# 与原版街机逐帧对拍

> 对象：REFLEC BEAT 悠久のリフレシア，数据版本 `MBR:J:A:A:2019121100`。
> 原版采样：RecollectBeat 本地 fixture 的 run4（60 Hz 限帧局）与 run1a（未限帧扩展覆盖）。
> 网页端：Chromium headless + SwiftShader WebGL2，`rbviewer-web` 的 wasm 构建。
> 最后核对：2026-11-24。

## 1. 数据来源

run4 是原版在容器桌面里以 60.00 圈/秒运行的一局，采样器逐帧读取活动对象记录（见 RecollectBeat
`docs/tech-profile.md` 5.2、K74）。fixture 由 `worker/m2core/export_fixtures.py` 导出，**不随仓库提交**：

| 项 | 值 |
|---|---|
| 曲目/谱面 | `2l01_zankokunatenshi_b.json`，226 个对象 |
| 谱面长度 | 93,940 ms；对象 starttime 380…91,479 ms |
| 装载种子 | `0x6b04d9dc`（原版 `sheet+0xa4`） |
| `player_side` | 0 |
| 采样帧 | 5,446 个唯一帧，帧号 22…5,502 |
| 对象位置观测 | 32,862 条 |
| 其中已判定行（`judged19c != 0`） | 166 条（探针注入与对面 CPU 命中的判定状态） |
| 未判定行 | 32,696 条 |

网页端读取 fixture 目录里的同一份 JSON（与全量语料中的同名文件 SHA-256 相同：
`9139b30868b95a54…`），用同一 seed、同一 `player_side`、`show_opponent=true`、Game 模式运行。

## 2. 两种检查

浏览器调用 `Viewer::validate_capture`，在 wasm 内运行 `rbviewer_core::Playback::compare_capture`。
它同时做两级检查：

### 2.1 路线级（模型一致性）

对每条观测使用采样器自己的 `c0m`（路线目标时间）和 `counter`，按谱面字段重建路线并积分
（与 RecollectBeat 的 `crates/rbsim/tests/motion_real.rs` 完全相同的方法），再与街机像素比较。
这是路线/速度/等待/步进模型的判据，不受原版渲染循环偶尔 0/2 步的影响。

| 分类 | 条数 |
|---|---:|
| 精确 | 25,767 |
| 晚一步 | 235 |
| 早一步 | 0 |
| 一像素 | 0 |
| 等待位置（入场点） | 6,860 / 6,860 |
| **无法解释** | **0** |

运动观测共 26,002 条，精确率 **99.10%**；235 条晚一步是采样器在对象步进与像素写入之间的已知读取
竞态，下一帧会补上两步。结果与原生 `rbsim` 的 `motion_real` 测试逐项相同。

### 2.2 同帧直接比较（渲染帧对齐）

把每条观测的帧号直接映射到 `Playback` 的逻辑步，取该步的场景位置：

| 分类 | 条数 | 说明 |
|---|---:|---|
| 精确 | 31,850 | 97.41% |
| 晚一步 | 441 | 场景的前一步等于街机位置 |
| 早一步 | 14 | 场景的后一步等于街机位置 |
| 一像素 | 61 | 浮点/取整差 |
| 缺失 | 198 | 该对象在前后三步都不在场景里（生成/判定/删除边缘） |
| 无法解释 | 132 | 两像素左右的偏差，全部可由路线级检查解释 |
| 已判定行 | 166 | 原版判定/命中状态，不参与同帧存在性检查 |

未判定行的“精确或一步内/一像素内”合计 **98.99%**（32,366 / 32,696）；132 条两像素偏差占 0.40%。
2026-11-25 长条头钉线（`c0` 降到 0 后位置冻结在目标点，ledger K62⑤）实装后，原本无法解释的
9 条按住阶段观测进入“精确”，另 1 条由“晚一步”进入“精确”：31,840 → 31,850，141 → 132，442 → 441。
钉线前这一批的差异正是旧模型让长条头飞过判定线造成的。

### 2.3 run1a：滑/顶部/链/反弹/随机 lane

run4 的 226 个对象全是底部 tap/long/slide，没有顶部、链、反弹或随机 lane。为避免把结论建立在
这张窄样本上，另用 **run1a**：未限帧，`5z01_chirno_h`，1,060 个对象（824 tap / 138 long / 98 slide，
58 顶部、312 链、504 反弹、850 随机 lane；seed `0x6b0461d1`、`player_side=1`）。

该局未限帧，帧号与对象步进不是 1:1，因此不用同帧比较；用采样器自带的 `c0m`/`counter` 重建模板
路线，并把街机记录的**浮点位置** `+0xA8/+0xAC` 与模型位置按 0.5px 容差、允许 0..8 步滞后匹配
（与 RecollectBeat 的 `routes_check.py` 同口径）：

| 分类（未判定 112,256 条） | 条数 |
|---|---:|
| 0 步（精确） | 97,096 |
| 1 步滞后 | 4,917 |
| 2 步滞后 | 17 |
| 等待（入场点） | 9,950 / 9,950 |
| 路线改写变体 | 276（note 200 / 883） |
| **无法解释** | **0** |

- `judged19c != 0` 的 1,748 条不计入未判定播放（原版这一局的命中与命中后弹回）。
- 顶部对象没有额外无法解释行；滑/长/链/随机 lane 同样在窗口内。
- **反弹入场点不是命中位置。** run1a 同一次采样里的 468 张反弹路线表，有 467 张模板头点等于
  源对象的**谱面目标点**（`route+0x18` 也等于该点），模型用的正是这个值。此前把“首帧观测位置与
  目标点相差 ≤25px”解释成“入场点取源命中位置”是误判：首帧观测时对象通常已经沿路线走了 0–2 步，
  差值是路线进度，不是入场点差异（K81）。
- 276 条来自两个**原地路线改写**，不是入场点规则：
  - note 883：原版模板头是 `(666,209)`（该对象首帧像素；正常模板应为源目标点 `(672,204)`），
    命令表 `[0,1,2,4,5,6]`，两个摆动槽位 17 / 6。`FUN_100a3070` 的两摆动点公式
    （`TABLE2 = [0,0,1,1,1,2,2]`，final slot 15、`rnd16c=1` → `0x13 − TABLE2[6] = 17`、
    `8 − TABLE2[6] = 6`）与该表逐项吻合；触发这次改写的条件尚未解出。
  - note 200：源对象被提前判定后，反弹对象先按正常模板生成；4 个路线步后原地重建为
    “头 = 当前像素 `(178,1074)`、无摆动点、剩余 c0=153”（命令表 `[0,4,6]`）。触发条件同样未解出。
- 参考实现 `routes_check.py` 的 pass 1 在同一局得到 93.86% 0 步、5.88% 1 步、0.26% 2–7 步、0 条
  无法解释；本工具允许 0–2 步和浮点容差后结果一致。

## 3. 已知不一致 / 未覆盖

1. **两次反弹路线改写**：见 2.3；note 883 是两摆动点的命中改写模板，note 200 是提前生成后的原地
   重建。两者的触发条件未解出，模型仍用出生时的单摆动点模板；run1a 里共 2 个对象 / 276 条观测。
2. **命中后弹回**：原版被判定对象会改写路线弹回；模拟核心直接移除判定对象，不实现弹回。run1a
   的 1,748 条已判定行因此不参与未判定播放的路线统计。
3. **type 4 开关长条**：判定只有单源描述，原版实测里没有样本；视觉合成模型（全长身体、金/紫
   交替段、边界圆）由录屏取证，见 `hold-rendering.md`；判定机制未对拍。
4. **顶部模板点**：参考实现 pass 3 对它自己的顶部模型报告了若干模板点差异；本运行时使用实测顶槽
   x=128/640/384，run1a 的位置检查没有顶部专属的无法解释行。更细的逐模板比对仍未做。
5. **长条身体的视觉模型**：尾端 = 头沿自己的像素轨迹回退 `min(lol, 一拍)` 步（type 1）或全程
   `lol` 步（type 4 按原长）的位置；lol 超过一拍时 type 1 的尾巴在按住阶段以 beat/lol 倍速追赶，
   恰在 hold 结束时到线；路线过墙拐角的 type 1 在拐角之前不显示身体（检测是结构性的：摆动点
   槽位生成在墙线上，墙步 = `ceil(段端时刻)`）。条纹贴图沿身体纵向均匀，拉伸
   不失真，身体不再封 312px。该视觉合成模型由用户口述的原版规则与 Broken WHITE HARD 录屏取证，
   细节与未证实项见 `hold-rendering.md`；原版的身体**渲染**没有被逐帧采样过（对象记录只有头的
   位置），逐帧对拍不覆盖它。

## 4. 为什么 run4 同帧不是 100%

1. **原版自身的步进抖动。** run4 的对象步进/计数器帧为 1 次的占 99.84%，另有 0 次 46 帧、2 次 5 帧
   （K74 原始记录）。因此原版某些帧的 `c0` 比干净 60 Hz 步进多 1；同一帧上对象位置会落在模拟两步
   之间，形成约 2 px 的差异。用采样器自己的 `c0m`/`counter` 重建路线后，这些行全部精确（路线级 0
   条无法解释）。
2. **生成/判定/删除边缘。** run4 含 104 次触摸注入和对面 CPU 的判定，166 条观测已处于判定状态；本工具
   不重放这些触摸，因此对象在场景中的存在/删除时刻不可能与这一局逐帧相同。路线级位置检查仍然覆盖
   它们。
3. **设计契约。** 模拟核心按 F17 固定每帧一步，不跟随渲染循环；正式游戏也不会复刻原版在这台机器
   上的 0/2 步抖动。把这种抖动当作规则去模拟，会破坏帧率无关性。

因此结论分三层：

- **未判定普通对象的路线/速度/等待/生成：一致。** run4 的 26,002 条运动观测全部有解释
  （99.10% 精确 + 0.90% 已知一步竞态），6,860 条等待观测全部在入场点，0 条无法解释；run1a 的
  112,256 条未判定观测在 0–2 步滞后窗口内 0 条无法解释，9,950/9,950 等待在入场点。run1a 覆盖了
  滑、顶部、链、反弹、随机 lane。
- **不是所有机制都逐像素一致。** 两个反弹对象的路线在出生后会被原版原地改写（2 个 note / 276 条），
  模型没有实现改写触发；命中后弹回路线未实现（1,748 条已判定行排除），type 4 没有原版样本。见第
  3 节。
- **按帧渲染：run4 98.96% 在一步或一像素内。** 剩余 0.43%（141 条）是原版渲染循环调度造成的两
  像素级差异，不是对象路线或时序规则差异；run1a 未限帧，帧级比较不适用。

## 5. 复现

```sh
# 原生核心：run4（60Hz）与 run1a（未限帧扩展覆盖）
RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures \
  cargo test -p rbviewer-core --test arcade -- --nocapture
RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures \
  cargo test -p rbviewer-core --test arcade_run1 -- --nocapture

# 浏览器（wasm）；测试未设置 RB_SKIN_DIR 时显式禁用贴图，验证 geometry fallback
scripts/build.sh
RB_DATA_DIR=/path/to/recollectbeat \
RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures \
  node tests/browser.mjs

# 浏览器（wasm）；设置 RB_SKIN_DIR 后验证原版贴图 atlas
RB_DATA_DIR=/path/to/recollectbeat \
RB_SKIN_DIR=/path/to/recollectbeat/skin \
RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures \
  node tests/browser.mjs

# 曲库/曲绘/音频/打击音（只写 ~/.local/share/recollectbeat），然后本地预览
python3 -I scripts/export_skin.py
python3 -I scripts/export_library.py
scripts/dev.sh

# 正式游戏侧的曲包解析器校验（同一 workspace，在仓库内运行）
RB_LIBRARY_DIR=/path/to/recollectbeat cargo test -p rbchart
```

`tests/browser.mjs` 会：

1. 把 `synthetic.json` 和 fixture 谱面复制到临时目录（不写仓库）；
2. 启动只读开发服务器与 headless Chromium（SwiftShader WebGL2）；
3. 跑合成谱面的哈希/回放测试；
4. 加载 run4 谱面、设置 seed/side/opponent，调用 `validate_capture` 与上表逐项核对；
5. 加载 run1a 谱面，把观测行写成临时 JSON 由页面 `fetch` 取回，调用 `validateRouteCapture`
   （wasm 内 `compare_route_float`）核对滞后分布、等待位置、两个路线改写 note（200/883）和 0 无法
   解释；
6. 截图写入 `tests/output/`（gitignored）。

`crates/rbviewer-core/tests/arcade.rs` 钉死 run4 的路线级/同帧数字；
`crates/rbviewer-core/tests/arcade_run1.rs` 钉死 run1a 的滞后分布、等待位置和两个路线改写 note。
浏览器测试通过 `validate_capture` / `validate_route_capture` 跑同一组数字，因此 wasm 与原生共用
同一份比对代码。数字变化必须重跑原版采样或明确说明是规则修订，不能静默更新。

## 6. 其他真实数据

- 全量语料 2,315 张：`RB_CHART_DIR=… cargo test -p rbviewer-core --test playback` 抽样 3 张，
  均解析、跑完并产生判定哈希。
- 浏览器性能基线：严格压力样本命令为 `RB_ANGLE=gl RB_BENCH_CHARTS=$HOME/.local/share/recollectbeat/fumens RB_BENCH_CHART='V2/notes_white_hard.json' RB_BENCH_START=49.37 RB_BENCH_CALLS=2000 node tests/performance.mjs`。它固定调用次数、谱面、Chromium 后端和运行状态，输出暂停重复调用、真实逐逻辑帧播放、可见对象状态与 renderer diagnostics。本次本机对 2,200 对象压力谱面约 1.80k 帧/秒；结果随浏览器、GPU、窗口尺寸和负载变化，不是硬件承诺。
- 同一压力谱面的 AutoPlay 判定哈希为 `0xba9a3f0622099772`，与原生 `rbviewer-hash` 相同；该检查证明 wasm 大谱面路径与原生一致。

## 7. AutoPlay 模式

`rbsim::Sim::new_autoplay` 是共享核心里的全 Perfect 模式：双侧对象在到达帧（判定时 `c0 = 1`）
记 JUST，长条每 10 步记 KEEP、尾部记 KEEP，开关长条的所有 SO 点记 KEEP；不消费触摸输入，判定
日志与 Game 模式不同。**网页端默认就是 AutoPlay**；URL 的 `mode=auto/game/preview` 或
`Viewer::set_options(..., "auto")` 可切换，正式游戏可以直接复用它做练习/演示模式。

浏览器测试对合成谱面（11 个本侧 + 9 个对面对象）核对：0 MISS、双侧头部全部 JUST、KEEP 事件
覆盖长条 tick/尾和开关长条点、得分 > 0，且 AutoPlay 的判定哈希与 Game 模式不同。没有 `mode=`
参数时首页断言 `options.mode == "auto"`、`show_opponent == true`；从曲库选择谱面后仍保持 AutoPlay。

AutoPlay 不参与 run4/run1a 的原版对拍：那两项使用 Game 模式或采样器自己的 `c0m`/`counter`，
AutoPlay 只作为读谱、截图和街机侦查工具。

修复记录：`Sim` 在一帧内应用到期判定时，`scheduled_judge` 生成的反弹对象会把新的自动判定排进
`pending`；旧代码随后用本帧的结转列表覆盖了整个 `pending`，导致**由 CPU/AutoPlay 判定源对象时
生成的反弹对象永远不被判定**。现在改为 `extend` 结转列表。Game 模式里本地漏打源对象走
`judge_actor`，在取 `pending` 之前排程，不受此 bug 影响；run4 的路线/同帧统计也没有变化。

## 8. 曲库、时间轴与播放条

### 8.1 曲库导出

`scripts/export_library.py` 连接三份本机数据（全部只读）：

1. `reflecbeat.dll` 的静态 MusicInfo 表（945 条，`0x101b4198`、步长 `0x22c`）；
2. 社区谱面语料 `<stem>_<b|m|h|s|w>.json`；
3. `graphics_jacket2/<id>.ifs` 曲绘（`argb8888rev`，214×214）。

当前数据版本导出结果：

| 项 | 数量 |
|---|---:|
| 歌曲（有谱面） | 667 |
| 命中静态曲表 | 664 |
| 有原版曲名 | 620 |
| 曲名回退到谱面文件名 | 47（44 首旧曲在静态表里标题为空 + 3 首谱面主干不在表内） |
| 谱面文件 | 2,315（含 `5k61_xgame_s` 这张额外 SPECIAL） |
| type 4 谱面 | 219（来自语料同级的 `type4-charts.txt`；例如 `1k01_colorful_w`） |
| 曲绘 PNG | 664 |
| OGG 曲目音频 | 666（原版 `.2dx` ADPCM → Ogg Vorbis q4） |
| 打击音 | 62 个 OGG，14 套音色（just/great/good/long_on/loop/end/rival） |

曲包按社区惯例排布：`fumens/<歌曲名>/song.json + cover.png + audio.ogg + notes_basic.json +
notes_medium.json + notes_hard.json + notes_white_hard.json`（SPECIAL 存在时多一张
`notes_special.json`）。`song.json` 的格式与校验在 `docs/chart-format.md` §2.6，
`rbchart::SongManifest` 是正式游戏和查看器共用的解析器。谱面/曲绘用硬链接，音频逐首转码。

canonical 数据根为 `~/.local/share/recollectbeat`，其中 `charts/<版本>/community/` 保存社区语料，`skin/` 保存 atlas，
`library.json` 只含元数据和相对曲包路径，`fumens/` 保存歌曲包，`sfx/` 保存 OGG 打击音；开发服务器优先读取
`fumens/*/song.json` 生成同样的索引。服务器按白名单提供 `/library/cover/<歌曲目录>`、
`/library/audio/<歌曲目录>.ogg` 和 `/library/sfx/<文件>`，并支持 HTTP Range（WebAudio 解码不需要，
但保留给其他播放器/媒体元素）。3 个谱面主干不在静态表
（`6k21_ohmyjam`、`6k53_gwvsmist`、`rb6_tutorial`），曲库仍列出它们的谱面；`rb6_tutorial`
没有曲绘/音频，另外两首按 stem 找到了音频。

`library.json` 的 `charts.<diff>.type4` 来自语料同级的 `type4-charts.txt`；难度下拉的“含 type 4”
按这个标记筛选，谱面难度按钮用橙色描边标出开关长条。当前 219 张，全部是 WHITE HARD（例如
`1k01_colorful_w`），可直接用于下一步原版 type 4 采样。

### 8.2 时间轴密度

`Playback::note_density(bins)` 从**同一份 runtime 表**统计对象到达时刻，反射对象也计入；它不是
另解析一遍谱面 JSON。核心测试 `timeline_density_covers_every_runtime_note` 对 1/7/64/512 个 bin
断言每个 runtime 对象恰好落进一个 bin。wasm 的 `Viewer::timeline_json(480)` 把结果显示在播放条；
浏览器测试断言 480 个 bin、总数 ≥ 20（合成谱面）。

### 8.3 播放条

浏览器测试对合成谱面核对：

- 播放/暂停按钮切换 `transport().playing`；
- `setTime(2.0)` 后时间标签为 `0:02.00 / 0:09.00`；
- `setSpeed(0.5)` / `setSpeed(1)` 生效；
- `setAbLoop(1,2)` 返回 A–B 区间，清除后不影响播放；
- 点击时间轴中点后 `transport().time ≈ 4.45 s`（合成谱面 `[-0.1, 9.0]` 的中点）；
- `openSettings(true)` 展开设置面板，页面无异常、无 console error。

真实曲库冒烟：`scripts/export_library.py` 后启动 `scripts/dev.sh`，无头 Chromium 打开首页可看到
667 首、664 张曲绘、`skin 26`；通过 `?song=1k01&diff=h&t=30` 载入 `カラフルミニッツ HARD 9`，
AutoPlay 模式下对象正常显示，时间轴已播放段高亮。这张真实曲库截图不参与仓库测试（依赖本机
游戏数据），浏览器测试使用仓库内的单曲测试曲库。

### 8.4 曲目音频与打击音

- 导出：`scripts/export_library.py` 从 `sound/2dx2|2dx/<audio_stem>.2dx` 提取 RIFF/WAVE，
  用 ffmpeg 转 Ogg Vorbis（`-q:a 4`），写进 `<歌曲目录>/audio.ogg`；从
  `sound/sys_sd_rb6/sys_shot_*.sd9` 转出 62 个 OGG，按 `sets`（14 套）与 `special`
  （damage/bigbang）写进 `library.json` 的 `sfx`。
- 前端：`loadSong()` 载入谱面后请求 `/library/audio/<歌曲目录>.ogg`，用 `decodeAudioData` 解码成
  `AudioBuffer`。播放时创建 `AudioBufferSourceNode`，用 `AudioContext.currentTime` 推导谱面时间：
  `offset + (ctxTime - startCtx) * speed + audioOffset`；暂停/seek/调速都重新起 source，因此
  时间与音频位置始终一致。负 starttime 的前奏用墙钟，到 0 秒才启动音频。
- 打击音：`Viewer::events_json(since)` 把判定日志按
  `[frame, player, note_index, kind, grade, x, y]` 暴露给 JS；`pollJudgements()` 每 tick 拉增量，
  `hit + JUST/GREAT/GOOD` 播 just/great/good，`tail-keep` 播 long_end，`point-keep` 播 just，
  对面 hit 优先用 `rival`。seek/重建引擎时 `eventCursor=null`，跳过历史事件。
- 浏览器测试（单曲测试曲库，用 ffmpeg 生成 10 s 静音 OGG）：解码后 `audio().kind == "song"`、
  `duration > 0`；`setSfxSet("default1")` 解码 5 个 buffer；关闭曲目音频后手动 `tick()` 8 次
  （每次 250 ms）推进判定，`sfxPlayed > 0`。真实曲库冒烟：`1k01` 的 94.7 s OGG 解码成功，
  从 60 s 开始播放 1 s 后 `transport().time ≈ 60.99`，同一段判定播放了 10 个打击音。
- 已知差异：默认 `default1` 音色；原版实际音色可能随歌曲/玩家设置变化，尚未解出映射；长按期间
  不实现 `long_loop` 的连续循环，只播头部/尾部/开关点。

## 9. 流速（HI-SPEED）

**流速是 viewer 扩展，不是原版行为；`hi_speed = 1.0` 是唯一的对拍口径。** 所有 run4/run1a 数字、
`synthetic.game-hash.txt` 与浏览器基准断言都在 1.0 下取得；arcade 测试在构造 `Options` 时显式写
`hi_speed: 1.0`。本节数值没有原版采样背书。

### 9.1 模型

用户拍板的模型是**距离 ×k、时间不变**，且**本地半场的线系间距不可变**（用户用截图纠正过第一版
把 aux↔判定线间距一起拉大的实现）。落地结构跟随原版"流速提升时把对方判定线后移"的行为：

- **对方半场作为刚性整体上移** `round(822·(k−1))` px：判定线、辅助线与全部目标槽位一起移动，
  半场内部的线间距在任何倍率下都是原版的 227。k=2 时对方判定线到 −618，整个对方半场已完全
  出屏——这也是默认不绘制对面半场（`show_opponent` 默认 false）的原因之一。
- **本地半场固定不动**：判定线 1098、辅助线 871、边框与边框槽位在所有倍率下保持原版像素，
  玩家读谱所依赖的线间距恒定。
- **入场线是对侧判定线内缩 72 px**（speed 1 的实测结构）。对方线后移后本地对象的入场点跟着
  下沉，runway 恰好变成 `822·k` px，而飞行步数不变——**后移本身就是加速机制**，两侧对称：
  对方对象的入场线不动（1026，贴着固定的本地线），但它们的目标线后移了，runway 同样 ×k。

k=2 的完整几何：

| 线 | speed 1 | k=2 |
|---|---:|---:|
| 本地判定线 `line_local` | 1098 | **1098（固定）** |
| 对方判定线 `line_opponent` | 204 | −618 |
| 本地辅助线 `aux_local` | 871 | **871（固定）** |
| 对方辅助线 `aux_opponent` | 431 | −391 |
| 本地入场线 `entry_local` | 276 | −546 |
| 对方入场线 `entry_opponent` | 1026 | **1026（固定）** |

不变量：x 几何（lane 宽、摆动 x、侧墙）与贴墙常数（边框、exit 墙、判定矩形尺寸）一律固定；摆动
槽位是飞行进度标记，距本侧判定线的距离按 k 缩放（对方侧绕后移后的线）；飞行步数（时间轴）不
缩放，对象视觉速度 ×k；MISS pass 线跟随判定线、106 px 余量按 k 缩放，miss 发生在到达之后相同的
步数上。浮点顺序钉死在 `rbsim::geometry::Geo`，speed=1 与原始整数链逐位一致（fixture 对拍数字
不变即证据）。

### 9.2 设计后果（非缺陷）

1. **两侧对象恰好被判定一次、时机与 speed 1 相同。** 对方对象在出屏线上被判定：策略命中照常于
   到达帧触发，通过线跟随判定线，不会提前 auto-miss。本功能顺带修了一个预先存在的核心漏洞——
   auto-miss 不清理 `pending` 排程会造成同一对象被判定两次；该路径只在策略排程的命中晚到对象已
   越过通过线时触发（`rbsim` `tests/api.rs` 的 `opponent_hit_scheduled_past_the_pass_line_is_cancelled`）。
   AutoPlay 日志与 speed 1 逐事件相同：本地侧连像素都逐字节一致（本地半场不动），对方事件仅 y
   随后移不同（`hi_speed_preserves_the_autoplay_log`）。
2. **顶部/边框槽对象比 k 略快。** 对象共用本侧唯一入场线（speed 1 的实测结构），所以 runway
   严格 ×k 的只有底部对象；顶部对象的 runway 从 595 变成 `595 + 822·(k−1)`（k=2 时约 2.4×），
   边框槽对象同理。这是"单入场线 + 刚性后移"结构的必然结果，速度次序不变、不可感知地区别于
   均匀加速，在此声明而非伪装成精确还原。
3. **反弹对象不加速。** 反弹对象的入场点是被击打源对象的场内目标点（固定），runway 无法拉长，
   保持 speed-1 飞行距离——模型已知局限，不是原版事实（原版没有流速功能）。
4. **摆动槽位/入场点可以出屏**，这是距离放大的预期结果；`preview` 模式的淘汰边界按
   `300 + 822·(k−1)` 外扩。
5. **exit 墙退化分支保留。** 边框槽目标在内边框盒之外，出墙射线可能没有正向交点；路线模板此时
   把 exit 放在目标点后最后一个飞行方向上的一段距离外（已验证采样中没有触发该分支的飞行）。
   未判定对象在到达后很快被淘汰，exit 段只影响淘汰前的飞行姿态。

### 9.3 验证

- `rbsim`：`Geo` 单元测试钉住 k=2 的全部线值、摆动槽位缩放与 pass 线（含 speed=1 与原版常量
  1204/98 逐位一致）；`tests/api.rs` 两个 hi-speed 用例（AutoPlay 日志逐事件等价且本地侧字节级
  一致、迟排程命中被 auto-miss 恰好取消一次）。
- `rbviewer-core`：`tests/fixtures/synthetic.game-hash-hispeed2.txt` 钉住 k=2 的原生判定哈希
  （`0xd703696e8b33584c`，events/frame 与 speed 1 相同）；
  `hi_speed2_recedes_the_opponent_half_and_scales_the_runway` 钉住 `Scene.geo` 全部线值；非法倍率
  拒绝（`invalid_hi_speed_is_rejected`）。
- 浏览器：`tests/browser.mjs` 的 hi-speed 段断言 URL `?hispeed=2` 生效、`scene.geo` 数值、
  wasm 哈希与原生钉住文件一致、事件数与 speed 1 相同，并截图 `tests/output/browser-hispeed.png`。
- 回归口径：所有 speed-1 数字（run4/run1a/合成谱面基准哈希）在本功能落地后逐位不变。
