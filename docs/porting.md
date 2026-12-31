# 与上游的关系

基准是 [cat-cursor](https://github.com/brocketdesign/cat-cursor) v1.4（`f4417f81`）的 `windows/` 目录。

| 上游 | 这里 |
|---|---|
| `Pose.cs` 的动作与计时 | `core/src/act.rs`、`state.rs` |
| `Pose.cs` 的姿势与弹簧 | `core/src/quadruped/pose.rs` |
| `Rig.cs` | `core/src/quadruped/rig.rs` |
| `Follower.cs` | `core/src/follower.rs` |
| `Style.cs` 的内置角色 | `core/characters/*.json` |
| `Still.cs` 的图片角色 | `core/src/picture.rs`、`render/src/sticker.rs` |
| `cat.hlsl`、`Renderer.cs` | `render/src/cat.wgsl`、`lib.rs` |

## 有意的不同

- 物种判断全部换成角色文件里的参数，着色器里也没有物种。
- 随机数可以指定种子；三角函数用 `libm`，不受各系统数学库的影响。
- 两帧间隔为 0 时不会算出无效数字。上游会除以 0。
- 上游每个角色只有一个 `accessory`；这里改为六个部位的换装，原来的三种配饰外观不变。
- 青蛙用 Noto Emoji 的图片，上游调用系统的 emoji 字体，所以样子不同。
- 没有闲置玩具，因此按上游“无玩具”的规则，闲置 40 秒后睡觉。
- 没有气泡、爱心、星星、拍击线和 Z 字等特效，由后续任务补上。定位要用的头、耳尖和落爪点已在 `RigFrame` 里给出。

## `SelfTest.cs` 的检查

跟随与动作的检查已移植到 `core/tests/behaviour.rs`。没有移植的：

| 检查 | 原因 |
|---|---|
| 各种玩具的玩耍、出现与消失、打字时不玩 | 闲置玩具不在本次范围 |
| 声音文件齐全 | 本次不含声音 |
| 随机造型存取、打开 Mac 版造型文件 | 角色改用新的文件格式，没有随机造型；对应的是 `core/tests/characters.rs` |
| 设置保存、复制与删除造型、开机启动 | 属于设置功能，不在核心里 |
| 多语言 | 本次不含界面文字 |
| 真实屏幕、系统指针、模拟输入、设置窗口 | 属于系统层，只能在 Windows 上测 |

`core/tests/golden.rs` 另外把结果与上游 C# 源码的实际输出逐项对比。
