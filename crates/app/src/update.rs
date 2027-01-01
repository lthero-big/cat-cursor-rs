//! 自动更新的接入：何时检查、把结果告诉主循环，以及看护刚换上的新版本。
//! 下载、验签和替换在 `cat-update`，说明见 `docs/update.md`。
use cat_update::{Check, Config, Error, Http, Updater, Version};
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 正式的下载地址。仓库改名或搬家时只改这里。
const OFFICIAL_URL: &str = "https://github.com/lthero-big/deskpaw/releases/latest/download";
/// 正式签名密钥的公钥，`scripts/package-update.sh --public-key` 的输出。
/// 已发布的程序只认它，换掉后旧版本就收不到更新。
const OFFICIAL_KEY: &str = "afbceaf1e02ec603c6fd26855544bc8a1eb2063160a20aa799fd187fb880b1a2";

/// 编译时可用环境变量改写，供本地测试。
const BASE_URL: &str = match option_env!("DESKPAW_UPDATE_URL") {
    Some(url) => url,
    None => OFFICIAL_URL,
};
/// 编译时可用环境变量改写，供本地测试；改写为空时没有更新功能，也不联网。
const PUBLIC_KEY: &str = match option_env!("DESKPAW_UPDATE_KEY") {
    Some(key) => key,
    None => OFFICIAL_KEY,
};
/// 本程序的版本号，打包时的 `--version` 必须与它相同。
pub const VERSION: &str = env!("DESKPAW_VERSION");

/// 新版本运行这么久才算启动成功。
pub const HEALTHY_AFTER: Duration = Duration::from_secs(10);
/// 新版本最多用这么久确认，超过就换回旧版。慢电脑上第一帧可能要好几秒。
const CONFIRM_LIMIT: Duration = Duration::from_secs(90);
const POLL: Duration = Duration::from_millis(200);

/// 公钥被改写为空时返回 `None`。
pub fn updater(exe: PathBuf) -> Option<Result<Updater, Error>> {
    if PUBLIC_KEY.is_empty() {
        return None;
    }
    let config = || {
        Ok(Config {
            app: "deskpaw".into(),
            exe,
            current: VERSION.parse().map_err(|_| Error::BadConfig("版本号应为 x.y.z"))?,
            base_url: BASE_URL.into(),
            public_key: cat_update::parse_public_key(PUBLIC_KEY).ok_or(Error::BadConfig("公钥无效"))?,
            download_timeout: Duration::from_secs(1800),
        })
    };
    Some(config().and_then(Updater::new))
}

/// 手动下载的网页。
pub fn page() -> &'static str {
    BASE_URL.strip_suffix("/download").unwrap_or(BASE_URL)
}

#[derive(Clone, Copy)]
pub struct Timing {
    /// 启动后多久第一次检查。
    pub first: Duration,
    pub every: Duration,
    /// 检查或下载失败后多久再试。
    pub retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        let hours = |n: u64| Duration::from_secs(n * 3600);
        Self { first: Duration::from_secs(30), every: hours(24), retry: hours(1) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// 没有更新功能。
    Off,
    Idle,
    Checking,
    Downloading(Version),
    /// 已下载并核对，重启即可换上。
    Ready(Version),
    UpToDate,
    /// GitHub 尚未发布过正式版（404），不属于检查失败。
    NoRelease,
    /// 曾经启动失败，不再安装。
    Skipped(Version),
    /// 程序所在目录不可写，只能手动下载。
    Manual(Version),
    Failed(String),
    /// 刚换上的新版本已确认。
    Updated(Version),
    /// 新程序的版本号不对，应当退出，由旧版本换回。
    Broken(String),
}

impl Status {
    /// 设置页更新按钮的文字，以及能不能点。
    pub fn menu(&self) -> (String, bool) {
        match self {
            Self::Off => ("检查更新（此版本不支持）".into(), false),
            Self::Checking => ("正在检查更新…".into(), false),
            Self::Downloading(v) => (format!("正在下载 {v}…"), false),
            Self::Ready(v) => (format!("新版本 {v} 已就绪，点此重启"), true),
            Self::Manual(v) => (format!("新版本 {v} 需手动下载…"), true),
            Self::UpToDate => ("已是最新 · 再次检查".into(), true),
            Self::NoRelease => ("还没有发布正式版 · 再次检查".into(), true),
            Self::Failed(_) => ("检查更新失败 · 重试".into(), true),
            Self::Skipped(v) => (format!("已跳过 {v} · 检查更新"), true),
            Self::Updated(v) => (format!("已更新到 {v} · 检查更新"), true),
            _ => ("检查更新".into(), true),
        }
    }

    /// 值得弹出的提示。自动检查没有结果或失败时保持安静。
    fn notice(&self, manual: bool) -> Option<String> {
        Some(match self {
            Self::Ready(v) => format!("新版本 {v} 已就绪，点此重启"),
            Self::Manual(v) => format!("新版本 {v}：程序所在文件夹不可写，点此手动下载"),
            Self::Updated(v) => format!("已更新到 {v}"),
            Self::UpToDate if manual => format!("已是最新版本 {VERSION}"),
            Self::NoRelease if manual => "还没有发布正式版".into(),
            Self::Skipped(v) if manual => format!("新版本 {v} 曾经启动失败，已跳过"),
            Self::Failed(why) if manual => format!("检查更新失败：{why}"),
            _ => return None,
        })
    }

    /// 真正失败时的简短原因，供设置页直接显示。
    pub fn short_reason(&self) -> Option<String> {
        let Self::Failed(why) = self else { return None };
        let line = why.lines().next().unwrap_or(why).trim();
        let mut out = String::new();
        for (i, ch) in line.chars().enumerate() {
            if i == 28 {
                out.push('…');
                break;
            }
            out.push(ch);
        }
        (!out.is_empty()).then_some(out)
    }
}

enum Ask {
    Check,
    /// 开关变了，重新计算等多久。
    Auto,
    Confirm,
}

/// 主循环这一侧。所有方法都立即返回，联网和读写磁盘都在后台线程。
pub struct Updates {
    ask: Option<Sender<Ask>>,
    news: Receiver<(Status, bool)>,
    auto: Arc<AtomicBool>,
    status: Status,
    /// 已经提示过要手动下载的版本，避免每天提示一次。
    told: Option<Version>,
}

impl Updates {
    pub fn off() -> Self {
        Self { ask: None, news: channel().1, auto: Default::default(), status: Status::Off, told: None }
    }

    /// `http` 在后台线程里调用。
    pub fn start(
        updater: Updater,
        http: impl FnOnce() -> Box<dyn Http> + Send + 'static,
        auto: bool,
        timing: Timing,
        log: fn(&str),
    ) -> Self {
        let (ask, asked) = channel();
        let (tell, news) = channel();
        let auto = Arc::new(AtomicBool::new(auto));
        let flag = auto.clone();
        std::thread::spawn(move || Worker { updater, http: http(), auto: flag, tell, timing, log }.run(&asked));
        Self { ask: Some(ask), news, auto, status: Status::Idle, told: None }
    }

    fn ask(&self, ask: Ask) {
        if let Some(sender) = &self.ask {
            let _ = sender.send(ask);
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// 手动检查，关闭自动更新时也有效。
    pub fn check(&self) {
        self.ask(Ask::Check);
    }

    /// 关闭后，正在进行的自动检查和下载也会停下。
    pub fn set_auto(&self, on: bool) {
        self.auto.store(on, Ordering::SeqCst);
        self.ask(Ask::Auto);
    }

    /// 新版本已正常运行，删除旧版本。
    pub fn confirm(&self) {
        self.ask(Ask::Confirm);
    }

    /// 每帧调用，返回需要弹出的提示。
    pub fn poll(&mut self) -> Option<String> {
        let (status, manual) = self.news.try_recv().ok()?;
        self.status = status;
        if let Status::Manual(v) = self.status {
            if self.told.replace(v) == Some(v) && !manual {
                return None;
            }
        }
        self.status.notice(manual)
    }
}

struct Worker {
    updater: Updater,
    http: Box<dyn Http>,
    auto: Arc<AtomicBool>,
    tell: Sender<(Status, bool)>,
    timing: Timing,
    log: fn(&str),
}

impl Worker {
    fn run(&self, asked: &Receiver<Ask>) {
        let mut next = Instant::now() + self.timing.first;
        // 上次下载好的。之后不再检查，重启后才会找更新的版本
        let mut ready = false;
        if let Ok(Some(version)) = self.updater.ready() {
            ready = true;
            self.tell(Status::Ready(version), false);
        }
        loop {
            let ask = if self.auto.load(Ordering::SeqCst) && !ready {
                asked.recv_timeout(next.saturating_duration_since(Instant::now()))
            } else {
                asked.recv().map_err(Into::into)
            };
            let manual = match ask {
                Ok(Ask::Auto) => continue,
                Ok(Ask::Confirm) => {
                    self.confirm();
                    continue;
                }
                Ok(Ask::Check) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if ready {
                continue;
            }
            let status = self.check(manual);
            ready = matches!(status, Status::Ready(_));
            let failed = matches!(status, Status::Failed(_));
            next = Instant::now() + if failed { self.timing.retry } else { self.timing.every };
            self.tell(status, manual);
        }
    }

    fn tell(&self, status: Status, manual: bool) {
        if let Status::Failed(why) = &status {
            (self.log)(&format!("检查更新失败：{why}"));
        }
        let _ = self.tell.send((status, manual));
    }

    fn check(&self, manual: bool) -> Status {
        let http = Gate { http: &*self.http, auto: &self.auto, manual };
        self.tell(Status::Checking, manual);
        self.fetch(&http, manual).unwrap_or_else(|error| match error {
            _ if http.closed() => Status::Idle,
            // GitHub 上还没有发布过正式版，404 单独处理，不归为失败
            Error::Http(404) => Status::NoRelease,
            error => Status::Failed(error.to_string()),
        })
    }

    fn fetch(&self, http: &Gate, manual: bool) -> Result<Status, Error> {
        let update = match self.updater.check(http)? {
            Check::Available(update) => update,
            Check::UpToDate => return Ok(Status::UpToDate),
            Check::Skipped(version) => return Ok(Status::Skipped(version)),
            Check::AwaitingConfirm(version) => return Err(Error::AwaitingConfirm(version)),
        };
        let version = update.version();
        self.tell(Status::Downloading(version), manual);
        match self.updater.download(http, &update) {
            Ok(()) => Ok(Status::Ready(version)),
            Err(Error::NotWritable(_)) => Ok(Status::Manual(version)),
            Err(error) => Err(error),
        }
    }

    fn confirm(&self) {
        for _ in 0..30 {
            match self.updater.confirm() {
                Ok(()) => {
                    // 编译时已检查过版本号格式，见 `updater`
                    let version = VERSION.parse().unwrap_or(Version(0, 0, 0));
                    return self.tell(Status::Updated(version), false);
                }
                Err(error @ Error::WrongVersion { .. }) => {
                    return self.tell(Status::Broken(error.to_string()), false);
                }
                // 磁盘忙或被杀毒软件占用，稍后再试；一直不成功时由旧版本换回
                Err(error) => (self.log)(&format!("确认更新失败：{error}")),
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

/// 自动更新被关掉时，不再发出请求，也不再接收内容。手动检查不受影响。
struct Gate<'a> {
    http: &'a dyn Http,
    auto: &'a AtomicBool,
    manual: bool,
}

impl Gate<'_> {
    fn closed(&self) -> bool {
        !self.manual && !self.auto.load(Ordering::SeqCst)
    }
}

impl Http for Gate<'_> {
    fn get(&self, url: &str, sink: &mut dyn FnMut(&[u8]) -> Result<(), Error>) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Interrupted);
        }
        self.http.get(url, &mut |chunk| if self.closed() { Err(Error::Interrupted) } else { sink(chunk) })
    }
}

/// 换上新版本之后由旧版本的进程调用：启动新版本，等它确认。
///
/// 新版本启动不了、提前出错退出或迟迟不确认时换回旧版，并返回换下的版本号，由调用方启动旧版。
/// `ending` 表示系统正在关机，这时进程退出不算新版本的错。
pub fn supervise(
    updater: &Updater,
    spawn: impl FnOnce() -> std::io::Result<Child>,
    ending: impl Fn() -> bool,
    log: fn(&str),
) -> Result<Option<Version>, Error> {
    supervise_for(CONFIRM_LIMIT, updater, spawn, ending, log)
}

fn supervise_for(
    limit: Duration,
    updater: &Updater,
    spawn: impl FnOnce() -> std::io::Result<Child>,
    ending: impl Fn() -> bool,
    log: fn(&str),
) -> Result<Option<Version>, Error> {
    let problem = match spawn() {
        Err(error) => format!("无法启动：{error}"),
        Ok(mut child) => {
            // 按次数累计，电脑睡眠的时间不算在内
            let mut waited = Duration::ZERO;
            loop {
                // 还没确认时这里返回 AwaitingConfirm
                if updater.ready().is_ok() {
                    return Ok(None);
                }
                if let Some(status) = child.try_wait()? {
                    // 正常退出是用户关掉了它，或者又启动了一个来接替；下次启动时会继续等待确认
                    if status.success() || ending() {
                        return Ok(None);
                    }
                    break format!("提前退出（{status}）");
                }
                if waited >= limit {
                    let _ = child.kill();
                    let _ = child.wait();
                    break "没有按时完成启动".into();
                }
                std::thread::sleep(POLL);
                waited += POLL;
            }
        }
    };
    log(&format!("新版本{problem}，换回旧版"));
    let mut tries = 50;
    loop {
        tries -= 1;
        match updater.rollback() {
            Err(Error::Busy) if tries > 0 => std::thread::sleep(Duration::from_millis(100)),
            // 刚好在退出前确认了
            Err(Error::NothingToRollBack) => return Ok(None),
            result => return result.map(Some),
        }
    }
}

#[cfg(test)]
#[path = "../../update/tests/common/mod.rs"]
mod common;

#[cfg(test)]
mod tests {
    use super::common::server::{Fault, Server};
    use super::*;
    use std::fs;

    const SOON: Timing =
        Timing { first: Duration::ZERO, every: Duration::from_secs(3600), retry: Duration::from_millis(100) };

    struct Setup {
        home: tempfile::TempDir,
        site: tempfile::TempDir,
        server: Server,
    }

    impl Setup {
        fn new(fault: Fault) -> Self {
            let (home, site) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            fs::write(home.path().join("deskpaw.exe"), "old").unwrap();
            let server = Server::start(site.path(), 0, fault).unwrap();
            Self { home, site, server }
        }
        fn publish(&self, version: &str, program: &str) {
            common::publish(self.site.path(), "deskpaw", version, program.as_bytes(), &common::key());
        }
        fn exe(&self) -> PathBuf {
            self.home.path().join("deskpaw.exe")
        }
        fn updater(&self, current: &str) -> Updater {
            self.updater_with(current, common::key().verifying_key().to_bytes())
        }
        fn updater_with(&self, current: &str, public_key: [u8; 32]) -> Updater {
            Updater::new(Config {
                app: "deskpaw".into(),
                exe: self.exe(),
                current: current.parse().unwrap(),
                base_url: self.server.base_url.clone(),
                public_key,
                download_timeout: Duration::from_secs(20),
            })
            .unwrap()
        }
        fn start(&self, auto: bool, timing: Timing) -> Updates {
            Updates::start(self.updater("0.1.0"), || common::client(Duration::from_secs(5)), auto, timing, |_| ())
        }
        fn requests(&self) -> usize {
            self.server.requests.lock().unwrap().len()
        }
    }

    /// 等到指定状态，返回途中弹出的提示。
    #[track_caller]
    fn wait(updates: &mut Updates, what: &str, done: impl Fn(&Status) -> bool) -> Vec<String> {
        let (start, mut notices) = (Instant::now(), Vec::new());
        while !done(updates.status()) {
            assert!(start.elapsed() < Duration::from_secs(20), "没有等到 {what}：{:?}", updates.status());
            notices.extend(updates.poll());
            std::thread::sleep(Duration::from_millis(1));
        }
        notices
    }

    #[test]
    fn official_key_and_address_are_usable() {
        assert!(OFFICIAL_URL.starts_with("https://"));
        let key = cat_update::parse_public_key(OFFICIAL_KEY).expect("公钥无效");
        let setup = Setup::new(Fault::None);
        // 用别的密钥签名的更新
        setup.publish("0.2.0", "new");
        let error = setup.updater_with("0.1.0", key).check(&*common::client(Duration::from_secs(5))).unwrap_err();
        assert!(matches!(error, Error::BadSignature), "{error}");
        // 程序实际使用的配置
        assert!(matches!(updater(setup.exe()), Some(Ok(_))));
    }

    #[test]
    fn checks_and_downloads_by_itself() {
        let setup = Setup::new(Fault::None);
        setup.publish("0.2.0", "new");
        let version = Version(0, 2, 0);
        let mut updates = setup.start(true, SOON);
        let notices = wait(&mut updates, "Ready", |s| *s == Status::Ready(version));
        assert_eq!(notices, ["新版本 0.2.0 已就绪，点此重启"]);
        assert_eq!(updates.status().menu(), ("新版本 0.2.0 已就绪，点此重启".into(), true));
        assert_eq!(fs::read(setup.exe()).unwrap(), b"old", "不重启就不替换");

        // 重启后不联网也知道已经下载好
        let before = setup.requests();
        let mut updates = setup.start(true, SOON);
        wait(&mut updates, "Ready", |s| *s == Status::Ready(version));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(setup.requests(), before);
    }

    #[test]
    fn no_requests_when_turned_off() {
        let setup = Setup::new(Fault::None);
        setup.publish("0.2.0", "new");
        let mut updates = setup.start(false, SOON);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(setup.requests(), 0);
        // 手动检查仍可用
        updates.check();
        wait(&mut updates, "Ready", |s| matches!(s, Status::Ready(_)));

        // 等待期间关掉，到时间也不检查；重新打开后继续
        let setup = Setup::new(Fault::None);
        let mut updates = setup.start(true, Timing { first: Duration::from_millis(300), ..SOON });
        updates.set_auto(false);
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(setup.requests(), 0);
        updates.set_auto(true);
        wait(&mut updates, "NoRelease", |s| *s == Status::NoRelease);
    }

    #[test]
    fn turning_off_stops_a_running_download() {
        let setup = Setup::new(Fault::Drip);
        setup.publish("0.2.0", &"new".repeat(1000));
        let mut updates = setup.start(true, SOON);
        wait(&mut updates, "Downloading", |s| matches!(s, Status::Downloading(_)));
        updates.set_auto(false);
        let notices = wait(&mut updates, "Idle", |s| *s == Status::Idle);
        assert!(notices.is_empty(), "{notices:?}");
        let before = setup.requests();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(setup.requests(), before);
    }

    #[test]
    fn failures_retry_quietly() {
        let setup = Setup::new(Fault::Tamper);
        setup.publish("0.2.0", "new");
        let mut updates = setup.start(true, SOON);
        let start = Instant::now();
        while setup.requests() < 9 {
            assert!(start.elapsed() < Duration::from_secs(20), "没有重试");
            assert_eq!(updates.poll(), None, "自动检查失败时不应提示");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(fs::read(setup.exe()).unwrap(), b"old");
    }

    #[test]
    fn manual_check_always_answers() {
        let setup = Setup::new(Fault::None);
        let mut updates = setup.start(false, SOON);
        let answer = |updates: &mut Updates, expected: &str| {
            updates.check();
            let start = Instant::now();
            loop {
                if let Some(text) = updates.poll() {
                    assert_eq!(text, expected);
                    return;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "没有回答：{expected}");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        answer(&mut updates, "还没有发布正式版");
        assert_eq!(updates.status(), &Status::NoRelease);
        assert_eq!(updates.status().menu(), ("还没有发布正式版 · 再次检查".into(), true));
        assert_eq!(updates.status().short_reason(), None);
        setup.publish("0.1.0", "same");
        answer(&mut updates, &format!("已是最新版本 {VERSION}"));
        setup.publish("0.2.0", "new");
        answer(&mut updates, "新版本 0.2.0 已就绪，点此重启");
    }

    #[test]
    fn real_failures_report_short_reason() {
        let setup = Setup::new(Fault::Tamper);
        setup.publish("0.2.0", "new");
        let mut updates = setup.start(false, SOON);
        updates.check();
        let notices = wait(&mut updates, "Failed", |s| matches!(s, Status::Failed(_)));
        assert!(notices.iter().any(|n| n.starts_with("检查更新失败：")), "{notices:?}");
        assert_eq!(updates.status().menu(), ("检查更新失败 · 重试".into(), true));
        assert!(updates.status().short_reason().is_some_and(|r| !r.is_empty()));

        for err in [Error::Offline, Error::Timeout, Error::BadSignature, Error::Http(503)] {
            let status = Status::Failed(err.to_string());
            assert_eq!(status.menu(), ("检查更新失败 · 重试".into(), true));
            assert_eq!(status.short_reason().as_deref(), Some(err.to_string().as_str()));
        }
        let long = Status::Failed("a".repeat(50));
        let short = long.short_reason().unwrap();
        assert!(short.ends_with('…') && short.chars().count() == 29);
    }

    /// 服务器不响应时，主循环的每次调用仍然立即返回。
    #[test]
    fn never_blocks_the_main_loop() {
        let setup = Setup::new(Fault::Stall);
        setup.publish("0.2.0", &"new".repeat(100_000));
        let mut updates = setup.start(true, SOON);
        wait(&mut updates, "Downloading", |s| matches!(s, Status::Downloading(_)));
        let start = Instant::now();
        for _ in 0..10_000 {
            updates.poll();
        }
        updates.check();
        updates.set_auto(true);
        let spent = start.elapsed();
        println!("一万帧共用 {spent:?}");
        // 一万帧合计也不到一帧的时间，留足余量给繁忙的 CI
        assert!(spent < Duration::from_millis(100), "{spent:?}");
    }

    #[test]
    fn manual_download_is_announced_once() {
        let (tell, news) = channel();
        let mut updates = Updates { news, ..Updates::off() };
        for _ in 0..2 {
            tell.send((Status::Manual(Version(0, 2, 0)), false)).unwrap();
        }
        assert!(updates.poll().unwrap().contains("手动下载"));
        assert_eq!(updates.poll(), None);
        assert!(updates.status().menu().1, "菜单里仍然能点");
    }

    /// 下载并换上 `new`，相当于用户点了重启。
    #[cfg(unix)]
    fn install(setup: &Setup, new: &str) -> Updater {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(setup.exe(), fs::Permissions::from_mode(0o755)).unwrap();
        setup.publish("0.2.0", new);
        let updater = setup.updater("0.1.0");
        let http = common::client(Duration::from_secs(5));
        let Check::Available(update) = updater.check(&*http).unwrap() else { panic!() };
        updater.download(&*http, &update).unwrap();
        updater.install().unwrap();
        updater
    }

    /// 其他测试同时启动进程时，刚写好的文件可能短暂不能执行。
    #[cfg(unix)]
    fn spawn(exe: PathBuf) -> std::io::Result<Child> {
        loop {
            match std::process::Command::new(&exe).spawn() {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => std::thread::sleep(POLL),
                result => return result,
            }
        }
    }

    #[cfg(unix)]
    fn run(setup: &Setup, new: &str, limit: Duration, ending: bool) -> Option<Version> {
        let updater = install(setup, new);
        let spawn = || spawn(setup.exe());
        supervise_for(limit, &updater, spawn, || ending, |_| ()).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn broken_versions_are_replaced_by_the_old_one() {
        let long = Duration::from_secs(20);
        for (new, limit) in
            [("not a program", long), ("#!/bin/sh\nexit 3", long), ("#!/bin/sh\nexec sleep 60", Duration::from_secs(1))]
        {
            let setup = Setup::new(Fault::None);
            assert_eq!(run(&setup, new, limit, false), Some(Version(0, 2, 0)), "{new}");
            assert_eq!(fs::read(setup.exe()).unwrap(), b"old", "{new}");
            // 不再安装同一个版本
            let mut updates = setup.start(true, SOON);
            wait(&mut updates, "Skipped", |s| *s == Status::Skipped(Version(0, 2, 0)));
        }
    }

    #[cfg(unix)]
    #[test]
    fn good_versions_stay() {
        // 用户在确认之前正常关掉，或者正在关机：不换回，下次启动继续等待确认
        for (new, ending) in [("#!/bin/sh\nexit 0", false), ("#!/bin/sh\nexit 1", true)] {
            let setup = Setup::new(Fault::None);
            assert_eq!(run(&setup, new, Duration::from_secs(20), ending), None);
            let pending = cat_update::Startup::AwaitingConfirm(Version(0, 2, 0));
            assert_eq!(setup.updater("0.2.0").recover().unwrap(), pending);
        }

        // 新版本确认后，旧版本的进程就可以结束
        let setup = Setup::new(Fault::None);
        let updater = install(&setup, "#!/bin/sh\nexec sleep 5");
        let new = setup.updater("0.2.0");
        let spawn = || {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                new.confirm().unwrap();
            });
            spawn(setup.exe())
        };
        let done = supervise_for(Duration::from_secs(20), &updater, spawn, || false, |_| ()).unwrap();
        assert_eq!(done, None);
        assert!(fs::read(setup.exe()).unwrap().starts_with(b"#!"), "确认后保留新版本");
    }
}
