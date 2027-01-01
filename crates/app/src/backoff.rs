//! 显示失败后隔多久重试。显卡重置要一小段时间才恢复，马上连试几次只会全部失败。
use std::time::{Duration, Instant};

/// 每次重试前等待的毫秒数，用完仍失败就放弃，共约 18 秒。
const WAITS: [u64; 7] = [250, 500, 1000, 2000, 4000, 5000, 5000];
/// 开机后台启动等待桌面或显示设备就绪的重试间隔，共约 63 秒。
const BOOT_WAITS: [u64; 16] = [250, 500, 1000, 2000, 4000, 5000, 5000, 5000, 5000, 5000, 5000, 5000, 5000, 5000, 5000, 5000];
/// 正常显示这么久之后，再出错就重新计数。
const STEADY: Duration = Duration::from_secs(10);

pub struct Backoff {
    pub failures: usize,
    waits: &'static [u64],
    next: Option<Instant>,
    /// 上次重建成功的时间，再次出错时清空。
    up: Option<Instant>,
}

impl Default for Backoff {
    fn default() -> Self {
        Self { failures: 0, waits: &WAITS, next: None, up: None }
    }
}

impl Backoff {
    /// 启动阶段等待桌面/显示设备就绪；后台开机启动时容忍更长的系统初始化耗时。
    pub fn for_startup(background: bool) -> Self {
        Self {
            failures: 0,
            waits: if background { &BOOT_WAITS } else { &WAITS },
            next: None,
            up: None,
        }
    }

    /// 记一次失败，返回多久后重试；失败太多次时返回 `None`。
    pub fn fail(&mut self, now: Instant) -> Option<Duration> {
        if self.up.take().is_some_and(|up| now.saturating_duration_since(up) > STEADY) {
            self.failures = 0;
        }
        let wait = Duration::from_millis(*self.waits.get(self.failures)?);
        self.failures += 1;
        self.next = Some(now + wait);
        Some(wait)
    }

    /// 重建成功。
    pub fn recovered(&mut self, now: Instant) {
        self.up = Some(now);
    }

    pub fn ready(&self, now: Instant) -> bool {
        self.next.is_none_or(|next| now >= next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_longer_each_time_then_gives_up() {
        let (mut b, mut now) = (Backoff::default(), Instant::now());
        let mut last = Duration::ZERO;
        for _ in WAITS {
            let wait = b.fail(now).unwrap();
            assert!(wait >= last && !b.ready(now) && b.ready(now + wait));
            (now, last) = (now + wait, wait);
        }
        assert_eq!(b.fail(now), None);
    }

    #[test]
    fn starts_over_after_running_steadily() {
        let (mut b, now) = (Backoff::default(), Instant::now());
        let first = b.fail(now).unwrap();
        // 刚恢复又出错，继续加长
        b.recovered(now + first);
        let second = b.fail(now + first).unwrap();
        assert!(second > first);
        // 重建本身很慢也不算正常运行
        let slow = now + Duration::from_secs(60);
        assert!(b.fail(slow).unwrap() > second);
        b.recovered(slow);
        assert_eq!(b.fail(slow + Duration::from_secs(60)), Some(first));
    }
}
