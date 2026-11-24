# RecollectBeat Viewer

网页端谱面播放验证器。它不是要替代正式游戏，而是把正式游戏计划使用的 **Rust 核心 + wgpu 渲染**
路线先在浏览器里跑通，并用原版街机的实测数据逐帧对拍，尽量在正式工程开始前暴露问题。

- 谱面解析、校验、装载、对象路线、等待/生成/消失、60 Hz 步进：直接复用 RecollectBeat 仓库的
  `rbchart` 与 `rbsim`（Cargo 路径依赖），没有重写。
- 渲染：wgpu 30.0.2，Web 端使用 WebGL2 后端；同一套 WGSL、实例化四边形管线和 768×1360 规则几何
  可以原样搬到 Android 的 Vulkan/GLES surface。
- 贴图：默认几何示意；可选加载由 `scripts/export_skin.py` 从本机原版 `gmobject.ifs` / `gmparts.ifs`
  导出的 note / 判定线 atlas。导出目录在仓库外，仓库不含任何原版素材。
- 时间：浏览器只提供“当前播放时间”（墙钟或 `audio.currentTime`）；核心把时间换算为逻辑步，
  不读刷新率、不数渲染帧。换 60/120/165 Hz 只改变采样次数，不改变判定日志。

详细的一致性验证见 [docs/verification.md](docs/verification.md)，复用边界见
[docs/reuse.md](docs/reuse.md)。

## 快速开始

依赖：Rust（带 `wasm32-unknown-unknown` 标准库）、Node 26（浏览器测试）、Python 3、Chromium。

```sh
# 一次性安装与 wasm-bindgen 0.2.130 匹配的 CLI
cargo install wasm-bindgen-cli --version 0.2.130 --locked

scripts/build.sh                 # 生成 www/pkg/
scripts/dev.sh                   # 构建并启动 http://127.0.0.1:8787/

# 可选：从本机原版数据导出贴图（只写仓库外）
python3 -I scripts/export_skin.py
RB_SKIN_DIR=~/.local/share/recollectbeat/viewer-skin scripts/dev.sh
```

`scripts/dev.sh` 会从 `${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat/charts/MBR-J-A-A-2019121100/community`
读取开发曲库，也会自动使用默认位置
`${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat/viewer-skin` 的贴图（如果已导出）。也可以显式指定：

```sh
RB_CHART_DIR=/path/to/community PORT=8787 scripts/dev.sh
```

没有曲库时仍可用左侧按钮或拖放打开单个社区 JSON。音频是可选的 WAV/OGG/MP3；加载后谱面时间跟随
`audio.currentTime`，不加载则用 `performance.now()`。原版 `.2dx` 不在此工具内解码。

## 验证

### 合成谱面（不需要游戏数据）

```sh
cargo test
node tests/browser.mjs
```

合成谱面 [tests/fixtures/synthetic.json](tests/fixtures/synthetic.json) 覆盖四种对象、双侧、顶部槽、
反弹、随机 lane、负 starttime 和 type 4；浏览器测试会核对 wasm 哈希与原生哈希
`0xb5c7b505f69a83b6` 完全一致。

### 原版街机逐帧对拍（run4 + run1a）

需要 RecollectBeat 本地 fixture（由原版采样导出，不入库）：

```sh
export RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures
cargo test -p rbviewer-core --test arcade -- --nocapture
node tests/browser.mjs
```

对拍数据：原版 60 Hz 限帧局 run4，曲目 `2l01_zankokunatenshi_b`（226 个对象），装载种子
`0x6b04d9dc`、`player_side=0`，共 32,862 条逐帧对象位置、5,446 个采样帧。网页端使用同一份谱面
JSON、同一 seed/侧，在 wasm 内运行同一个 `Playback` 比对：

| 检查 | 结果 |
|---|---|
| 路线级（用采样器自带 `c0m`/`counter` 重建路线） | 25,767 精确 / 235 一步竞态 / 0 早一步 / 0 亚像素 / **0 无法解释**（26,002 条运动观测，精确率 99.10%） |
| 等待阶段 | 6,860 / 6,860 条位于入场点 |
| 同帧直接比较（未判定行） | 31,840 精确 / 442 晚一步 / 14 早一步 / 61 一像素 / 198 生成/判定/删除边缘 / 141 两像素内偏差，共 32,696 条 |
| 已判定行 | 166 条（原版这一局的判定/命中状态）；不参与同帧存在性检查，仍参与路线级位置检查 |

路线级结果与 RecollectBeat 仓库的原生 `rbsim` `motion_real` 测试逐项相同；同帧比较的 141 条两像素
偏差来自原版自身少量计数器帧上出现 0 或 2 次对象步进（K74 记录 0 次 46 帧、2 次 5 帧），属于
渲染循环调度抖动，不是路线规则差异。模拟核心按契约 F17 固定每帧一步，不复刻这种抖动。详见
[docs/verification.md](docs/verification.md)。

run4 只有底部 tap/long/slide，没有顶部、链、反弹和随机 lane。为了不把结论建立在这张窄样本上，
另外用 **run1a**（未限帧，`5z01_chirno_h`，1,060 个对象：824 tap / 138 long / 98 slide，58 顶部、
312 链、504 反弹、850 随机 lane）做路线级对拍。该局未限帧，帧号不能直接比较，因此用采样器自己的
`c0m`/`counter` 和参考工具的 0–8 步滞后窗口、0.5px 浮点容差：

| 检查（未判定行，112,256 条） | 结果 |
|---|---|
| 0 步（精确） | 97,096（94.9% of moving） |
| 1 步滞后 | 4,917（4.8%） |
| 2 步滞后 | 17 |
| 等待位置（入场点） | 9,950 / 9,950 |
| 反弹入场点近似 | 276 条，来自 note 200 / 883（原版用源对象命中位置，模型用目标点，K77 实测入场差 ≤24.8px） |
| 无法解释 | **0** |

已判定行 1,748 条不计入未判定播放（原版这一局的触摸命中与命中后弹回路线不在本工具范围内）。结论：
**未判定对象的路线/速度/等待/生成在 run4 + run1a 上都有解释，0 条无法解释**；反弹入场点和命中后
弹回不是逐像素一致，见“已知边界”。

### 真实大谱面

```sh
RB_CHART_DIR=/home/.../community cargo test -p rbviewer-core --test playback
```

浏览器端还实测了 2,200 对象的 `4t96_v2_w.json`：载入约 0.3 s、整曲跑完约 0.13 s，判定哈希
`0xd8e04be39c4669aa` 与原生 `rbviewer-hash` 相同。

## 目录

| 路径 | 内容 |
|---|---|
| `crates/rbviewer-core` | 平台无关的播放层：时间→步、场景提取、游戏/预览模式、街机采样比对 |
| `crates/rbviewer-web` | wasm-bindgen 入口、wgpu 渲染器、WGSL |
| `www/` | 前端：谱面加载、播放控制、HUD、音频时钟、开发曲库 |
| `scripts/` | `build.sh`、`dev.sh`、只读开发服务器 |
| `scripts/export_skin.py` | 从本机原版 IFS 导出 note/判定线 atlas 到仓库外 |
| `crates/rbviewer-core/tests/arcade_run1.rs` | run1a 的路线级覆盖（滑/顶部/链/反弹/随机 lane） |
| `tests/fixtures/synthetic.json` | 自制测试谱面（不是游戏数据） |
| `tests/browser.mjs` | 无 npm 依赖的 CDP 端到端测试 |
| `docs/verification.md` | 原版对拍方法与结果 |
| `docs/reuse.md` | 与正式 Android 工程的复用边界 |

## 已知边界

- **贴图**：原版 atlas 由本机游戏数据导出到仓库外；仓库不含原版贴图/音频/字体。没有导出时自动
  回到规则几何示意。贴图加载器与 atlas 格式本身是正式工程皮肤层的原型。
- **反弹入场点**：原版反射对象从源对象**命中位置**入场；本模型用源对象的谱面目标点。K77 实测入场
  差最大 24.8px，run1a 中 2 个 note（200/883）的 276 条观测因此整条路线有偏移，已单独归类。
- **命中后弹回**：原版被判定对象会改写路线弹回；模拟核心直接移除判定对象，不实现弹回。run1a 的
  1,748 条已判定行因此不参与未判定播放的路线统计。
- **type 4 开关长条**：判定只有单源描述，原版实测里没有样本；贴图已能显示，但机制未与原版对拍。
- 没有输入与判定 UI；Game 模式以“无本地触摸 + 对面准时命中”运行，用来验证对象生命周期与运动。
- Web 端走 WebGL2；正式 Android 工程的 wgpu 后端会是 Vulkan/GLES，渲染器代码可按 surface 替换。
- 真机时序、输入延迟、音频同步和 Android 性能不在本工具的验证范围内。

参考 [jubeat-chart-viewer](https://github.com/Thregren/jubeat-chart-viewer)（MIT）的静态 Web、音频时钟
与端到端测试思路；本仓库没有复制其代码。
