# ReflecBeat Viewer

网页端谱面预览器。它不是要替代正式游戏，而是把正式游戏计划使用的 **Rust 核心 + wgpu 渲染**路线
先在浏览器里跑通，并用原版街机的实测数据逐帧对拍，尽量在正式工程开始前暴露问题。

- 谱面解析、校验、装载、对象路线、等待/生成/消失、60 Hz 步进：直接复用同一 workspace 的
  `rbchart` 与 `rbsim`（Cargo 路径依赖），没有重写。
- 渲染：wgpu 30.0.2，Web 端使用 WebGL2 后端；同一套 WGSL、实例化四边形管线和 768×1360 规则几何
  可以原样搬到 Android 的 Vulkan/GLES surface。
- 贴图：默认自动加载由 `scripts/export_skin.py` 从本机原版 `gmobject.ifs` / `gmparts.ifs` 导出的
  note / 判定线 atlas；没有导出时回到规则几何示意。仓库不含任何原版素材。
- 界面皮肤：`viewer/www/ui/` 有一套参考原版视觉重新手绘的自制 SVG（羊皮纸卡片、金饰卷草、
  难度宝珠、水晶按钮、占位曲绘徽章、选曲背景），开箱即是完整外观；本机导出过原版 UI PNG 时
  会自动覆盖 SVG 做对照，规格与加载顺序见 `../docs/assets.md` §2。
- 曲库：默认加载由 `scripts/export_library.py` 从本机原版静态曲表、社区谱面与 `graphics_jacket2`
  导出的全量曲库（当前数据版本 667 首 / 2,315 张谱面 / 664 张曲绘 / 666 首音频），按社区惯例
  排成 `fumens/<歌曲名>/{song.json, cover.png, audio.ogg, notes_<难度>.json}`；支持搜索、版本/难度
  筛选、三种排序，难度下拉里的“含 type 4”直接筛出 219 张开关长条谱面（例如 `1k01` 的 WHITE HARD）。
- 音频：曲包内 `audio.ogg` 由原版 `.2dx`（44.1 kHz ADPCM）转码；浏览器用 WebAudio 解码并作为
  权威时钟。打击音从原版 `sys_sd_rb6/sys_shot_*` 转成 OGG，按判定事件（JUST/GREAT/GOOD、长条尾、
  开关点、对面 rival）实时播放。音频与打击音可单独开关。
- 时间：浏览器只提供“当前播放时间”（WebAudio 时钟或墙钟）；核心把时间换算为逻辑步，
  不读刷新率、不数渲染帧。换 60/120/165 Hz 只改变采样次数，不改变判定日志。
- 模式：**AutoPlay（默认，双侧全 Perfect，长条/开关长条全程保持）**、Game（真实 `rbsim::Sim`，
  本地无输入）、Preview（双侧全谱、无判定）。AutoPlay 复用 `rbsim::Sim::new_autoplay`，正式游戏
  可以直接把它做成练习/演示模式。
- 播放条：重播、播放/暂停、停止、A–B 循环、精确拖动 seek、0.25–2× 调速，以及按对象到达时刻
  计算的密度时间轴（已播放部分高亮）。

详细的一致性验证见 [docs/verification.md](docs/verification.md)，复用边界见
[docs/reuse.md](docs/reuse.md)。

## 快速开始

依赖：Rust（带 `wasm32-unknown-unknown` 标准库）、Node 26（浏览器测试）、Python 3、Chromium、
Pillow（导出贴图/曲绘）、ffmpeg（把 `.2dx`/`.sd9` 转成 OGG）。以下命令在 `viewer/` 目录运行。

```sh
# 安装与 wasm-bindgen 0.2.130 匹配的 CLI（装到用户缓存，不动全局 cargo prefix）
cargo install --root "${XDG_CACHE_HOME:-$HOME/.cache}/recollectbeat/wasm-bindgen" \
  wasm-bindgen-cli --version 0.2.130 --locked
export WASM_BINDGEN="${XDG_CACHE_HOME:-$HOME/.cache}/recollectbeat/wasm-bindgen/bin/wasm-bindgen"

# 可选：从本机原版数据导出贴图与曲库（只写仓库外）
python3 -I scripts/export_skin.py
python3 -I scripts/export_library.py

scripts/build.sh                 # 生成 www/pkg/
scripts/dev.sh                   # 构建并启动 http://127.0.0.1:8787/
```

`scripts/dev.sh` 会读取：

| 环境变量         | 默认位置                                                                                   | 内容                                    |
| ---------------- | ------------------------------------------------------------------------------------------ | --------------------------------------- |
| `RB_DATA_DIR`    | `${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat`                                      | canonical 数据根目录                     |
| `RB_CHART_VERSION` | `MBR-J-A-A-2019121100`                                                                    | `charts/` 下的数据版本                   |
| `RB_CHART_DIR`   | `$RB_DATA_DIR/charts/$RB_CHART_VERSION/community`                                           | 社区谱面语料（由 `rbtools batch` 生成） |
| `RB_SKIN_DIR`    | `$RB_DATA_DIR/skin`                                                                         | note / 判定线 atlas                     |
| `RB_LIBRARY_DIR` | `$RB_DATA_DIR`                                                                              | `library.json` + `fumens/` 曲包 + `sfx/` |
| `RB_FUMENS_DIR`  | `$RB_LIBRARY_DIR/fumens`                                                                     | 歌曲曲包目录                             |
| `RB_SFX_DIR`    | `$RB_LIBRARY_DIR/sfx`                                                                        | OGG 打击音目录                           |
| `RB_LIBRARY_MANIFEST` | `$RB_LIBRARY_DIR/library.json`                                                           | 曲库索引                                 |
| `RB_SERVER_ROOT` | `www`                                                                                        | 静态网页根目录                           |
| `RB_VIEWER_PORT` | `${PORT:-8787}`                                                                              | 本地服务端口                             |

`scripts/dev.sh` 会一次性导出并使用 `RB_DATA_DIR`、`RB_CHART_DIR`、`RB_SKIN_DIR`、`RB_LIBRARY_DIR`、
`RB_FUMENS_DIR`、`RB_SFX_DIR`、`RB_LIBRARY_MANIFEST`、`RB_SERVER_ROOT`、`RB_VIEWER_PORT`；没有曲库时仍可用
左侧曲库的 ＋、文件选择器或拖放打开单个社区 JSON；没有贴图时使用几何示意。
曲目音频默认跟随曲包的 `audio.ogg`（WebAudio 解码、播放速率与时间轴一致）；也可以在设置里用
文件选择器临时覆盖成 WAV/OGG/MP3，或关闭自动曲目音频改用 `performance.now()` 墙钟。

### 曲库导出

`scripts/export_library.py` 只读本机游戏数据，把四部分连接起来：

1. `reflecbeat.dll` 内的静态 MusicInfo 表（945 条，含曲名/曲师/难度等级/谱面与音频主干）；
2. 社区谱面语料（`<stem>_<b|m|h|s|w>.json`）；
3. `graphics_jacket2/<id>.ifs` 曲绘纹理；
4. `sound/2dx2`、`sound/2dx` 曲目音频与 `sound/sys_sd_rb6/sys_shot_*` 打击音。

输出在仓库外，曲包按社区惯例排布：

```
recollectbeat/
  charts/MBR-J-A-A-2019121100/community/  # 社区谱面语料
  skin/atlas.json  skin/atlas.png        # 原版 note/判定线 atlas
  library.json
  fumens/カラフルミニッツ/
    song.json  cover.png  audio.ogg
    notes_basic.json  notes_medium.json  notes_hard.json  notes_white_hard.json
  sfx/sys_shot_default1_just.ogg ...
```

当前数据版本得到 667 首（664 首命中静态表、620 首有原版曲名；另外 47 首回退到谱面文件名：44 首
旧曲在静态表里标题为空，3 首谱面主干不在表内）、2,315 张谱面、664 张曲绘、666 首 OGG 音频、
62 个打击音（14 套音色）。`5k61` 多出的 `_s`（SPECIAL）谱面也会被收进曲库。谱面/曲绘用硬链接
避免复制 800 MB 语料；音频逐首用 ffmpeg 转码（可用 `--audio-jobs` 控制并行度）。导出器默认写入
`~/.local/share/recollectbeat`，曲绘解码只使用临时缓存，不在数据根留下 `jackets/` 目录。开发服务器优先使用
`library.json`，缺失时直接扫描 `fumens/*/song.json`，并按白名单提供曲包内的封面、音频与谱面；
`charts` 路径就是曲包内的 `notes_*.json`。

### 页面链接与调试 API

- `?song=1k01&diff=h&t=30`：直接打开某首歌的 HARD 谱面并 seek 到 30 s。
- `?chart=path/to.json&mode=game`：打开任意谱面路径；`mode` 可取 `auto` / `game` / `preview`。
- `?settings=1`：启动时展开右下角设置面板（截图/排查用）。
- `?q=...&version=6&diffFilter=t4&sort=level`：给曲库预设搜索/筛选/排序；例如
  `?diffFilter=t4` 直接列出 219 张开关长条谱面。
- `window.__rbViewer`：`loadSong(id, diff)`、`timeline()`、`transport()`、`setSpeed()`、
  `setAbLoop(a,b)`、`audio()`、`setSfxSet()`、`events()`、`tick()`、`library()`、`songs()`、
  `validateCapture()`、`validateRouteCapture()` 等。`tick()` 可在无头 Chromium 里手动推进一帧
  （headless 会节流 rAF，浏览器测试用它验证打击音事件）。

## 部署（Cloudflare Pages）

站点是纯静态的：Pages 直接发文件，路径映射由 `viewer/deploy/_worker.js` 完成。它把本地开发
服务器（`serve.py`）的只读接口映射到静态文件，前端不需要区分本地与线上：

| 开发服务器 | Pages 上的文件 |
| --- | --- |
| `/api/library` | `api/library.json` |
| `/api/charts` | `api/charts.json` |
| `/api/chart?path=<rel>` | `fumens/<rel>` |
| `/library/cover/<dir>` | `fumens/<dir>/cover.png` |
| `/library/audio/<dir>.ogg` | `fumens/<dir>/audio.ogg` |
| `/library/sfx/<file>` | `sfx/<file>` |

构建时素材只从仓库外读取，不入库：

```sh
scripts/build.sh                      # 先生成 www/pkg/
python3 -I scripts/build_site.py      # 默认输出 $RB_DATA_DIR/.pages/site
```

`build_site.py` 在同卷时用硬链接把 `fumens/`、`sfx/`、`skin/` 接到输出目录，跨卷才复制；
索引里的 `source` 字段（本机绝对路径）会在发布前删除。没有原版数据时只构建前端骨架：

```sh
python3 -I scripts/build_site.py --skeleton   # 输出 viewer/dist/site
```

本地预览与首次部署：

```sh
cd "${RB_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat}/.pages/site"
npx wrangler@4 pages dev . --port 8790

npx wrangler@4 login
npx wrangler@4 pages project create recollectbeat --production-branch main
scripts/deploy_pages.sh
```

`deploy_pages.sh` 先跑 `build_site.py`，再 `wrangler pages deploy`。首次上传约 1.9 GiB；之后 Pages
按内容哈希增量上传，只传变化的文件。免费档限制：单文件 25 MiB、每个站点 20,000 个文件；当前曲库
4,500 个文件、最大 2.4 MiB。

更新曲库：重新导出 `library.json` 与 `fumens/`，重跑 `deploy_pages.sh`。输出目录不会自动删除旧文件；
要清掉不再引用的资源，换一个空目录重建再部署。

Pages 的 Range 支持不保证 206。当前播放器把音频整段读进 `AudioBuffer` 解码，不依赖 Range；如果以后
改成 `<audio>` 流式播放，先用 `Range: bytes=0-1023` 验证线上行为。

曲目、封面与音源的版权属于 KONAMI 及各素材作者。公开部署等于对外分发，请自行评估访问控制。

## 验证

### 合成谱面（不需要游戏数据）

```sh
cargo test
node tests/library.mjs
node tests/audio.mjs
node tests/skin.mjs
node tests/viewer.mjs
node tests/timeline.mjs
node tests/options.mjs
node tests/url.mjs
node tests/loop.mjs
node tests/transport.mjs
node tests/difficulty.mjs
node tests/cards.mjs
node tests/keyboard.mjs
node tests/files.mjs
node tests/library-view.mjs
node tests/audio-view.mjs
node tests/options-view.mjs
node tests/layout-view.mjs
node tests/file-input-view.mjs
node tests/playback-view.mjs
node tests/skin-view.mjs
node tests/playback-controls-view.mjs
node tests/visual-settings-view.mjs
node tests/architecture.mjs
node tests/browser.mjs
```

合成谱面 [tests/fixtures/synthetic.json](tests/fixtures/synthetic.json) 覆盖四种对象、双侧、顶部槽、
反弹、随机 lane、负 starttime 和 type 4。浏览器测试使用一个单曲测试曲库（1×1 曲绘，不依赖本机
游戏数据），核对：

- `tests/library.mjs` 使用注入式 fetch 验证曲库 API、文件列表回退、BPM 缓存、资源 URL 和难度
  可用/回退/循环规则，并检查 `main.js` 不重新拥有曲库端点，曲库模块保持无 DOM 依赖；
- `tests/audio.mjs` 使用 fake AudioContext 验证音频加载、播放时钟、偏移、旧请求淘汰、SFX 和
  `main.js` 的 WebAudio 状态边界；
- `tests/skin.mjs` 使用注入式 fetch 验证 atlas/UI 资源读取、缓存策略和 `/skin` URL 边界；
- `tests/viewer.mjs` 使用 fake wasm binding 验证 JSON 快照解析、可选导出回退和生成绑定边界；
- `tests/timeline.mjs` 验证谱面密度回退、时间与像素换算、预卷和末端 bin 边界；
- `tests/options.mjs` 验证播放选项的种子解析、模式回退、HI-SPEED 转换和快照回填；
- `tests/url.mjs` 验证 viewer 深链查询参数与歌曲历史 URL 的稳定契约；
- `tests/loop.mjs` 验证 A–B 循环的设置、重设、清除和边界归一规则；
- `tests/transport.mjs` 验证墙钟回退、音频时钟优先级和谱面边界动作；
- `tests/difficulty.mjs` 验证卡片和详情共用的难度族名与等级字形映射；
- `tests/cards.mjs` 验证曲库卡片的显示难度选择规则；
- `tests/keyboard.mjs` 验证快捷键映射、输入控件屏蔽和难度选择 payload；
- `tests/files.mjs` 验证拖放文件的音频扩展名、JSON 谱面和 Files payload 识别；
- `tests/library-view.mjs` 验证曲库视图的筛选归一、结果计数和曲库摘要投影；
- `tests/audio-view.mjs` 验证音频设置视图的 SFX 集合初始化、切换和缺失降级；
- `tests/options-view.mjs` 验证播放选项表单、快照回填、HI-SPEED/对面切换和种子重抽；
- `tests/layout-view.mjs` 验证设置遮罩、曲库/播放条抽屉和播放条高度变量；
- `tests/file-input-view.mjs` 验证文件选择器、拖放遮罩和音频/谱面回调分发；
- `tests/playback-view.mjs` 验证播放时间、时钟、错误摘要格式化、fps 投影和空态提示开关；
- `tests/skin-view.mjs` 验证皮肤 atlas 上传、状态投影和卡片选中态像素降级；
- `tests/playback-controls-view.mjs` 验证播放按钮、时间轴拖拽暂停/恢复、指针取消状态机和调速框回写；
- `tests/visual-settings-view.mjs` 验证对象缩放档位归一和多押特效互斥状态；
- `tests/architecture.mjs` 集中扫描页面与曲库、音频、皮肤、wasm、时间轴、选项、URL、循环、运输、详情和曲库视图模块的源码边界；

- 页面默认模式是 `auto`，双侧默认绘制；
- `/api/library` 返回曲包条目，封面 `/library/cover/<歌曲目录>` 可加载；
- 点击难度从 `fumens/<歌曲>/notes_hard.json` 加载，仍是 AutoPlay，480 个 bin 的密度时间轴非空；
- 曲包 `audio.ogg` 经 WebAudio 解码为 AudioBuffer（`audio().kind === "song"`），打击音 5 个 buffer
  可解码；手动 `tick()` 推进时间后 `sfxPlayed > 0`（headless 没有 rAF，故用 tick）；
- 播放条 DOM（播放/暂停、时间标签、点击时间轴中点 seek）与 A–B/调速调试 API；
- wasm 哈希与原生哈希 `0xf88b55bc149ec173` 完全一致；
- AutoPlay 下本侧 11 个、对面 9 个对象的头部全部 JUST，长条 tick/尾和开关长条点全部 KEEP，
  0 MISS，判定日志与 Game 模式不同。

### 原版街机逐帧对拍（run4 + run1a）

需要 RecollectBeat 本地 fixture（由原版采样导出，不入库）：

```sh
export RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures
cargo test -p rbviewer-core --test arcade -- --nocapture
cargo test -p rbviewer-core --test arcade_run1 -- --nocapture
node tests/browser.mjs
```

对拍数据：原版 60 Hz 限帧局 run4，曲目 `2l01_zankokunatenshi_b`（226 个对象），装载种子
`0x6b04d9dc`、`player_side=0`，共 32,862 条逐帧对象位置、5,446 个采样帧。网页端使用同一份谱面
JSON、同一 seed/侧，在 wasm 内运行同一个 `Playback` 比对：

| 检查                                            | 结果                                                                                                       |
| ----------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| 路线级（用采样器自带 `c0m`/`counter` 重建路线） | 25,767 精确 / 235 一步竞态 / 0 早一步 / 0 亚像素 / **0 无法解释**（26,002 条运动观测，精确率 99.10%）      |
| 等待阶段                                        | 6,860 / 6,860 条位于入场点                                                                                 |
| 同帧直接比较（未判定行）                        | 31,840 精确 / 442 晚一步 / 14 早一步 / 61 一像素 / 198 生成/判定/删除边缘 / 141 两像素内偏差，共 32,696 条 |
| 已判定行                                        | 166 条（原版这一局的判定/命中状态）；不参与同帧存在性检查，仍参与路线级位置检查                            |

路线级结果与本仓库原生的 `rbsim` `motion_real` 测试逐项相同；同帧比较的 141 条两像素
偏差来自原版自身少量计数器帧上出现 0 或 2 次对象步进（K74 记录 0 次 46 帧、2 次 5 帧），属于
渲染循环调度抖动，不是路线规则差异。模拟核心按契约 F17 固定每帧一步，不复刻这种抖动。详见
[docs/verification.md](docs/verification.md)。

run4 只有底部 tap/long/slide，没有顶部、链、反弹和随机 lane。为了不把结论建立在这张窄样本上，
另外用 **run1a**（未限帧，`5z01_chirno_h`，1,060 个对象：824 tap / 138 long / 98 slide，58 顶部、
312 链、504 反弹、850 随机 lane）做路线级对拍。该局未限帧，帧号不能直接比较，因此用采样器自己的
`c0m`/`counter` 和参考工具的 0–8 步滞后窗口、0.5px 浮点容差：

| 检查（未判定行，112,256 条） | 结果                                                                                      |
| ---------------------------- | ----------------------------------------------------------------------------------------- |
| 0 步（精确）                 | 97,096（94.9% of moving）                                                                 |
| 1 步滞后                     | 4,917（4.8%）                                                                             |
| 2 步滞后                     | 17                                                                                        |
| 等待位置（入场点）           | 9,950 / 9,950                                                                             |
| 路线改写变体                 | 276 条，来自 note 200 / 883（原版在出生后原地重建了这两个反弹对象的模板；触发条件未解出） |
| 无法解释                     | **0**                                                                                     |

已判定行 1,748 条不计入未判定播放（原版这一局的触摸命中与命中后弹回路线不在本工具范围内）。结论：
**未判定对象的路线/速度/等待/生成在 run4 + run1a 上都有解释，0 条无法解释**。同一次采样里的 468 张
反弹路线表有 467 张模板头点等于源对象的谱面目标点，证明模型的入场点规则是对的；276 条是两次原地
路线改写，不是入场点差异。命中后弹回与这两次改写仍未实现，见“已知边界”。

### 真实大谱面

```sh
RB_CHART_DIR=/home/.../community cargo test -p rbviewer-core --test playback
```

浏览器端性能基线使用 `tests/performance.mjs`；严格压力样本命令为 `RB_ANGLE=gl RB_BENCH_CHARTS=$HOME/.local/share/recollectbeat/fumens RB_BENCH_CHART='V2/notes_white_hard.json' RB_BENCH_START=49.37 RB_BENCH_CALLS=2000 node tests/performance.mjs`。它固定 Chromium GL 后端、谱面、起始时间和调用次数，输出暂停重复调用、真实逐逻辑帧播放、状态与 renderer diagnostics；本次本机对 2,200 对象压力谱面约 1.80k 帧/秒。该数值随浏览器、GPU、窗口尺寸和负载变化，不是硬件承诺。判定哈希 `0xba9a3f0622099772` 与原生 `rbviewer-hash` 相同。

## 目录

| 路径                                        | 内容                                                                                  |
| ------------------------------------------- | ------------------------------------------------------------------------------------- |
| `crates/rbviewer-core`                      | 平台无关的播放层：时间→步、场景提取、游戏/AutoPlay/预览模式、密度时间轴、街机采样比对 |
| `crates/rbviewer-web`                       | wasm-bindgen 入口、canvas surface、`timeline_json`                                  |
| `crates/rbrender`                          | 平台无关的 wgpu 渲染器与 WGSL（web 与 Android 共用，只换 surface）                  |
| `www/`                                      | 前端：曲库、播放条、设置面板、HUD、WebAudio 时钟、曲包服务                            |
| `scripts/`                                  | `build.sh`、`dev.sh`、只读开发服务器                                                  |
| `scripts/export_skin.py`                    | 从本机原版 IFS 导出 note/判定线 atlas 到仓库外                                        |
| `scripts/export_library.py`                 | 连接静态曲表、谱面、曲绘、原版音频与打击音，导出 `fumens/` 曲包到仓库外               |
| `scripts/arcade_ifs.py`                     | 两个导出脚本共用的只读 IFS 纹理解码                                                   |
| `crates/rbviewer-core/tests/arcade_run1.rs` | run1a 的路线级覆盖（滑/顶部/链/反弹/随机 lane）                                       |
| `tests/fixtures/synthetic.json`             | 自制测试谱面（不是游戏数据）                                                          |
| `tests/browser.mjs`                         | 无 npm 依赖的 CDP 端到端测试（含测试曲库）                                            |
| `tests/performance.mjs`                     | 无 npm 依赖的 CDP 性能基线与 renderer diagnostics                                    |
| `docs/verification.md`                      | 原版对拍方法与结果                                                                    |
| `docs/reuse.md`                             | 与正式 Android 工程的复用边界                                                         |

## 已知边界

- **贴图与曲绘**：原版 atlas / 曲绘由本机游戏数据导出到仓库外；仓库不含原版贴图/音频/字体/曲绘。
  曲库元数据来自本机 `reflecbeat.dll` 静态表；47 首旧曲标题为空，使用谱面文件名回退。没有导出
  时自动回到几何示意/文件列表。
- **路线改写**：原版会在两种尚未解出触发条件的情况下原地重建对象的路线模板（头点改成当前像素，
  摆动点重算）。run1a 里命中该情况的是 note 200 / 883，共 276 条观测，已单独归类；普通反弹对象
  的模板头点等于源对象目标点（468 张表里 467 张）。
- **命中后弹回**：原版被判定对象会改写路线弹回；模拟核心直接移除判定对象，不实现弹回。run1a 的
  1,748 条已判定行因此不参与未判定播放的路线统计。
- **type 4 开关长条**：判定只有单源描述，原版实测里没有样本；贴图已能显示，机制未与原版对拍。
- **AutoPlay 对拍**：本工具的 AutoPlay 是共享核心的独立实现（到达帧 JUST、长条/开关长条 KEEP），
  不与原版街机内部的 EDX=1 自动判定路径逐事件对拍；两者用途不同。
- **打击音色**：默认使用原版 `default1` 套；原版实际音色可能随歌曲/玩家设置变化，映射尚未解出。
  长按期间只播放头部/尾部/开关点，不实现 `long_loop` 的连续循环；对面命中使用 `_rival` 单音。
- Web 端走 WebGL2；正式 Android 工程的 wgpu 后端会是 Vulkan/GLES，渲染器代码可按 surface 替换。
- 真机时序、输入延迟、音频设备延迟和 Android 性能不在本工具的验证范围内。

参考 [jubeat-chart-viewer](https://github.com/Thregren/jubeat-chart-viewer)（MIT）的静态 Web、曲库
浏览、音频时钟与端到端测试思路；本仓库没有复制其代码。
