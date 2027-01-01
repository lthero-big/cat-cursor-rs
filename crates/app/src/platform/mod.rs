//! 系统层。每个系统提供 `run` 和 `report`；以后支持 macOS 时在这里加一个目录。
#[cfg(windows)]
mod windows;
#[cfg(any(windows, test))]
mod zones;
#[cfg(windows)]
pub use self::windows::{report, run};

#[cfg(not(windows))]
mod other {
    pub fn run(_: crate::options::Command) -> Result<(), Box<dyn std::error::Error>> {
        Err("目前只支持 Windows 10/11".into())
    }
    pub fn report(message: &str) {
        eprintln!("{message}");
    }
}
#[cfg(not(windows))]
pub use other::{report, run};
