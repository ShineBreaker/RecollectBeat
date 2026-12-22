# 谱面原始特征

Web wasm 的 Viewer 分析接口输出单谱原始特征，以及可选 normalized 分位。曲库每轴至少四个有效谱面时，使用含当前谱面的曲库样本按中间秩百分位，平手取中位名次；上下界映射到 0/100。没有样本或少于四谱时不输出分位。分位只用于各轴独立相对位置，不相加、不等于整体定数；Android 结算面板显示 Rust 原始特征与标签，不伪造曲库分位。Viewer 分析在用户点击后才读取当前可访问曲库谱面，不阻塞播放渲染。

`rbchart::analysis::analyze_chart` 为一个已校验的社区谱面生成确定性的结构测量。它不使用成绩、玩家历史、外部曲库，也不伪装成官方定数。schema 为 `1`；公式变化时递增 `algorithmVersion`，缓存方应把它与谱面内容版本一起保存。时间使用谱面毫秒；计数单位是原谱面 note，不展开长条节拍、反射结果或模拟事件。

| 轴 | 原始口径 |
|---|---|
| `volume` | 原始 note 数 / `max(chart.length, 最晚到达时间, 0)` 秒；空/零长谱用 1 秒分母。 |
| `peak` | 以每个 note 到达时间为起点的右开 4 秒窗口，取最大 note 数 / 4 秒。 |
| `chord` | 与前一组首 note 到达时间相差不超过 10 ms 的组内，属于大小至少 2 的组的 note 比例。 |
| `sameSideStream` | 到达排序后相邻 note 位于同一谱面 side 的比例；少于 2 个 note 为 0。 |
| `longSwitch` | 原始 Long 与 SwitchLong note 数 / 原始 note 数；少于 1 个 note 为 0，两类互斥。 |
| `movement` | 到达排序后、两端位置均可确定的相邻 note lane/TOP 槽位差绝对值均值；随机位置对该轴略过。 |
| `rhythmChanges` | 谱面 BPM change 记录数，计入实际 BPM 变化事件。 |
| `visualLoad` | 在任一 note 到达时刻，`starttime <= t <= starttime + flytime` 的原始 note 并发数最大值。 |

`timeline` 按 1 秒桶计数，分类为 Tap/Long/Slide/SwitchLong；`maxConcurrent` 采用与 `visualLoad` 相同的包含端点定义，`nps` 为桶计数除以桶秒数。为容纳恰好落在歌曲长度边界的对象，会保留其起始时间所在的完整 1 秒末桶；因此最后一桶的 `endMs` 允许大于 `lengthMs`。负到达时间归入首桶。空谱也返回有限的零特征。

结构标签只报告这些固定首版阈值：`peak_density` (4 秒峰值密度 >= 8 NPS)、`same_side_stream` (相邻同侧比例 >= 0.5)、`dense_chords` (同刻 note 占比 >= 0.25)、`long_segments` (Long/SwitchLong 占比 >= 0.25)、`bpm_changes` (至少一次 BPM change)。标签不表示难度等级。

单测以手工谱面覆盖空谱、同刻容差、类型轴、BPM change 与终点桶边界；对外稳定使用排序后的 axes 键值与 timeline，不依赖哈希映射插入顺序。
