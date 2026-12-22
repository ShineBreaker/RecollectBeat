# 单局成绩报告

报告 schema 2 增加长度、失分时间点、算法版本与谱面侧/CLEAR 数据。Android 结算底部「详细成绩」可查看报告、点下一评级试算或点时间线查看分段，并通过系统分享 PNG 或 JSON 文件。

Android JSONL 和 Web IndexedDB 各自按曲目/谱面路径、难度与谱面 hash 分组，保留最近 200 局及最高分、最高达成率（两项记录可独立保留），跳过坏行。AutoPlay 不入库。

Web 端另外为手动 Game 记录本地触摸（画布归一坐标与谱面时刻；单局最多 100,000 个事件，最近 20 局保留回放），历史报告可将触摸按原时刻送回同一模拟核心。回放不再次入历史，重载内容或倒带会开启新输入流。它不是 RB plus 的 CPU GHOST；Android 本地历史目前不含触摸回放。

`Playback::run_report_json(player_index)` 和 Web 的 `ViewerBridge.runReport(player)` 按需读取当前进度，不推进时钟。Preview 没有报告；0 是本地玩家，1 是对手，不是谱面侧。双人模式的双方判定合并到玩家 0。`autoplay` 只标识自动演示，不应作为手动记录保存。

报告中的 `chartHash` 是谱面重新序列化后的 FNV-1a 64 位内容标记，用于区分修订。`score` 使用结算目标分，`achievementBasisPoints` 为已截断的万分比。`byNoteKind` 依次为普通、长条、滑动、切换长条；`bySide` 为谱面 0/1 侧，`byPosition` 为底部/TOP。每组各自合计等于五档判定总数。

`timingBuckets` 的第一个桶为 MISS，其余按 c0 从 ≤−3 到 ≥3，包含保持判定。它与只统计本地手动命中的 `timing`（嵌套键为 `mean_ms`、`median_ms`、`on_time`）不同；自动演示和对手的 `timing` 为空。

`sections` 按物件到达时间每 8 秒分组，略过空段，负时间归入首段；长条的所有事件归到头部所在段。头与切换点满权重 6，保持节拍和尾部满权重 1。`lossBySection` 为最多三个有损失的段索引。`rankGap` 按核心的浮点截断规则求下一评级所需的整数权重；各档转 JUST 是独立试算，数量不够时为 null，保持节拍和尾部的 MISS 不可换成 JUST。
