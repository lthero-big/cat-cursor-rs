# DeskPaw（桌爪）

中文 | [English](README.en.md)

轻量桌面宠物，用 Rust 与 `wgpu` 编写。默认跟着鼠标指针奔跑互动，也可以放在桌面任意角落陪伴、换装、喂食与玩毛线球。首版面向 Windows 10/11，共用核心与系统层分离，为后续支持 macOS 预留了结构。

> 官网落地页与 Windows 首个正式版正在准备中，正式版发布后将同步开放官网与下载。

![DeskPaw 实时渲染预览：多种动物、自由换装与闲置动作](docs/assets/deskpaw-preview.gif)

## 主要特色

- **实时骨骼渲染，动作平滑过渡**：四足角色由程序骨骼与着色器实时绘制，奔跑、转头、打滚、伸懒腰与闲置动作之间通过弹簧平滑衔接，不做硬切；按包围盒剪裁绘制面积，长期开着也保持轻量。
- **20 只内置动物 + 自定义图片角色**：包含猫、狗、狐狸、兔子、小熊、仓鼠等 20 只内置角色（按分类筛选），也支持导入本地 PNG 图片作为自定义桌宠。
- **46 件服饰混搭 + 毛色与描边自定义**：涵盖头饰、眼镜、耳机、颈饰、衣服、背饰、鞋子 7 个部位共 46 件单品，内置 6 套主题搭配（女仆、巫师、海盗、火枪手、骑士、行商），支持点图穿脱、保存命名搭配、随机换装，并可逐部位修改四足角色的毛色与描边粗细/颜色；颜色和所有滑动条数值均可直接输入。
- **跟随光标 / 桌宠双模式**：默认追着光标跑，点击拍爪、滚动打滚、晃动抚摸或转晕；取消“跟随光标”后可拖到桌面任意位置停驻，右击宠物弹出自绘快捷菜单。
- **轻量互动与脚印留痕**：支持喂小鱼干、扔出可抓甩与追扑的毛线球、4 种闲置玩具（毛线球、小老鼠、羽毛棒、小鱼干）、6 种可单独开关的闲置小动作（左右扭动、扭屁股再扑、跟节奏点头、开心蹦跳、原地转圈、揣手趴着），以及雪地、湿印、泥印三种按物种形状印下的脚印（保留时间可调）。
- **可选键盘互动，保护隐私**：默认关闭，关闭时不注册任何键盘设备；开启后打字时宠物会跟着踩小键盘，但按键只换算成约 15 个粗略物理区域，具体按了什么键立即丢弃，不保存、不写日志、不上传。
- **动物与衣服可单独更新**：除软件自动更新外，已支持经 Ed25519 验签的独立内容包，后续基于已有骨骼与形状的新动物、新服饰无需重装整个程序即可获取。程序只在检查和下载更新时联网，不上传任何数据，也可在设置里关闭自动更新。

## 使用方法

### 快捷操作

- **启动与设置**：双击 `deskpaw.exe` 启动，小宠出现后自动打开设置窗口（可在设置页底部关闭“启动时打开设置”）；已在运行时再次双击只打开设置窗口，不会重复启动。双击托盘爪印或右击选择“设置…”也可打开设置。
- **切换开关**：使用全局快捷键 `Ctrl+Alt+Shift+C`，或在托盘菜单中开关“启用桌宠”。
- **桌面宠物模式**：右击托盘取消“跟随光标”后，直接拖动角色到桌面任意位置；重启会保留位置。右击宠物本体可弹出快捷菜单：喂食、扔出/收起毛线球、随机换装、恢复跟随光标或打开设置。
- **喂食与毛线球**：“喂食”放置一份小鱼干，跟随时把光标移到鱼旁或桌宠模式下它都会自己过去吃；扔出毛线球后宠物会追扑拍打，用户也可以抓起毛线球甩出。
- **换装与毛色**：设置页支持滚轮浏览；在“换装”页点图片即可穿上、再点脱下，已保存的搭配可起名并跨角色使用；“随机换装”记住服装和配色而不改毛色，“脱下全部”恢复角色自带装扮；图片角色不支持换装和改毛色。
- **醒后追赶与闲置**：睡醒或晕倒起身会先在原地活动一会儿再跑回光标，等待时间与追赶速度均可在设置中调整；光标不动时偶尔伸爪扒拉光标，可关闭。

### 命令行参数

```text
deskpaw.exe [--display wgpu|layered] [--follow 24] [--follow-drag 40]
deskpaw.exe --background   启动时不打开设置窗口，可与第一行参数合用
deskpaw.exe --quit         退出正在运行的程序
deskpaw.exe --restore      退出程序并强制恢复系统指针
```

- `--display wgpu`（默认）通过 DirectComposition 直接由显卡显示；`--display layered` 使用离屏贴图兼容模式。
- 跟随速度默认 `24`，拖动时按 `40/24` 倍换算。
- 配置保存在 `%LOCALAPPDATA%\DeskPaw`（首次启动若存在旧目录 `%LOCALAPPDATA%\CatCursorRs` 会自动复制迁移并保留旧目录）；日志位于 `%TEMP%\deskpaw.log`。

## 隐私与来源说明

- **网络与隐私**：程序只在检查和下载软件/内容包更新时联网，不上传任何数据；键盘互动默认关闭且绝不记录按键内容。
- **来源与移植**：本项目最初参考并移植自 [brocketdesign/cat-cursor](https://github.com/brocketdesign/cat-cursor)（基准：v1.4，提交 `f4417f81`）。上游没有声明许可证，源自上游的部分不在本仓库许可范围内，详见 [NOTICE.md](NOTICE.md) 与 [docs/porting.md](docs/porting.md)。
- **声音**：`crates/audio/sounds/` 不含上游音频，动物叫声与呼噜来自逐条核对过的 CC0 / 公有领域真实录音，交互音效为自合成，详见 [crates/audio/sounds/README.md](crates/audio/sounds/README.md)。
- **许可证**：本项目自己编写的部分采用 [MITNC-1.1](LICENSE)（MIT + No Capture，源码可见，不属于 OSI 开源许可证）。

---

## 项目结构与开发

| 目录 | 内容 |
|---|---|
| `crates/core` | 共用核心：动作、骨骼、跟随逻辑、角色与服装定义；不依赖操作系统 API，可在 Linux 上测试 |
| `crates/render` | 用 `wgpu` 把角色画到贴图或 PNG 上，桌面与网页共用骨骼渲染逻辑 |
| `crates/effects` | 矢量特效、食物、毛线球、闲置玩具与小键盘绘制 |
| `crates/audio` | 音效加载、合成与播放 |
| `crates/settings` | 本地设置与自定义角色存储 |
| `crates/app` | 程序入口与系统层：透明窗口、指针替换、输入监听、托盘、设置窗口 |
| `crates/update` | 自动更新与签名内容包：检查、下载、验签、替换与回滚 |
| `site` | 官网落地页与 WebAssembly 入口（`site/wasm`），随首个正式版一同公开 |

### 构建与测试命令

```sh
cargo test --workspace --locked                         # 渲染测试需要显卡，或 Linux 上的 mesa-vulkan-drivers
cargo run -p cat-render --bin sheet -- sheet.png        # 输出全部角色 × 全部动作的总览图
cargo run -p cat-render --bin outfits                   # 输出单件服装和混搭两张总览图
npm --prefix site ci && npm --prefix site run build     # 构建官网静态资源与 WebAssembly（需 wasm32-unknown-unknown 与 wasm-bindgen）
```

- 设置窗口离屏截图（Linux 安装 Noto Sans CJK 后）：`STUDIO_SHOTS=./studio cargo test --locked -p cat-cursor studio::tests::screenshots`
- 真实 Windows 桌面端到端测试（会接管鼠标，默认忽略）：`cargo test -p cat-cursor --test desktop -- --ignored --exact works_on_a_real_desktop`

### 开发文档

- [如何添加新角色](docs/add-character.md)
- [如何添加一件服装](docs/add-outfit.md)
- [衣服与动物内容包制作与校验](docs/content.md)
- [自动更新的接入、打包和测试](docs/update.md)
- [与上游的关系、差异和未移植的检查](docs/porting.md)
- [性能：怎么测量，以及防止变慢的检查](docs/performance.md)
