use std::time::{Duration, Instant};
use windows::Win32::{
    Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
    System::Com::*,
    UI::WindowsAndMessaging::*,
};

pub fn busy() -> bool {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe {
        GetCursorInfo(&mut info).is_ok()
            && [IDC_WAIT, IDC_APPSTARTING].iter().any(|id| LoadCursorW(None, *id).ok() == Some(info.hCursor))
    }
}

pub struct Volume {
    endpoint: Option<IAudioEndpointVolume>,
    previous: Option<f32>,
    next: Instant,
    refresh: Instant,
}
impl Volume {
    pub fn new() -> Option<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        }
        let now = Instant::now();
        Some(Self { endpoint: None, previous: None, next: now, refresh: now })
    }
    fn open() -> windows::core::Result<IAudioEndpointVolume> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
        }
    }
    pub fn change(&mut self) -> Option<f32> {
        let now = Instant::now();
        if now < self.next {
            return None;
        }
        self.next = now + Duration::from_millis(50);
        if now >= self.refresh {
            self.refresh = now + Duration::from_secs(2);
            self.endpoint = Self::open().ok();
        }
        let endpoint = self.endpoint.as_ref()?;
        let value = unsafe {
            if endpoint.GetMute().ok()?.as_bool() {
                0.
            } else {
                endpoint.GetMasterVolumeLevelScalar().ok()?
            }
        };
        self.previous.replace(value).filter(|old| *old != value).map(|_| value)
    }
}
impl Drop for Volume {
    fn drop(&mut self) {
        self.endpoint = None;
        unsafe { CoUninitialize() }
    }
}
