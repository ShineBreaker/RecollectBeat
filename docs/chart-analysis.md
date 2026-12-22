# 谱面原始特征

选曲页另外给出两项**本地参考等级**，不是官方定数。两者都排除目标谱和相同内容标记，不发送数据。结构参考取八轴分位绝对差之和最小的四张有正等级标注的谱（含边界同距）的平均等级。个人拟合以其他有标注谱的手动最佳 AR 为自变量、标注等级为因变量做一元最小二乘回归，再代入本谱最佳 AR，限制在已观测等级内。须至少八张参照谱、三个等级，AR 有变化、与等级相关系数 ≤ −0.4，且目标 AR 在样本区间内。任一项缺依据显示「—」；该估计只描述这个玩家在本库的表现，不是多人难度或技能分。

选曲「谱面分析」与 Web 共用 Rust。命令行运行 `cargo run -p rbtools -- analyze <chart.json>` 输出原始特征。分析上限为 24 小时。曲库至少 4 张有效谱才显示分位，各轴以中间秩（平手取平均名次）投影至 0–100；分位不可相加，也不是难度定数。雷达旁保留原始值，TOP 过半标记为 TOP 主导，时间线标出最早的峰值窗口和 BPM 事件。

个人倾向另需至少 4 谱的本地手动记录。按当前版本逐谱取最佳 AR，各轴以该谱该轴分位 + 1 加权，输出加权平均 AR 百分数，不代替技能分。若各轴不全同，取最低轴，推荐在该轴分位 ≥ 50 且尚未满 AR 的已玩谱中分位 × 距满 AR 差值最大的一张。不是基于群体数据拟合的难度。

Web 每批最多读取 8 谱并缓存最多 512 份；目录/来源变化会清空缓存。Android 在 `Dispatchers.IO` 上分批读 24 谱。两端都在任务结束前校验上下文/关闭标记，过期请求不覆写新曲。`rbchart::analysis::analyze_chart` 为一个已校验的社区谱面生成确定性的结构测量。它不使用成绩、玩家历史、外部曲库，也不伪装成官方定数。schema 为 `1`；公式变化时递增 `algorithmVersion`，缓存方应把它与谱面内容版本一起保存。时间使用谱面毫秒；计数单位是原谱面 note，不展开长条节拍、反射结果或模拟事件。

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

结构标签只报告这些固定首版阈值：`top_majority` (TOP 占比 > 50%)、`peak_density` (4 秒峰值密度 >= 8 NPS)、`same_side_stream` (相邻同侧比例 >= 0.5)、`dense_chords` (同刻 note 占比 >= 0.25)、`long_segments` (Long/SwitchLong 占比 >= 0.25)、`bpm_changes` (至少一次 BPM change)。标签不表示难度等级。

单测以手工谱面覆盖空谱、同刻容差、类型轴、BPM change 与终点桶边界；对外稳定使用排序后的 axes 键值与 timeline，不依赖哈希映射插入顺序。
