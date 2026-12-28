# RB plus / RBFF v11–v20 谱面格式与字段映射参考

本文档说明 RBFF v11 / v13 / v14（RB plus 及早期街机）与 RBFF v20（Reflesia 社区 JSON）在二进制记录结构与游戏对象语义上的对应关系，作为 `crates/rbchart`、`crates/rbsim`、`crates/rbrender` 的事实参考。

## 1. 格式同源性与版本演化

RBFF v11、v13、v14 与 v20 使用同一套 44 字节文件头 + 变长音符表 + 36 字节 BPM 事件表 + 16 字节附加点（`sopoints`）表的二进制布局：

| 版本 (`format_type`) | 引入阶段 | 关键语义变化 |
|---|---|---|
| `11` | 早期版本 | 仅 `Tap (0)` 与 `Long (1)`；非 TOP 音符尚未引入固定落点，`position` 恒为 `0`，语义等价于随机落点（`-1`） |
| `13` | Vertical Object 阶段 | 引入竖直下落音符（VO）：随机落点改写为 `position = -1`，固定底部轨道写 `position ∈ 0..=6` |
| `14` | Sliding Object 阶段 | 在 v13 基础上新增 `type = 2`（Slider 滑动音符），`sopoints` 存储各拐点/终点的目标底部轨道（`0..=6`）与时序；出现 `isset = 2` 标记 |
| `20` | Reflesia 阶段 | 新增 `type = 3`（BigBang 宽条音符）与 `type = 4`（SwitchLong 开关长按）；`sopoints` 复用于 `type = 4` 开关点，其 `position` 字段改存 16-bit 视觉标志位 |

## 2. 二进制布局与 `rbchart` 字段映射

### 2.1 文件头（44 字节）

| 偏移 | 类型 | `rbchart::Chart` 字段 | 说明 |
|---|---|---|---|
| `0x00` | `[u8; 4]` / `u32` | `header` | 魔数 `"RBFF"` (`0x46464252`) |
| `0x04` | `u32`（低字节） | `format_type` (`type`) | 版本号：`11` / `13` / `14` / `20` |
| `0x08` | `[u8; 8]` | — | 保留 0 字节 |
| `0x10` | `f32` | `startbpm` | 起始 BPM（IEEE 754 单精度浮点，非整型流速） |
| `0x14` | `u32` | `length` | 曲目长度（毫秒） |
| `0x18` | `[u8; 4]` | — | 保留 0 字节 |
| `0x1C` | `u16` | `numnotes` | 音符数 |
| `0x1E` | `u16` | `numbpmchanges` | BPM / 时间事件数 |
| `0x20` | `u16` | `numgeneratednotes` | 直接生成的源音符数（`magicnumber & 0x10`） |
| `0x22` | `u16` | — | 保留 0 字节 |
| `0x24` | `u32`（低 16 位） | `numsopoints` | 附加点数量（v14 为 Slider 拐点数，v20 为 SwitchLong 开关点数） |
| `0x28` | `[u8; 4]` | — | 保留 0 字节 |

### 2.2 音符记录（变长）

| 顺序 | 类型 | `rbchart::Note` 字段 | 说明 |
|---|---|---|---|
| 1 | `i32` | `starttime` | 出现时刻（毫秒，可为负预卷） |
| 2 | `i32` | `flytime` | 飞行时长（毫秒）；到达时刻为 `starttime + flytime` |
| 3 | `u16` | `id` | 数组下标（`id == index`） |
| 4 | `i16` | `source` | 反射来源音符下标；`-1` 表示非反射音符 |
| 5 | `u16` | `numreflectnotes` | 反射目标数量 |
| 6 | `[u16; N]` | `reflectnotes` | 反射目标音符下标列表（与目标的 `source` 互逆） |
| 7 | `u8` | `numalsoreflectednotes` | 同时反射附加计数（Just Reflec 判定资格相关） |
| 8 | `u8` | `side` | 谱面半侧 `0` / `1`（非固定屏幕侧） |
| 9 | `u8` | `istop` | `0` 底部对象 / `1` 上轨 TOP 对象 |
| 10 | `u8` | `type` (`kind`) | `0` Tap、`1` Long、`2` Slider (v14)、`3` Slide/BigBang (v20)、`4` SwitchLong (v20) |
| 11 | `u16` | `lolength` | 仅 `type == 1` 长按持续毫秒数；其余类型为 `0` |
| 12 | `i16` | `position` | TOP：`0..=2` 槽位；底部：v11 恒为 `0`（随机），v13+ 中 `-1` 随机、`0..=6` 固定底部轨道、`-3/-4` 边界哨兵 |
| 13 | `u8` + 3B pad | `isset` | 宽度/入口标志位；bit 1 (`isset & 2`) 置位时固定落点音符仍使用随机斜飞入口而非直落 |
| 14 | `u8` + 3B pad | `magicnumber` | 位标志：`0x01` 同时押、`0x02` 斜同时押、`0x04` 双侧、`0x08` 含 chain 扩展块、`0x10` 源音符、`0x20` 有反射、`0x40` TOP 邻轨冲突保留 |
| 15 | `u8` + 7B pad | `param36` | 未文档化单字节（保留透传，零值省略） |
| 16 | `[i16; 4]` + 4B pad（仅 `magicnumber & 0x08`） | `chainlastid` / `chainnextid` / `chainid` / `chaindeltatime` | 链表前驱、后继、链编号与时间间隔（毫秒） |

### 2.3 BPM 事件表（每条 36 字节）

| 偏移 | 类型 | `rbchart::BpmChange` 字段 | 说明 |
|---|---|---|---|
| `0x00` | `u16` | `type` (`kind`) | `3` 表示 BPM 变更，`4` 表示时间标记（无 BPM 变化） |
| `0x02` | `u16` | `id` | 事件序号 |
| `0x04` | `i32` | `time` | 生效时刻（毫秒） |
| `0x08` | `u32` | — | 保留 `0` |
| `0x0C` | `u32` | — | 固定标签 `3` |
| `0x10` | `f32` | `event` | 绝对 BPM（IEEE 754 单精度浮点）；`type == 4` 时为 `0.0` |
| `0x14` | `[u8; 16]` | — | 保留 `0` |

### 2.4 附加点表（`sopoints`，每条 16 字节）

二进制结构随版本存在两种字段排布（均映射到 `rbchart::SoPoint`）：

- **v14（Slider 拐点，`note.type == 2`）**：`noteid (u16)`, `id (u16)`, `position (u16: 0..=6 底部轨道)`, `pad (u16 = 0)`, `starttime (i32)`, `flytime (i32)`。
- **v20（SwitchLong 开关点，`note.type == 4`）**：`noteid (u16)`, `id (u16)`, `starttime (i32)`, `flytime (i32)`, `flags (u32 -> position: u16)`。

在社区 JSON 中两者共用 `SoPoint { noteid, id, position, starttime, flytime }`，运行时依据所属音符 `notes[noteid].kind` 区分语义：
- 属于 `Kind::Slider (2)` 时：`position` 为目标底部轨道 `0..=6`；
- 属于 `Kind::SwitchLong (4)` 时：`position` 为开关点标志位（bit 0 同时押环、bit 1 斜环）。

## 3. 关键玩法与视觉契约

### 3.1 v11 位置归一化
当 `chart.format_type <= 12` 时，非 TOP 音符的 `position == 0` 语义为“未指定轨道”。运行时加载器在 `format_type <= 12` 下将其视作 `-1`（随机分配），不触发竖直下落逻辑；转换工具在导出时亦应归一化为 `-1`。

### 3.2 Vertical Object（竖直下落音符，VO）
在 `format_type >= 13` 的谱面中，满足以下全部条件的音符为原生 VO：
- 非 TOP（`!istop`）；
- 类型为 `Tap (0)` 或 `Long (1)`；
- 非反射源音符（`source < 0`）；
- 指定了固定底部轨道（`position ∈ 0..=6`）且未设置斜飞标志（`(isset & 2) == 0`）。

行为契约：
- 入口横坐标与目标落点横坐标一致（竖直下落，无侧壁反射）；
- 与全局直落显示选项（`FallMode::Vertical`）相互独立：原生 VO 始终使用 VO 专属皮肤角色（`vo_local`/`vo_opponent`、带反射时 `vo_gold_local`/`vo_gold_opponent`、长按头 `long_head_vo_local`/`long_head_vo_opponent`）；
- `isset & 2 != 0` 的固定落点音符仍走随机入口斜飞，不标为 VO。

### 3.3 Sliding Object（滑动音符，Slider，`type == 2`）
每个 `Kind::Slider` 音符由起点 `P_0`（音符自身：`position ∈ 0..=6`, `starttime`, `flytime`）和 `N >= 1` 个有序 `SoPoint` 拐点/终点 `P_1..=P_N` 组成：
- 所有点均位于底部 7 条轨道（`0..=6`，经 `SLOT_MAP` 映射至 `final_slot ∈ 9..=15`，兼容 `player_side = 0/1/2` 镜像），非 TOP、无 chain；
- 到达时刻严格递增（`t_0 < t_1 < ... < t_N`，其中 `t_k = starttime_k + flytime_k`）；
- 飞行阶段（`frame < t_0`）：按源音符竖直飞向 `P_0` 目标点；
- 滑行阶段（`t_0 <= frame <= t_N`）：滑块头钉在判定线上，横坐标在当前活跃折线段 `(P_{k-1}, P_k)` 之间线性插值，并随时间推进裁剪已过判定线的轨迹；
- 判定契约（60Hz 确定性）：
  - 起点 `P_0` 按 `WINDOWS_A` 判定（`Hit` / `HeadMiss`，满权重 6）；
  - 每个拐点与终点 `P_1..=P_N` 为独立满权重 6 节点（手指在到达窗口内接触滑块矩形即记 `PointKeep(Just)`，超时记 `PointMiss(Miss)`）；
  - 长度 `>= 30` 帧的折线段内按既有周期节奏（首 tick 15 帧、每 10 帧一次、末 15 帧保留）采样持续接触（`TickKeep(Keep)` / `TickMiss(Miss)`，权重 1）；
- 皮肤角色：起点与中间拐点按屏幕水平移动方向选择 `slider_left_*` / `slider_right_*` / `slider_up_*`，折线段使用 `slider_body`，终点使用 `slider_end_*`。
