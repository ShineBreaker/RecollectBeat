# 单局成绩报告

报告 schema 2 增加长度、失分时间点、算法版本与谱面侧/CLEAR 数据。Android 结算页可直接纵向滚动到报告，点下一评级试算或点时间线查看分段，并通过系统分享 PNG 或 JSON 文件；判定、类型/侧/位置拆分、谱面画像与同版历史都以图表呈现。

Android JSONL 和 Web IndexedDB 各自按曲目/谱面路径、难度与谱面 hash 分组，保留最近 200 局及最高分、最高达成率（两项记录可独立保留），跳过坏行。仅 AutoPlay 不入库；其余 18 个 Mod（含 Infinite JUST REFLEC）均按手动成绩入库，`mods` 快照与 `scoreMultiplier` 随记录保存。

Web 端另外为手动 Game 记录本地触摸（画布归一坐标与谱面时刻；单局最多 100,000 个事件，最近 20 局保留回放），历史报告可将触摸按原时刻送回同一模拟核心，并在单局报告头与历史列表展示 Mod 徽章和 `scoreMultiplier`。Web 报告的 `seed`、`hiSpeed`、`gauge`、`fallMode`、`judgeAreaPercent`、`showOpponent` 与 `mods` 快照供回放恢复该局设置（旧报告缺少这些字段时沿用当前设置）；回放期间不写入新历史，也不合并 Just Collection。Android 手动单局也把进入判定核心的帧级指针事件随报告保存在本地 JSONL 中（同 100,000 上限；仅 AutoPlay 不记录，含 Infinite JUST REFLEC 在内的其余 Mod 均记录）；历史详情可调用离线重放器，在同一谱面 hash、设置与 60Hz 步长下重算，并逐项比较分数、达成率、判定、分段、失分点等确定性字段。重放不写入新历史；已知不可复算的音频时序遥测不参与比较。离线核验对缺少 `scoreMultiplier` 的旧版报告启用 legacy 计分（倍率恒为 1.00 并恢复 9999 上限），同时忽略 `mods`、`unranked` 与新增报告元数据字段；新报告仍严格校验全部字段。该核验不是 RB plus 的 CPU GHOST。

Android 输入轨迹 schema 1 记录谱面 hash、难度、玩家侧、种子、流速、量表、判定范围、下落模式、对手显示、`mods` 快照、`infiniteJustReflec`（Rust 字段 `infinite_just_reflec`）与 CPU 设置（`opponentLevel`、`opponentJustReflec` 等），以及按固定帧序号排列的指针 Down/Move/Up 事件。`infiniteJustReflec` 用于兼容旧轨迹：回放时与 `mods.infinite_just_reflec` 取或；旧轨迹缺少后加入的显示字段时按默认值读取；缺少 `complete` 或有效谱面 hash 的轨迹不视为可核验。历史详情可将同一轨迹交给只读回放会话：回放忽略新的真实触摸、不写新成绩与 Just Collection，结束后返回原历史列表。

`Playback::run_report_json(player_index)` 和 Web 的 `ViewerBridge.runReport(player)` 按需读取当前进度，不推进时钟。Preview 没有报告；0 是本地玩家，1 是对手，不是谱面侧。双人模式的双方判定合并到玩家 0。报告同时携带 `seed`、`hiSpeed`、`gauge`、`fallMode`、`judgeAreaPercent`、`showOpponent` 等播放元数据。`autoplay` 只标识自动演示，不应作为手动记录保存；`unranked` 仅在 `autoplay` 或 Auto 模式时为真，其余 Mod（含 Infinite JUST REFLEC）均计记录。

报告中的 `chartHash` 是谱面重新序列化后的 FNV-1a 64 位内容标记，用于区分修订。`score` 使用结算目标分，不设 9999 上限：每个音符判定按 `score_value × scoreMultiplier` 以 `f64` 精度累加后四舍五入；Just Reflec 的 `+10` 与曲终连击奖励（上限 50）不乘倍率；Wind Up/Wind Down 按每个 note 到达时刻的瞬时速率取倍率，时长统一按 `chart.length`（为 0 时使用结束帧时间且至少 1 秒），与 Android/Web 的音频 `TempoMap` 同一口径。`RunReport` 新增 `scoreMultiplier`（Rust 字段 `score_multiplier`，camelCase JSON）：记录本局配置的分数倍率，Wind Up/Wind Down 取起始与结束倍率的中点；成绩与历史行按恒定形式 `×1.23` 展示，起止区间 `×1.00→1.23` 仅来自 `state_json` 的 `score_multiplier_range`，用于 READY/HUD 实时显示。`achievementBasisPoints` 为已截断的万分比。`byNoteKind` 依次为普通、长条、滑动、切换长条；`bySide` 为谱面 0/1 侧，`byPosition` 为底部/TOP。每组各自合计等于五档判定总数。

`timingBuckets` 的第一个桶为 MISS，其余按 c0 从 ≤−3 到 ≥3，包含保持判定。它与只统计本地手动命中的 `timing`（嵌套键为 `mean_ms`、`median_ms`、`on_time`）不同；自动演示和对手的 `timing` 为空。

`sections` 按物件到达时间每 8 秒分组，略过空段，负时间归入首段；长条的所有事件归到头部所在段。头与切换点满权重 6，保持节拍和尾部满权重 1。`lossBySection` 为最多三个有损失的段索引。`rankGap` 按核心的浮点截断规则求下一评级所需的整数权重；各档转 JUST 是独立试算，数量不够时为 null，保持节拍和尾部的 MISS 不可换成 JUST。
