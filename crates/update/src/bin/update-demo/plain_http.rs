//! 只支持 http 的极简客户端，让测试能在没有 WinHTTP 的系统上运行。不用于正式程序。

use cat_update::{Error, Http, Result};
use std::{
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    net::TcpStream,
    time::Duration,
};

pub struct PlainHttp {
    idle: Duration,
}

impl PlainHttp {
    pub fn new(idle: Duration) -> Self {
        Self { idle }
    }
}

fn network(e: io::Error) -> Error {
    match e.kind() {
        ErrorKind::ConnectionRefused => Error::Offline,
        ErrorKind::WouldBlock | ErrorKind::TimedOut => Error::Timeout,
        _ => Error::Interrupted,
    }
}

impl Http for PlainHttp {
    fn get(&self, url: &str, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let rest = url.strip_prefix("http://").ok_or(Error::BadConfig("只支持 http"))?;
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let mut stream = TcpStream::connect(host).map_err(network)?;
        stream.set_read_timeout(Some(self.idle)).map_err(network)?;
        write!(stream, "GET /{path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: updater\r\nConnection: close\r\n\r\n")
            .map_err(network)?;

        let mut reader = BufReader::new(stream);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            if reader.read_line(&mut head).map_err(network)? == 0 {
                return Err(Error::Interrupted);
            }
        }
        match head.split(' ').nth(1) {
            Some("200") => {}
            Some("302") => {
                let location = head.lines().find_map(|l| l.strip_prefix("Location: ")).ok_or(Error::Interrupted)?;
                return self.get(&format!("http://{host}{location}"), sink);
            }
            status => return Err(Error::Http(status.and_then(|s| s.parse().ok()).unwrap_or(0))),
        }
        let mut buf = [0; 16 * 1024];
        loop {
            match reader.read(&mut buf).map_err(network)? {
                0 => return Ok(()),
                n => sink(&buf[..n])?,
            }
        }
    }
}
