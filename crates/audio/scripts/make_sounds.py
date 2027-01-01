#!/usr/bin/env python3
"""Cuts the clips in crates/audio/sounds from the recordings listed in sounds/README.md.

Needs numpy and ffmpeg. Put the originals in one directory, named as in SOURCES, then run:
  python3 make_sounds.py ORIGINALS_DIR
Taps, rolls and falls are synthesized here and need no recording.
"""
import hashlib
import subprocess
import sys
import wave
from pathlib import Path

import numpy as np

SR = 24_000
OUT = Path(__file__).resolve().parent.parent / "sounds"

# file name -> first 16 hex digits of its SHA-256
SOURCES = {
    "cat6.oga": "fdbfa1c5d5f7f18b",
    "cat7.ogg": "501f1f65174df4c1",
    "cat8.ogg": "5591a74b3dd34e14",
    "dogL1.wav": "dac717f83b7f6a7a",
    "dogS6.wav": "021f424f843e20ec",
    "duck2.ogg": "24eefe8a596b6c8a",
    "fox1.mp3": "b53f9ec913fdc710",
    "bearcub.mp3": "d28010a16461c62c",
    "gp1.ogg": "f3d227adaf76981a",
    "gp2.ogg": "f700138991316c4a",
    "purr5.ogg": "cd4bd1d17f838bc5",
}

# name: (low cut Hz, high cut Hz, loudness dB, noise reduction dB, speed, [(file, start s, end s), ...])
VOICES = {
    "cat": (250, 4500, -23, 0, 1, [
        ("cat6.oga", 0.29, 1.36), ("cat6.oga", 3.60, 4.76), ("cat6.oga", 6.70, 7.60),
        ("cat7.ogg", 2.64, 3.55), ("cat7.ogg", 3.88, 4.80), ("cat8.ogg", 4.62, 5.50)]),
    "dog-large": (110, 3500, -23, 6, 1, [
        ("dogL1.wav", 0.20, 0.72), ("dogL1.wav", 2.08, 2.66), ("dogL1.wav", 3.66, 4.20),
        ("dogL1.wav", 4.26, 4.74), ("dogL1.wav", 5.00, 5.56), ("dogL1.wav", 7.76, 8.40)]),
    "dog-small": (180, 4500, -24, 6, 1, [
        ("dogS6.wav", 1.08, 1.42), ("dogS6.wav", 2.71, 3.08), ("dogS6.wav", 3.47, 3.81),
        ("dogS6.wav", 4.42, 4.76), ("dogS6.wav", 8.33, 8.69), ("dogS6.wav", 9.30, 9.64)]),
    "duck": (250, 4200, -25, 8, 1, [
        ("duck2.ogg", 0.29, 0.57), ("duck2.ogg", 0.60, 1.12), ("duck2.ogg", 1.15, 1.42),
        ("duck2.ogg", 1.43, 1.98), ("duck2.ogg", 2.00, 2.74)]),
    "fox": (300, 4500, -24, 0, 1, [
        ("fox1.mp3", 0.62, 1.42), ("fox1.mp3", 2.35, 2.95), ("fox1.mp3", 4.22, 4.90), ("fox1.mp3", 7.60, 8.30)]),
    "bear": (180, 3000, -24, 10, 1, [
        ("bearcub.mp3", 0.50, 1.05), ("bearcub.mp3", 1.74, 2.06), ("bearcub.mp3", 2.44, 2.67),
        ("bearcub.mp3", 4.72, 4.98), ("bearcub.mp3", 5.27, 6.02)]),
    # Guinea pigs stand in for these two, whose own voices are hardly audible.
    "rabbit": (300, 3000, -27, 10, 0.85, [
        ("gp2.ogg", 1.04, 1.40), ("gp2.ogg", 1.93, 2.22), ("gp2.ogg", 2.37, 2.60),
        ("gp2.ogg", 2.78, 3.06), ("gp2.ogg", 3.14, 3.42), ("gp2.ogg", 6.36, 6.66)]),
    "hamster": (600, 5000, -28, 10, 1.25, [
        ("gp1.ogg", 0.55, 1.05), ("gp1.ogg", 1.12, 1.48), ("gp1.ogg", 1.52, 1.89),
        ("gp1.ogg", 1.94, 2.29), ("gp1.ogg", 2.36, 2.91)]),
    "purr": (45, 2500, -25, 6, 1, [
        ("purr5.ogg", 0.80, 3.50), ("purr5.ogg", 2.36, 5.08), ("purr5.ogg", 4.18, 6.82), ("purr5.ogg", 5.82, 8.95)]),
}


def load(path, chain):
    cmd = ["ffmpeg", "-v", "error", "-i", str(path), "-ac", "1", "-af", chain, "-ar", str(SR), "-f", "f32le", "-"]
    return np.frombuffer(subprocess.run(cmd, check=True, capture_output=True).stdout, np.float32).astype(float)


def spectrum_gain(x, gain):
    n = len(x) + SR // 4  # room for the filter to ring out instead of wrapping around
    f = np.fft.rfftfreq(n, 1 / SR)
    return np.fft.irfft(np.fft.rfft(x, n) * gain(f), n)[: len(x)]


def bandpass(x, low, high):
    return spectrum_gain(x, lambda f: 1 / np.sqrt(1 + (low / np.maximum(f, 1e-3)) ** 6) / np.sqrt(1 + (f / high) ** 6))


def loudness(x):
    """Loudest 100 ms in dB, with lows discounted roughly as the ear does."""
    y = spectrum_gain(x, lambda f: f / np.hypot(f, 150))
    power = np.convolve(y * y, np.ones(SR // 10) / (SR // 10))
    return 10 * np.log10(power.max() + 1e-12)


def fade(x, start, end):
    a, b = int(start * SR), int(end * SR)
    x = x.copy()
    x[:a] *= np.sin(np.linspace(0, np.pi / 2, a)) ** 2
    x[-b:] *= np.cos(np.linspace(0, np.pi / 2, b)) ** 2
    return x


def save(name, x, level):
    x = x * 10 ** ((level - loudness(x)) / 20)
    x = 0.5 * np.tanh(x / 0.5)  # rounds off the rare peak
    x = np.pad(x - x.mean() * np.hanning(len(x)) * 2, SR // 200)
    with wave.open(str(OUT / f"{name}.wav"), "wb") as w:
        w.setparams((1, 2, SR, 0, "NONE", ""))
        w.writeframes((x * 32767).round().astype("<i2").tobytes())


def even(x):
    """Brings quiet breaths of a purr closer to the loud ones."""
    level = np.sqrt(np.convolve(x * x, np.hanning(SR // 3) / (SR / 6), "same")) + 1e-6
    return x * (level / level.max()) ** -0.45


def noise(rng, seconds, low, high):
    return bandpass(rng.standard_normal(int(seconds * SR)), low, high)


def thump(rng, seconds, pitch, decay):
    """A padded knock: a sinking low tone with a little cloth noise."""
    t = np.arange(int(seconds * SR)) / SR
    tone = np.sin(2 * np.pi * np.cumsum(pitch * (1 + 0.6 * np.exp(-t / 0.02))) / SR)
    cloth = noise(rng, seconds, 200, 900)
    return (tone + 0.35 * cloth / abs(cloth).max()) * np.exp(-t / decay) * np.minimum(t / 0.006, 1)


def place(parts, seconds):
    x = np.zeros(int(seconds * SR))
    for at, gain, part in parts:
        i = int(at * SR)
        part = part[: len(x) - i]
        x[i : i + len(part)] += gain * part
    return x


def synthesize():
    for i in range(1, 5):
        rng = np.random.default_rng(i)
        near = lambda v: v * rng.uniform(0.9, 1.1)
        save(f"tap-left-{i}", fade(thump(rng, 0.09, near(230), 0.014), 0.003, 0.02), -29)
        save(f"tap-right-{i}", fade(thump(rng, 0.09, near(175), 0.016), 0.003, 0.02), -29)
        fall = [(0, 1, thump(rng, 0.35, near(95), 0.07)), (near(0.17), near(0.35), thump(rng, 0.3, near(130), 0.05))]
        rustle = noise(rng, 0.5, 250, 1100)
        fall.append((0.02, 0.12, rustle / abs(rustle).max() * np.exp(-np.arange(len(rustle)) / SR / 0.12)))
        save(f"fall-{i}", fade(place(fall, 0.55), 0.005, 0.15), -24)
        cloth = noise(rng, 0.5, 250, 1000) * np.hanning(int(0.5 * SR))
        roll = [(0, 0.45, cloth / abs(cloth).max())]
        roll += [(near(at), g, thump(rng, 0.15, near(170), 0.03)) for at, g in [(0.06, 0.5), (0.2, 0.7), (0.34, 0.4)]]
        save(f"roll-{i}", fade(place(roll, 0.5), 0.02, 0.1), -27)


def main():
    src = Path(sys.argv[1])
    for name, want in SOURCES.items():
        got = hashlib.sha256((src / name).read_bytes()).hexdigest()[:16]
        assert got == want, f"{name} is not the recorded original ({got})"
    for old in OUT.glob("*.wav"):
        old.unlink()
    for name, (low, high, level, nr, speed, cuts) in VOICES.items():
        chain = f"highpass=f={low}"
        if nr:
            chain += f",afftdn=nr={nr}:nf=-45"
        if speed != 1:
            chain += f",aresample=48000,asetrate={int(48000 * speed)}"
        for i, (file, a, b) in enumerate(cuts, 1):
            x = load(src / file, chain)[int(a / speed * SR) : int(b / speed * SR)]
            x = bandpass(x, low, high)
            if name == "purr":
                x = fade(even(x), 0.15, 0.4)
            else:
                x = fade(x, 0.015, min(0.12, len(x) / SR * 0.35))
            save(f"{name}-{i}", x, level)
    synthesize()


main()
