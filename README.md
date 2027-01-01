# DeskPaw（桌爪）

轻量桌面宠物，默认跟随鼠标指针奔跑互动，也可停留在桌面任意位置陪伴、换装与喂食。Rust 编写，先支持 Windows 10/11，共用核心与系统层分离，结构上为 macOS 预留。

本项目最初参考并移植自 [brocketdesign/cat-cursor](https://github.com/brocketdesign/cat-cursor)（基准：v1.4，提交 `f4417f81`）。

## 许可证

本项目自己编写的部分采用 [MITNC-1.1](LICENSE)（MIT + No Capture，源码可见，不属于 OSI 开源许可证）。
源自上游的代码和形象不在此许可范围内，上游没有声明许可证，详见 [NOTICE.md](NOTICE.md)。

## 结构

| 目录 | 内容 |
|---|---|
| `crates/core` | 共用核心：动作、骨骼、跟随逻辑、角色定义。不依赖任何操作系统 API，可在 Linux 上测试 |
| `crates/render` | 用 `wgpu` 把角色画到贴图或 PNG 上，不管窗口 |
| `crates/app` | 程序入口与系统层：透明窗口、指针替换、输入监听、托盘。各系统的代码放在 `src/platform/<系统>/` |
| `crates/update` | 自动更新：检查、下载、验签、替换和换回旧版 |

## 常用命令

```sh
cargo test                                              # 渲染测试需要显卡，或 Linux 上的 mesa-vulkan-drivers
cargo run -p cat-render --bin sheet -- sheet.png        # 输出全部角色 × 全部动作的总览图
cargo run -p cat-render --bin outfits                     # 输出单件服装和混搭两张总览图
```

- [如何添加新角色](docs/add-character.md)
- [如何添加一件服装](docs/add-outfit.md)
- [自动更新的接入、打包和测试](docs/update.md)
- [与上游的关系、差异和未移植的检查](docs/porting.md)
- [性能：怎么测量，以及防止变慢的检查](docs/performance.md)

## 运行与使用

```
deskpaw.exe [--display wgpu|layered] [--follow 24] [--follow-drag 40]
deskpaw.exe --background 启动时不打开设置窗口，可与第一行的参数合用
deskpaw.exe --quit       退出正在运行的程序
deskpaw.exe --restore    退出程序并强制恢复系统箭头
```

- 右击托盘爪印，取消“跟随光标”后拖动角色即可放置桌宠。右击宠物可喂食、扔出或收起毛线球、随机换装、恢复跟随或打开设置。重启保留位置，重新勾选后角色跑回光标。
- “随机换装”按角色记住服装和配色，毛色保持原样。“脱下全部”恢复角色自带装扮。图片角色无法换装。
- “喂食”一次放一份小鱼干。跟随时把光标移到鱼旁，桌宠会自己去吃，吃完回到原处。
- 睡醒或晕倒后，角色先在原地活动，再跑回光标。等待时间和追赶速度在设置窗口调整。光标不动时偶尔伸爪扒拉，可以关闭。
- 从托盘扔出毛线球，角色会追过去扑、拨着玩，玩够了再回来；移动光标、点击或滚动会让它马上回来。球还在桌面上时，它隔一阵会再去玩，也不会另外变出玩具。
- 双击 `deskpaw.exe`，小猫出现后会打开设置窗口，关掉窗口小猫继续运行。不想每次都弹出，可在设置页「启动」一栏关闭“启动时打开设置”。自动更新后的重启不弹。
- **开机自动启动**默认关闭。打开方法：双击托盘爪印（或右击选择“设置…”）→ 切到「设置」页并滚动到「启动」一栏 → 打开“开机自动启动”。关闭方法：在同一位置再次点击关闭，系统里的启动登记会立即清除。该功能只登记当前用户启动项，不需要管理员权限，开机后在后台静默启动宠物，不弹设置窗口。若在 Windows 任务管理器「启动应用」里禁用了 DeskPaw，设置页会如实显示为关闭，手动重新打开开关即可恢复。
- 小猫已在运行时再次双击，会打开它的设置窗口，不会重启。带 `--display` 等参数启动，或正在运行的是别的版本时，新的程序会接替旧的。
- 快捷键 `Ctrl+Alt+Shift+C` 开关。
- `--display wgpu`（默认，红色项圈）由显卡直接显示；`--display layered`（绿色项圈）是上游的贴图方式。
- 双击托盘爪印或右击选择“设置…”。换装和设置页可用滚轮浏览。点图片选择闲置玩具。点服装图片穿上，再点一次脱下；保存的搭配可以起名，并跨角色使用。
- 跟随速度默认 24，拖动时按 40/24 倍换算。键盘互动默认关闭，关闭时不注册键盘设备。开启后只按物理位置区分 15 个区域，不记录按了什么键。
- 设置保存在 `%LOCALAPPDATA%\DeskPaw`；首次启动时若存在旧版 `%LOCALAPPDATA%\CatCursorRs`，会自动复制迁移并保留旧目录。
- 设置窗口使用系统中文字体。Linux 安装 Noto Sans CJK 后，设置环境变量 `STUDIO_SHOTS` 为输出目录，运行 `cargo test --locked -p cat-cursor studio::tests::screenshots` 可离屏输出三档缩放预览。
- 程序只在检查和下载更新时联网，不上传任何数据。设置页底部的“更新”分组可以手动检查、查看版本号和关闭“自动更新”，新内容默认先提醒，点击后才下载，也可打开“自动下载新内容”。软件新版会自动下载，可点“重启更新”或等下次启动时生效。详见 [自动更新](docs/update.md)。
- 日志在 `%TEMP%\deskpaw.log`，只有启动信息、设置窗口打开的每一步和错误。设置窗口出问题时，请附上最后几行。
- 性能记录默认关闭，见 [性能](docs/performance.md)。
- `cargo test` 不会动桌面。完整的桌面测试会控制鼠标，需手动运行：
  `cargo test -p cat-cursor --test desktop -- --ignored --exact works_on_a_real_desktop`
