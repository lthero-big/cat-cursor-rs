//! `update-test-server <目录> [端口] [stall|truncate|tamper|drip]`，按 Ctrl+C 结束。

mod server;

use server::{Fault, Server};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("用法：update-test-server <目录> [端口] [stall|truncate|tamper|drip]");
    let port = args.next().map_or(8765, |p| p.parse().expect("端口无效"));
    let fault = match args.next().as_deref() {
        None => Fault::None,
        Some("stall") => Fault::Stall,
        Some("truncate") => Fault::Truncate,
        Some("tamper") => Fault::Tamper,
        Some("drip") => Fault::Drip,
        Some(other) => panic!("未知故障：{other}"),
    };
    let server = Server::start(root.as_ref(), port, fault)?;
    println!("{}", server.base_url);
    loop {
        std::thread::park();
    }
}
