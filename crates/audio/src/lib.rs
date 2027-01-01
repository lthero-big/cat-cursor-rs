//! Embedded sound effects. Where each clip comes from: `sounds/README.md`.
//! Windows and macOS play through the default device.
//! Other targets use silent output so tests need no audio drivers.
use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Sample rate of every clip. Nothing in them reaches above 8 kHz.
const RATE: u32 = 24_000;

macro_rules! sounds {
    ($($name:ident => $file:literal [$($n:literal)+]),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
        pub enum Sound { $($name),+ }

        impl Sound {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            /// The versions of this sound, as WAV files.
            fn takes(self) -> &'static [&'static [u8]] {
                match self {
                    $(Self::$name => &[$(include_bytes!(concat!("../sounds/", $file, "-", $n, ".wav"))),+]),+
                }
            }
        }
    };
}

sounds! {
    Click => "tap-left" [1 2 3 4],
    RightClick => "tap-right" [1 2 3 4],
    Scroll => "roll" [1 2 3 4],
    Purr => "purr" [1 2 3 4],
    Fall => "fall" [1 2 3 4],
    Cat => "cat" [1 2 3 4 5 6],
    Fox => "fox" [1 2 3 4],
    Rabbit => "rabbit" [1 2 3 4 5 6],
    Hamster => "hamster" [1 2 3 4 5],
    Bear => "bear" [1 2 3 4 5],
    SmallDog => "dog-small" [1 2 3 4 5 6],
    LargeDog => "dog-large" [1 2 3 4 5 6],
    Duck => "duck" [1 2 3 4 5],
}

impl Sound {
    pub fn is_click(self) -> bool {
        matches!(self, Self::Click | Self::RightClick)
    }

    /// Time from one start to the next. Requests in between are dropped, not delayed.
    fn gap(self) -> Duration {
        Duration::from_millis(match self {
            Self::Click | Self::RightClick => 60,
            Self::Scroll => 1500,
            Self::Fall => 2000,
            // Calls and purrs. Longer than the longest purr, so they never overlap.
            _ => 4000,
        })
    }
}

fn decode(wav: &[u8]) -> hound::Result<Vec<i16>> {
    let mut reader = hound::WavReader::new(wav)?;
    let spec =
        hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    if reader.spec() != spec {
        return Err(hound::Error::FormatError("expected mono 24 kHz PCM16"));
    }
    reader.samples().collect()
}

/// One playback: which version, how fast (which also shifts the pitch) and how loud.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Take {
    index: usize,
    speed: f32,
    gain: f32,
}

/// Decides whether and how each request is played.
struct Picker {
    last: HashMap<Sound, (Instant, usize)>,
    rng: u64,
}

impl Picker {
    fn new(seed: u64) -> Self {
        Self { last: HashMap::new(), rng: seed | 1 }
    }

    /// Xorshift64.
    fn random(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * ((self.random() >> 40) as f32 / (1u64 << 24) as f32)
    }

    fn pick(&mut self, sound: Sound, at: Instant) -> Option<Take> {
        let last = self.last.get(&sound).copied();
        if last.is_some_and(|(t, _)| at.saturating_duration_since(t) < sound.gap()) {
            return None;
        }
        let count = sound.takes().len() as u64;
        let index = match last {
            // Skip over the previous version.
            Some((_, old)) => {
                let i = (self.random() % (count - 1)) as usize;
                i + (i >= old) as usize
            }
            None => (self.random() % count) as usize,
        };
        self.last.insert(sound, (at, index));
        Some(Take { index, speed: self.between(0.95, 1.05), gain: self.between(0.8, 1.) })
    }
}

/// Requests waiting for the audio thread, and clips playing at once.
const LIMIT: usize = 6;

#[derive(Clone)]
pub struct Audio(mpsc::SyncSender<(Sound, f32, Instant)>);

impl Audio {
    pub fn new() -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(LIMIT);
        thread::Builder::new().spawn(move || {
            let mut picker = Picker::new(RandomState::new().hash_one(0));
            let mut speaker = Speaker::default();
            loop {
                // Block for good while the device is closed, so silence costs nothing.
                let next = match speaker.close_after() {
                    Some(wait) => rx.recv_timeout(wait),
                    None => rx.recv().map_err(Into::into),
                };
                match next {
                    Ok((sound, volume, at)) => {
                        if let Some(take) = picker.pick(sound, at) {
                            if let Ok(samples) = decode(sound.takes()[take.index]) {
                                speaker.play(samples, take.speed, volume * take.gain);
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => speaker = Speaker::default(),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })?;
        Ok(Self(tx))
    }

    /// Best effort. Drop excess events instead of waiting for a speaker.
    pub fn play(&self, sound: Sound, volume: f32) {
        if volume.is_finite() && volume > 0.0 {
            let _ = self.0.try_send((sound, volume.min(1.0), Instant::now()));
        }
    }
}

/// The default output device. Opened by the first clip and shared by those that follow, because opening
/// it takes time and closing it cuts off what is still in its buffer. Closed after a short silence,
/// so the next clip finds the current default device.
#[cfg(any(windows, target_os = "macos"))]
#[derive(Default)]
struct Speaker {
    device: Option<(rodio::OutputStream, rodio::OutputStreamHandle)>,
    /// When each playing clip ends.
    ends: Vec<Instant>,
    /// When to close the device.
    close: Option<Instant>,
}

#[cfg(any(windows, target_os = "macos"))]
impl Speaker {
    const IDLE: Duration = Duration::from_secs(3);

    fn close_after(&self) -> Option<Duration> {
        self.close.map(|at| at.saturating_duration_since(Instant::now()))
    }

    fn play(&mut self, samples: Vec<i16>, speed: f32, volume: f32) {
        let now = Instant::now();
        self.ends.retain(|end| *end > now);
        if self.ends.len() >= LIMIT {
            return;
        }
        if self.device.is_none() {
            self.device = rodio::OutputStream::try_default().ok();
        }
        let Some((_, handle)) = &self.device else { return };
        let Ok(sink) = rodio::Sink::try_new(handle) else {
            // The device is gone. Look for another one next time.
            *self = Self::default();
            return;
        };
        let rate = (RATE as f32 * speed) as u32;
        let end = Instant::now() + Duration::from_secs_f64(samples.len() as f64 / rate as f64);
        sink.set_volume(volume);
        sink.append(rodio::buffer::SamplesBuffer::new(1, rate, samples));
        sink.detach();
        self.ends.push(end);
        self.close = self.close.max(Some(end + Self::IDLE));
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
#[derive(Default)]
struct Speaker;

#[cfg(not(any(windows, target_os = "macos")))]
impl Speaker {
    fn close_after(&self) -> Option<Duration> {
        None
    }
    fn play(&mut self, _: Vec<i16>, _: f32, _: f32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn max_secs(sound: Sound) -> f64 {
        match sound {
            Sound::Click | Sound::RightClick => 0.12,
            Sound::Purr => 3.3,
            _ => 1.2,
        }
    }

    /// Loudest 100 ms of the clip in dBFS.
    fn loudness(pcm: &[i16]) -> f64 {
        let window = (RATE as usize / 10).min(pcm.len());
        let energy = |s: &[i16]| s.iter().map(|&v| (v as f64 / 32768.).powi(2)).sum::<f64>() / window as f64;
        10. * pcm.windows(window).step_by(240).map(energy).fold(0., f64::max).log10()
    }

    #[test]
    fn every_clip_is_short_soft_and_clean() {
        let mut total = 0;
        for &sound in Sound::ALL {
            assert!((4..=6).contains(&sound.takes().len()), "{sound:?}");
            let mut levels = vec![];
            for (i, wav) in sound.takes().iter().enumerate() {
                let name = format!("{sound:?} {}", i + 1);
                total += wav.len();
                let pcm = decode(wav).unwrap();
                let secs = pcm.len() as f64 / RATE as f64;
                assert!((0.05..=max_secs(sound)).contains(&secs), "{name}: {secs:.2} s");
                let level = loudness(&pcm);
                assert!((-30. ..=-19.).contains(&level), "{name}: {level:.1} dB");
                levels.push(level);
                let peak = pcm.iter().map(|v| v.unsigned_abs()).max().unwrap();
                assert!(peak <= 16384, "{name}: peak {peak}");
                // Silent ends, or it would click.
                let edge = RATE as usize / 500;
                let ends = pcm[..edge].iter().chain(&pcm[pcm.len() - edge..]);
                assert!(ends.map(|v| v.unsigned_abs()).max().unwrap() <= 32, "{name}: edges");
                let mean = pcm.iter().map(|&v| v as f64).sum::<f64>() / pcm.len() as f64;
                assert!(mean.abs() < 33., "{name}: offset {mean:.1}");
            }
            let range = levels.iter().fold(f64::MIN, |a, &b| a.max(b)) - levels.iter().fold(f64::MAX, |a, &b| a.min(b));
            assert!(range <= 3., "{sound:?}: versions differ by {range:.1} dB");
        }
        // They are part of the program, so this is what the download grows by.
        assert!(total <= 2_000_000, "{total} bytes");
    }

    #[test]
    fn versions_never_repeat_and_vary_slightly() {
        for &sound in Sound::ALL {
            let mut picker = Picker::new(7);
            let mut at = Instant::now();
            let mut seen = vec![0; sound.takes().len()];
            let mut last: Option<Take> = None;
            for _ in 0..500 {
                at += sound.gap();
                let take = picker.pick(sound, at).unwrap();
                assert!((0.95..=1.05).contains(&take.speed) && (0.8..=1.).contains(&take.gain), "{take:?}");
                if let Some(last) = last {
                    assert_ne!(take.index, last.index, "{sound:?}");
                    assert_ne!((take.speed, take.gain), (last.speed, last.gain));
                }
                seen[take.index] += 1;
                last = Some(take);
            }
            assert!(seen.iter().all(|&n| n > 30), "{sound:?} {seen:?}");
        }
    }

    #[test]
    fn bursts_play_only_the_first() {
        for &sound in Sound::ALL.iter().filter(|s| !s.is_click()) {
            let mut picker = Picker::new(7);
            let start = Instant::now();
            assert!(picker.pick(sound, start).is_some());
            // Dropped requests do not push the next one back.
            for ms in (0..sound.gap().as_millis() as u64).step_by(100) {
                assert_eq!(picker.pick(sound, start + Duration::from_millis(ms)), None, "{sound:?} {ms}");
            }
            assert!(picker.pick(sound, start + sound.gap()).is_some());
        }
        // Different sounds do not hold each other back.
        let mut picker = Picker::new(7);
        let now = Instant::now();
        assert!(Sound::ALL.iter().all(|&s| picker.pick(s, now).is_some()));
    }

    #[test]
    fn a_purr_ends_before_the_next() {
        for wav in Sound::Purr.takes() {
            let slowest = decode(wav).unwrap().len() as f64 / RATE as f64 / 0.95;
            assert!(slowest < Sound::Purr.gap().as_secs_f64());
        }
    }

    #[test]
    fn full_queue_never_waits() {
        let (tx, rx) = mpsc::sync_channel(1);
        let audio = Audio(tx);
        audio.play(Sound::Cat, 2.);
        audio.play(Sound::Click, 0.5);
        let (sound, volume, _) = rx.try_recv().unwrap();
        assert_eq!((sound, volume), (Sound::Cat, 1.));
        assert!(rx.try_recv().is_err());
    }
}
