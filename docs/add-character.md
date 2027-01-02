# 如何添加新角色

## 加一只四足动物

1. 复制 `crates/core/characters/` 里最像的一个文件，改名为 `24-tiger.json` 这样的形式。开头的数字决定排列顺序。
2. 修改 `id`（不能与别的角色重复）、`name`、`word`，再调整外观。
3. 画出来看效果，不用改任何 Rust 代码：

   ```sh
   cargo run -p cat-render --bin sheet -- sheet.png
   ```

   也可以先放在别的目录里试：`… --bin sheet -- sheet.png 我的目录`。
4. 运行 `cargo test`，它会检查身体是否完整、有没有超出画布。

文件写错时会指出字段和应有的内容，例如：`ears.size 应为 0.2 到 2 之间的数字，实际是 "big"`。

### 字段

颜色都是六位十六进制，不带 `#`。标“可省”的字段可以不写，其余必填。

| 字段 | 含义 |
|---|---|
| `schema_version` | 固定为 `1` |
| `kind` | `quadruped`（四足骨骼）、`biped`（双足骨骼）或 `picture`（单张图片） |
| `category` | 可省。角色分类：`cat` 猫、`dog` 狗、`other` 兔和其他、`duck` 鸭、`custom` 自定义。省略时四足归为 `other`，图片归为 `custom` |
| `footprint` | 四足角色可选，省略时为 `cat`。可填 `cat` 猫、`dog` 狗、`fox` 狐狸、`rabbit` 兔、`bear` 熊、`hamster` 仓鼠、`web` 蹼、`dot` 圆。穿鞋时优先用鞋底，图片角色固定用圆印。 |
| `word` | 说话时气泡里的字 |
| `accent` | 爱心、星星等特效的颜色 |
| `anchor.reach` | 指针在脚前方多远。四足角色的前爪落在 `33`，一般不用改 |
| `anchor.scale` | 整体大小，`1` 为标准 |
| `body.chub`、`body.head` | 胖瘦、头的大小，`1` 为标准 |
| `body.body_length`、`body.leg_length` | 可省。身长（`0.7`–`1.4`）、腿长（`0.45`–`1.35`）比例，默认 `1` |
| `body.fluff`、`body.head_width`、`body.leg_fluff`、`body.crown_puff` | 可省。颈部蓬松度（`0`–`1`）、头宽（`1`–`1.45`）、腿毛蓬松度（`0`–`1`）、头顶蓬毛团（`0`–`1`） |
| `coat.pattern` | `solid` 纯色、`tabby` 虎斑、`tuxedo` 白肚白爪、`patches` 色块、`points` 重点色、`spots` 斑点、`urajiro` 浅腹浅颊、`husky` 面罩白领、`mask` 深色面罩、`feather` 羽状饰毛 |
| `coat.fur`、`coat.fur2` | 毛色、花纹颜色 |
| `coat.socks` | 可省。单独指定脚的颜色 |
| `coat.blaze` | 可省。`tuxedo`/`urajiro`/`husky` 额头白道或花纹变体 |
| `eyes` | `color` 眼白或虹膜、`pupil` 瞳孔、`pupil_size` 0–1、`size` |
| `ears.shape` | `pointed` 尖耳、`long` 长耳、`round` 圆耳、`floppy` 垂耳、`bat` 宽圆立耳、`semi_flop` 半立折耳 |
| `ears.size` | 大小，`1` 为标准 |
| `ears.inner` | 可省。耳朵内侧的颜色（`feather`/`mask` 且 `both_marked: true` 时染整只耳面） |
| `ears.both_marked` | 可省。`patches` 染两只耳朵；`feather`/`mask` 配合 `ears.inner` 染整只耳面 |
| `muzzle` | 整组可省。突出的口鼻：`base_radius`、`length`、`tip_radius`、`drop`、`blend`、`color`（可省）、`jowls`（可省，`0`–`1`，下垂嘴皮） |
| `nose` | 整组可省。鼻头：`reach` 伸出多远（没有口鼻时约 `0.97`）、`drop`、`width`、`height`、`color`、`smile`（可省，闭嘴时画微笑嘴角） |
| `tail` | `{"shape":"long","length":1,"fluff":1,"curl":0,"lift":0}` 长尾（`curl` 卷背、`lift` 仰角偏移均可省），或 `{"shape":"puff","size":1}` 短圆尾；后者可加 `"white":true` 变成白绒球 |
| `outline` | 描边的 `color` 和 `width` |
| `outfit` | 整组可省。默认穿戴，例如 `{ "neck": { "item": "collar", "colors": ["D8392F"] } }`。部位和款式见[如何添加一件服装](add-outfit.md) |

现有的形状不够用时（例如大象的鼻子），需要在 `quadruped/spec.rs`、`rig.rs` 和 `character.rs` 里加一种。

## 用一张图片做角色

将 `kind` 设为 `"picture"`，并把透明背景 PNG 放在同一目录，`picture.file` 只写文件名，`picture.placement` 选 `"centered"`（居中，适合只有头的图）或 `"standing"`（脚踩底边，适合全身像）。白边会自动加上。

## 以后增加新的角色类型

双足骨骼、逐帧图片等新类型需要写代码，但不用改状态机和跟随逻辑：

1. `character.rs`：给 `Look` 加一种外观，并加上读取它的函数。
2. `puppet.rs`：给 `Puppet` 和 `Drawing` 各加一种，根据 `State` 得出要画的内容。
3. `crates/render`：画出新的 `Drawing`。

逐帧角色需要的信息 `State` 都已提供：

| 需要 | 用什么 |
|---|---|
| 播放哪组图 | `state.act` |
| 播放第几帧 | `state.frame(帧数, fps)`：走跑按步态、一次性动作按进度、其余按时间循环 |
| 自己算帧 | `state.progress()`、`state.phase`、`state.t` |
| 左右镜像 | `state.faces_left()`，上下移动时不会来回翻面 |
| 正面或背面 | `state.faces_away()` |

`anchor.reach` 要按图里手或脚落在哪里来定，例如 `0` 表示双脚就站在指针下。
