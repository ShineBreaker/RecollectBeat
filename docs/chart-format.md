# 谱面格式：社区 JSON 与街机 `.ply`

> 数据版本：`MBR:J:A:A:2019121100`。最后核对：2026-11-24。
> 运行时只读社区 JSON；街机 `.ply` 只作为开发期语料，由 `rbtools` 无损转换。
> 字节布局与字段语义已用全量 2315 张谱面核对（`crates/rbtools` 的读取器与 golden 测试）。

## 1. 两种格式的关系

谱面源文件采用自制谱社区在用的 JSON 格式（参考项目 `rbsimulator` 的 `fumens/*.json`）。它是街机
`.ply` 的逐字段转写：所有对象、BPM 事件与 SO 点都原样保留，不做语义归并。游戏内 `.ply` 由独立的
桌面工具 `rbtools` 转换：

```sh
rbtools ply2json <in.ply> <out.json>    # 单张，转换后校验
rbtools verify <chart.json>             # 解析并校验社区 JSON
rbtools golden <in.ply> <chart.json>    # JSON 与原 .ply 逐字段比对
rbtools batch <src-dir> <out-dir>       # 整目录转换
rbtools stats <dir> [--ply]             # 覆盖率统计
```

转换是双向可验证的：`golden` 要求 JSON 解析结果与 `.ply` 解析结果完全相等（含计数字段）。

## 2. 社区 JSON

### 2.1 顶层

| 字段 | 类型 | 含义 |
|---|---|---|
| `header` | u32 | 魔数；现行数据全部为 `0x46464252` |
| `type` | u32 | 格式版本；现行数据 20，社区旧样本 14（两者都接受） |
| `startbpm` | f64 | 起始 BPM（街机里是 f32） |
| `length` | u32 | 曲长，毫秒 |
| `numnotes` | u32 | 对象数，必须等于 `notes` 长度 |
| `numbpmchanges` | u32 | 事件数，必须等于 `bpmchanges` 长度 |
| `numgeneratednotes` | u32 | `magicnumber & 0x10` 的对象数（源对象） |
| `numsopoints` | u32 | SO 点数，必须等于 `sopoints` 长度 |
| `notes[]` | 数组 | 对象 |
| `bpmchanges[]` | 数组 | BPM 变更与时间标记 |
| `sopoints[]` | 数组 | 开关长条的切换点 |

时间单位全部是毫秒，允许负值（前奏预滚）。

### 2.2 `notes[]`

| 字段 | 类型 | 含义 |
|---|---|---|
| `starttime` | i32 | 出现时刻 |
| `flytime` | i32 | 飞行时长；`starttime + flytime` 是到达判定线的时刻 |
| `id` | u16 | 对象编号 |
| `source` | i32 | 反弹对象的源对象 id；源对象为 -1 |
| `numreflectnotes` | u16 | `reflectnotes` 长度 |
| `reflectnotes` | u16[] | 由该对象反射出的对象 id |
| `numalsoreflectednotes` | i32 | 另一个反射计数；街机记录里是 u8 |
| `side` | u8 | 谱面半侧，0 或 1 |
| `istop` | u8 | 1 = 顶部对象 |
| `type` | u8 | 0 点击 / 1 长条 / 3 滑动 / 4 开关长条。参考项目把 `type >= 2` 一律当滑动处理；本数据版本的谱面里 type 2 不存在（`docs/tech-profile.md` 的类型分布），自制谱社区却有使用 type 2 的老谱面，它们的语义（SO 点作滑动轨迹节点）与本版的 type 4 完全不同。**运行时目前拒绝 type 2**，兼容它需要另行确认语义，不能照搬参考实现的猜法 |
| `lolength` | u16 | 长条长度，毫秒；只有 type 1 非零 |
| `position` | i16 | 底部 lane 或顶部槽位；-1 = 随机 lane |
| `isset` | u8 | 宽 note 标记：1/2 分别对应原版 240px/360px 的 bigbang 头部与 120/180 的横向判定半宽；0 为普通对象 |
| `magicnumber` | u8 | 标志位，见下 |
| `param36` | u8 | 扩展键，未解字节；为 0 时不写出 |
| `chainlastid` | i32 | 链尾 id；无链时为 -1 |
| `chainnextid` | i32 | 链后继 id；无链时为 -1 |
| `chainid` | i32 | 链编号；无链时为 0 |
| `chaindeltatime` | i32 | 链时间差；无链时为 0 |

`magicnumber` 的已知位：`0x01` 模拟、`0x02` 顶部+长条+模拟、`0x04` 两侧、`0x08` 带链扩展、
`0x10` 源对象、`0x20` 反射列表非空。位 0/1/2 的精确语义仍有未解部分，读取器只原样保留。

本数据版本的 2315 张谱面中，`notes[i].id == i`，`source` / `chainlastid` / `chainnextid` /
`sopoints[].noteid` 引用这些 id，因此同时也是数组下标。读取器当前按下标使用这些字段；`id` 与下标
不一致的谱面会在校验阶段被显式拒绝，直到补上 id→下标翻译（参考项目在按到达时间排序后做同样的翻译）。

### 2.3 `bpmchanges[]`

| 字段 | 类型 | 含义 |
|---|---|---|
| `type` | u16 | 3 = BPM 变更，4 = 只标时间（值恒为 0）；缺省/0 按 3 处理 |
| `id` | u16 | 事件编号 |
| `time` | i32 | 时刻，毫秒 |
| `event` | f64 | BPM 绝对值（街机里是 f32） |

`type` 是我们的扩展键：社区老文件没有它，读成 0。这个键让 8192 条纯时间标记在往返转换中不丢失。

### 2.4 `sopoints[]`

| 字段 | 类型 | 含义 |
|---|---|---|
| `noteid` | u16 | 所属开关长条的 id |
| `id` | u16 | 点编号，同一对象内按升序排列 |
| `position` | u16 | **街机记录里的 32 位 flags**（实测取值 0/1/3），不是位置；程序只读 bit0（光圈）与 bit1（斜圈），更高位无分支 |
| `starttime` | i32 | 这个点自己的出现时刻 |
| `flytime` | i32 | 与所属对象相同 |

键名 `position` 是参考项目在布局未明时的命名；为兼容社区文件保留，语义按 flags 处理。
全量 39,174 个 SO 点只出现 0、1、3；`0x101569e0` 把 bit0/bit1 分别复制到标记记录的
`+0x175/+0x176`，没有 bit2 及以上的读取路径。

原版 switch 绘制器读取最低两位。位 0 让动作圆带同时押光圈，位 1 为该光圈选择谱面侧的斜向图案。标准样式区分三种图案，经典样式统一使用放射光。奇数段收尾的半圆尾帽跳过光圈。动作圆本身的 ON/OFF 图案按段序选择（REA `0x101569e0`、`0x10156d40`、`0x10157bb0`，K115）。

开关长条的图形到线时刻为开始时间和飞行时间各自转为整数步数后的和。判定使用两项毫秒数之和转成整数步数，两者可相差一步（K116）。

### 2.5 运行时派生视图

`rbchart::NoteView` 只解释已经确定的字段：`arrival_ms = starttime + flytime`；底部对象的
`lane = 6 - position`（0..=6），顶部对象的 `top_slot = position`（0..=2）；`source` 由
`magicnumber & 0x10` 判定；随机 lane（`position < 0`）不给出 lane。

**谱面 `side` 与屏幕上下半不是同一概念。** 屏幕侧（路线表的 side）0 是上半、1 是下半；单人模式下
本地玩家的对象始终走下半（判定线 y=1098）。本地打谱面的哪一侧由 play request 的 `player_side` 决定：
运行时对象记录的 `+0x148 = (chart_side != player_side)`，0 表示本地。已验证的两局分别使用
`player_side = 0`（限帧 60Hz）与 `player_side = 1`（未限帧）。此前"1P 固定打 side = 1"的说法只对
后一局成立，已按代码与两局数据更正。

### 2.6 曲包目录（`fumens/`）

正式游戏与网页查看器统一使用按歌曲分目录的曲包，而不是把全量谱面平铺在一个目录里：

```
fumens/
  カラフルミニッツ/
    song.json
    cover.png
    audio.ogg
    notes_basic.json
    notes_medium.json
    notes_hard.json
    notes_white_hard.json
    notes_special.json        # 只有存在该难度时才放
  6k53 HAPPY☆PARADISE☆GALAXY/
    ...
```

| 文件 | 必需 | 内容 |
|---|---|---|
| `song.json` | 是 | 曲目元数据与文件清单，见下表 |
| `cover.png` | 否 | 曲绘；缺失时 UI 用占位图 |
| `audio.ogg` | 否 | 曲目音频；查看器由原版 `.2dx` 转码生成 |
| `notes_basic.json` | 至少一个 | BASIC 谱面，格式就是 2.1–2.4 的社区 JSON |
| `notes_medium.json` | 否 | MEDIUM |
| `notes_hard.json` | 否 | HARD |
| `notes_special.json` | 否 | SPECIAL |
| `notes_white_hard.json` | 否 | WHITE HARD |

`song.json`：

| 字段 | 类型 | 含义 |
|---|---|---|
| `format` | u32 | 曲包格式版本，当前为 1 |
| `id` | string | 街机 4 字符曲目 ID（如 `1k01`） |
| `title` | string | 曲名；同时用于目录名（重复时导出器追加 ID） |
| `artist` | string | 曲师 |
| `version` | u32 | 世代数字（1–6）；0 表示未知 |
| `version_name` | string | 世代名称（如 `悠久のリフレシア`） |
| `levels` | object | 难度 → 等级；键为 `b/m/h/s/w`，值可为 `null` |
| `skill_coefficients` | object，可选 | 各难度的技能点系数，正整数 1–65535，如 `{"b":30,"h":60}`。该难度缺少有效系数时，结算单曲技能点显示为横杠，选曲详情切到技能率显示时宝珠数字整槽隐藏（K194）。旧包仍可导入。 |
| `type4` | object | 难度 → 是否含 type 4（开关长条） |
| `charts` | object | 难度 → `notes_*.json` 文件名；没有该难度时不写 |
| `cover` | string/null | 曲绘文件名，如 `cover.png` |
| `audio` | string/null | 音频文件名，如 `audio.ogg` |
| `genre_id` | u8，可选 | 乐曲种类编号 0–6（名称表见 `assets/taxonomy.json`，与世代名共用一份）：0 动画、1 联动、2 古典、3 原创、4 东方、5 VOCALOID、6 ひなビタ。来源是静态曲表 `+0x00c` 的单比特标记（`genre_id = log2(该值)`，知识台账 K213）；类别名称是按成员推断并由用户确认的（**不是原版数据里的标签**）。旧包与自制包可以缺该字段。 |
| `genre` | string，可选 | 上面类别的导出名称；客户端以编号为准，缺失或不一致时用 `assets/taxonomy.json` 里的名字。 |
| `bpm` | f64，可选 | 曲目级 BPM（导出器取 HARD 谱面的 `startbpm`，没有 HARD 取第一个可用难度；全语料绝大多数曲目各难度一致，少数不一致时以 HARD 为准）。BPM 可为小数。缺失时客户端可从谱面文件头（`startbpm` 在前 8KB 内）惰性补读。它只用于列表排序与筛选，不参与游玩时钟。 |

约束（游戏导入器与查看器都应按此校验）：

- `song.json` 必须存在；`charts` 里至少一项，所有值是**当前目录内的文件名**，不允许 `..`、绝对
  路径或子目录。
- `notes_*.json` 必须是 2.1–2.4 的社区 JSON，并通过 `rbchart` 的严格校验。
- `cover` / `audio` 为 `null` 时允许缺失；非 `null` 时文件必须存在。
- `genre_id` / `bpm` 可缺失；一旦写出必须可读：`genre_id` 在 0–6，`bpm` 为有限正数。
- 目录名只是展示名；曲名/曲师以 `song.json` 为准。同名歌曲由导出器在目录名后追加 ID 保证唯一。
- 查看器的 `scripts/export_library.py` 从原版静态曲表、社区语料和 `.2dx` 音频生成这个目录；
  仓库里不提交任何曲包内容。

## 3. 街机 `.ply` 二进制布局

所有整数小端。文件由 44 字节头、`numnotes` 条对象记录、`numbpmchanges` 条事件记录、`numsopoints`
条 SO 点记录依次组成。

### 3.1 文件头（44 字节）

| 偏移 | 大小 | 字段 |
|---|---|---|
| 0 | 4 | `header` u32（实测 `0x46464252`） |
| 4 | 1 | `type` u8（20） |
| 5 | 11 | 保留，全 0 |
| 16 | 4 | `startbpm` f32 |
| 20 | 4 | `length` u32 |
| 24 | 4 | 保留，全 0 |
| 28 | 2 | `numnotes` u16 |
| 30 | 2 | `numbpmchanges` u16 |
| 32 | 2 | `numgeneratednotes` u16 |
| 34 | 2 | 保留，全 0 |
| 36 | 2 | `numsopoints` u16 |
| 38 | 6 | 保留，全 0 |

### 3.2 对象记录（`38 + 2 × numreflectnotes` 字节）

| 偏移 | 大小 | 字段 |
|---|---|---|
| 0 | 4 | `starttime` i32 |
| 4 | 4 | `flytime` i32 |
| 8 | 2 | `id` u16 |
| 10 | 2 | `source` i16 |
| 12 | 2 | `numreflectnotes` u16 |
| 14 | 2R | `reflectnotes` u16[] |
| 14+2R | 1 | `numalsoreflectednotes` u8 |
| 15+2R | 1 | `side` u8 |
| 16+2R | 1 | `istop` u8 |
| 17+2R | 1 | `type` u8 |
| 18+2R | 2 | `lolength` u16 |
| 20+2R | 2 | `position` i16 |
| 22+2R | 1 | `isset` u8 |
| 23+2R | 3 | 保留，全 0 |
| 26+2R | 1 | `magicnumber` u8 |
| 27+2R | 3 | 保留，全 0 |
| 30+2R | 1 | `param36`（`magicnumber` 后 11 字节里唯一的非零字节） |
| 31+2R | 7 | 保留，全 0 |

若 `magicnumber & 0x08`，记录再追加 12 字节：

| 相对偏移 | 大小 | 字段 |
|---|---|---|
| 38+2R | 2 | `chainlastid` i16 |
| 40+2R | 2 | `chainnextid` i16 |
| 42+2R | 2 | `chainid` i16 |
| 44+2R | 2 | `chaindeltatime` i16 |
| 46+2R | 4 | 保留，全 0 |

### 3.3 事件记录（36 字节）

| 偏移 | 大小 | 字段 |
|---|---|---|
| 0 | 2 | `type` u16 |
| 2 | 2 | `id` u16 |
| 4 | 4 | `time` i32 |
| 8 | 4 | 保留，全 0 |
| 12 | 4 | 常量字，实测恒为 3 |
| 16 | 4 | `event` f32 |
| 20 | 16 | 保留，全 0 |

### 3.4 SO 点（16 字节）

| 偏移 | 大小 | 字段 |
|---|---|---|
| 0 | 2 | `noteid` u16 |
| 2 | 2 | `id` u16 |
| 4 | 4 | `starttime` i32 |
| 8 | 4 | `flytime` i32 |
| 12 | 4 | `flags` u32（JSON 里叫 `position`，只接受 0..=0xFFFF） |

### 3.5 文件尾

最后一条记录之后必须正好是文件尾。允许全 0 填充；出现非零尾字节即报错，不静默忽略。

## 4. 校验规则

读取器在返回谱面前执行以下检查，任何一条不满足都报错，未知取值不静默回退：

- `type` ∈ {20, 14}；`startbpm` 是正的有限数。
- `numnotes` / `numbpmchanges` / `numsopoints` 与数组长度一致；`numgeneratednotes` 等于
  `magicnumber & 0x10` 的对象数。
- 对象 `type` ∈ {0, 1, 3, 4}，`side` ∈ {0, 1}，`istop` ∈ {0, 1}，`flytime >= 0`。
- `numreflectnotes` 与 `reflectnotes` 长度一致，引用下标在范围内。
- `source`、`chainlastid`、`chainnextid` 为 -1 或有效对象下标。
- `type` 1 的 `lolength > 0`；其他类型的 `lolength == 0`（含 type 4，长度由 SO 点决定）。
- SO 点的 `noteid` 指向 type 4 对象；同一对象的 SO 点 id 严格递增；每个 type 4 对象至少有一个 SO 点；
  `flytime >= 0`。
- BPM 事件 `type` ∈ {0, 3, 4}；type 4 的 `event == 0`，其余为正值；`time` 允许为负。

## 5. 全量验证

数据版本 `MBR:J:A:A:2019121100`（`data/sound/ply2`）：

- 谱面 **2315 张**，对象 **1,818,146** 个，文件总字节 **79,266,114**，FNV-1a 64 指纹
  `0x24ff_4acd_392b_6762`（按文件路径排序后对全部字节计算）。
- 每张 `.ply` 都解析到精确文件尾；`.ply → JSON → .ply` 逐字段比对 **2315/2315** 一致。
- 对象类型分布：0 = 1,637,423；1 = 126,039；3 = 41,042；4 = 13,642。
- 两侧各 909,073 个对象；源对象 644,103（`magic & 0x10`），反弹对象 1,174,043，带链 556,967；
  顶部对象 242,868；随机 lane 1,359,703。
- `serde_json` 必须启用 `float_roundtrip`：`.ply` 里的 f32 被写成 f64 十进制，关闭该特性时 10 张
  谱面的 BPM 回读差 1 ulp，golden 失败。

真数据测试位于 `crates/rbtools/tests/golden_real.rs`，通过 `RB_ARCADE_PLY_DIR` 指向
`data/sound/ply2` 时运行；未设置时跳过。测试同时钉死上述数量与指纹，换数据版本会显式失败。
