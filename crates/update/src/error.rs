use crate::Version;
use std::{fmt, io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

/// 出现任何错误时，现有程序都没有被改动，除非 `recover` 的说明另有指出。
#[derive(Debug)]
pub enum Error {
    /// 连不上服务器：断网、域名解析失败、连接被拒绝。
    Offline,
    Timeout,
    /// 传到一半断开。
    Interrupted,
    /// 服务器返回了 200 以外的状态。还没有发布过版本时，GitHub 返回 404。
    Http(u16),
    /// 其他网络错误，附系统错误码。
    Network(u32),
    /// 签名不对，或清单不是用对应私钥签的。
    BadSignature,
    BadManifest(String),
    /// 文件大小或内容与清单不符。
    Corrupt,
    /// 程序所在目录不可写，只能手动下载。
    NotWritable(PathBuf),
    /// 另一个进程正在更新。
    Busy,
    /// 已经换上新版本，等待 `confirm` 或 `rollback`。
    AwaitingConfirm(Version),
    /// 没有可安装的更新：没有下载好，或不比当前版本新。
    NothingToInstall,
    /// 没有可以换回的旧版本。
    NothingToRollBack,
    /// 正在运行的版本不是刚装上的那个。
    WrongVersion {
        expected: Version,
        running: Version,
    },
    BadConfig(&'static str),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Offline => write!(f, "无法连接更新服务器"),
            Self::Timeout => write!(f, "连接更新服务器超时"),
            Self::Interrupted => write!(f, "下载中断"),
            Self::Http(status) => write!(f, "更新服务器返回 {status}"),
            Self::Network(code) => write!(f, "网络错误 {code}"),
            Self::BadSignature => write!(f, "更新的签名无效"),
            Self::BadManifest(why) => write!(f, "更新信息无效：{why}"),
            Self::Corrupt => write!(f, "更新文件与签名信息不符"),
            Self::NotWritable(dir) => write!(f, "目录不可写，请手动下载更新：{}", dir.display()),
            Self::Busy => write!(f, "另一个更新正在进行"),
            Self::AwaitingConfirm(v) => write!(f, "已换上 {v}，尚未确认启动成功"),
            Self::NothingToInstall => write!(f, "没有可安装的更新"),
            Self::NothingToRollBack => write!(f, "没有可换回的旧版本"),
            Self::WrongVersion { expected, running } => write!(f, "应为 {expected}，实际运行的是 {running}"),
            Self::BadConfig(why) => write!(f, "更新配置无效：{why}"),
            Self::Io(e) => write!(f, "读写文件失败：{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
