# 如何制作一个闲置小动作

闲置小动作完全由 JSON 数据定义，不需要写代码。内置动作存放在 `crates/core/moves/`，内容包扩展动作存放在包内 `moves/` 目录，两者走同一套读取、校验与播放逻辑。

> 走、跑、坐、睡、拍爪等基础动作仍由软件内置逻辑驱动，不通过此格式定义。

## 快速开始

1. 复制 `crates/core/moves/` 中最接近的一份文件（例如 `01-sway.json`）。内置文件开头的数字决定默认排列顺序。
2. 修改 `id`（稳定唯一标识，发布后不要修改）、`name`、`name_en`、`group`、`duration`、`weight`、`after_fall`、`preview_at`。
3. 在 `signals` 中定义随时间变化的标量曲线，再在 `quadruped` / `biped` / `picture` 中绑定到身体各部位。
4. 本地验证与打包：
   - 运行 `cargo test --locked -p cat-core --test idle_moves` 检查格式、物理边界与过渡。
   - 放进内容包目录的 `moves/` 下，使用 `scripts/package-content.sh` 打包（见 [内容包说明](content.md)），打包工具会自动检查所有角色穿满最重装备时的图元数与裁剪面积预算。

文件写错时会一次性列出全部问题与字段路径；遇到更高的 `schema_version` 或不认识的字段时不会静默忽略，而是明确拒绝并提示**请更新软件**。

---

## 顶层字段

| 字段 | 类型 | 必填 | 范围 / 说明 |
|---|---|---|---|
| `schema_version` | 整数 | 是 | 固定为 `1`。大于 `1` 时拒绝并提示更新软件 |
| `id` | 字符串 | 是 | `1`–`48` 个小写 ASCII 字母、数字、`-` 或 `_`，以字母或数字开头。用于保存用户开关状态，发布后不可变更 |
| `name` | 字符串 | 是 | 中文显示名称（最多 32 个字符） |
| `name_en` | 字符串 | 是 | 英文显示名称（最多 48 个字符） |
| `group` | 字符串 | 是 | 动作页分组：`calm`（安静）或 `lively`（活泼） |
| `duration` | 数字 | 是 | 总时长（秒），`0.2`–`12.0` |
| `weight` | 数字 | 是 | 随机抽选权重，`0.05`–`20.0`（安静动作建议更高） |
| `after_fall` | 布尔 | 是 | 晕倒起身后的缓冲期是否允许出现（剧烈跳/转圈建议 `false`） |
| `preview_at` | 数字 | 是 | 动作页静止卡片的代表帧时刻（秒），`0`–`duration` |
| `turn` | 曲线对象 | 否 | 整身额外自转角（弧度），如转圈 `0 → 2π`。在 `t = 0` 处必须为 `0`，峰值角速度不超过 `14 rad/s` |
| `picture_spin_center` | 布尔 | 否 | 默认 `false`。为 `true` 时图片角色改为绕贴纸中心按 `turn` 旋转 |
| `signals` | 对象 | 否 | 命名标量曲线表（最多 16 个），供各体型轨道复用，可按任意键顺序声明 |
| `quadruped` | 轨道列表 | 否 | 四足骨骼轨道（最多 64 条） |
| `biped` | 轨道列表 | 否 | 两足骨骼轨道（最多 64 条） |
| `picture` | 轨道列表 | 否 | 单张图片角色轨道（最多 64 条） |

`quadruped`、`biped`、`turn` 至少需提供其中一项。

### 省略某一类角色时的处理规则

为了兼顾制作效率与全角色兼容，省略某一类角色的轨道列表时，加载器会自动派生安全映射（若显式写成空列表 `[]`，则表示该类角色只执行 `turn` 和基础呼吸）：

- **只写 `quadruped`，省略 `biped`**：自动将通用位移与姿态（`body.x`、`hip.y`、`chest.y/z`、`head.*`、`head_yaw/pitch/roll`、`tail_side → tail_wag`、`lift`、`squash`、`eye_open`、`mouth`、`fl.z/fr.z → foot_l.z/foot_r.z`）按两足比例安全映射。
- **只写 `biped`，省略 `quadruped`**：自动将通用身体、头部、尾巴、起伏、表情及脚步抬升安全映射到四足骨骼。
- **省略 `picture`**：自动从已有骨骼轨道的 `body.x`、`lift`、`squash`、`head_roll` 派生轻量贴纸位移、压扁与轻摇动画。

如需让四足（如挠痒抬后腿）和两足（如翅膀轻拍脸颊）呈现各自专属的细节，推荐同时编写 `quadruped`、`biped` 和 `picture`。

---

## 曲线类型（`signals`、内联 `curve`、`turn`）

所有曲线均为纯声明式数据，不包含任何脚本或可执行逻辑。单个动作总曲线数（`signals` + 各轨道内联 `curve` + `turn`）上限为 **64**。

### 1. `keys`：分段关键帧

```json
{
  "type": "keys",
  "points": [
    { "t": 0.0, "v": 0.0, "ease": "smooth" },
    { "t": 0.45, "v": 1.0, "ease": "hold" },
    { "t": 1.0, "v": 0.0 }
  ],
  "repeat": 0.6,
  "fade_in": 0.06,
  "fade_out": 0.06
}
```

- `points`：2–32 个点，每项含 `t`（秒，必须**严格递增**）、`v`（`-200`–`200`）和可选 `ease`（`linear` 默认、`smooth` 三次平滑、`hold` 保持前值）。
- `repeat`（可选）：周期重复时长（`0.05`–`duration`），启用时关键帧 `t` 不得超过 `repeat`。
- `fade_in` / `fade_out`（可选）：首尾平滑淡入淡出时长（秒），自动用 `smoothstep` 包络防止起止硬切。

### 2. `arc`：抛物线脉冲（起跳/压扁）

```json
{
  "type": "arc",
  "start": 0.18,
  "length": 0.42,
  "amp": 27.0,
  "repeat": 0.6,
  "fade_in": 0.06,
  "fade_out": 0.06
}
```

在 `[start, start + length]` 内按 `amp * 4 * u * (1 - u)` 变化，首尾精确归零，适合跳跃、蓄力压扁等平滑弧线。

### 3. `wave`：周期波形

```json
{
  "type": "wave",
  "shape": "sin",
  "period": 0.30,
  "phase": 0.0,
  "amp": 1.25,
  "power": 1.0,
  "start": 0.0,
  "end": 2.2,
  "fade_in": 0.2,
  "fade_out": 0.2,
  "envelope": "crouch"
}
```

- `shape`：`sin`、`cos` 或 `beat`（`0.5 * (1 - cos(2π(t - phase) / period))`，范围 `0..1`，适合点头节拍）。
- `period`：周期秒数（`0.05`–`duration * 4`）；`phase`：时间相位偏移（秒，默认 `0`）。
- `power`（可选，`0.25`–`4.0`，默认 `1.0`）：波形指数（如点头用 `beat` + `power: 1.5`）。
- `start` / `end`（可选）：有效时间窗，必须 `end > start`。
- `envelope`（仅 `signals` 中可用，可选）：乘以另一个命名信号作为包络（解析时自动拓扑排序，禁止自引用或循环引用）。

---

## 轨道格式与可用目标

每条轨道的字段：

| 字段 | 说明 |
|---|---|
| `target` | 必填，见下表各体型支持的目标名 |
| `signal` / `curve` | 二选一：引用 `signals` 中的信号名，或直接内联一条曲线 |
| `scale` | 可选，缩放倍率（`-100`–`100`，默认 `1.0`） |
| `rectify` | 可选，采样后整流：`none`（默认）、`pos`（`max(x, 0)`）、`neg`（`max(-x, 0)`）、`abs`（`abs(x)`） |
| `op` | 可选：`add`（默认，叠加到待机姿势）或 `mix`（按 `0..1` 权重向 `to` 插值，适合覆盖待机尾摆） |
| `to` | `op: "mix"` 时的目标值（默认 `0`） |
| `side` | 可选布尔（默认 `false`）。为 `true` 时乘以朝向屏幕一侧的符号（四足/两足为可见侧 `±1`，图片为朝向 `±1`） |

多条轨道可以指向同一个 `target`，按列表顺序依次累加或插值。

### 四足目标（`quadruped`）

- 整体水平前移：`body.x`（同步平移 `hip`、`chest`、`head` 与四只脚）
- 关节坐标（每个支持 `.x` / `.y` / `.z`，x 向前、y 向左、z 向上）：`hip`、`chest`、`head`、`fl`（左前爪）、`fr`（右前爪）、`hl`（左后爪）、`hr`（右后爪）、`tail_base`
- 头部与表情：`head_yaw`、`head_pitch`、`head_roll`、`ear_back`、`eye_open`、`mouth`
- 尾巴与躯干：`tail_up`、`tail_curl`、`tail_side`、`tail_side_curl`、`tail_wave`、`roll_x`、`lift`、`squash`

### 两足目标（`biped`）

- 整体水平前移：`body.x`
- 关节坐标（`.x` / `.y` / `.z`）：`pelvis`、`chest`、`head`、`wing_l_mid`、`wing_l_tip`、`wing_r_mid`、`wing_r_tip`、`foot_l`、`foot_r`
- 角度、表情与躯干：`foot_l_pitch`、`foot_r_pitch`、`head_yaw`、`head_pitch`、`head_roll`、`body_roll`、`body_pitch`、`roll_x`、`lift`、`eye_open`、`mouth`、`squash`、`tail_wag`

### 图片角色目标（`picture`）

- `x`（水平位移，同步移动影子）、`y`（竖直抬升）、`rotation`（逆时针弧度）、`squash`（宽加高减压扁）、`scale_x`、`scale_y`

---

## 校验边界与设计建议

加载器在解析后会对 `[0, duration]` 均匀采样，遇到以下问题会直接拒绝并给出具体原因：

- 任意字段缺失、类型错误（如数字写成文字/空值）、非有限数值、不认识的字段或更高版本号。
- 关键帧时间倒序或相等、时长超出 `0.2`–`12.0` 秒、信号/轨道/曲线/关键帧超过上限。
- `turn` 起步不为 `0` 或角速度超过 `14 rad/s`。
- 采样出现穿地（四足脚 `z + lift < 1.0`、两足脚 `z + lift < 0.5`）、`lift` 超出 `[-2, 45]`、`squash` 超出 `[-0.45, 0.45]` 或关节/图片越出画布安全范围。

**制作建议**：
- 动作首尾使用 `fade_in` / `fade_out` 或 `smooth` 关键帧回到 `0`，保证开始、自然结束与任意时刻被打断都无硬切。
- 前移后需要退回原点时（如扑跃），配合交替抬脚的 `pos`/`neg` 步态与反向微移，避免脚底在地面打滑。
- 为不同角色（如长耳兔、矮腿柯基、柯尔鸭）留出顶部和前后画布余量，并通过 `package_content` 验证全角色与全服装。
