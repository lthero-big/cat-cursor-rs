//! Embedded effects from brocketdesign/cat-cursor f4417f81, Sounds/.
//! Private use only. Windows and macOS play through the default device.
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

            fn decode(self) -> hound::Result<Vec<i16>> {
                let bytes: &[u8] = match self {
                    $(Self::$name => include_bytes!(concat!("../sounds/", $file, ".wav"))),+
                };
                let mut reader = hound::WavReader::new(bytes)?;
                let spec = reader.spec();
                if spec.channels != 1 || spec.sample_rate != 48000 || spec.bits_per_sample != 16 {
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
                let Some(samples) = cache
                    .entry(sound)
                    .or_insert_with(|| sound.decode().ok().map(Arc::new))
                    .clone()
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
        || last
            .get(&sound)
            .is_none_or(|t| at.duration_since(*t) >= COOLDOWN)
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
    sink.append(rodio::buffer::SamplesBuffer::new(
        1,
        48000,
        (*samples).clone(),
    ));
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
    #[test]
    fn clips() {
        assert_eq!(Sound::ALL.len(), 11);
        for sound in Sound::ALL {
            let pcm = sound.decode().unwrap();
            assert!(pcm.len() >= 1000 && pcm.iter().any(|&v| v != 0));
        }
    }
    #[test]
    fn throttle() {
        let now = Instant::now();
        for &s in Sound::ALL {
            let last = HashMap::from([(s, now)]);
            assert_eq!(
                allowed(&last, s, now),
                matches!(s, Sound::Click | Sound::RightClick)
            );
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
