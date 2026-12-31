//! Embedded sound effects synthesized from scratch by `scripts/generate_sounds.py`.
//! Windows and macOS play through the default device.
//! Other targets use silent output so tests need no audio drivers.
use std::{
    collections::HashMap,
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};

macro_rules! sounds {
    ($($name:ident => $file:literal),+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
        pub enum Sound { $($name),+ }

        impl Sound {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            fn wav_bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$name => include_bytes!(concat!("../sounds/", $file, ".wav"))),+
                }
            }

            fn decode(self) -> hound::Result<Vec<i16>> {
                let mut reader = hound::WavReader::new(self.wav_bytes())?;
                let spec = reader.spec();
                if spec.channels != 1
                    || spec.sample_rate != 48000
                    || spec.bits_per_sample != 16
                    || spec.sample_format != hound::SampleFormat::Int
                {
                    return Err(hound::Error::FormatError("expected mono 48 kHz PCM16"));
                }
                reader.samples().collect()
            }
        }
    };
}

sounds! {
    Click => "tap", RightClick => "tap2", Scroll => "roll",
    Purr => "purr", Fall => "fall", Cat => "voice-cat", Fox => "voice-fox",
    Rabbit => "voice-bunny", Bear => "voice-bear", Dog => "voice-dog", Picture => "voice-picture"
}

const LIMIT: usize = 6;
const COOLDOWN: Duration = Duration::from_millis(450);

#[derive(Clone)]
pub struct Audio(mpsc::SyncSender<(Sound, f32, Instant)>);

impl Audio {
    pub fn new() -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(LIMIT);
        thread::Builder::new().spawn(move || {
            let mut last = HashMap::new();
            let mut cache = HashMap::new();
            let mut active = Vec::<thread::JoinHandle<()>>::new();
            for (sound, volume, at) in rx {
                active.retain(|job| !job.is_finished());
                if active.len() >= LIMIT || !allowed(&last, sound, at) {
                    continue;
                }
                let Some(samples) = cache.entry(sound).or_insert_with(|| sound.decode().ok().map(Arc::new)).clone()
                else {
                    continue;
                };
                if let Ok(job) = thread::Builder::new().spawn(move || output(samples, volume)) {
                    active.push(job);
                    last.insert(sound, at);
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

fn allowed(last: &HashMap<Sound, Instant>, sound: Sound, at: Instant) -> bool {
    matches!(sound, Sound::Click | Sound::RightClick)
        || last.get(&sound).is_none_or(|t| at.duration_since(*t) >= COOLDOWN)
}

#[cfg(any(windows, target_os = "macos"))]
fn output(samples: Arc<Vec<i16>>, volume: f32) {
    // Reopen for each short clip so a stale stream cannot pin a disconnected device.
    let Ok((_stream, handle)) = rodio::OutputStream::try_default() else {
        return;
    };
    let Ok(sink) = rodio::Sink::try_new(&handle) else {
        return;
    };
    let timeout = Duration::from_secs_f64(samples.len() as f64 / 48000.0 + 2.0);
    sink.set_volume(volume);
    sink.append(rodio::buffer::SamplesBuffer::new(1, 48000, (*samples).clone()));
    let start = Instant::now();
    while !sink.empty() && start.elapsed() < timeout {
        thread::sleep(Duration::from_millis(15));
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn output(_: Arc<Vec<i16>>, _: f32) {}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RATE: usize = 48_000;

    fn max_duration_secs(sound: Sound) -> f64 {
        match sound {
            Sound::Click | Sound::RightClick => 0.10,
            Sound::Scroll => 0.65,
            Sound::Purr | Sound::Fall => 2.00,
            Sound::Cat | Sound::Fox | Sound::Rabbit | Sound::Bear | Sound::Dog | Sound::Picture => 1.00,
        }
    }

    #[test]
    fn clips_format_and_duration() {
        assert_eq!(Sound::ALL.len(), 11);
        let mut total_bytes = 0usize;
        for &sound in Sound::ALL {
            let raw = sound.wav_bytes();
            total_bytes += raw.len();
            let reader = hound::WavReader::new(raw).unwrap();
            let spec = reader.spec();
            assert_eq!(spec.channels, 1, "{sound:?} must be mono");
            assert_eq!(spec.sample_rate, SAMPLE_RATE as u32, "{sound:?} must be 48 kHz");
            assert_eq!(spec.bits_per_sample, 16, "{sound:?} must be 16-bit");
            assert_eq!(spec.sample_format, hound::SampleFormat::Int, "{sound:?} must be integer PCM");

            let pcm = sound.decode().unwrap();
            assert!(pcm.len() >= 1000 && pcm.iter().any(|&v| v != 0), "{sound:?} must be non-empty");
            let duration_secs = pcm.len() as f64 / SAMPLE_RATE as f64;
            let limit = max_duration_secs(sound);
            assert!(duration_secs <= limit, "{sound:?} duration {duration_secs:.3}s exceeds limit {limit:.3}s");
        }
        // Keep total embedded WAV size within the original budget so exe size does not grow.
        assert!(total_bytes <= 760_000, "total embedded WAV bytes {total_bytes} exceeds 760000 budget");
    }

    #[test]
    fn clips_peak_edges_and_loudness() {
        const EDGE_SAMPLES: usize = SAMPLE_RATE * 2 / 1000; // 2 ms at 48 kHz
        let mut min_rms_db = f64::INFINITY;
        let mut max_rms_db = f64::NEG_INFINITY;

        for &sound in Sound::ALL {
            let pcm = sound.decode().unwrap();
            let peak_i16 = pcm.iter().map(|&s| (s as i32).unsigned_abs()).max().unwrap_or(0);
            let peak = peak_i16 as f64 / 32768.0;
            assert!(
                (0.25..=0.90).contains(&peak),
                "{sound:?} peak {peak:.4} outside safe non-clipping range [0.25, 0.90]"
            );
            assert!(peak_i16 < i16::MAX as u32, "{sound:?} must not clip at i16::MAX/MIN");

            // Leading and trailing 2 ms must stay near zero to prevent start/stop clicks.
            let head_max = pcm[..EDGE_SAMPLES].iter().map(|&s| (s as i32).unsigned_abs()).max().unwrap_or(0);
            let tail_max =
                pcm[pcm.len() - EDGE_SAMPLES..].iter().map(|&s| (s as i32).unsigned_abs()).max().unwrap_or(0);
            assert!(
                head_max <= 32 && tail_max <= 32,
                "{sound:?} edges not silent: head_max={head_max}, tail_max={tail_max}"
            );

            let mean = pcm.iter().map(|&s| s as f64 / 32768.0).sum::<f64>() / pcm.len() as f64;
            assert!(mean.abs() < 0.005, "{sound:?} DC offset too high: {mean:.5}");

            let rms = (pcm
                .iter()
                .map(|&s| {
                    let v = s as f64 / 32768.0;
                    v * v
                })
                .sum::<f64>()
                / pcm.len() as f64)
                .sqrt();
            let rms_db = 20.0 * rms.log10();
            assert!((-21.0..=-12.0).contains(&rms_db), "{sound:?} overall RMS {rms_db:.2} dBFS outside [-21.0, -12.0]");
            min_rms_db = min_rms_db.min(rms_db);
            max_rms_db = max_rms_db.max(rms_db);
        }

        let spread = max_rms_db - min_rms_db;
        assert!(
            spread <= 5.0,
            "overall loudness spread across clips too wide: {spread:.2} dB ({min_rms_db:.2}..{max_rms_db:.2})"
        );
    }

    #[test]
    fn throttle() {
        let now = Instant::now();
        for &s in Sound::ALL {
            let last = HashMap::from([(s, now)]);
            assert_eq!(allowed(&last, s, now), matches!(s, Sound::Click | Sound::RightClick));
            assert!(allowed(&last, s, now + COOLDOWN));
            assert!(allowed(&last, Sound::Fox, now) || s == Sound::Fox);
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
