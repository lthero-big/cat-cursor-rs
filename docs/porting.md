# 与上游的关系

基准是 [cat-cursor](https://github.com/brocketdesign/cat-cursor) v1.4（`f4417f81`）的 `windows/` 目录。

| 上游 | 这里 |
|---|---|
| `Pose.cs` 的动作与计时 | `core/src/act.rs`、`state.rs` |
| `Pose.cs` 的姿势与弹簧 | `core/src/quadruped/pose.rs`、`play.rs` |
| `Toys.cs` 的轨迹、姿势与绘制 | `core/src/toy.rs`、`quadruped/play.rs`、`effects/src/toy.rs` |
| `Rig.cs` | `core/src/quadruped/rig.rs` |
| `Follower.cs` | `core/src/follower.rs` |
| `Style.cs` 的内置角色 | `core/characters/*.json` |
| `Still.cs` 的图片角色 | `core/src/picture.rs`、`render/src/sticker.rs` |
| `cat.hlsl`、`Renderer.cs` | `render/src/cat.wgsl`、`lib.rs` |

## 有意的不同

- 物种判断全部换成角色文件里的参数，着色器里也没有物种。
- 随机数可以指定种子；闲置玩具使用由同一种子派生的独立随机流（`toy_rng`），不扰动原有眨眼/抖耳/伸懒腰序列；三角函数用 `libm`，不受各系统数学库的影响。
- 两帧间隔为 0 时不会算出无效数字。上游会除以 0。
- 上游每个角色只有一个 `accessory`；这里改为六个部位的换装，原来的三种配饰外观不变。
- 已移除内置青蛙，保留图片角色支持供自定义导入使用；新增多种原创四足狗品种。
- 黑猫可单独戴圣诞帽。旧设置会把原来的节日造型迁到黑猫，已有的黑猫搭配和毛色分别优先保留。
- 闲置玩具（`Act::Play`）与 4 种玩具绘制已在 `core`、`effects`、`settings` 完成，规则与上游 v1.4 一致（不玩 40 秒睡觉，开启玩具 80 秒睡觉）。唯一有意微调：`Toy::Fish` 仰卧抱踢阶段将 `lift` 由 `2.0` 微调至 `6.0` 并增加 `ear_back = 0.65`，使耳朵顺势贴向地面、避免兔子长耳在 `240×220` 画布底边被裁切；其余关节与四种玩具轨迹均与上游逐项一致。
- 气泡、爱心、星星、拍击线、Z 字与闲置玩具绘制在 `effects` 模块中完成。定位要用的头、耳尖和落爪点已在 `RigFrame` 里给出。

## `SelfTest.cs` 的检查

跟随与动作的检查已移植到 `core/tests/behaviour.rs`，闲置玩具检查在 `core/tests/toys.rs`。没有移植的：

| 检查 | 原因 |
|---|---|
| 声音文件齐全 | 声音模块检查在 `crates/audio` |
| 随机造型存取、打开 Mac 版造型文件 | 角色改用新的文件格式，没有随机造型；对应的是 `core/tests/characters.rs` |
| 设置保存、复制与删除造型、开机启动 | 属于设置功能，不在核心里 |
| 多语言 | 本次不含界面文字 |
| 真实屏幕、系统指针、模拟输入、设置窗口 | 属于系统层，只能在 Windows 上测 |

`core/tests/golden.rs` 另外把结果与上游 C# 源码的实际输出逐项对比。
