//! 只用于测试的本地服务器。模仿 GitHub Releases：`/latest/download/<文件>` 跳转到真正的文件。
//! 只监听 127.0.0.1。

use std::{
    io::{BufRead, BufReader, Result, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

/// 传程序文件时制造的故障。清单总是正常返回。
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub enum Fault {
    None,
    /// 传到一半不再发送。
    Stall,
    /// 传到一半断开。
    Truncate,
    /// 改掉一个字节。
    Tamper,
    /// 每次只发一点，永远发不完。
    Drip,
}

pub struct Server {
    pub base_url: String,
    /// 收到的全部请求，含请求头。
    #[allow(dead_code)]
    pub requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start(root: &Path, port: u16, fault: Fault) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let base_url = format!("http://{}/latest/download", listener.local_addr()?);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (root, log) = (root.to_path_buf(), requests.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (root, log) = (root.clone(), log.clone());
                std::thread::spawn(move || serve(stream, root, fault, log));
            }
        });
        Ok(Self { base_url, requests })
    }
}

fn serve(mut stream: TcpStream, root: PathBuf, fault: Fault, log: Arc<Mutex<Vec<String>>>) -> Result<()> {
    let mut request = String::new();
    let mut reader = BufReader::new(stream.try_clone()?);
    while !request.ends_with("\r\n\r\n") {
        if reader.read_line(&mut request)? == 0 {
            return Ok(());
        }
    }
    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
    log.lock().unwrap().push(request);

    if let Some(file) = path.strip_prefix("/latest/download/") {
        return write!(
            stream,
            "HTTP/1.1 302 Found\r\nLocation: /files/{file}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
    }
    let name = path.strip_prefix("/files/").filter(|n| !n.contains(['/', '\\', ':']) && !n.starts_with('.'));
    let Some(mut body) = name.and_then(|n| std::fs::read(root.join(n)).ok()) else {
        return write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    let fault = if path.ends_with(".exe") || path.ends_with(".paw") { fault } else { Fault::None };
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    let half = body.len() / 2;
    match fault {
        Fault::None => stream.write_all(&body),
        Fault::Tamper => {
            body[half] ^= 1;
            stream.write_all(&body)
        }
        Fault::Truncate => stream.write_all(&body[..half]),
        Fault::Stall => {
            stream.write_all(&body[..half])?;
            std::thread::sleep(Duration::from_secs(60));
            Ok(())
        }
        Fault::Drip => body.iter().try_for_each(|byte| {
            stream.write_all(&[*byte])?;
            std::thread::sleep(Duration::from_millis(100));
            Ok(())
        }),
    }
}
