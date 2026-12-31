//! 用 Windows 自带的 WinHTTP 发 GET 请求。证书校验、系统代理和跳转都由系统处理。

use crate::{Error, Http, Result};
use std::{ffi::c_void, time::Duration};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{Foundation::GetLastError, Networking::WinHttp::*},
};

pub struct WinHttp {
    idle: Duration,
}

impl WinHttp {
    /// `idle` 是解析、连接、等待回应和两次收到数据之间各自允许的最长时间。
    pub fn new(idle: Duration) -> Self {
        Self { idle }
    }
}

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Self> {
        if raw.is_null() {
            Err(last_error())
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last_error() -> Error {
    classify(unsafe { GetLastError() }.0)
}

fn network(error: windows::core::Error) -> Error {
    // HRESULT 的低 16 位是原来的错误码
    classify(error.code().0 as u32 & 0xffff)
}

fn classify(code: u32) -> Error {
    match code {
        ERROR_WINHTTP_TIMEOUT => Error::Timeout,
        ERROR_WINHTTP_NAME_NOT_RESOLVED | ERROR_WINHTTP_CANNOT_CONNECT => Error::Offline,
        ERROR_WINHTTP_CONNECTION_ERROR | ERROR_WINHTTP_INVALID_SERVER_RESPONSE => Error::Interrupted,
        code => Error::Network(code),
    }
}

impl Http for WinHttp {
    fn get(&self, url: &str, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let (secure, rest) = match url.split_once("://") {
            Some(("https", rest)) => (true, rest),
            Some(("http", rest)) => (false, rest),
            _ => return Err(Error::BadConfig("只支持 http 和 https")),
        };
        let slash = rest.find('/').unwrap_or(rest.len());
        let (host, path) = rest.split_at(slash);
        let (host, port) = match host.split_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| Error::BadConfig("端口无效"))?),
            None => (host, if secure { 443 } else { 80 }),
        };
        let millis = i32::try_from(self.idle.as_millis()).unwrap_or(i32::MAX);

        // 句柄按声明的相反顺序关闭：请求、连接、会话
        unsafe {
            // 固定的客户端名，不含版本和系统信息
            let session = Handle::new(WinHttpOpen(
                w!("updater"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ))?;
            WinHttpSetTimeouts(session.0, millis, millis, millis, millis).map_err(network)?;
            let limit = millis.to_ne_bytes();
            WinHttpSetOption(Some(session.0), WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, Some(&limit))
                .map_err(network)?;
            let connection = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
            let request = Handle::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                &HSTRING::from(path),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) },
            ))?;
            // 不带 cookie，也不自动用 Windows 账户登录
            let disabled = (WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION).to_ne_bytes();
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&disabled)).map_err(network)?;

            // 默认的跳转规则：自动跟随，但不允许从 https 跳到 http
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(network)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(network)?;

            let (mut status, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut status).cast()),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(network)?;
            if status != 200 {
                return Err(Error::Http(status as u16));
            }

            let mut buf = vec![0u8; 64 * 1024];
            loop {
                // ReadData 会等到缓冲区填满才返回，所以只读已经到达的部分，让调用方能及时检查总时限
                let (mut available, mut read) = (0, 0);
                WinHttpQueryDataAvailable(request.0, &mut available).map_err(network)?;
                if available == 0 {
                    return Ok(());
                }
                let wanted = available.min(buf.len() as u32);
                WinHttpReadData(request.0, buf.as_mut_ptr().cast(), wanted, &mut read).map_err(network)?;
                if read == 0 {
                    return Ok(());
                }
                sink(&buf[..read as usize])?;
            }
        }
    }
}
