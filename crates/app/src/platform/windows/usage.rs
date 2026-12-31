//! 性能记录：读取本进程的资源占用，并把结果写进日志。
use super::{scale_at, Result};
use crate::options::Perf;
use crate::perf::{Recorder, Usage};
use crate::playback::{Playback, Step};
use crate::scene::Scene;
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;
use windows::core::HSTRING;
use windows::Win32::Foundation::{FILETIME, POINT};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

/// 正常使用时，每段记录多久，秒。
const PERIOD: f64 = 60.;

/// 播放内置操作的进度。
pub enum Play {
    /// 没有在播放，使用真实鼠标。
    Off,
    Step(POINT, Step),
    Over,
}

pub struct Meter {
    recorder: Recorder,
    gpu: Option<GpuLoad>,
    perf: Perf,
    /// 播放内置操作时：进度、开始时刻和光标起点。
    playback: Option<(Playback, Option<Instant>, POINT)>,
}

impl Meter {
    pub fn new(perf: Perf) -> Self {
        let playback = perf.playback.is_some().then(|| (Playback::default(), None, screen_center()));
        // 必须在建立显卡设备之前打开，设备才会启用计时。
        let recorder = Recorder::new(refresh_rate());
        Self { recorder, gpu: GpuLoad::new(), perf, playback }
    }

    /// 日志开头的环境说明。
    pub fn start(&mut self, display: impl std::fmt::Debug, gpu_name: &str, at: POINT) -> Result<()> {
        let mut text = format!(
            "\n==== {} ====\n显示方式 {display:?}  显卡 {gpu_name}\n刷新率 {:.1} Hz  缩放 {:.0}%  处理器线程 {}\n",
            self.perf.playback.as_deref().unwrap_or("正常使用"),
            refresh_rate(),
            scale_at(at) * 100.,
            std::thread::available_parallelism().map_or(1, |n| n.get()),
        );
        if self.gpu.is_none() {
            let _ = writeln!(text, "系统没有提供本进程的显卡占用");
        }
        self.write(&text)?;
        let usage = self.usage();
        self.recorder.begin(if self.playback.is_some() { "准备" } else { "使用中" }, usage);
        Ok(())
    }

    /// 播放内置操作时的光标起点。
    pub fn origin(&self) -> Option<POINT> {
        self.playback.as_ref().map(|p| p.2)
    }

    /// 播放内置操作时，返回这一帧的光标位置和操作。
    pub fn play(&mut self, scene: &mut Scene) -> Result<Play> {
        let Some((playback, started, origin)) = &mut self.playback else { return Ok(Play::Off) };
        let time = started.get_or_insert_with(Instant::now).elapsed().as_secs_f64();
        let Some(step) = playback.step(time, scene) else { return Ok(Play::Over) };
        let k = scale_at(*origin);
        let at = POINT { x: origin.x + (step.offset.0 * k) as i32, y: origin.y + (step.offset.1 * k) as i32 };
        self.enter(step.label)?;
        Ok(Play::Step(at, step))
    }

    /// 每帧开头调用。
    pub fn frame(&mut self, timings: Vec<f32>) -> Result<()> {
        self.recorder.frame(timings);
        if self.playback.is_none() && self.recorder.seconds() > PERIOD {
            self.section("使用中")?;
        }
        Ok(())
    }

    /// 换到 `label` 这一段；没有变化时什么也不做。
    fn enter(&mut self, label: &'static str) -> Result<()> {
        if self.recorder.label() != label {
            self.section(label)?;
        }
        Ok(())
    }

    fn section(&mut self, next: &'static str) -> Result<()> {
        let usage = self.usage();
        let label = self.recorder.label();
        if let Some(text) = self.recorder.finish(usage).filter(|_| label != "准备") {
            self.write(&text)?;
        }
        // 读取和写日志花的时间不算进下一段。
        let usage = self.usage();
        self.recorder.begin(next, usage);
        Ok(())
    }

    fn write(&self, text: &str) -> Result<()> {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&self.perf.log)?;
        // 首行加标记，记事本才会按 UTF-8 打开。
        if file.metadata()?.len() == 0 {
            file.write_all("\u{feff}DeskPaw（桌爪）性能日志\n".as_bytes())?;
        }
        Ok(file.write_all(text.replace('\n', "\r\n").as_bytes())?)
    }

    fn usage(&mut self) -> Usage {
        let mut usage = Usage { gpu: self.gpu.as_mut().and_then(GpuLoad::read), ..Default::default() };
        unsafe {
            let me = GetCurrentProcess();
            let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
            if GetProcessTimes(me, &mut created, &mut exited, &mut kernel, &mut user).is_ok() {
                let seconds = |t: FILETIME| ((u64::from(t.dwHighDateTime) << 32) + u64::from(t.dwLowDateTime)) as f64;
                usage.cpu = (seconds(kernel) + seconds(user)) / 1e7;
            }
            let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
            let size = size_of_val(&memory) as u32;
            if GetProcessMemoryInfo(me, (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(), size).is_ok() {
                (usage.private, usage.working) = (memory.PrivateUsage as u64, memory.WorkingSetSize as u64);
            }
        }
        usage
    }
}

impl Drop for Meter {
    /// 从任何地方退出都写下最后一段。
    fn drop(&mut self) {
        let _ = self.section("");
    }
}

/// 桌面合成器的刷新率。
fn refresh_rate() -> f64 {
    let mut info = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let read = unsafe { DwmGetCompositionTimingInfo(Default::default(), &mut info) };
    let rate = info.rateRefresh; // 结构体按 1 字节对齐，先复制出来
    if read.is_ok() && rate.uiDenominator > 0 && rate.uiNumerator > 0 {
        f64::from(rate.uiNumerator) / f64::from(rate.uiDenominator)
    } else {
        60.
    }
}

/// 主屏幕工作区的中心。
fn screen_center() -> POINT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
    let r = info.rcWork;
    POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }
}

/// 本进程占用显卡的比例，与任务管理器同源。
struct GpuLoad {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl GpuLoad {
    fn new() -> Option<Self> {
        let path = format!("\\GPU Engine(pid_{}_*)\\Utilization Percentage", std::process::id());
        let mut query = PDH_HQUERY::default();
        unsafe {
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let mut load = Self { query, counter: Default::default() };
            let added = PdhAddEnglishCounterW(query, &HSTRING::from(path), 0, &mut load.counter) == 0;
            added.then_some(load)
        }
    }

    /// 上次读取以来各引擎的平均占用之和。
    fn read(&mut self) -> Option<f64> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut bytes, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
            let mut items = vec![
                PDH_FMT_COUNTERVALUE_ITEM_W::default();
                (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())
            ];
            if items.is_empty()
                || PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut bytes,
                    &mut count,
                    Some(items.as_mut_ptr()),
                ) != 0
            {
                return None;
            }
            Some(items[..count as usize].iter().map(|i| i.FmtValue.Anonymous.doubleValue).sum())
        }
    }
}

impl Drop for GpuLoad {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
