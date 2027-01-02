//! 版本号与签名清单。
//!
//! 清单文件第一行是签名（十六进制），其余全部字节是被签名的 JSON。
//! 签名和内容放在同一个文件里，发布新版时不会只取到其中一半。

use crate::{Error, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// 三段数字的版本号，例如 `1.2.3`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(pub u32, pub u32, pub u32);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl FromStr for Version {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, String> {
        let number = |part: &str| {
            let plain = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            let canonical = part == "0" || !part.starts_with('0');
            (plain && canonical).then(|| part.parse().ok()).flatten()
        };
        let parts: Option<Vec<u32>> = s.split('.').map(number).collect();
        match parts.as_deref() {
            Some(&[a, b, c]) => Ok(Self(a, b, c)),
            _ => Err(format!("版本号无效：{s}")),
        }
    }
}

impl TryFrom<String> for Version {
    type Error = String;
    fn try_from(s: String) -> std::result::Result<Self, String> {
        s.parse()
    }
}

impl From<Version> for String {
    fn from(v: Version) -> Self {
        v.to_string()
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Manifest {
    pub app: String,
    pub version: Version,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub inventory: Vec<crate::content::Item>,
    pub minimum: Option<Version>,
}

impl Manifest {
    /// 先验签，再解析。验签之前不使用文件里的任何内容。
    pub fn verify(signed: &[u8], key: &VerifyingKey, app: &str) -> Result<Self> {
        let newline = signed.iter().position(|&b| b == b'\n').ok_or(Error::BadSignature)?;
        let signature: [u8; 64] = unhex(&signed[..newline]).ok_or(Error::BadSignature)?;
        let payload = &signed[newline + 1..];
        key.verify_strict(payload, &Signature::from_bytes(&signature)).map_err(|_| Error::BadSignature)?;

        let manifest: Self = serde_json::from_slice(payload).map_err(|e| Error::BadManifest(e.to_string()))?;
        if manifest.app != app {
            return Err(Error::BadManifest(format!("这是 {} 的更新", manifest.app)));
        }
        // 文件名会拼进网址
        let safe = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
        if manifest.file.is_empty() || manifest.file.starts_with('.') || !manifest.file.bytes().all(safe) {
            return Err(Error::BadManifest("文件名无效".into()));
        }
        Ok(manifest)
    }
}

fn unhex<const N: usize>(text: &[u8]) -> Option<[u8; N]> {
    if text.len() != N * 2 {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = [0; N];
    for (byte, pair) in out.iter_mut().zip(text.as_chunks::<2>().0) {
        *byte = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(out)
}

/// 把打包脚本输出的 64 位十六进制公钥转成字节。
pub fn parse_public_key(hex: &str) -> Option<[u8; 32]> {
    unhex(hex.trim().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        let v = |s: &str| s.parse::<Version>().unwrap();
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "+1.2.3", "1.2.3-beta", "01.2.3", "1..3", "1.2.99999999999"] {
            assert!(bad.parse::<Version>().is_err(), "{bad}");
        }
    }
}
