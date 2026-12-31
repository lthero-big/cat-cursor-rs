//! 真实地替换一个正在运行的程序，再换回来。

mod common;

use common::{
    hex, key, publish,
    server::{Fault, Server},
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

struct Demo {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Demo {
    fn start(exe: &Path, server: &Server) -> Self {
        let mut child = Command::new(exe)
            .args([&server.base_url, &hex(key().verifying_key().as_bytes())])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Self { child, input, output }
    }
    #[track_caller]
    fn expect(&mut self, command: &str, answer: &str) {
        writeln!(self.input, "{command}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), answer, "命令 {command}");
    }
    fn quit(mut self) {
        writeln!(self.input, "quit").unwrap();
        assert!(self.child.wait().unwrap().success());
    }
}

fn program(version: &str) -> Vec<u8> {
    let mut data = fs::read(env!("CARGO_BIN_EXE_update-demo")).unwrap();
    data.extend(format!("\nDEMO-VERSION={version}").bytes());
    data
}

#[test]
fn replace_and_restore_a_running_program() {
    let (home, site) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let exe = home.path().join("demo.exe");
    fs::copy(env!("CARGO_BIN_EXE_update-demo"), &exe).unwrap(); // 保留可执行权限
    fs::write(&exe, program("1.0.0")).unwrap();
    let server = Server::start(site.path(), 0, Fault::None).unwrap();
    publish(site.path(), "demo", "2.0.0", &program("2.0.0"), &key());
    let is = |version: &str| fs::read(&exe).unwrap() == program(version);

    // 1.0.0 运行时把自己换成 2.0.0
    let mut old = Demo::start(&exe, &server);
    old.expect("version", "1.0.0");
    old.expect("recover", "Normal");
    old.expect("check", "Available(2.0.0)");
    old.expect("download", "done");
    assert!(is("1.0.0"));

    // 替换期间不断查看，正常情况下程序文件一刻也不会消失
    let (stop, watched) = (std::sync::atomic::AtomicBool::new(false), exe.clone());
    let missing = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            // 有时限，install 断言失败时测试不会卡住
            let started = std::time::Instant::now();
            let mut missing = 0u32;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) && started.elapsed().as_secs() < 30 {
                missing += matches!(watched.try_exists(), Ok(false)) as u32;
            }
            missing
        });
        old.expect("install", "2.0.0");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        watcher.join().unwrap()
    });
    println!("替换期间程序文件缺失的次数：{missing}");
    assert_eq!(missing, 0);
    assert!(is("2.0.0"));
    old.expect("version", "1.0.0");

    // 新旧两个都在运行时，新版换回旧版
    let mut new = Demo::start(&exe, &server);
    new.expect("version", "2.0.0");
    new.expect("recover", "AwaitingConfirm(Version(2, 0, 0))");
    new.expect("rollback", "2.0.0");
    assert!(is("1.0.0"));
    old.quit();
    new.quit();

    // 换回后能运行，不会再装 2.0.0，但会装更新的 2.0.1
    let mut old = Demo::start(&exe, &server);
    old.expect("version", "1.0.0");
    old.expect("recover", "Normal");
    old.expect("check", "Skipped(Version(2, 0, 0))");
    publish(site.path(), "demo", "2.0.1", &program("2.0.1"), &key());
    old.expect("download", "done");
    old.expect("install", "2.0.1");
    old.quit();

    let mut new = Demo::start(&exe, &server);
    new.expect("version", "2.0.1");
    new.expect("confirm", "done");
    new.expect("check", "UpToDate");
    new.expect("recover", "Normal");
    new.quit();
    assert!(is("2.0.1"));

    let mut left: Vec<_> =
        fs::read_dir(home.path().join("demo.update")).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["lock", "state.json"], "确认后应清理干净");
}
