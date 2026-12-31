# 自动更新

`crates/update` 负责检查、下载、校验、替换和换回旧版。它不碰托盘、设置和重启，由调用方安排。

## 接入

```rust
use cat_update::{Check, Config, Error, Startup, Updater, Version, WinHttp};

let updater = Updater::new(Config {
    app: "myapp".into(),                       // 与打包时的 --app 一致
    exe,                                       // 启动时取一次 current_exe() 并保存
    current: env!("CARGO_PKG_VERSION").parse().unwrap(),
    base_url: "https://github.com/<用户>/<仓库>/releases/latest/download".into(),
    public_key: PUBLIC_KEY,                    // 32 字节，可用 parse_public_key 从十六进制转换
    download_timeout: Duration::from_secs(1800),
})?;
let http = WinHttp::new(Duration::from_secs(30));
```

所有函数都会阻塞，在后台线程调用。

| 时机 | 调用 |
|---|---|
| 程序启动时 | `recover()`。返回 `Normal` 时正常启动；返回 `AwaitingConfirm` 说明刚换上新版本 |
| 新版本正常运行一会儿后 | `confirm()`，删除旧文件。返回 `WrongVersion` 时应当 `rollback()` |
| 检查更新 | `check(&http)`，得到 `Available(update)` 后 `download(&http, &update)` |
| 用户点“重启更新”，或下次启动时 | `ready()` 有值就 `install()`，然后启动新程序并退出 |
| 守护进程发现新版本启动失败 | 先 `recover()`，若为 `AwaitingConfirm` 再 `rollback()`，然后启动旧版 |

- 下载好的更新在重启后仍然有效，`install()` 会重新核对一遍。
- 程序运行时可以直接 `install()` 或 `rollback()`，Windows 允许给运行中的程序改名。
- 换回过的版本不会再安装，`check` 返回 `Skipped`；发布更高的版本即可恢复更新。
- 目录不可写时返回 `NotWritable`，应提示手动下载。`check_writable()` 可以提前查询。
- 还没有发布过版本时，GitHub 返回 404，即 `Http(404)`。
- “启动失败”由调用方判断，这里不计次数。

完整的例子见 `crates/update/src/bin/update-demo/main.rs`。

## 磁盘上的文件

都在程序旁边的 `<程序名>.update` 目录：

| 文件 | 内容 |
|---|---|
| `new.exe`、`new.manifest` | 下载好、等待安装的版本和它的签名清单 |
| `old.exe` | 换下的旧版，`confirm` 后删除 |
| `state.json` | 未完成的替换，和不再安装的版本 |
| `trash-N` | 正在运行、暂时删不掉的文件，以后清理 |
| `lock` | 防止两个进程同时更新 |

替换时先给旧程序加一个硬链接当备份，再用一次改名覆盖，所以程序文件始终存在。
FAT 格式的磁盘没有硬链接，会退回两次改名：中间有极短的时间没有程序文件，若恰好断电，需要由仍能运行的程序调用 `recover()`，
或手动把 `old.exe` 移回原处。

## 安全

- 清单用 Ed25519 签名，内容包括软件标识、版本号、文件名、大小和 SHA-256。先验签，再使用其中的内容。
- 只接受比当前更高的版本。
- 只允许 https；`http://127.0.0.1` 和 `http://localhost` 仅供测试。
- 只发 GET 请求，客户端名固定为 `updater`，不带版本、设备标识、cookie 或 Windows 账户。
- 能阻断网络的人可以让程序收不到更新，但不能让它装上未签名或更旧的版本。

## 打包

需要 bash 和 OpenSSL 3。私钥放在仓库之外，脚本会拒绝仓库里的或他人可读的私钥。

```sh
openssl genpkey -algorithm ed25519 -out ~/keys/update.pem && chmod 600 ~/keys/update.pem
scripts/package-update.sh --key ~/keys/update.pem --public-key
scripts/package-update.sh --key ~/keys/update.pem --app myapp --version 0.2.0 --exe myapp.exe --out dist
```

把 `dist` 里的两个文件都传到同一个 Release。`--version` 必须与程序自己报告的版本一致。

## 本地测试

```sh
cargo test -p cat-update
cargo run -p cat-update --bin update-test-server -- dist            # 正常
cargo run -p cat-update --bin update-test-server -- dist 8765 stall # 也可以是 truncate、tamper、drip
```

测试服务器只监听本机，启动后输出可以填进 `base_url` 的网址。
