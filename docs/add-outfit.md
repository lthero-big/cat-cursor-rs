# 如何添加一件服装

1. 复制 `crates/core/outfits/` 里最像的一个文件，改名为 `15-crown.json` 这样的形式。开头的数字决定排列顺序，十位代表部位。
2. 修改 `id`（不能与别的服装重复）、`name`、`colors`，再调整 `shapes`。
3. 画出来看效果，不用改任何 Rust 代码：

   ```sh
   cargo run -p cat-render --bin outfits -- 单件.png 混搭.png
   ```

   也可以先放在别的目录里试：`… --bin outfits -- 单件.png 混搭.png 我的目录`。
4. 运行 `cargo test`。`every_planned_garment_is_there` 记着每个部位有几件，加了新款要把数量一起改掉。

文件写错时会指出文件名和字段，例如：`文件 15-crown.json 有问题：shapes[1].from 应为 3 个数字，例如 [0, 0, 0]，实际是 [1,2]`。

## 字段

| 字段 | 含义 |
|---|---|
| `schema_version` | 固定为 `1` |
| `id` | 保存搭配时用的名字，发布后不要再改 |
| `name` | 显示给用户的名字 |
| `slot` | 穿在哪里，见下表。每个部位最多穿一件 |
| `colors` | 一到两种默认颜色：主色、辅色。六位十六进制，不带 `#`。用户可以改掉 |
| `shapes` | 组成服装的形状，见下文。每个形状的 `color` 写 `1`（主色）或 `2`（辅色） |

## 部位和坐标

每个点写成 `[前, 左, 上]`，从下表的原点算起。服装会跟着身体转动，也会随角色的头和胖瘦缩放。

| `slot` | 原点 | 参考尺寸 | 形状上限 |
|---|---|---|---|
| `head` | 头的中心 | 头的半径约 18；尖耳在左右 9–13 处 | 16 |
| `eyes` | 头的中心 | 眼睛在 `[18, ±8.2, 0.6]`，半径约 4.7 | 18 |
| `neck` | 脖子正前方的表面 | 圆环例外：绕着脖子画，半径以脖子为 1 | 16 |
| `body`、`back` | 背部中间的表面 | 前后各约 14 到头，身体半径约 14 | 10、14 |
| `feet` | 脚掌中心 | 脚掌半径约 6，向前伸出 3。写一只，自动穿到四只脚 | 每只 4 |

上限按“穿满六件也画得下”分配，超出时读取就会报错。

## 形状

### `capsule` 胶囊

两端都是圆头，粗细可以不同。两端重合就是一个球。

| 字段 | 含义 |
|---|---|
| `from`、`to` | 两端的位置 |
| `radii` | 两端的半径 |
| `mirror` | 可省。`true` 时左右各画一个，算两个形状 |
| `sway` | 可省。两端左右飘动的幅度，例如帽尖用 `[0, 2]` |
| `blend` | 可省。轮廓与相邻形状融合得多圆滑 |

### `ring` 圆环

| 字段 | 含义 |
|---|---|
| `at` | 圆心 |
| `size` | 两个半径：前后、左右。`facing` 为 `front` 时是上下、左右 |
| `thickness` | 粗细（半径） |
| `segments` | 可省，4 到 12，默认 10。每段算一个形状 |
| `facing` | 可省。`up` 平放（帽檐），`front` 朝前（镜框） |
| `mirror` | 可省。左右各画一个 |

### `paint` 染色

直接给身体染色，适合贴身的衣服和靴筒，不占形状数量。只能用于 `body` 和 `feet`，同一个身体部位只能染一次。靴子会盖住衣服。

| 字段 | 含义 |
|---|---|
| `on` | `torso` 躯干、`neck` 脖子、`upper_arm` 上臂、`forearm` 前臂、`thigh` 大腿、`shin` 小腿 |
| `from`、`to` | 染哪一段，0 到 1。躯干从臀到胸，脖子从胸到头，四肢从上到下 |
| `stripes` | 可省。辅色条纹的条数 |

## 设计建议

- 默认大小只有 72，轮廓要简单，颜色要与毛色分得开。
- 帽子戴在两耳之间，让耳朵露出来。高帽要矮一些，坐着时头顶离画布上沿不远。
- 眼镜的横梁放在前方 19 以外，才不会陷进脸里。
- 不要照搬其他作品的具体款式。

## 在程序里使用

```rust
let mut wardrobe = Wardrobe::builtin().clone();
let bad = wardrobe.load_dir(dir)?;            // 可选：用户自己的服装，坏文件逐个报告

let mut outfit = character.outfit.clone();    // 角色默认的穿戴
outfit.set(Slot::Head, Some(Worn { item: "beanie".into(), colors: vec![[0.2, 0.5, 0.9]] }));
outfit.set(Slot::Eyes, None);                 // 脱下
let problems = puppet.wear(&outfit, &wardrobe);

let surprise = Outfit::random(&wardrobe, seed);       // 只换服装和服装颜色
let saved = outfit.to_json();                         // 用 Outfit::parse 读回
let style = character.to_json();                      // 毛色、花纹、眼睛和穿戴一起保存
```

图片角色（青蛙）不能换装，`wear` 什么也不做。以后的新角色类型自己决定每个部位在身上的位置，四足角色的写在 `quadruped/dress.rs`。
