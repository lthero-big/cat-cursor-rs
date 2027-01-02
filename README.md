# DeskPaw（桌爪）

中文 | [English](README.en.md)

轻量桌面宠物，默认跟着鼠标指针奔跑互动，也可以放到桌面任意角落陪着你、换装、喂食与玩毛线球。首版面向 Windows 10/11，共用部分已与系统层分离，后续计划支持 macOS。

> **在线体验官网**：[https://lthero.cat/](https://lthero.cat/) · **下载 Windows 正式版（v1.0.0）**：[GitHub Releases](https://github.com/lthero-big/deskpaw/releases/latest)（Windows 10/11 x64，解压即用）

![DeskPaw 实时渲染预览：多种动物、自由换装与闲置动作](docs/assets/deskpaw-preview.gif)

## 主要特色

- **动作衔接自然，轻量省资源**：奔跑、转头、打滚、伸懒腰与闲置动作之间自然过渡，不做硬切；画面只重绘宠物所在的一小块区域，长期开着也轻巧省电。
- **21 只内置动物**：包含猫、狗、柯尔鸭、困困鸭、狐狸、兔子、小熊、仓鼠等 21 只内置角色，支持在设置窗口按分类筛选（猫、狗、鸭、兔和其他）。
- **46 件服饰混搭 + 毛色与描边自定义**：涵盖头饰、眼镜、耳机、颈饰、衣服、背饰、鞋子 7 个部位共 46 件单品，内置 6 套主题搭配（女仆、巫师、海盗、火枪手、骑士、行商），支持点图穿脱、保存命名搭配、随机换装，并可分别修改宠物各部位的毛色与描边粗细、颜色；颜色和所有滑动条数值均可直接输入。
- **跟随光标 / 桌宠双模式**：默认追着光标跑，点击拍爪、滚动打滚、轻晃打呼噜、猛晃转晕；取消“跟随光标”后可拖到桌面任意位置停驻，右击宠物弹出自绘快捷菜单。
- **轻量互动与脚印留痕**：支持喂小鱼干、扔出可抓甩与追扑的毛线球、4 种闲置玩具（毛线球、发条老鼠、羽毛、毛绒小鱼）、6 种可单独开关的闲置小动作（左右扭动、扭屁股再扑、跟节奏点头、开心蹦跳、原地转圈、揣手趴着），以及雪地、湿印、泥印三种按动物脚型印下的脚印（保留时间可调）。
- **6 项可自定义全局快捷键**：在「设置 → 快捷键」中点击即可录制、清除或恢复默认，支持显示/隐藏宠物（默认 `Ctrl+Alt+Shift+C`）、打开设置、切换跟随模式、喂食、丢毛线球与随机换装。
- **可选键盘互动，保护隐私**：默认关闭，关闭时不注册任何键盘设备；开启后打字时宠物会跟着踩小键盘，按键只换算成约 15 个粗略物理区域，具体按了什么键立即丢弃，不保存、不写日志、不上传。
- **7 类内容可单独更新**：除软件自动更新（下载后提醒重启生效）外，已支持经过数字签名校验的独立内容包，动物、衣服、主题套装、闲置小动作、声音、闲置玩具与脚印样式均可无需重装软件单独更新；新内容默认先提醒、点击后才下载，也可在设置里打开“自动下载新内容”。程序只在检查和下载更新时联网，不上传任何数据；关闭自动更新后，只有你手动点击“检查更新”时才联网。

## 使用方法

### 快捷操作

- **启动与设置**：从 [GitHub Releases](https://github.com/lthero-big/deskpaw/releases/latest) 下载 Windows 10/11 x64 正式版压缩包解压后，双击 `deskpaw.exe` 启动，小宠出现后自动打开设置窗口（可在设置页「启动」一栏关闭“启动时打开设置”；自动更新后的重启不弹）；已在运行时再次双击只打开设置窗口，不会重复启动。双击托盘爪印或右击选择“设置…”也可打开设置。
- **开机自动启动**：默认关闭。在设置窗口切到「设置」页的「启动」一栏即可打开或关闭，关闭时系统里的启动登记会立即清除。仅登记当前用户启动项，不需要管理员权限，开机后在后台出现小宠、不弹设置窗口。若在 Windows 任务管理器「启动应用」里禁用了 DeskPaw，设置页会如实显示为关闭，重新打开即可恢复。
- **全局快捷键**：在「设置 → 快捷键」中点击按键即可改键，立即生效并保存，按 `Esc` 或切换窗口取消，也可逐项清除或恢复默认。显示/隐藏宠物默认用 `Ctrl+Alt+Shift+C`，打开设置、切换跟随模式、喂食、丢毛线球和随机换装默认未设置。支持 `Ctrl`/`Alt`/`Win` 加其他键（可同时按 `Shift`）或单按 `F1–F12`；重复或被其他程序占用时保留原键。快捷键由 Windows 登记，录制只处理设置窗口收到的按键，仅保存确认的组合键。
- **桌面宠物模式**：右击托盘取消“跟随光标”后，直接拖动角色到桌面任意位置；重启会保留位置。右击宠物本体可弹出快捷菜单：喂食、扔出/收起毛线球、随机换装、恢复跟随光标或打开设置。
- **喂食与毛线球**：“喂食”放置一份小鱼干，跟随时把光标移到鱼旁或桌宠模式下它都会自己过去吃；扔出毛线球后宠物会追扑拍打，用户也可以抓起毛线球甩出。
- **换装与毛色**：设置页支持滚轮浏览；在“换装”页点图片即可穿上、再点脱下，已保存的搭配可起名并跨角色使用；“随机换装”记住服装和配色而不改毛色，“脱下全部”恢复角色自带装扮。
- **醒后追赶与闲置**：睡醒或晕倒起身会先在原地活动一会儿再跑回光标，等待时间与追赶速度均可在设置中调整；光标不动时偶尔伸爪扒拉光标，可关闭。

### 命令行参数

```text
deskpaw.exe [--display wgpu|layered] [--follow 24] [--follow-drag 40]
deskpaw.exe --background   启动时不打开设置窗口，可与第一行参数合用
deskpaw.exe --quit         退出正在运行的程序
deskpaw.exe --restore      退出程序并强制恢复系统指针
```

- `--display wgpu`（默认）在 Windows 上通过 DirectX 12 直接显示（无显卡时自动降级）；`--display layered` 使用离屏贴图兼容模式。
- 跟随速度默认 `24`，拖动时按 `40/24` 倍换算。
- 配置保存在 `%LOCALAPPDATA%\DeskPaw`（首次启动若存在旧目录 `%LOCALAPPDATA%\CatCursorRs` 会自动复制迁移并保留旧目录）；日志位于 `%TEMP%\deskpaw.log`。

## 隐私与来源说明

- **网络与隐私**：程序只在检查和下载软件/内容包更新时联网（关闭自动更新后仅手动检查时联网），不上传任何数据；键盘互动默认关闭且绝不记录按键内容。
- **来源与移植**：本项目最初参考并移植自 [brocketdesign/cat-cursor](https://github.com/brocketdesign/cat-cursor)（基准：v1.4，提交 `f4417f81`）。上游没有声明许可证，源自上游的部分不在本仓库许可范围内，详见 [NOTICE.md](NOTICE.md) 与 [docs/porting.md](docs/porting.md)。
- **声音**：`crates/audio/sounds/` 不含上游音频，动物叫声与呼噜来自逐条核对过的 CC0 / 公有领域真实录音，交互音效为自合成，详见 [crates/audio/sounds/README.md](crates/audio/sounds/README.md)。
- **许可证**：本项目自己编写的部分采用 [MITNC-1.1](LICENSE)（MIT + No Capture，源码可见，不属于 OSI 开源许可证）。

---

## 项目结构与开发

| 目录 | 内容 |
|---|---|
| `crates/core` | 共用核心：动作、骨骼、跟随逻辑、角色、服装、套装、闲置小动作、玩具与脚印定义；不依赖操作系统 API，可在 Linux 上测试 |
| `crates/render` | 用 `wgpu` 把角色画到贴图或 PNG 上，也提供官网构建期缩略图生成工具 `web_thumbs` |
| `crates/effects` | 纯 CPU 矢量特效、气泡文字、食物、毛线球、闲置玩具与小键盘绘制 |
| `crates/audio` | 音效加载、合成与播放 |
| `crates/settings` | 本地设置存储与旧版配置迁移 |
| `crates/app` | 程序入口与系统层：透明窗口、指针替换、输入监听、全局快捷键、托盘、设置窗口 |
| `crates/update` | 软件自动更新与 Ed25519 签名内容包热更新：检查、下载、验签、替换与回滚 |
| `site` | 官网落地页（基于 `cat-core` / `cat-render` 编译的 WebAssembly + WebGL2 实时渲染与构建期缩略图图集），已上线至 [lthero.cat](https://lthero.cat/) |

### 构建与测试命令

```sh
cargo test --workspace --locked                         # 渲染测试需要显卡，或 Linux 上的 mesa-vulkan-drivers
cargo run -p cat-render --bin sheet -- sheet.png        # 输出全部角色 × 全部动作的总览图
cargo run -p cat-render --bin outfits                   # 输出单件服装和混搭两张总览图
npm --prefix site ci && npm --prefix site run build     # 构建官网静态资源、WebAssembly 与缩略图图集（需 wasm-bindgen、ffmpeg 与 Vulkan/软件渲染）
```

- 设置窗口离屏截图（Linux 安装 Noto Sans CJK 后）：`STUDIO_SHOTS=./studio cargo test --locked -p cat-cursor studio::tests::screenshots`
- 真实 Windows 桌面端到端测试（会接管鼠标，默认忽略）：`cargo test -p cat-cursor --test desktop -- --ignored --exact works_on_a_real_desktop`

### 开发文档

- [如何添加新角色](docs/add-character.md)
- [如何添加一件服装](docs/add-outfit.md)
- [如何添加闲置小动作](docs/add-move.md)
- [7 类内容包制作与校验](docs/content.md)
- [自动更新的接入、打包和测试](docs/update.md)
- [与上游的关系、差异和未移植的检查](docs/porting.md)
- [性能：怎么测量，以及防止变慢的检查](docs/performance.md)
