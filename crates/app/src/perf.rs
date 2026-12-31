//! 性能记录：默认关闭，用 `--perf-log <文件>` 打开。
//!
//! 只记录耗时和资源占用，不记录鼠标位置、按键和文件路径，也不联网。
use std::cell::Cell;
use std::fmt::Write as _;
use std::time::Instant;

/// 一帧里分别计时的部分。
#[derive(Clone, Copy)]
pub enum Phase {
    /// 动作计算。
    Step,
    /// 桌面上的毛线球。
    Ball,
    /// 等显卡给出可以画的画面。
    Acquire,
    /// 准备并提交画面，包括特效。
    Draw,
    /// `Draw` 中在 CPU 上画特效和玩具的部分。
    Effects,
    /// 交给系统显示；兼容模式下还包括读回像素。
    Present,
    /// 等待屏幕刷新。
    Wait,
}
const PHASES: [&str; 7] = ["动作", "毛线球", "等画面", "绘制提交", "其中特效", "显示", "等刷新"];

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static SPENT: Cell<[f32; 7]> = const { Cell::new([0.; 7]) };
}

pub fn on() -> bool {
    ON.get()
}

/// 执行 `work`，打开记录时把耗时计入 `phase`。关闭时只多一次判断。
#[inline]
pub fn time<T>(phase: Phase, work: impl FnOnce() -> T) -> T {
    if !on() {
        return work();
    }
    let start = Instant::now();
    let done = work();
    let mut spent = SPENT.get();
    spent[phase as usize] += ms(start);
    SPENT.set(spent);
    done
}

fn ms(since: Instant) -> f32 {
    since.elapsed().as_secs_f32() * 1000.
}

/// 某一时刻的资源占用，由系统层读取。
#[derive(Clone, Copy, Debug, Default)]
pub struct Usage {
    /// 本进程累计用掉的处理器时间，秒。
    pub cpu: f64,
    /// 专用内存和工作集，字节。
    pub private: u64,
    pub working: u64,
    /// 上次读取以来的显卡占用，百分比。
    pub gpu: Option<f64>,
}

#[derive(Default)]
struct Section {
    label: &'static str,
    seconds: f64,
    intervals: Vec<f32>,
    phases: [Vec<f32>; 7],
    gpu: Vec<f32>,
}

/// 按场景分段统计。
pub struct Recorder {
    /// 显示器刷新率。
    hz: f64,
    cores: usize,
    section: Section,
    started: Instant,
    from: Usage,
    frame: Option<Instant>,
}

impl Recorder {
    pub fn new(hz: f64) -> Self {
        ON.set(true);
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        Self { hz, cores, section: Default::default(), started: Instant::now(), from: Default::default(), frame: None }
    }

    /// 开始新的一段。`usage` 在两段之间读取，不计入任何一段的帧间隔。
    pub fn begin(&mut self, label: &'static str, usage: Usage) {
        self.section = Section { label, ..Default::default() };
        self.from = usage;
        self.started = Instant::now();
        self.frame = None;
        SPENT.take();
    }

    pub fn label(&self) -> &'static str {
        self.section.label
    }

    /// 本段已经记录了多久，秒。
    pub fn seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// 每帧开始时调用一次，`gpu` 是这段时间内新得到的显卡耗时（毫秒）。
    pub fn frame(&mut self, gpu: impl IntoIterator<Item = f32>) {
        let spent = SPENT.take();
        if let Some(last) = self.frame.replace(Instant::now()) {
            self.section.intervals.push(ms(last));
            for (all, one) in self.section.phases.iter_mut().zip(spent) {
                all.push(one);
            }
        }
        self.section.gpu.extend(gpu);
    }

    /// 结束本段并返回文字报告；没有帧时返回 `None`。
    pub fn finish(&mut self, usage: Usage) -> Option<String> {
        self.section.seconds = self.seconds();
        let s = std::mem::take(&mut self.section);
        if s.intervals.is_empty() {
            return None;
        }
        let cpu = (usage.cpu - self.from.cpu) / s.seconds;
        let total: f32 = s.intervals.iter().sum();
        // 超过一个半刷新周期，说明至少漏掉了一次刷新。
        let late = s.intervals.iter().filter(|t| f64::from(**t) > 1500. / self.hz).count();
        let n = s.intervals.len();
        let mut out = format!("[{}] {:.1} 秒，{n} 帧\n", s.label, s.seconds);
        let _ = writeln!(
            out,
            "  帧率 {:.1}  超时帧 {late}（{:.2}%）  帧间隔毫秒 {}",
            n as f32 * 1000. / total,
            late as f64 * 100. / n as f64,
            spread(s.intervals)
        );
        let _ = writeln!(
            out,
            "  CPU 占整机 {:.2}%（占单核 {:.1}%）  显卡 {}  内存 专用 {:.1} MB，工作集 {:.1} MB",
            cpu * 100. / self.cores as f64,
            cpu * 100.,
            usage.gpu.map_or("读不到".into(), |g| format!("{g:.1}%")),
            usage.private as f64 / 1048576.,
            usage.working as f64 / 1048576.
        );
        if !s.gpu.is_empty() {
            let _ = writeln!(out, "  显卡绘制角色毫秒 {}", spread(s.gpu));
        }
        for (name, times) in PHASES.iter().zip(s.phases) {
            if times.iter().any(|t| *t > 0.) {
                let _ = writeln!(out, "  {name}毫秒 {}", spread(times));
            }
        }
        Some(out)
    }
}

/// 中位数、p95 和最长。
fn spread(mut v: Vec<f32>) -> String {
    v.sort_by(f32::total_cmp);
    let at = |q: f32| v[((v.len() - 1) as f32 * q).round() as usize];
    format!("中位 {:.3} / p95 {:.3} / 最长 {:.3}", at(0.5), at(0.95), at(1.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn off_records_nothing_and_on_reports_each_section() {
        assert_eq!(time(Phase::Draw, || 7), 7);
        assert_eq!(SPENT.get(), [0.; 7]);

        let mut r = Recorder::new(60.);
        r.begin("跟随", Usage::default());
        for _ in 0..4 {
            r.frame([0.5]);
            time(Phase::Draw, || std::thread::sleep(Duration::from_millis(2)));
        }
        r.frame([]);
        let text = r.finish(Usage { cpu: 0.001, private: 3 << 20, working: 5 << 20, gpu: None }).unwrap();
        assert!(text.contains("[跟随]") && text.contains("，4 帧"), "{text}");
        assert!(text.contains("显卡 读不到") && text.contains("专用 3.0 MB"), "{text}");
        assert!(text.contains("绘制提交毫秒") && !text.contains("毛线球"), "{text}");
        r.begin("空", Usage::default());
        assert!(r.finish(Usage::default()).is_none());
        ON.set(false);
    }

    #[test]
    fn spread_is_ordered() {
        assert_eq!(spread((1..=101).rev().map(|n| n as f32).collect()), "中位 51.000 / p95 96.000 / 最长 101.000");
    }
}
