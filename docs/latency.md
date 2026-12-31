# 延迟、判定偏差与校准

本文记录 RecollectBeat 的全局音频偏移、判定偏差统计与校准建议在共享 Rust 核心、Android 与
Web 预览器中的事实契约。两端共用 `crates/rbviewer-core/src/timing.rs` 的过滤、统计与四态
校准资格规则；Android 与 Web 各自的时钟/运行态只负责把音频是否驱动时钟、本局是否被污染
这两项事实准确上报。

## 1. 偏移符号与存储

- 全局音频偏移单位毫秒（整数），范围 `-300..=300`，默认 `0`，步进 `1 ms`。
  `AUDIO_OFFSET_MIN_MS = -300`、`AUDIO_OFFSET_MAX_MS = 300` 定义在 `rbviewer-core`
  （`crates/rbviewer-core/src/timing.rs`），Web 在 `viewer/www/audio-view.mjs` 导出同值。
- 符号约定以用户可感知结果为准：**正值让谱面音符相对音频更晚到达（延后音符），负值提前**。
  所有入口（设置页、校准建议应用、JNI、Web 输入）都按此约定归一与钳制。
- 时钟层统一由 `rbtime::ClockModel::chart_time` 应用偏移：
  `chart_time = audio_s - lead_s - user_offset_s`。等价地，谱面时间 `t` 对应音频流时间
  `audio_s = t + lead_s + user_offset_s`；前导静音与预排程音效按同一关系换算。
- Android `SharedPreferences`（文件 `player_settings`）：
  - `audio_offset_ms`（Int，默认 0，读取时钳制到 ±300）；旧版本 ±100 ms 范围内的 5 ms
    倍数原值原样兼容。
  - `show_timing`（Boolean，默认 true）。
- Web `localStorage`：
  - `recollectbeat.audioOffsetMs`（整数字符串；非法/空值回退 0，越界钳制并用归一值回写）。
  - `recollectbeat.showTiming`（`'true'` / `'false'`；缺失或非法值按 true）。
- 偏移只有一个全局值，没有每谱面/每难度/在线偏移；设备输出延迟仍由音频锚点（Android）
  与浏览器 `latencyHint`/`currentTime` 自身承担，不做设备延迟测量或 Offset Wizard。

## 2. 判定偏差样本

- 逻辑步长 `MS_PER_STEP = 1000 / 60 ≈ 16.6667 ms`（60 Hz 定步长，不随渲染帧率变化）。
- `rbsim::JudgementEvent` 的 `Hit` 事件在到达步 `c0 = 1`；偏差步数定义为
  `deviation_steps = 1 - c0`：
  - `c0 = 1` → `0.0 ms`（正点，计入 `on_time`）；
  - `c0 = 3` → `-2` 步 ≈ `-33.3 ms`（早，计入 `early`）；
  - `c0 = -2` → `+3` 步 ≈ `+50.0 ms`（晚，计入 `late`）。
- 样本过滤集中在 `rbviewer_core::timing`：只接受 `Mode::Game`、`event.player == 0` 且
  `EventKind::Hit` 的事件。对手事件（`player == 1`）、AutoPlay 模式全部事件、Miss /
  HeadMiss / TickKeep / TickMiss / TailKeep / TailMiss / PointKeep / PointMiss / AutoMiss
  全部排除。双人模式下两侧半场都归入 `player == 0`，因此都是本地样本。
- 单样本只能落在 60 Hz 整步（`±16.67 ms` 的倍数）；偶数样本的中位数可以是半步
  `8.33 ms`。校准建议最后四舍五入到 1 ms，因此最多保留约半步步长的残差。

## 3. 统计与校准资格（共享核心）

`TimingSummary`（可 `Serialize`）字段：

| 字段 | 含义 |
|---|---|
| `samples` | 已接受的本地 `Hit` 样本数 |
| `min_samples` | 校准阈值，固定 50 |
| `last_ms` | 最新样本偏差（ms）；无样本时为 `null` |
| `mean_ms` | 全部样本平均值（ms） |
| `median_ms` | 中位数（ms）；偶数样本取中间两值平均 |
| `early` / `on_time` / `late` | 偏差为负 / 零 / 正的样本计数 |

- `TimingTracker` 增量维护计数与 `BTreeMap<i32, u32>` 偏差直方图并在每次 `push` 后重算
  缓存 summary；`summary()` 为缓存读，不重扫判定日志。`summarize(events, mode)` 用临时
  tracker 提供等价结果。
- `Playback` 在 `refresh_visual_events` 对新增日志 `events[point_event_cursor..]` 逐个
  `push`，在 `reset_engine`（首次装载、`restart`、后退 seek、`rebuild`）清零。因此偏差统计
  永远描述当前引擎日志，与存档/UI 分离。
- `GameState.timing` 带出当前 `TimingSummary`；Web `hud_json` 顶层 `timing` 与
  `state_json.game.timing` 都来自同一缓存；Android `state_json.timing` 同样序列化该结构。
- `CalibrationStatus`（`#[serde(tag = "status", rename_all = "snake_case")]`）四态与优先级：
  1. 音频没有驱动时钟（`audio_driven == false`）→ `no_audio`（无 `delta_ms`）；
  2. 本局内音频偏移或音频源发生变化（`timing_contaminated == true`）→ `mixed_offset`；
  3. `samples < min_samples`（默认 50）→ `insufficient`；
  4. 否则 `ready`，`delta_ms = round(median_ms)`（相对本局基线的建议增量）。
- 建议的绝对偏移为 `run_offset_ms + delta_ms`，再钳制到 `±300`。**从不自动应用**：用户必须
  显式确认；忽略只隐藏当前局建议；取消不改设置。
- 不保留跨局建议历史，不使用 UR 衰减；一个建议只基于本局样本与本局基线。

## 4. Android 会话与 state_json

- `AudioSink` 新增 `drives_clock() -> bool`，默认 `false`。真实 `audio::Sink`（混音器 + DAC
  锚点）返回 `true`；`SilentSink` 与测试用的记录型 sink 保持 `false`（测试可覆写）。
- 可移植 `SessionSetup { player_side, hi_speed, gauge_mode, opponent, autoplay,
  judge_area_percent, audio_offset_ms, ready_frames }` 与 `Session::with_setup`：
  - 偏移在构建时钳制到 ±300，写入 `ClockModel`，并在首次 `play` 前生效：Ready 的
    `chart_time()` 起点为 `-lead_s - user_offset_s`；预排程 SFX 与动态对手反射音效的流帧
    均包含 `user_offset_s`；`SilentSink` 暂停恢复的 `chart_frames` 也包含
    `(chart_time + lead_s + user_offset_s) * rate`，非零偏移下暂停/恢复不跳变。
  - 记录 `audio_driven = audio.drives_clock()`，`run_offset_ms = None`，
    `timing_contaminated = false`。
  - `with_audio_gauge` 委托 `with_setup`（偏移 0，保持旧调用兼容）。
- `Session::play()`：
  - 从 Ready 或 Ended 开始新局时记录 `run_offset_ms = Some(user_offset_ms)` 并清
    `timing_contaminated = false`；Ended 重开还会经 `playback.restart()` 清零引擎与 timing
    tracker。
  - Paused 恢复不改基线。
- `Session::stop()` 回到 Ready 并清 `run_offset_ms = None`、`timing_contaminated = false`。
- `Session::set_user_offset_ms(ms)`：钳制 ±300、实时写 `ClockModel` 与 `user_offset_ms`；
  仅当本局已开始（`run_offset_ms.is_some()`）、当前为 Playing/Paused 且新值不同于本局基线时
  置 `timing_contaminated = true`。Ready/Ended 修改不污染；下一局 `play()` 捕获新基线。
- JNI `nativeLoadSong(..., judgeAreaPercent, audioOffsetMs)` 在入口钳制偏移并放入
  `shell::LoadSong`，渲染线程以 `Session::with_setup` 创建会话；`nativeSetAudioOffset` 保留
  后续实时更新。Kotlin `RbPlayer.kt` 与 `PlayScreen.kt` 同步传参；`PlayScreen` 装载 effect
  不把 `audioOffsetMs` 当作重载 key，避免在结算应用建议时触发重载，首次装载仍通过
  `SessionSetup` 携带当前设置，`LaunchedEffect(songReady, settings.audioOffsetMs)` 继续用
  `nativeSetAudioOffset` 同步后续变化。
- `Session::state_json_for_field` 在 `json!` 字面量之后（避免宏递归预算）追加五个键：
  - `timing`: `TimingSummary`；
  - `calibration`: `CalibrationStatus` 的 tagged JSON（`ready` 带整数 `delta_ms`）；
  - `audio_driven`: bool；
  - `timing_contaminated`: bool；
  - `run_offset_ms`: int 或 null（本局原生基线，供 Kotlin 直接使用，不从设置猜测）。
  - 不输出 `dev_ms` 或逐条判定偏差字段。
- Kotlin `TimingState.kt`：`TimingState.parse` 容错缺失/null 字段；未知 `calibration.status`
  保守视为 `null`（不提供 Apply）；`runOffsetMs` 取顶层 `run_offset_ms`；
  `formatSignedMs` 以 `Locale.ROOT` 输出一位小数（`0.0` 无符号、正 `+`、负 `-`、null `—`）；
  `timingPanelState` 纯函数实现与 Web 相同的状态优先级。
- Android 游玩中不提供偏移调节入口（无 break 概念；预排程混音器帧难以中途取消重排；会污染
  单局校准基线）。入口仅设置页与结算建议；设备上不构造 `mixed_offset` 入口。
- 判定 caption 逐条偏差文本不在 Android 范围：渲染器 `draws_caption` 对
  Just/Great/Good/Keep/Miss 全部返回 true，`state_json` 的 `judgements` fallback 列表为空，
  逐条 Compose 叠加在真机不可达。改为游玩 HUD 的最新/平均摘要与结算汇总/校准面板。

## 5. Web 音频与运行态

### 5.1 偏移、资源身份与事件

- `AudioEngine` 偏移字段为 `userOffset` 秒，`setUserOffset(seconds)`；
  `clockTime = startOffset + (currentTime - startContext) * speed - userOffset`。
  暂停 seek 把 `startOffset` 设为 `clamp(time + userOffset, 0, duration)`；`startAt` 用
  `position = time + userOffset`、`start = now + max(0, -position) / speed`、
  `startOffset = max(0, position)`，返回是否真正起播。
- `bufferId` 在每次成功 decode 与 `clear()` 时递增。`resource()` 返回
  `{id, kind, src, hasBuffer, duration, endChartTime}`，其中
  `duration = buffer?.duration ?? null`、`endChartTime = duration - userOffset`
  （无 buffer 时二者均为 `null`）。
- `isDrivingClock()` 仅在 `source !== null && context !== null && context.state === 'running'`
  时为 true；`isPlaying()` 保留旧语义 `source !== null`。
- `ensureContext()` 只负责创建/复用 context 与节点，并保留既往的 fire-and-forget resume；
  启动路径使用 `async ensureRunning(timeoutMs = 500)`：context 不存在返回 false，已 running
  直接 true；否则等待 `context.resume()` 与超时 race 后以 `context.state === 'running'`
  判定（首次 suspended→running 异步期不再立刻起播，也不无限等待）。
- `subscribe(listener)` / `unsubscribe(listener)`：事件在状态提交之后派发，每个 listener
  独立 `try/catch` 隔离异常。listener 抛错不会触发 `onDecodeError`、也不会把 `ok` 置 false。
- 事件形状 `{type, reason, resource, driving}`（`clear` 无 reason）：
  - `decode` 成功：`{type:'buffer', reason:'decoded', resource, driving}`；
  - `clear()`：`{type:'clear', resource, driving:false}`（先清状态并递增 bufferId）；
  - `startAt` / `stopSource`：`{type:'source', reason:'restart'|'stopped', resource, driving}`；
    `startAt` 替换旧源时在新源状态提交后只发一次 `reason:'restart'`（不暴露瞬时空源），
    `setSpeed` 直接调用 `startAt` 完成重启；`stopSource` 停源后发 `reason:'stopped'`；
  - `source.onended`（仅自然结束，`stopSource` 会先摘掉 `onended`）：
    `{type:'source', reason:'natural', resource, driving:false}`；
  - `context.onstatechange`：`{type:'context', reason:'statechange', resource, driving}`。

### 5.2 audioPending 与启动门禁

- `loadSong` 在调用 `loadChartFromPath` 前，若 `state.useSongAudio && song.audio && song.dir`
  置 `state.audioPending = true`，随后 `await loadChartFromPath(...)`、`await loadSongAudio(song)`，
  并在 `finally` 清除 `audioPending` 与刷新 transport。解码期间：
  - 播放按钮禁用（`PlaybackView.updateTransport` 使用 `canPlay = loaded && !audioPending`）；
  - `PlaybackControlsView.togglePlayback` 与 `startClock` 均拒绝；Space / Enter / 调试
    `play()` 不会先用墙钟启动再切音频。
- `state.audioPending` 由 `audioLoadToken` 发放的待解码槽位集合（`audioPendingOwners`）管理：
  `loadSong`（谱面阶段与解码阶段各占一个槽位）、`loadAudioFile` 与非播放态
  `onSongAudioChange(true)` 的解码各自 `beginAudioPending()` 占用槽位并在 `finally`
  `endAudioPending(token)` 释放；仅当集合为空时清除 `audioPending`，并发解码不会因先完成的
  旧任务提前放行播放。`songLoadToken` 使被后续 `loadSong` 取代的旧任务在应用谱面/音频前判定
  过期并返回 null（不触发 `decidePlay().then(startClock)`，也不清除新任务的 pending）；
  `loadChartFromPath` 与 `loadChartText` 在读取谱面/下一帧之后、应用前也会复检过期状态。任何
  不经 `loadSong` 的独立谱面加载（`loadLocalChartFile`/拖放、
  `window.__rbViewer.loadChartText/loadChartPath`、路由 `?chart=`、`clearChart`）都调用
  `invalidatePendingLoads()`：递增 `songLoadToken` 并 `clearAudioPending()`（递增
  `audioLoadToken`、清空槽位、立即清 `audioPending`），配合 `audio.clear()` 取消旧解码，使仍在
  等待的旧 `loadSong` 返回 null 且不会启动播放。`onSongAudioChange(false)` 同样调用
  `clearAudioPending()` 并 `audio.clear()`（取消在途解码），不会让旧 decode Promise 继续阻塞
  播放。活动播放中打开 `onSongAudioChange(true)` 不阻塞当前播放，解码完成由 buffer 事件置污染。
- `loadAudioFile` 在 `!state.playing` 时同样占用槽位并在 `finally` 释放。
- `loadChartText` 的顺序固定为：`stopClock()` → `runState.reset()` →
  `timingView.resetRun()` → 无条件 `audio.clear()`（同时清除旧 `song` 与临时 `file` 音频）；
  这样 clear 事件到达时已不处于旧局。
- `onSongAudioChange(true)` 异步 `loadSongAudio`，不阻塞当前播放；活跃播放中完成时由 buffer
  事件置污染；`false` 时无条件 `audio.clear()`。
- `startClock` 为异步且防重入：`if (!state.loaded || state.audioPending || state.starting)
  return`；到结尾先 `seekTo(state.first)`；置 `state.starting = true` 并递增
  `state.clockToken`，`await audio.ensureRunning()`；token 已变 / 未 loaded / 仍 pending 则退出；
  否则置 `state.playing = true`，`audio.hasBuffer()` 时 `audio.startAt(...)`，按
  `runState.runStarted ? resume(...) : startNew({offsetMs, audioId, driving})` 更新运行态，
  重置 SFX 排程、`lastNow`、transport/HUD，最后清 `starting`。即使 `ensureRunning` 超时/被
  拒，仍可按墙钟启动，此时 `audioDriven=false`，校准状态为 `no_audio`。
- `stopClock` 递增 `clockToken`、清 `starting`、停源/排程并置 `playing=false`；暂停不重置
  `runState` 或 timing 统计。
- `sampleClock` 仅在 `audio.isDrivingClock()` 时使用音频时钟；context 挂起时回退墙钟，避免
  时钟冻结在最后一次 `currentTime`。

### 5.3 TimingRunState 与真实日志重置点

- `TimingRunState` 字段：`runStarted, runOffsetMs, contaminated, audioDriven, audioId,
  audioEnded, samplesAtEnd`。
  - `reset()` 清空全部（`runStarted/audioDriven/audioEnded = false`，基线 `null`）。
  - `startNew({offsetMs, audioId, driving})` 显式清 `contaminated=false`、记录基线与源 id、清
    `audioEnded`/`samplesAtEnd`。
  - `resume({offsetMs, audioId, driving})` 保留本局基线；offset / audioId / driving 任一变化
    置 `contaminated=true`，并更新当前字段。自然终局（`audioEnded=true`）后的暂停/恢复中
    `driving=false` 视为预期（尾段无源可启）：不污染、不改写 `audioDriven`；其余字段仍按
    变化规则处理。
  - `noteOffsetChange(offsetMs, {live})`：仅 `runStarted && live && offset != 基线` 置污染。
    单局内任何偏移变化（含校准建议 Apply）都使整局样本失去可校准性，后续样本继续累计但
    `CalibrationStatus` 恒为 `mixed_offset`，绝不产生基于混合样本的新 `delta_ms` 建议。
  - `noteAudioEvent(event, {playing, stateTime, samples})`：
    - `buffer` / `clear`：仅 `runStarted` 且 `resource.id != audioId` 时置污染并更新
      `audioId`、`audioDriven`（`clear` 恒为 false；buffer 取 `event.driving && hasBuffer`）。
      首次 decode 发生在 run 之前则忽略。
    - `context`：仅 `playing` 时若 `driving` 变化（启动前已 `await ensureRunning`，非初始
      启动）置污染并更新 `audioDriven`。暂停时挂起不污染。
    - `source`：`reason === 'restart' | 'stopped'` 忽略（`setSpeed`、播放中 seek/loop、
      暂停停源等合法源重启都不污染）；`reason === 'natural'` 时按 buffer 时长判定：
      `stateTime >= endChartTime - 0.25` 视为正常终局（`audioEnded = true`、锁定
      `samplesAtEnd` 为事件携带的精确样本数、不污染、`audioDriven` 保持）；显著早于
      `endChartTime` 则置污染并 `audioDriven = false`。
    - `clock`（由 `main.js` 的 `updateHud` 合成）：仅 `playing` 时，若尚未 `audioEnded`、
      仍明显早于 `endChartTime` 且 `!driving` 则置污染并 `audioDriven = false`；自然终局后
      `stateTime >= endChartTime` 的 source 为空不判失效。
  - `observeSamples(samples)`：`audioEnded` 后若样本数大于锁定的 `samplesAtEnd`（音频结束后
    仍有新命中），置污染并 `audioDriven = false`（进入 `no_audio` 优先级）；无新样本保持干净。
- 背景事件里的自然终局精确样本数由 `main.js` 在 `audio.subscribe` 中优先读取
  `state.viewer.state().game.timing.samples`；读取失败时退回 `hud.timing.samples`。
- **真实日志重置点**只包括：
  1. `loadChartText`（在 `audio.clear()` 之前）；
  2. `applyOptions` 中 `setOptions` 重建后（若已 loaded）；
  3. `seekTo` 后退（`frameAtTime(target) < frameAtTime(state.time)`）：播放中立即
     `runState.startNew(...)` + `timingView.resetRun()`（含播放中 Restart/Home/A-B loop/
     到头重绕），暂停/非播放时 `runState.reset()` + `timingView.resetRun()` 等下次
     `startClock` 以 `startNew` 开局；
  4. `startClock` 在结尾先 `seekTo(first)` 再开新局。
  - **不在**通用 `applyLoaded` 重置（例如皮肤切换触发的 `onSkinChange` 不对应引擎日志重置）。
  - `clearChart` 调试接口同时执行 `stopClock`、`runState.reset`、`timingView.resetRun`、
    `audio.clear` 与清空 DOM 动态文案。

### 5.4 显示、校准面板与调试 API

- `TimingView` 接控件 `{hudTiming, showTiming, calibrationBody, calibrationStatus,
  calibrationSuggestion, applySuggestion, dismissSuggestion}`、`storage`、`getOffsetMs`、
  `getRunOffsetMs`、`getCalibration`、`getRunStarted`、`onApplyOffset`、
  `onShowTimingChange`。
  - 非 loaded、无 HUD、非 `game` 模式或 `showTiming=false`：同时隐藏 `#hudTiming` 与
    `#timingCalibrationBody`，并清空动态文案。
  - 未开局（`runStarted=false`）或无 `timing`：校准状态显示 `timing.calibration_empty`，
    隐藏 HUD 与 Apply/Dismiss。
  - 已开局：`samples == 0` 时 `#hudTiming` 与 `#timingCalibrationStatus` 均显示
    `timing.hud_empty`；有样本时 HUD 在存在 `last_ms` 时显示 `timing.hud`（最新/平均/n），
    否则显示 `timing.hud_summary`，校准面板状态显示 `timing.calibration_summary`。
  - 校准状态与优先级同 Rust/Android：`no_audio` / `mixed_offset` / `insufficient` 只显示
    原因，无 Apply；`ready` 时 `raw = runOffset + delta_ms`、`target = clamp(raw, ±300)`、
    `current = getOffsetMs()`：`applied && target==current` → `applied`；否则 `ignored` →
    隐藏建议；否则 `raw` 越界且 `target==current` → `limited`；否则 `target==current` →
    `ok`；否则显示建议 + Apply/Dismiss。Apply 调用 `onApplyOffset(target)` 并置
    `applied=true`，同时记录 `appliedTargetMs=target`；偏移变化随即经
    `runState.noteOffsetChange` 标记整局 `mixed_offset`（禁用后续校准建议），但 `TimingView`
    在 `calibration.status === 'mixed_offset' && applied && current === appliedTargetMs` 时仍显示
    `timing.calibration_applied` 确认反馈（游玩/暂停/暂停恢复均生效，但不会以当前偏移与历史
    混合样本再生成 delta 建议）；之后若当前偏移与 applied 值不同则显示 `mixed_offset`；
    Dismiss 只在本局隐藏；`resetRun()` 清 `applied/appliedTargetMs/ignored`。
  - `start()` 只读取/归一 `showTiming`（不写存储）；`bind()` 写存储并调用回调；
    `refreshLocalized()` 重译当前动态文案与按钮标签（由 `refreshLocalizedUi` 调用）。
- 调试 API：`window.__rbViewer.transport()` 增 `audioPending, starting, runStarted,
  audioDriven, contaminated, audioEnded`；新增 `timingRun()`（返回 `snapshot()`）与
  `calibration()`（未开局返回 null，否则 `viewer.calibration(audioDriven, contaminated)`）；
  另有 `clearChart()` 用于清空谱面并验证旧动态文案清除。

## 6. 显示与 `showTiming`

- Android：
  - 游玩 HUD 在 `showTiming && (PLAYING || PAUSED) && samples > 0` 时显示在顶部栏左下方
    半透明摘要 `play_timing_hud`（最新偏差、平均、样本数 n），由独立 `State<TimingState?>`
    驱动叶子组合，20 Hz 轮询不触发整屏重组。
  - 结算 `ResultBoard` 在 `showTiming && !autoplay && samples > 0` 时显示延迟校准卡：
    复用 JUST COLLECTION 底框 `result_base_01`，与收集卡并排于右下区（768×1360 的右侧列，
    不遮挡分数面板与返回/重试按钮，随结算入场动画一起淡入/被跳过），内容为标题、状态、
    平均/中位与样本数、早/正点/晚计数，底栏为建议的 Apply/Dismiss 或当前偏移。
    Apply 打开确认 `AlertDialog`（标题/正文/确认/取消；每个 lambda 内再 `ProvideLocalized`），
    确认后 `onSettings(settings.copy(audioOffsetMs=target))` 持久化并在下一局/重试生效；
    取消仅关闭；忽略只隐藏当前局。`applied`/`ignored` 按 `resultStartNs` 重置。
  - 关闭 `showTiming` 隐藏游玩 HUD 与结算 timing 面板；设置开关保留。
  - 游玩中无逐条 caption 偏差文本（见 §4）。
- Web：
  - `#hudTiming` 与设置页「判定与校准」分组中的 `#timingCalibrationBody`（状态摘要、
    建议/原因、Apply/Dismiss）受 `#showTiming` 与同一 `recollectbeat.showTiming` 控制；
    动态节点不加 `data-i18n`，由 `TimingView` 用 `t()` 生成并在语言切换时
    `refreshLocalized()`。
  - 校准建议使用 `settings.calibration*` / `timing.*` 三语键；按钮标签由视图动态设置。
- Web 无独立结果页：汇总与校准建议常驻设置分组的判定与校准区，未开局显示空态。

## 7. 已知边界

- **Web 无曲目音频（墙钟回退）**：全局偏移只作用于音频时钟，不改变墙钟时间；该局
  `audioDriven=false`，校准状态为 `no_audio`，不提供建议。
- **Android 无逐条 caption 偏差文本**：原生 renderer 恒绘制五级 caption，`judgements`
  fallback 为空；若未来要逐条偏差文本需改 `rbrender` renderer/图集/`SceneCaption` 并在设备验证，
  当前明确不做。
- **Android 单局内无偏移编辑入口**：设备上不会产生 `mixed_offset` 场景（无 break/暂停内
  偏移控件）；`mixed_offset` 由 `crates/rbandroid` 主机测试与 Web e2e 覆盖。`limited` 在结算
  通过边界偏移触发。
- **单局中改偏移/音频源**：任何实时偏移变化（包括校准建议 Apply 或 Web 设置页手动
  `user`/`reset`）或音频源变化都会整局标记 `mixed_offset` 并禁用校准，不按样本分段记录；
  Apply 后的 `timing.calibration_applied` 只是 `TimingView` 持有的显式确认文案，不会让混合
  新旧偏移的后续样本产生新的 `delta_ms` 建议（`calibration.status` 始终 `mixed_offset`）；
  暂停恢复后整局仍为 `mixed_offset` 且确认文案保留，手动再改偏移或新建/重载一局后清除。
  音频自然结束后新增命中才按 `no_audio` 处理。
- **预排程音效按 play 时偏移**：AutoPlay/对手的整曲音效在播放前按当前偏移编排，`play()`
  稳定排序后一次发布只读排程，回调按游标取用，暂停恢复不重排。现场打击音使用独立的
  256 项命令环；环满或样本槽耗尽立即拒绝并计入 `Mixer::dropped_commands()`，不阻塞歌曲。
  回调只借用歌曲和音效快照，释放与格式转换留在控制线程。播放中途改偏移不重排已排程帧
  （Web 端则会取消并重排未来音源）。
- **量化精度**：60 Hz 步长约 16.67 ms，单样本只能落整步；建议四舍五入到 1 ms，偶数样本中位数
  可半步。
- **不做**：每谱面/每难度/在线偏移、平台固定设备延迟常量、视觉/输入独立偏移、麦克风回环
  / Offset Wizard、首启强制校准、自动应用建议、跨局历史/UR 衰减、长条 body tick/tail 与
  switch-long Point 样本。
- 真机/模拟器上的 Compose 新叠加层与结算布局未在 host JVM/Node 渲染；需按 §9 人工冒烟。

## 8. Android 音频优先与播放路径遥测

- Android 按系统报告的原生采样率打开 AAudio（未知时先试 48 kHz），请求游戏用途、低延迟、独占；独占失败尝试共享，原生流不可用再试 cpal。实际模式、burst、缓冲和回调到输出的估算值以设备日志为准，并非触摸到扬声器实测。低延迟被拒或实测超过 35 ms 时允许 SoundPool 备路；高增益仍由混音器保留原值。
- `rb-sim` 按音频时钟推进 60 Hz 确定性判定。符合条件的手动按下事件只读预判并提前发声，真实判定才计分；同一步的后续移动可能改变实际归属，已经发出的瞬态声音不能撤销。自动、回放和不确定的目标不走预发声。
- `rb-render` 仅取最新场景。过期超过一个逻辑步的快照不呈现，通知模拟端按当前时刻重建。只在状态变化时重建完整 JSON，局内 HUD 与场景共用同一步的数据。模拟补步从不等于跳过判定。
- **显示采样（场景按显示刷新取亚步坐标）**：场景只由持有 `Session` 的 `rb-sim` 产出，但采样时刻跟着显示刷新走。
  - 每次显示刷新先取走当帧快照，即使本次不画也不积压。渲染端登记下一次刷新时间，唤醒 `rb-sim` 重新计算等待时间，不等待其返回。模拟端按音频时钟推进判定，在目标前 3 ms 内才生成待画场景，避免过早占满信箱。
  - 采样时刻经同一条时钟模型换算成谱面时间（`Session::display_step_fraction`），再用 `rbviewer_core::step_fraction_at` 求出它在当前逻辑步内的位置，由 `Playback::scene_with_caption_rows_at_fraction` 按这个位置提取场景（与原来的亚步插值同一套算式）。**不跨步外插**：采样时刻落在尚未推进到的下一步、或已经过去的步时退回当前时刻的分数；正好落在步边界时分数为 0，场景退回整像素那一路。
  - 只动渲染采样点：判定、计分、发声、用户偏移、回放与 HUD 帧不受影响（`display_sampling_changes_only_the_sampled_geometry` 逐字比对 120 Hz 采样与完全不采样两种跑法的 HUD 帧）。同一个逻辑步内可以产出多份场景，但只在渲染端取走上一份之后才生产，渲染停摆期间零产出、零积压；`Paused` / `Ready` 没有显示采样唤醒。
  - 由此 60/90/120 Hz 下每次刷新都换一份坐标：`a_moving_note_advances_on_every_display_refresh` 用真实 `Session` + `SimChannel` 驱动两条循环，要求有效更新率 ≥ 0.95、单帧位移在平均值的 0.35..1.6 倍之间、三条刷新率折算速度一致。修复前同一用例的 120 Hz 有效更新率是 0.49（每两帧复用同一份 60 Hz 场景）。
- 性能保护（`Pacer`）只看实测渲染工作量（整帧耗时与等待纹理时间）：单帧超过一个显示周期或等纹理超过 3/5 周期才跳帧并降档，且绝不连续跳两帧。**不再**按「回调比 VSync 晚半个周期」跳帧——调度抖动或系统合成器以 FIFO 交付帧时那一刻会长期为真，实际情况是每两帧丢一次显示刷新、看起来像 30 Hz 锁帧。
- 性能保护默认自动：按显示周期、实测整帧耗时和获取纹理的等待决定是否省去本次渲染；持续过载时依次降低装饰刷新、限制击打特效并关闭震动、去掉背景与击打动画。稳定后每 3 秒恢复一级。仅跳帧不降画质，始终极简锁定最低档。调试显示本局主动跳帧累计与档位，不代表系统合成器丢帧。

`rb-sim` 约每 2 秒汇总一次 `TELEMETRY`（`adb logcat -s RecollectBeat`），随后清空窗口。DebugDump 中的 `telemetry` 为当前窗口快照。

各字段记录的事实、以及容易误读的边界：

| 字段 | 记录的事实 | 不计入 / 易误读 |
|---|---|---|
| `frames` | `Playing` 会话中 `Renderer::render` 返回成功的帧 | 菜单/卡面/Studio 刷新、Ready/Paused/Ended 的会话帧、acquire 失败的帧都不计 |
| `sim_catchup_steps` | 一次 `Session::advance` 内游标连跨的逻辑步数（`after - before - 1`） | 不是被合成器丢掉的显示帧；它可能来自模拟线程晚醒，而非已渲染帧被丢弃 |
| `hud_under_uploads` | `Playing` 期间 Compose 上传且渲染器接受的 behind-notes HUD 图 | Studio/菜单刷新、Ready 阶段、被渲染器拒绝、surface 已释放（无 presenter）的上传都不计 |
| `audio_xrun_callbacks` | 当前输出流音频回调自报的错误回调累计数（`AudioSink::xruns`） | 不是硬件 XRun 总数；随会话换流归零，不随 2 s 窗口清零 |
| `touch_due_wait` | `time_at_frame(due_frame) - event.time_s`，事件等待所属逻辑步的**采样下限** | 不是实测延迟：`due_frame` 向上取整、`advance_to` 向下取整，构成 0..16.67 ms 地板 |
| `touch_to_queue` | 硬件时间戳 → 模拟线程把事件取走（`Session::push_touch`）的 `CLOCK_MONOTONIC` 差 | 只到队列消费为止，不含到逻辑步的部分 |
| `touch_to_step` | 硬件时间戳 → 真正消费该事件的 `Session::advance` 的 `CLOCK_MONOTONIC` 差 | 仅当该次 `advance` 实际跨步（`after > before`）且事件落在跨越的步内（`due_frame <= after`）才记；时间现读单调时钟，不用可能陈旧的 vsync 时间戳 |
| `render_wall` | `Renderer::render` 整次调用的墙钟，含等 surface texture | 不是 CPU 时间；场景提取与 HUD 快照在调用之外 |
| `render_acquire` | `render_wall` 里 `get_current_texture()` 的等待部分 | — |

- `touch_to_step` 只统计手动游玩：`Mode::Auto` 由模拟器自己判定、从不消费 tracker，故不排队
  等消费的样本（`touch_to_queue` / `touch_due_wait` 仍按事件计入）。晚到事件（`due_frame` 已 ≤ 当前
  帧）不会在未跨步的 `advance` 里提前记账，而是留到下一次真正跨步。
- 直方图分桶：`0..16 ms` 每桶 1 ms；`≥16 ms` 自 16 ms 起按 2 倍递增（桶 `16+j` 覆盖
  `[16·2^j, 16·2^(j+1)) ms`），共 32 桶覆盖约 17 分钟。
- P50/P99 是**桶上界的近似**，日志与 JSON 均以 `p50<=` / `p99<=` 标出：`0..16 ms` 误差 < 1 ms
  （足以区分 3 ms 与 5 ms 的帧耗），`≥16 ms` 误差最大为一个桶宽（例如 120 ms 落在 `[64,128) ms`，
  报 128 ms）。`min`/`avg`/`max` 是精确值，卡顿一定在 `max` 上原样可见。
- 主机测试（`crates/rbandroid`）：
  - `telemetry.rs`：分桶精度（3 ms vs 5 ms 可区分）、120 ms 的桶误差与精确 `max`、窗口重启、
    `value()` 字段齐备（含 `audio_xrun_callbacks`）。
  - `session/tests.rs`：`touch_inside_a_step_is_applied_at_the_next_step_boundary`（due 下限与
    队列耗时分开记）、`late_touch_is_counted_only_when_a_step_actually_consumes_it`（未跨步不记、
    跨步后记一次并判一次）、`blocked_render_thread_reports_wall_clock_latency_and_still_judges_the_press`
    （合成 120 ms 阻塞：队列耗时 < 120 ms、到步耗时 ≥ 120 ms、拍点仍判 JUST、`sim_catchup_steps > 0`
    而 `frames == 0`）。这些用例各自持有独立的 `Telemetry` 静态实例并注入 `Session`，不读进程级
    `TELEMETRY`，并行执行不会互相假绿。

## 9. 验证清单

### 主机与静态检查（可在无设备环境执行）

```sh
cargo test -p rbviewer-core
cargo test -p rbandroid            # 含 SessionSetup/校准状态机/state_json/JNI 契约测试
cargo clippy -p rbviewer-core -p rbandroid --all-targets -- -D warnings
just clippy-android                # Android target 编译 rbandroid（需 rustup stable）
cargo clippy -p rbviewer-web --target wasm32-unknown-unknown -- -D warnings
just build-kotlin
player/gradlew -p player :app:testDebugUnitTest -PskipRust=true -q
just viewer-tests                  # 含 tests/timing-view.mjs
cargo fmt --check
```

- `crates/rbandroid/tests/jni_contract.rs` 以显式期望签名表校验 `nativeLoadSong` 的 arity
  （Kotlin 11 参数 / Rust 去掉 env+this 后 11 参数）、顺序与末尾
  `audioOffsetMs ↔ audio_offset_ms`，并校验 `nativeSetAudioOffset` 与其余声明的 arity/类型
  匹配；不按 snake/camel 归一后逐名比较（已知 `justCollection` ↔ `collection_enabled`）。
- `viewer/tests/browser.mjs` 覆盖偏移/showTiming 存储与恢复/归一/重置、无音频 `no_audio` 与
  Apply 隐藏、`audioPending` 禁止提前播放、有音频 `audioDriven`/`insufficient`、播放中
  Home/restart 新局 `samples=0`、`setSpeed` 不污染、播放中改偏移 `mixed_offset`、暂停同偏移
  恢复不污染/改偏移后恢复污染、`setOptions` 重建重置、语言切换动态重译与清空谱面；≥50 命中
  ready/Apply 由 Rust/Kotlin 主机测试、Node 单测与设备冒烟覆盖（浏览器不跑脆弱 50 次指针脚本）。
- `viewer/tests/audio.mjs` 用假时钟/假源覆盖音频短于/长于谱面的事件序列（自然结束 vs 主动
  stopSource），`viewer/tests/timing-view.mjs` 覆盖运行态与视图优先级。

### Android 真实交付路径与 Waydroid 冒烟（人工逐项记录）

```sh
player/gradlew -p player :app:assembleDebug   # 不带 -PskipRust=true，产出并打包 .so
waydroid session start
waydroid show-full-ui
adb connect 192.168.240.112:5555
adb push player/app/build/outputs/apk/debug/app-debug.apk /data/local/tmp/rb.apk
adb shell pm install -r -g /data/local/tmp/rb.apk
adb logcat -s RecollectBeat
```

- [ ] a) 新 `nativeLoadSong` 11 参数装载无 `UnsatisfiedLinkError`/崩溃；日志见 loading / song loaded。
- [ ] b) 设置页第 3 页偏移 ±1、滑条（601 档，±300/1 ms）、重置与「显示判定偏差」开关在三语
  下持久化（杀进程/重建后保持；旧 `audio_offset_ms` 值兼容钳制）。
- [ ] c) READY 启动与跳过 READY 自动开始时初始偏移生效（含 AutoPlay/预排程音效对齐）。
- [ ] d) 暂停/恢复无时间跳变（含非零偏移与 SilentSink）。
- [ ] e) 无音频曲目（不含 audio 的测试曲包，SilentSink）结算显示无音频原因且无 Apply。
- [ ] f) 有音频手动游玩 ≥50 命中后结算显示统计/建议；zh/en/ja 下确认框标题/正文/按钮均为
  对应语言；在 768×1360 截屏检查结算叠层（ResultEntrance 播放中/跳过后层级正确、长文案不溢出、
  不遮挡分数面板/返回/重试按钮、ResultEntrance 播放中/跳过层级）；应用后偏移保存并下一局生效，
  取消无变化。
- [ ] g) 覆盖 `insufficient` / `ok` / `limited` / `applied` / `dismissed`（通过命中数、边界偏移、
  忽略/应用），并确认游玩中只显示 HUD 最新/平均（无 caption 逐条偏差文本）。
  `mixed_offset` 在 Android 设备上 N/A（无单局中改偏移 UI；由主机测试与 Web e2e 覆盖）。
- [ ] 测试曲经 SAF 导入（设置 → 导入 → 曲包目录/压缩包），而非 `adb push` 到应用专属目录。
- 若环境无 Waydroid/无法打包 APK，必须如实报告未验证/受阻，不得以 `build-kotlin` 或
  `clippy-android` 替代。
