#!/usr/bin/env python3
"""Deterministic from-scratch synthesizer for cat-cursor-rs sound effects.

Generates all 11 embedded mono 48 kHz 16-bit PCM WAV files in
`crates/audio/sounds/` using only the Python 3 standard library.
No external assets, samples, or services are used.

Usage:
  python3 crates/audio/scripts/generate_sounds.py
  python3 crates/audio/scripts/generate_sounds.py --check
  python3 crates/audio/scripts/generate_sounds.py --stats
  python3 crates/audio/scripts/generate_sounds.py --preview-zip preview.zip
"""

from __future__ import annotations

import argparse
import hashlib
import io
import math
import struct
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path

SR = 48_000
TWO_PI = 2.0 * math.pi


class Rng:
    """Deterministic SplitMix64 PRNG (independent of Python's random module)."""

    def __init__(self, seed: int) -> None:
        self.state = seed & 0xFFFFFFFFFFFFFFFF

    def next_u64(self) -> int:
        self.state = (self.state + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        return z ^ (z >> 31)

    def uniform(self) -> float:
        """Return a float in [-1.0, 1.0]."""
        return (self.next_u64() >> 11) * (2.0 / (1 << 53)) - 1.0


class Biquad:
    """Transposed Direct Form II biquad filter (Audio EQ Cookbook)."""

    def __init__(self) -> None:
        self.b0 = 1.0
        self.b1 = 0.0
        self.b2 = 0.0
        self.a1 = 0.0
        self.a2 = 0.0
        self.z1 = 0.0
        self.z2 = 0.0

    def _set(self, b0: float, b1: float, b2: float, a0: float, a1: float, a2: float) -> None:
        inv = 1.0 / a0
        self.b0 = b0 * inv
        self.b1 = b1 * inv
        self.b2 = b2 * inv
        self.a1 = a1 * inv
        self.a2 = a2 * inv

    def set_lowpass(self, fc: float, q: float = 0.7071) -> None:
        fc = max(20.0, min(0.42 * SR, fc))
        q = max(0.3, min(20.0, q))
        w0 = TWO_PI * fc / SR
        c = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * q)
        self._set((1.0 - c) * 0.5, 1.0 - c, (1.0 - c) * 0.5, 1.0 + alpha, -2.0 * c, 1.0 - alpha)

    def set_highpass(self, fc: float, q: float = 0.7071) -> None:
        fc = max(20.0, min(0.42 * SR, fc))
        q = max(0.3, min(20.0, q))
        w0 = TWO_PI * fc / SR
        c = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * q)
        self._set((1.0 + c) * 0.5, -(1.0 + c), (1.0 + c) * 0.5, 1.0 + alpha, -2.0 * c, 1.0 - alpha)

    def set_bandpass(self, fc: float, q: float = 2.0) -> None:
        """Constant 0 dB peak gain bandpass filter."""
        fc = max(30.0, min(0.42 * SR, fc))
        q = max(0.4, min(25.0, q))
        w0 = TWO_PI * fc / SR
        c = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * q)
        self._set(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha)

    def process(self, x: float) -> float:
        y = self.b0 * x + self.z1
        self.z1 = self.b1 * x - self.a1 * y + self.z2
        self.z2 = self.b2 * x - self.a2 * y
        return y


def clamp(x: float, lo: float, hi: float) -> float:
    return lo if x < lo else (hi if x > hi else x)


def smoothstep(t: float) -> float:
    t = clamp(t, 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def eval_curve(t: float, points: list[tuple[float, float]]) -> float:
    """Cosine-eased piecewise interpolation across (t_norm, value) points."""
    if t <= points[0][0]:
        return points[0][1]
    if t >= points[-1][0]:
        return points[-1][1]
    for i in range(len(points) - 1):
        t0, v0 = points[i]
        t1, v1 = points[i + 1]
        if t <= t1:
            if t1 <= t0:
                return v1
            u = (t - t0) / (t1 - t0)
            w = 0.5 - 0.5 * math.cos(math.pi * u)
            return v0 + (v1 - v0) * w
    return points[-1][1]


def soft_limit(x: float, knee: float) -> float:
    """Transparent soft saturation above `knee`, strictly bounded below 1.0."""
    ax = abs(x)
    if ax <= knee:
        return x
    excess = (ax - knee) / (1.0 - knee)
    limited = knee + (1.0 - knee) * math.tanh(excess)
    return limited if x >= 0.0 else -limited


def apply_fade(samples: list[float], fade_in_ms: float, fade_out_ms: float) -> None:
    n = len(samples)
    fi = min(n // 2, int(round(fade_in_ms * SR / 1000.0)))
    fo = min(n // 2, int(round(fade_out_ms * SR / 1000.0)))
    for i in range(fi):
        w = 0.5 - 0.5 * math.cos(math.pi * (i + 0.5) / fi)
        samples[i] *= w
    for i in range(fo):
        w = 0.5 - 0.5 * math.cos(math.pi * (i + 0.5) / fo)
        samples[n - 1 - i] *= w


def filter_buffer_lp(samples: list[float], fc: float, q: float = 0.7071) -> list[float]:
    flt = Biquad()
    flt.set_lowpass(fc, q)
    return [flt.process(x) for x in samples]


def filter_buffer_hp(samples: list[float], fc: float, q: float = 0.7071) -> list[float]:
    flt = Biquad()
    flt.set_highpass(fc, q)
    return [flt.process(x) for x in samples]


def finalize_clip(
    raw: list[float],
    target_rms_db: float,
    max_peak: float = 0.84,
    fade_in_ms: float = 6.0,
    fade_out_ms: float = 16.0,
    pad_start_ms: float = 3.0,
    pad_end_ms: float = 4.0,
    hp_hz: float = 45.0,
    lp_hz: float = 5500.0,
) -> list[int]:
    """Polish, normalize, edge-pad, and deterministically quantize a mono clip."""
    buf = list(raw)
    if hp_hz > 0.0:
        buf = filter_buffer_hp(buf, hp_hz, 0.7071)
    if lp_hz > 0.0:
        buf = filter_buffer_lp(buf, lp_hz, 0.7071)

    # Remove DC offset before fading.
    mean = sum(buf) / max(1, len(buf))
    buf = [x - mean for x in buf]
    apply_fade(buf, fade_in_ms, fade_out_ms)

    pad_s = int(round(pad_start_ms * SR / 1000.0))
    pad_e = int(round(pad_end_ms * SR / 1000.0))
    total_len = pad_s + len(buf) + pad_e

    # Scale to hit target whole-file RMS while preserving soft headroom.
    target_rms = 10.0 ** (target_rms_db / 20.0)
    energy = sum(x * x for x in buf)
    cur_rms = math.sqrt(energy / max(1, total_len))
    if cur_rms > 1e-12:
        gain = target_rms / cur_rms
    else:
        gain = 1.0

    # Apply gain and gentle soft-limiting if peaks exceed ceiling.
    scaled = [x * gain for x in buf]
    peak = max((abs(x) for x in scaled), default=0.0)
    if peak > max_peak:
        # Soft-compress peaks smoothly into [0.72 * max_peak, max_peak].
        knee = max_peak * 0.75
        scaled = [soft_limit(x / max_peak, knee / max_peak) * max_peak for x in scaled]
        # Re-check exact hard ceiling.
        peak2 = max((abs(x) for x in scaled), default=0.0)
        if peak2 > max_peak:
            s2 = max_peak / peak2
            scaled = [x * s2 for x in scaled]

    # Re-apply short micro-fade so soft-limiting cannot introduce boundary steps.
    apply_fade(scaled, min(fade_in_ms, 3.0), min(fade_out_ms, 5.0))

    padded = [0.0] * pad_s + scaled + [0.0] * pad_e

    # Deterministic symmetric quantization to signed 16-bit PCM.
    pcm: list[int] = []
    for x in padded:
        v = clamp(x, -0.999, 0.999) * 32767.0
        if v >= 0.0:
            q = int(math.floor(v + 0.5))
        else:
            q = -int(math.floor(-v + 0.5))
        pcm.append(max(-32767, min(32767, q)))
    return pcm


def encode_wav_pcm16(pcm: list[int]) -> bytes:
    """Encode mono 48 kHz 16-bit PCM samples as canonical 44-byte header WAV."""
    num_samples = len(pcm)
    data_size = num_samples * 2
    buf = io.BytesIO()
    buf.write(b"RIFF")
    buf.write(struct.pack("<I", 36 + data_size))
    buf.write(b"WAVE")
    buf.write(b"fmt ")
    buf.write(struct.pack("<IHHIIHH", 16, 1, 1, SR, SR * 2, 2, 16))
    buf.write(b"data")
    buf.write(struct.pack("<I", data_size))
    buf.write(struct.pack(f"<{num_samples}h", *pcm))
    return buf.getvalue()


@dataclass(frozen=True)
class FormantSpec:
    freq_curve: list[tuple[float, float]]
    q: float
    gain: float


def render_formant_syllable(
    duration: float,
    f0_curve: list[tuple[float, float]],
    amp_curve: list[tuple[float, float]],
    formants: list[FormantSpec],
    *,
    tilt: float = 1.35,
    max_harmonics: int = 14,
    vibrato_hz: float = 5.5,
    vibrato_depth: float = 0.014,
    vibrato_onset: float = 0.25,
    breath_gain: float = 0.06,
    breath_fc: float = 1350.0,
    am_hz: float = 0.0,
    am_depth: float = 0.0,
    body_mix: float = 0.16,
    warmth_drive: float = 1.15,
    seed: int = 1,
) -> list[float]:
    """Synthesize a smooth vocal syllable via bandlimited glottal source + formants."""
    n = int(round(duration * SR))
    out = [0.0] * n
    rng = Rng(seed)

    f_filters = [Biquad() for _ in formants]
    breath_bp = Biquad()
    breath_bp.set_bandpass(breath_fc, 1.3)
    body_lp = Biquad()
    body_lp.set_lowpass(420.0, 0.7071)

    phase = 0.0
    vib_phase = 0.0
    am_phase = 0.0
    update_step = 16

    for i in range(n):
        u = i / max(1, n - 1)
        f0 = eval_curve(u, f0_curve)
        amp = eval_curve(u, amp_curve)

        # Gentle vibrato fades in smoothly after onset.
        if vibrato_depth > 0.0:
            vib_env = smoothstep((u - vibrato_onset) / max(0.05, 1.0 - vibrato_onset))
            vib_phase += TWO_PI * vibrato_hz / SR
            f0 *= 1.0 + vibrato_depth * vib_env * math.sin(vib_phase)

        if i % update_step == 0:
            for flt, spec in zip(f_filters, formants):
                fc = eval_curve(u, spec.freq_curve)
                flt.set_bandpass(fc, spec.q)

        phase += TWO_PI * f0 / SR
        if phase >= TWO_PI:
            phase -= TWO_PI

        # Bandlimited additive glottal pulse (zero aliasing, smooth spectral tilt).
        k_limit = min(max_harmonics, max(2, int(5200.0 / max(f0, 60.0))))
        glottal = 0.0
        for k in range(1, k_limit + 1):
            glottal += math.sin(k * phase) / (k ** tilt)
        glottal = math.tanh(warmth_drive * glottal)

        # Subtle airy breath component shaped by bandpass noise.
        breath = breath_bp.process(rng.uniform()) * breath_gain

        excite = glottal + breath
        formant_sum = 0.0
        for flt, spec in zip(f_filters, formants):
            formant_sum += flt.process(excite) * spec.gain

        # Blend a touch of low-passed fundamental body for cozy warmth.
        sample = formant_sum + body_lp.process(glottal) * body_mix

        if am_depth > 0.0 and am_hz > 0.0:
            am_phase += TWO_PI * am_hz / SR
            mod = 1.0 - am_depth * 0.5 * (1.0 - math.cos(am_phase))
            sample *= mod

        out[i] = sample * amp

    return out


def mix_at(dst: list[float], src: list[float], offset_s: float, gain: float = 1.0) -> None:
    start = int(round(offset_s * SR))
    end = min(len(dst), start + len(src))
    for i in range(max(0, start), end):
        dst[i] += src[i - start] * gain


# ---------------------------------------------------------------------------
# Sound effects (non-voice)
# ---------------------------------------------------------------------------


def synth_tap() -> list[int]:
    """Left click: short, soft, rounded marimba/paw-pad tap (~0.050 s)."""
    dur = 0.0445
    n = int(round(dur * SR))
    out = [0.0] * n
    rng = Rng(1001)
    puff_bp = Biquad()
    puff_bp.set_bandpass(1350.0, 1.5)

    phase = 0.0
    for i in range(n):
        t = i / SR
        # Smooth downward pitch drop gives a soft tactile pop.
        f0 = 205.0 + 235.0 * math.exp(-t / 0.0085)
        phase += TWO_PI * f0 / SR
        attack = smoothstep(t / 0.0018)
        body_env = attack * math.exp(-t / 0.0115)
        body = (math.sin(phase) + 0.22 * math.sin(2.0 * phase)) * body_env

        # Subtle muffled paw-pad touch transient.
        puff_env = smoothstep(t / 0.0012) * math.exp(-t / 0.0038)
        puff = puff_bp.process(rng.uniform()) * 0.28 * puff_env

        out[i] = body + puff

    return finalize_clip(
        out,
        target_rms_db=-17.5,
        max_peak=0.68,
        fade_in_ms=1.8,
        fade_out_ms=6.5,
        pad_start_ms=2.5,
        pad_end_ms=3.0,
        hp_hz=70.0,
        lp_hz=3800.0,
    )


def synth_tap2() -> list[int]:
    """Right click: slightly deeper, warmer wooden/bubble tap (~0.058 s)."""
    dur = 0.0525
    n = int(round(dur * SR))
    out = [0.0] * n
    rng = Rng(1002)
    puff_bp = Biquad()
    puff_bp.set_bandpass(1050.0, 1.4)

    phase1 = 0.0
    phase2 = 0.0
    for i in range(n):
        t = i / SR
        # Lower pitch contour than left click so left/right are distinct by ear.
        f0 = 172.0 + 180.0 * math.exp(-t / 0.0105)
        phase1 += TWO_PI * f0 / SR
        phase2 += TWO_PI * (f0 * 1.498) / SR  # soft warm fifth overtone
        attack = smoothstep(t / 0.0020)
        env = attack * math.exp(-t / 0.0135)
        body = (math.sin(phase1) + 0.30 * math.sin(phase2) * math.exp(-t / 0.009)) * env

        puff_env = smoothstep(t / 0.0014) * math.exp(-t / 0.0042)
        puff = puff_bp.process(rng.uniform()) * 0.28 * puff_env

        out[i] = body + puff

    return finalize_clip(
        out,
        target_rms_db=-17.5,
        max_peak=0.66,
        fade_in_ms=2.0,
        fade_out_ms=8.0,
        pad_start_ms=2.5,
        pad_end_ms=3.0,
        hp_hz=60.0,
        lp_hz=3500.0,
    )


def synth_roll() -> list[int]:
    """Scroll / tumble: breezy soft whoosh with playful arched wooden bumps (~0.48 s)."""
    dur = 0.465
    n = int(round(dur * SR))
    out = [0.0] * n
    rng = Rng(1003)

    whoosh_bp = Biquad()
    whoosh_lp = Biquad()
    whoosh_lp.set_lowpass(1900.0, 0.7071)

    for i in range(n):
        u = i / max(1, n - 1)
        if i % 16 == 0:
            fc = eval_curve(u, [(0.0, 260.0), (0.35, 760.0), (0.68, 620.0), (1.0, 240.0)])
            whoosh_bp.set_bandpass(fc, 2.0)
        env = eval_curve(u, [(0.0, 0.0), (0.14, 0.65), (0.48, 1.0), (0.82, 0.55), (1.0, 0.0)])
        w = whoosh_lp.process(whoosh_bp.process(rng.uniform()))
        out[i] = w * 0.65 * env

    # Layer 4 soft tumbling bubble-marimba pulses across the roll arc.
    bumps = [
        (0.035, 255.0, 340.0, 0.095, 0.60),
        (0.135, 320.0, 440.0, 0.100, 0.85),
        (0.245, 390.0, 515.0, 0.105, 0.90),
        (0.350, 295.0, 365.0, 0.105, 0.62),
    ]
    for offset, f_start, f_peak, bdur, gain in bumps:
        bn = int(round(bdur * SR))
        ph = 0.0
        bump_buf = [0.0] * bn
        for j in range(bn):
            t = j / SR
            u = j / max(1, bn - 1)
            f = f_start + (f_peak - f_start) * math.sin(math.pi * u)
            ph += TWO_PI * f / SR
            env = smoothstep(t / 0.006) * math.exp(-t / 0.026) * (1.0 - smoothstep((u - 0.75) / 0.25))
            bump_buf[j] = (math.sin(ph) + 0.18 * math.sin(2.0 * ph)) * env
        mix_at(out, bump_buf, offset, gain)

    return finalize_clip(
        out,
        target_rms_db=-16.2,
        max_peak=0.76,
        fade_in_ms=10.0,
        fade_out_ms=35.0,
        pad_start_ms=5.0,
        pad_end_ms=10.0,
        hp_hz=65.0,
        lp_hz=3600.0,
    )


def synth_purr() -> list[int]:
    """Purr: warm, cozy two-breath cat purr with ~25.5 Hz soft pulse + airy whisper (~1.75 s)."""
    dur = 1.72
    n = int(round(dur * SR))
    out = [0.0] * n
    rng = Rng(1004)

    chest_bp = Biquad()
    chest_bp.set_bandpass(135.0, 1.8)
    throat_bp = Biquad()
    throat_bp.set_bandpass(320.0, 1.6)
    air_bp = Biquad()
    air_bp.set_bandpass(520.0, 1.2)
    warm_lp = Biquad()
    warm_lp.set_lowpass(1050.0, 0.7071)

    pulse_phase = 0.0
    sub_phase = 0.0

    for i in range(n):
        u = i / max(1, n - 1)
        # Two gentle breathing swells (inhale + exhale).
        breath_env = eval_curve(
            u,
            [
                (0.00, 0.00),
                (0.08, 0.78),
                (0.24, 1.00),
                (0.42, 0.72),
                (0.48, 0.34),
                (0.56, 0.80),
                (0.74, 0.96),
                (0.90, 0.62),
                (1.00, 0.00),
            ],
        )

        # Organic gentle rate variation between inhale (~26.5 Hz) and exhale (~24.5 Hz).
        rate = 25.5 + 1.1 * math.sin(TWO_PI * u)
        pulse_phase += TWO_PI * rate / SR
        if pulse_phase >= TWO_PI:
            pulse_phase -= TWO_PI

        # Smooth rounded motor pulse (not a sharp click).
        pulse = (0.5 + 0.5 * math.sin(pulse_phase)) ** 2.6

        # Warm chest harmonics driven by the purr pulse.
        sub_phase += TWO_PI * (rate * 3.0) / SR
        if sub_phase >= TWO_PI:
            sub_phase -= TWO_PI
        motor_tone = (
            0.55 * math.sin(pulse_phase)
            + 0.45 * math.sin(2.0 * pulse_phase)
            + 0.35 * math.sin(sub_phase)
            + 0.20 * math.sin(4.0 * pulse_phase)
        )
        chest = chest_bp.process(motor_tone * (0.45 + 0.55 * pulse))

        # Soft breathy fuzz modulated by the purr pulse.
        noise = rng.uniform()
        throat = throat_bp.process(noise) * (0.30 + 0.70 * pulse)
        air = air_bp.process(noise) * (0.40 + 0.60 * pulse)

        mixed = warm_lp.process(chest * 1.05 + throat * 0.78 + air * 0.36)
        out[i] = mixed * breath_env

    return finalize_clip(
        out,
        target_rms_db=-16.0,
        max_peak=0.72,
        fade_in_ms=50.0,
        fade_out_ms=100.0,
        pad_start_ms=10.0,
        pad_end_ms=20.0,
        hp_hz=40.0,
        lp_hz=1650.0,
    )


def synth_fall() -> list[int]:
    """Dizzy faint / fall: cute warbly descending slide + soft cushioned thump (~1.45 s)."""
    dur = 1.42
    n = int(round(dur * SR))
    out = [0.0] * n
    rng = Rng(1005)

    # Part 1: Soft flute-like dizzy descending glissando with playful wobble (0.00 - 0.94 s).
    slide_dur = 0.94
    sn = int(round(slide_dur * SR))
    slide_buf = [0.0] * sn
    air_bp = Biquad()
    air_bp.set_bandpass(900.0, 1.8)
    ph = 0.0
    wob_ph = 0.0
    for i in range(sn):
        u = i / max(1, sn - 1)
        base_f = eval_curve(
            u,
            [
                (0.00, 620.0),
                (0.14, 650.0),
                (0.42, 470.0),
                (0.74, 300.0),
                (1.00, 185.0),
            ],
        )
        wob_rate = 7.8 - 2.4 * u
        wob_ph += TWO_PI * wob_rate / SR
        wob_env = smoothstep(u / 0.12) * (1.0 - 0.35 * u)
        f = base_f * (1.0 + 0.055 * wob_env * math.sin(wob_ph))

        ph += TWO_PI * f / SR
        env = eval_curve(
            u,
            [(0.0, 0.0), (0.06, 0.92), (0.30, 1.0), (0.78, 0.72), (0.94, 0.25), (1.0, 0.0)],
        )
        # Soft ocarina timbre (mostly fundamental + gentle 2nd harmonic + light breath).
        tone = math.sin(ph) + 0.24 * math.sin(2.0 * ph) + 0.06 * math.sin(3.0 * ph)
        breath = air_bp.process(rng.uniform()) * 0.10
        slide_buf[i] = (tone + breath) * env * 0.75

    mix_at(out, slide_buf, 0.015, 1.0)

    # Part 2: Tiny pause, then soft cushioned rug-plop (0.98 - 1.36 s).
    thump_dur = 0.36
    tn = int(round(thump_dur * SR))
    thump_buf = [0.0] * tn
    plop_lp = Biquad()
    plop_lp.set_lowpass(260.0, 1.1)
    ph_t = 0.0
    for i in range(tn):
        t = i / SR
        f = 56.0 + 98.0 * math.exp(-t / 0.032)
        ph_t += TWO_PI * f / SR
        env = smoothstep(t / 0.007) * math.exp(-t / 0.072)
        body = (math.sin(ph_t) + 0.22 * math.sin(2.0 * ph_t) * math.exp(-t / 0.03)) * env
        puff = plop_lp.process(rng.uniform()) * 0.45 * smoothstep(t / 0.006) * math.exp(-t / 0.045)
        thump_buf[i] = (body + puff) * 0.95

    mix_at(out, thump_buf, 0.98, 1.0)

    return finalize_clip(
        out,
        target_rms_db=-16.0,
        max_peak=0.80,
        fade_in_ms=12.0,
        fade_out_ms=45.0,
        pad_start_ms=10.0,
        pad_end_ms=20.0,
        hp_hz=40.0,
        lp_hz=3200.0,
    )


# ---------------------------------------------------------------------------
# Animal voices (2 candidates per animal: A = selected, B = alternate)
# ---------------------------------------------------------------------------


def synth_voice_cat_a() -> list[int]:
    """Cat candidate A (selected): sweet melodic kitten 'mi-aa-o~' (~0.62 s)."""
    raw = render_formant_syllable(
        duration=0.59,
        f0_curve=[
            (0.00, 440.0),
            (0.14, 650.0),
            (0.32, 710.0),
            (0.60, 565.0),
            (0.84, 435.0),
            (1.00, 380.0),
        ],
        amp_curve=[
            (0.00, 0.00),
            (0.08, 0.62),  # gentle closed 'm' nasal onset
            (0.22, 1.00),  # open 'aa' peak
            (0.56, 0.90),
            (0.82, 0.48),
            (1.00, 0.00),
        ],
        formants=[
            FormantSpec([(0.0, 340.0), (0.14, 520.0), (0.30, 860.0), (0.64, 640.0), (1.0, 390.0)], q=4.8, gain=1.15),
            FormantSpec([(0.0, 1950.0), (0.16, 2150.0), (0.34, 1520.0), (0.70, 1040.0), (1.0, 860.0)], q=5.2, gain=0.82),
            FormantSpec([(0.0, 2750.0), (0.45, 2550.0), (1.0, 2300.0)], q=5.5, gain=0.28),
        ],
        tilt=1.12,
        vibrato_hz=5.8,
        vibrato_depth=0.015,
        vibrato_onset=0.32,
        breath_gain=0.045,
        breath_fc=1550.0,
        body_mix=0.14,
        warmth_drive=1.25,
        seed=2101,
    )
    return finalize_clip(
        raw,
        target_rms_db=-15.5,
        max_peak=0.80,
        fade_in_ms=10.0,
        fade_out_ms=42.0,
        pad_start_ms=10.0,
        pad_end_ms=20.0,
        hp_hz=90.0,
        lp_hz=3900.0,
    )


def synth_voice_cat_b() -> list[int]:
    """Cat candidate B: short curious trill-chirp 'mrr-meow?' (~0.52 s)."""
    raw = render_formant_syllable(
        duration=0.49,
        f0_curve=[
            (0.00, 410.0),
            (0.24, 500.0),
            (0.55, 680.0),
            (0.82, 760.0),
            (1.00, 680.0),
        ],
        amp_curve=[
            (0.00, 0.00),
            (0.10, 0.70),
            (0.28, 0.85),
            (0.52, 1.00),
            (0.84, 0.62),
            (1.00, 0.00),
        ],
        formants=[
            FormantSpec([(0.0, 350.0), (0.35, 810.0), (0.80, 600.0), (1.0, 460.0)], q=4.6, gain=1.10),
            FormantSpec([(0.0, 1850.0), (0.40, 1580.0), (1.0, 1280.0)], q=5.0, gain=0.78),
            FormantSpec([(0.0, 2650.0), (1.0, 2450.0)], q=5.2, gain=0.25),
        ],
        tilt=1.18,
        vibrato_hz=24.0,
        vibrato_depth=0.020,
        vibrato_onset=0.0,
        am_hz=26.0,
        am_depth=0.22,
        breath_gain=0.05,
        body_mix=0.16,
        warmth_drive=1.22,
        seed=2102,
    )
    return finalize_clip(
        raw,
        target_rms_db=-15.5,
        max_peak=0.80,
        fade_in_ms=10.0,
        fade_out_ms=35.0,
        pad_start_ms=10.0,
        pad_end_ms=20.0,
        hp_hz=90.0,
        lp_hz=3800.0,
    )


def synth_voice_fox_a() -> list[int]:
    """Fox candidate A (selected): nimble cheeky rising-falling fox yip 'yi-a!' (~0.42 s)."""
    raw = render_formant_syllable(
        duration=0.395,
        f0_curve=[
            (0.00, 560.0),
            (0.20, 920.0),
            (0.42, 1020.0),
            (0.72, 740.0),
            (1.00, 520.0),
        ],
        amp_curve=[
            (0.00, 0.00),
            (0.09, 0.92),
            (0.32, 1.00),
            (0.68, 0.65),
            (0.88, 0.30),
            (1.00, 0.00),
        ],
        formants=[
            FormantSpec([(0.0, 480.0), (0.34, 840.0), (0.75, 620.0), (1.0, 460.0)], q=4.6, gain=1.08),
            FormantSpec([(0.0, 2150.0), (0.36, 1780.0), (1.0, 1380.0)], q=5.0, gain=0.80),
            FormantSpec([(0.0, 2900.0), (1.0, 2550.0)], q=5.2, gain=0.24),
        ],
        tilt=1.22,
        vibrato_hz=8.5,
        vibrato_depth=0.018,
        vibrato_onset=0.18,
        breath_gain=0.075,
        breath_fc=1750.0,
        body_mix=0.14,
        warmth_drive=1.22,
        seed=2201,
    )
    return finalize_clip(
        raw,
        target_rms_db=-15.8,
        max_peak=0.80,
        fade_in_ms=7.0,
        fade_out_ms=30.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=110.0,
        lp_hz=3700.0,
    )


def synth_voice_fox_b() -> list[int]:
    """Fox candidate B: playful 3-pulse fox chitter-laugh 'he-he-he!' (~0.46 s)."""
    dur = 0.435
    out = [0.0] * int(round(dur * SR))

    pulses = [
        (0.005, 0.115, 620.0, 880.0, 0.80, 2202),
        (0.145, 0.120, 680.0, 960.0, 0.94, 2203),
        (0.290, 0.135, 650.0, 910.0, 1.00, 2204),
    ]
    for offset, pdur, f_lo, f_hi, gain, seed in pulses:
        seg = render_formant_syllable(
            duration=pdur,
            f0_curve=[(0.0, f_lo), (0.38, f_hi), (1.0, f_lo * 0.92)],
            amp_curve=[(0.0, 0.0), (0.16, 1.0), (0.55, 0.88), (1.0, 0.0)],
            formants=[
                FormantSpec([(0.0, 520.0), (0.45, 780.0), (1.0, 540.0)], q=4.2, gain=1.0),
                FormantSpec([(0.0, 1980.0), (0.45, 1720.0), (1.0, 1480.0)], q=4.6, gain=0.72),
                FormantSpec([(0.0, 2750.0), (1.0, 2500.0)], q=5.0, gain=0.20),
            ],
            tilt=1.32,
            vibrato_depth=0.0,
            breath_gain=0.09,
            breath_fc=1650.0,
            body_mix=0.16,
            seed=seed,
        )
        mix_at(out, seg, offset, gain)

    return finalize_clip(
        out,
        target_rms_db=-15.8,
        max_peak=0.80,
        fade_in_ms=6.0,
        fade_out_ms=26.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=110.0,
        lp_hz=3600.0,
    )


def synth_voice_bunny_a() -> list[int]:
    """Bunny candidate A (selected): velvet-soft delicate double 'pu-chuu' squeak (~0.38 s)."""
    dur = 0.355
    out = [0.0] * int(round(dur * SR))

    # Very soft flute-like harmonic rolloff + lower LP cutoff so it's cozy & never shrill.
    squeak1 = render_formant_syllable(
        duration=0.125,
        f0_curve=[(0.0, 590.0), (0.48, 760.0), (1.0, 670.0)],
        amp_curve=[(0.0, 0.0), (0.20, 0.90), (0.58, 1.0), (0.88, 0.38), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 420.0), (0.5, 560.0), (1.0, 450.0)], q=2.8, gain=0.95),
            FormantSpec([(0.0, 1280.0), (0.5, 1480.0), (1.0, 1240.0)], q=3.2, gain=0.45),
        ],
        tilt=2.60,
        max_harmonics=5,
        vibrato_hz=6.5,
        vibrato_depth=0.008,
        vibrato_onset=0.25,
        breath_gain=0.055,
        breath_fc=1250.0,
        body_mix=0.52,
        warmth_drive=0.85,
        seed=2301,
    )
    squeak2 = render_formant_syllable(
        duration=0.145,
        f0_curve=[(0.0, 660.0), (0.44, 850.0), (0.78, 790.0), (1.0, 690.0)],
        amp_curve=[(0.0, 0.0), (0.18, 0.94), (0.54, 1.0), (0.86, 0.40), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 440.0), (0.5, 580.0), (1.0, 460.0)], q=2.8, gain=0.95),
            FormantSpec([(0.0, 1340.0), (0.5, 1540.0), (1.0, 1280.0)], q=3.2, gain=0.45),
        ],
        tilt=2.65,
        max_harmonics=5,
        vibrato_hz=7.0,
        vibrato_depth=0.010,
        vibrato_onset=0.25,
        breath_gain=0.055,
        breath_fc=1300.0,
        body_mix=0.52,
        warmth_drive=0.85,
        seed=2302,
    )
    mix_at(out, squeak1, 0.005, 0.86)
    mix_at(out, squeak2, 0.185, 1.00)

    return finalize_clip(
        out,
        target_rms_db=-16.5,
        max_peak=0.72,
        fade_in_ms=7.0,
        fade_out_ms=24.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=110.0,
        lp_hz=2300.0,
    )


def synth_voice_bunny_b() -> list[int]:
    """Bunny candidate B: single soft rounded nose-whimper chirp (~0.32 s)."""
    raw = render_formant_syllable(
        duration=0.295,
        f0_curve=[(0.0, 560.0), (0.34, 790.0), (0.68, 740.0), (1.0, 610.0)],
        amp_curve=[(0.0, 0.0), (0.14, 0.90), (0.46, 1.0), (0.80, 0.50), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 400.0), (0.45, 550.0), (1.0, 420.0)], q=2.8, gain=0.95),
            FormantSpec([(0.0, 1220.0), (0.45, 1440.0), (1.0, 1180.0)], q=3.2, gain=0.45),
        ],
        tilt=2.65,
        max_harmonics=5,
        vibrato_hz=6.5,
        vibrato_depth=0.009,
        vibrato_onset=0.25,
        breath_gain=0.06,
        breath_fc=1200.0,
        body_mix=0.55,
        warmth_drive=0.85,
        seed=2303,
    )
    return finalize_clip(
        raw,
        target_rms_db=-16.5,
        max_peak=0.72,
        fade_in_ms=8.0,
        fade_out_ms=26.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=110.0,
        lp_hz=2250.0,
    )


def synth_voice_bear_a() -> list[int]:
    """Bear candidate A (selected): deep, warm, cuddly honey-bear hum 'mm-hmm~' (~0.76 s)."""
    raw = render_formant_syllable(
        duration=0.73,
        f0_curve=[
            (0.00, 148.0),
            (0.22, 182.0),
            (0.46, 174.0),
            (0.76, 146.0),
            (1.00, 126.0),
        ],
        amp_curve=[
            (0.00, 0.00),
            (0.10, 0.82),
            (0.32, 1.00),
            (0.68, 0.84),
            (0.88, 0.44),
            (1.00, 0.00),
        ],
        formants=[
            FormantSpec([(0.0, 310.0), (0.35, 420.0), (0.75, 360.0), (1.0, 290.0)], q=3.4, gain=1.20),
            FormantSpec([(0.0, 680.0), (0.35, 820.0), (0.75, 700.0), (1.0, 610.0)], q=4.0, gain=0.65),
            FormantSpec([(0.0, 1850.0), (1.0, 1650.0)], q=4.5, gain=0.14),
        ],
        tilt=1.42,
        max_harmonics=12,
        vibrato_hz=4.5,
        vibrato_depth=0.014,
        vibrato_onset=0.25,
        am_hz=20.0,
        am_depth=0.16,  # subtle warm bear-chest rumble
        breath_gain=0.05,
        breath_fc=620.0,
        body_mix=0.35,
        warmth_drive=1.20,
        seed=2401,
    )
    return finalize_clip(
        raw,
        target_rms_db=-15.5,
        max_peak=0.78,
        fade_in_ms=16.0,
        fade_out_ms=65.0,
        pad_start_ms=10.0,
        pad_end_ms=20.0,
        hp_hz=45.0,
        lp_hz=2200.0,
    )


def synth_voice_bear_b() -> list[int]:
    """Bear candidate B: friendly two-beat teddy-cub grunt 'hm-hmm~' (~0.72 s)."""
    dur = 0.69
    out = [0.0] * int(round(dur * SR))

    g1 = render_formant_syllable(
        duration=0.22,
        f0_curve=[(0.0, 155.0), (0.45, 192.0), (1.0, 162.0)],
        amp_curve=[(0.0, 0.0), (0.16, 0.90), (0.55, 1.0), (0.85, 0.45), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 320.0), (0.5, 430.0), (1.0, 340.0)], q=3.4, gain=1.15),
            FormantSpec([(0.0, 700.0), (0.5, 860.0), (1.0, 680.0)], q=4.0, gain=0.62),
            FormantSpec([(0.0, 1850.0), (1.0, 1700.0)], q=4.5, gain=0.14),
        ],
        tilt=1.45,
        am_hz=22.0,
        am_depth=0.15,
        breath_gain=0.055,
        breath_fc=650.0,
        body_mix=0.34,
        seed=2402,
    )
    g2 = render_formant_syllable(
        duration=0.38,
        f0_curve=[(0.0, 160.0), (0.30, 186.0), (0.72, 152.0), (1.0, 132.0)],
        amp_curve=[(0.0, 0.0), (0.14, 0.95), (0.46, 1.0), (0.82, 0.48), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 330.0), (0.35, 415.0), (1.0, 300.0)], q=3.4, gain=1.18),
            FormantSpec([(0.0, 720.0), (0.35, 830.0), (1.0, 620.0)], q=4.0, gain=0.62),
            FormantSpec([(0.0, 1800.0), (1.0, 1620.0)], q=4.5, gain=0.14),
        ],
        tilt=1.42,
        am_hz=19.0,
        am_depth=0.18,
        breath_gain=0.05,
        breath_fc=600.0,
        body_mix=0.36,
        seed=2403,
    )
    mix_at(out, g1, 0.010, 0.85)
    mix_at(out, g2, 0.275, 1.00)

    return finalize_clip(
        out,
        target_rms_db=-15.5,
        max_peak=0.78,
        fade_in_ms=12.0,
        fade_out_ms=50.0,
        pad_start_ms=10.0,
        pad_end_ms=20.0,
        hp_hz=45.0,
        lp_hz=2200.0,
    )


def synth_voice_dog_a() -> list[int]:
    """Dog candidate A (selected): bouncy cheerful puppy double-woof 'wof-wof!' (~0.48 s)."""
    dur = 0.455
    out = [0.0] * int(round(dur * SR))

    woof1 = render_formant_syllable(
        duration=0.165,
        f0_curve=[(0.0, 210.0), (0.20, 355.0), (0.58, 285.0), (1.0, 190.0)],
        amp_curve=[(0.0, 0.0), (0.08, 1.0), (0.36, 0.92), (0.72, 0.34), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 420.0), (0.22, 680.0), (0.70, 450.0), (1.0, 350.0)], q=3.8, gain=1.18),
            FormantSpec([(0.0, 880.0), (0.22, 1200.0), (0.70, 840.0), (1.0, 720.0)], q=4.2, gain=0.78),
            FormantSpec([(0.0, 2150.0), (1.0, 1850.0)], q=4.6, gain=0.20),
        ],
        tilt=1.22,
        vibrato_hz=5.5,
        vibrato_depth=0.006,
        breath_gain=0.12,
        breath_fc=1000.0,
        body_mix=0.26,
        warmth_drive=1.28,
        seed=2501,
    )
    woof2 = render_formant_syllable(
        duration=0.195,
        f0_curve=[(0.0, 235.0), (0.18, 395.0), (0.56, 310.0), (1.0, 200.0)],
        amp_curve=[(0.0, 0.0), (0.08, 1.0), (0.38, 0.94), (0.74, 0.36), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 440.0), (0.20, 720.0), (0.70, 460.0), (1.0, 360.0)], q=3.8, gain=1.18),
            FormantSpec([(0.0, 920.0), (0.20, 1260.0), (0.70, 860.0), (1.0, 740.0)], q=4.2, gain=0.78),
            FormantSpec([(0.0, 2200.0), (1.0, 1900.0)], q=4.6, gain=0.20),
        ],
        tilt=1.22,
        vibrato_hz=5.5,
        vibrato_depth=0.006,
        breath_gain=0.12,
        breath_fc=1050.0,
        body_mix=0.26,
        warmth_drive=1.28,
        seed=2502,
    )
    mix_at(out, woof1, 0.005, 0.88)
    mix_at(out, woof2, 0.225, 1.00)

    return finalize_clip(
        out,
        target_rms_db=-15.6,
        max_peak=0.80,
        fade_in_ms=5.0,
        fade_out_ms=26.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=65.0,
        lp_hz=3100.0,
    )


def synth_voice_dog_b() -> list[int]:
    """Dog candidate B: single warm rounded puppy 'woof!' (~0.36 s)."""
    raw = render_formant_syllable(
        duration=0.335,
        f0_curve=[(0.0, 245.0), (0.20, 415.0), (0.50, 345.0), (0.82, 240.0), (1.0, 195.0)],
        amp_curve=[(0.0, 0.0), (0.10, 1.0), (0.36, 0.94), (0.72, 0.45), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 450.0), (0.24, 680.0), (0.72, 460.0), (1.0, 360.0)], q=3.4, gain=1.15),
            FormantSpec([(0.0, 940.0), (0.24, 1250.0), (0.72, 880.0), (1.0, 740.0)], q=3.8, gain=0.72),
            FormantSpec([(0.0, 2250.0), (1.0, 1950.0)], q=4.5, gain=0.18),
        ],
        tilt=1.35,
        vibrato_hz=5.5,
        vibrato_depth=0.008,
        breath_gain=0.11,
        breath_fc=1050.0,
        body_mix=0.28,
        seed=2503,
    )
    return finalize_clip(
        raw,
        target_rms_db=-15.6,
        max_peak=0.80,
        fade_in_ms=6.0,
        fade_out_ms=30.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=70.0,
        lp_hz=3100.0,
    )


def synth_voice_picture_a() -> list[int]:
    """Picture/Frog candidate A (selected): cute bubbly two-pulse frog ribbit 'gu-gua!' (~0.34 s)."""
    dur = 0.315
    out = [0.0] * int(round(dur * SR))

    # Pulse 1: short bubbly throat croak 'gu'
    p1 = render_formant_syllable(
        duration=0.115,
        f0_curve=[(0.0, 195.0), (0.55, 310.0), (1.0, 275.0)],
        amp_curve=[(0.0, 0.0), (0.15, 0.95), (0.60, 1.0), (0.88, 0.35), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 380.0), (0.65, 760.0), (1.0, 640.0)], q=4.6, gain=1.05),
            FormantSpec([(0.0, 920.0), (0.65, 1420.0), (1.0, 1200.0)], q=4.8, gain=0.72),
            FormantSpec([(0.0, 2100.0), (1.0, 2200.0)], q=5.0, gain=0.15),
        ],
        tilt=1.45,
        am_hz=38.0,
        am_depth=0.45,  # unmistakable playful frog ribbit bubble texture
        breath_gain=0.03,
        body_mix=0.25,
        seed=2601,
    )
    # Pulse 2: brighter upward croak-pop 'gua!'
    p2 = render_formant_syllable(
        duration=0.145,
        f0_curve=[(0.0, 225.0), (0.48, 430.0), (0.82, 390.0), (1.0, 310.0)],
        amp_curve=[(0.0, 0.0), (0.12, 1.0), (0.56, 0.96), (0.86, 0.38), (1.0, 0.0)],
        formants=[
            FormantSpec([(0.0, 420.0), (0.55, 920.0), (1.0, 700.0)], q=4.6, gain=1.05),
            FormantSpec([(0.0, 1020.0), (0.55, 1680.0), (1.0, 1340.0)], q=4.8, gain=0.75),
            FormantSpec([(0.0, 2200.0), (1.0, 2350.0)], q=5.0, gain=0.16),
        ],
        tilt=1.45,
        am_hz=42.0,
        am_depth=0.40,
        breath_gain=0.03,
        body_mix=0.24,
        seed=2602,
    )
    mix_at(out, p1, 0.005, 0.85)
    mix_at(out, p2, 0.145, 1.00)

    return finalize_clip(
        out,
        target_rms_db=-15.8,
        max_peak=0.78,
        fade_in_ms=5.0,
        fade_out_ms=22.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=75.0,
        lp_hz=3400.0,
    )


def synth_voice_picture_b() -> list[int]:
    """Picture/Frog candidate B: cheerful bouncy sticker bubble-pop 'boing-pop!' (~0.30 s)."""
    dur = 0.275
    n = int(round(dur * SR))
    out = [0.0] * n

    # Two-stage friendly bubble-drop chirp (pure, clean, cute sticker sound).
    notes = [
        (0.005, 0.105, 340.0, 560.0, 0.80),
        (0.105, 0.155, 520.0, 820.0, 1.00),
    ]
    for offset, ndur, f0, f1, gain in notes:
        nn = int(round(ndur * SR))
        nbuf = [0.0] * nn
        ph = 0.0
        for i in range(nn):
            t = i / SR
            u = i / max(1, nn - 1)
            f = f0 + (f1 - f0) * smoothstep(u)
            ph += TWO_PI * f / SR
            env = smoothstep(t / 0.008) * math.exp(-t / (ndur * 0.42)) * (1.0 - smoothstep((u - 0.78) / 0.22))
            nbuf[i] = (math.sin(ph) + 0.22 * math.sin(2.0 * ph) + 0.06 * math.sin(3.0 * ph)) * env
        mix_at(out, nbuf, offset, gain)

    return finalize_clip(
        out,
        target_rms_db=-16.0,
        max_peak=0.78,
        fade_in_ms=6.0,
        fade_out_ms=22.0,
        pad_start_ms=10.0,
        pad_end_ms=15.0,
        hp_hz=80.0,
        lp_hz=3600.0,
    )


# ---------------------------------------------------------------------------
# Registry
# ---------------------------------------------------------------------------

# The 11 embedded files committed to `crates/audio/sounds/`.
SELECTED_SOUNDS: list[tuple[str, callable]] = [
    ("tap.wav", synth_tap),
    ("tap2.wav", synth_tap2),
    ("roll.wav", synth_roll),
    ("purr.wav", synth_purr),
    ("fall.wav", synth_fall),
    ("voice-cat.wav", synth_voice_cat_a),
    ("voice-fox.wav", synth_voice_fox_a),
    ("voice-bunny.wav", synth_voice_bunny_a),
    ("voice-bear.wav", synth_voice_bear_a),
    ("voice-dog.wav", synth_voice_dog_a),
    ("voice-picture.wav", synth_voice_picture_a),
]

# Preview ZIP mapping: Chinese names grouped by usage, including 2 candidates per voice.
PREVIEW_ENTRIES: list[tuple[str, callable, str]] = [
    ("01-左键点击.wav", synth_tap, "tap.wav（已采用）"),
    ("02-右键点击.wav", synth_tap2, "tap2.wav（已采用）"),
    ("03-滚轮滚动.wav", synth_roll, "roll.wav（已采用）"),
    ("04-呼噜.wav", synth_purr, "purr.wav（已采用）"),
    ("05-转晕晕倒.wav", synth_fall, "fall.wav（已采用）"),
    ("06-猫叫-候选A（已采用）.wav", synth_voice_cat_a, "voice-cat.wav（甜软滑音喵）"),
    ("06-猫叫-候选B.wav", synth_voice_cat_b, "备选（短促带颤音的疑问喵）"),
    ("07-狐狸叫-候选A（已采用）.wav", synth_voice_fox_a, "voice-fox.wav（轻快上扬小狐狸叫）"),
    ("07-狐狸叫-候选B.wav", synth_voice_fox_b, "备选（俏皮三连狐狸轻笑）"),
    ("08-兔子叫-候选A（已采用）.wav", synth_voice_bunny_a, "voice-bunny.wav（轻柔双声小啾啾）"),
    ("08-兔子叫-候选B.wav", synth_voice_bunny_b, "备选（单声轻软鼻音啾）"),
    ("09-小熊叫-候选A（已采用）.wav", synth_voice_bear_a, "voice-bear.wav（低沉温暖长哼声）"),
    ("09-小熊叫-候选B.wav", synth_voice_bear_b, "备选（两拍亲切小熊哼）"),
    ("10-小狗叫-候选A（已采用）.wav", synth_voice_dog_a, "voice-dog.wav（轻快双声小狗汪汪）"),
    ("10-小狗叫-候选B.wav", synth_voice_dog_b, "备选（单声圆润小狗汪）"),
    ("11-图片角色与青蛙叫-候选A（已采用）.wav", synth_voice_picture_a, "voice-picture.wav（轻快气泡咕呱）"),
    ("11-图片角色与青蛙叫-候选B.wav", synth_voice_picture_b, "备选（通用气泡叮咚）"),
]


def clip_metrics(pcm: list[int]) -> dict[str, float]:
    n = len(pcm)
    floats = [s / 32768.0 for s in pcm]
    peak = max((abs(x) for x in floats), default=0.0)
    rms = math.sqrt(sum(x * x for x in floats) / max(1, n))
    rms_db = 20.0 * math.log10(max(rms, 1e-12))
    peak_db = 20.0 * math.log10(max(peak, 1e-12))
    dc = sum(floats) / max(1, n)
    edge = min(96, n // 4)  # 2 ms at 48 kHz
    head_max = max((abs(s) for s in pcm[:edge]), default=0)
    tail_max = max((abs(s) for s in pcm[n - edge :]), default=0)
    # Zero-crossing rate (rough brightness indicator, in Hz).
    zc = sum(1 for a, b in zip(pcm, pcm[1:]) if (a < 0 <= b) or (b < 0 <= a))
    zcr_hz = 0.5 * zc / (n / SR)
    return {
        "dur_s": n / SR,
        "peak": peak,
        "peak_db": peak_db,
        "rms_db": rms_db,
        "dc": dc,
        "head_max": float(head_max),
        "tail_max": float(tail_max),
        "zcr_hz": zcr_hz,
    }


def build_preview_zip(zip_path: Path) -> None:
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    readme_lines = [
        "cat-cursor-rs 自制音效试听包",
        "==============================",
        "",
        "全部音效均由仓库内脚本 crates/audio/scripts/generate_sounds.py 从零合成，",
        "格式为单声道、48 kHz、16 位 PCM WAV。",
        "6 种角色叫声各提供 2 个候选；文件名标注“（已采用）”的是当前仓库保留的版本。",
        "",
        "文件清单：",
    ]
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for arcname, fn, desc in PREVIEW_ENTRIES:
            pcm = fn()
            wav_bytes = encode_wav_pcm16(pcm)
            m = clip_metrics(pcm)
            info = zipfile.ZipInfo(arcname, date_time=(2026, 12, 31, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(info, wav_bytes)
            readme_lines.append(
                f"- {arcname}  ({m['dur_s']:.2f}s, RMS {m['rms_db']:.1f} dBFS) — {desc}"
            )
        readme_info = zipfile.ZipInfo("00-试听说明.txt", date_time=(2026, 12, 31, 0, 0, 0))
        readme_info.compress_type = zipfile.ZIP_DEFLATED
        zf.writestr(readme_info, ("\n".join(readme_lines) + "\n").encode("utf-8"))


def main() -> int:
    default_out = Path(__file__).resolve().parent.parent / "sounds"
    parser = argparse.ArgumentParser(description="Synthesize cat-cursor-rs WAV sound effects.")
    parser.add_argument("--out-dir", type=Path, default=default_out, help="Output directory for WAVs")
    parser.add_argument("--check", action="store_true", help="Verify existing WAVs match script output byte-for-byte")
    parser.add_argument("--stats", action="store_true", help="Print acoustic statistics for all clips and candidates")
    parser.add_argument("--preview-zip", type=Path, default=None, help="Write Chinese-named preview ZIP with candidates")
    args = parser.parse_args()

    if args.preview_zip is not None:
        build_preview_zip(args.preview_zip)
        print(f"Wrote preview ZIP: {args.preview_zip} ({args.preview_zip.stat().st_size} bytes)")

    if args.stats:
        print(f"{'Name':<36} {'Dur(s)':>6} {'Bytes':>7} {'Peak':>6} {'RMS(dB)':>8} {'Head':>4} {'Tail':>4} {'ZCR(Hz)':>8}")
        print("-" * 88)
        for arcname, fn, _ in PREVIEW_ENTRIES:
            pcm = fn()
            wav_bytes = encode_wav_pcm16(pcm)
            m = clip_metrics(pcm)
            print(
                f"{arcname:<36} {m['dur_s']:>6.3f} {len(wav_bytes):>7d} "
                f"{m['peak']:>6.3f} {m['rms_db']:>8.2f} {int(m['head_max']):>4d} "
                f"{int(m['tail_max']):>4d} {m['zcr_hz']:>8.1f}"
            )
        print()

    total_bytes = 0
    mismatches = 0
    args.out_dir.mkdir(parents=True, exist_ok=True)
    for filename, fn in SELECTED_SOUNDS:
        pcm = fn()
        wav_bytes = encode_wav_pcm16(pcm)
        total_bytes += len(wav_bytes)
        path = args.out_dir / filename
        digest = hashlib.sha256(wav_bytes).hexdigest()[:12]
        if args.check:
            if not path.exists() or path.read_bytes() != wav_bytes:
                print(f"MISMATCH: {path}", file=sys.stderr)
                mismatches += 1
            else:
                print(f"OK {filename:<18} {len(wav_bytes):>7d} B  sha256:{digest}")
        else:
            path.write_bytes(wav_bytes)
            print(f"WROTE {filename:<18} {len(wav_bytes):>7d} B  sha256:{digest}")

    print(f"Total embedded WAV size: {total_bytes} bytes ({total_bytes / 1024:.1f} KiB)")
    return 1 if mismatches else 0


if __name__ == "__main__":
    raise SystemExit(main())
