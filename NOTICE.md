# 来源与第三方内容

本仓库的 [LICENSE](LICENSE)（MITNC-1.1）**只适用于本项目自己编写的部分**，不包括下面列出的内容。

## cat-cursor

本项目参考并移植自 [brocketdesign/cat-cursor](https://github.com/brocketdesign/cat-cursor)（v1.4，提交 `f4417f81`）。
该项目没有声明许可证，相关权利归原作者所有，本仓库无权对这些部分授予任何许可。使用或分发前请自行取得原作者同意。

- 移植的代码、动作、绘制和内置角色：对应关系见 [docs/porting.md](docs/porting.md)。

如果你是原作者，希望调整署名或移除内容，请提交 issue。

## 声音

`crates/audio/sounds/` 不含上游音频。动物叫声和呼噜剪辑自 CC0 或公有领域的真实录音，点击、滚动和摔倒由本项目合成。每段录音的网址、作者、许可和修改见 [crates/audio/sounds/README.md](crates/audio/sounds/README.md)。

## 其他

- 字体（DejaVu、Noto CJK 子集）：见 [crates/effects/assets/fonts/NOTICE.md](crates/effects/assets/fonts/NOTICE.md)。
- 青蛙图片（Noto Emoji）：见 [crates/core/characters/NOTICE.md](crates/core/characters/NOTICE.md)。
- Rust 依赖按各自的许可证提供，见 `Cargo.lock`。
