# 与正式 Android 工程的复用边界

viewer 不是正式游戏，唯一的目的是把正式游戏的**核心技术路线**提前放到浏览器里验证。下面的表说明
哪些代码会原样复用、哪些是 Web 专用胶水。

## 1. 分层

| 层 | viewer | 正式 Android 工程 | 复用方式 |
|---|---|---|---|
| 谱面格式/校验 | `crates/rbchart` | 同一 crate | 路径依赖/同 workspace，原样 |
| 装载、路线、判定、计分 | `crates/rbsim` | 同一 crate | 路径依赖/同 workspace，原样 |
| 播放光标、场景提取、布局变换 | `rbviewer-core` | 同层 | 原样（不依赖 wasm/设备） |
| 渲染 | `rbrender` 的 wgpu 30.0.2 + WGSL（`rbviewer-web` 只做 canvas surface） | 同一个 `rbrender`，Vulkan/GLES surface | 管线、着色器、实例格式、768×1360 变换原样；surface 创建替换 |
| 皮肤/贴图 | `SkinCatalog`（`/skin/*` 导入覆盖 + 内置 SVG 图集） | 同一 atlas/manifest 格式，Vulkan/GLES 纹理 | atlas 格式、角色映射、采样管线原样；素材由玩家导入或用内置自绘图集 |
| 时间 | 浏览器 WebAudio 时钟 / `performance.now` | AAudio 锚点 + `AChoreographer`，音频为权威时钟 | `rbtime::ClockModel` 已实现（锚点→谱面时间，平滑/重定基），壳只喂锚点与 monotonic 时刻 |
| 音频 | WebAudio `AudioBuffer` 播放、`AudioContext.currentTime` | 解码、混音、AAudio 输出 | `rbaudio`：`decode_file`/`Mixer`/`Output`（DAC 锚点）；打击音按 `rbsim` 判定日志触发 |
| 输入 | 鼠标/多点触摸（Game 模式） | 触摸硬件时间戳 → `PointerEvent` → 应生效的逻辑步 → 每步触点集 | `rbviewer-core::PointerTracker` 已实现，`Playback::advance_to_with_input` 原样复用；壳只负责取时间戳与像素→逻辑坐标（`PlayfieldProjection::pixel_to_logical`，2D Letterbox 与 `layout::playfield_to_logical` 等价，倾斜轨道下为 3D 逆投影） |
| UI | DOM（曲库、播放条、设置面板） | 原生/自绘 UI | 不复用 |
| 曲包导入 | `viewer/www/importer.mjs` + IndexedDB | `SongLibrary.kt`（SAF/ZIP） | 同一 `song.json` 包契约（见 `docs/assets.md` §2.1）；两端均为本机导入不上传 |
| 开发服务器 | `scripts/serve.py` | 无 | 不复用；只服务用户自备的本地数据根（可选） |

`rbviewer-core` 的约束是“不读墙钟、不碰设备、不依赖平台库”；这正是正式工程要求的模拟核心形态。
时间轴由 JS 传入，核心只做 `time -> logic step -> scene`，因此 60/120/165 Hz、丢帧、暂停、拖动都不会
改变判定结果。浏览器测试用同一份合成谱面在 60/90/120/144/165 Hz 采样下得到同一哈希（`cargo test`）。

高于 60 Hz 的屏幕上同一个逻辑步会占两三帧（165 Hz 按 2/3/3 交替）。场景提取为此做**纯渲染层的
步内插值**：`Playback::step_fraction` 给出光标在当前逻辑步内的小数位置，场景把对象位置按速度
外推到步内分数处，生长中的尾部连续衔接。判定、输入、事件全部留在整数步上；精确落在步边界的
时间（测试、逐帧核对）小数部分为零，画面退回整数步位置。

## 2. 渲染复用

Web 端为了兼容性使用 wgpu 的 **WebGL2** 后端；Android 端使用 wgpu 的 **Vulkan/GLES** 后端。两者共享：

- `shader.wgsl`：实例化四边形；实心圆角矩形（lane/边界/回退对象）和 atlas 纹理 quad 共用一次
 draw call；
- `Instance`（center/half/color/radius/uv/flags，64 字节）与顶点布局；
- `layout::view_transform` / `playfield_rect`：768×1360 的等比缩放、letterbox 与 scissor；
- 颜色空间处理（sRGB surface 时把 sRGB 颜色转线性，并按 surface 选择 sRGB/线性 atlas 格式）；
- 皮肤 atlas：按角色（`tap_local`、`long_head_top_opponent`、`judge_line_local` 等）映射的
 `atlas.json` + `atlas.png` 同形契约；资源由玩家导入或用内置自绘图集，几何只决定表现。

需要替换的只有：canvas/window surface 的创建、尺寸来源、帧呈现循环，以及皮肤资源的来源
（导入或内置）。判定线与槽位的规则几何不变；贴图只决定表现。

## 3. 已验证的行为

- `rbchart` + `rbsim` 能被编译到 `wasm32-unknown-unknown`，并在浏览器里装载大对象数谱面；
- 同一个核心在原生与 wasm 上产生相同判定哈希（合成谱面）；
- wgpu + WGSL 在 WebGL2 上可用，渲染管线/实例格式可移植；
- 时间由外部时钟驱动时，60/90/120/144/165 Hz 采样得到同一状态；
- AutoPlay 模式在核心内把双侧全部对象判为 JUST、长条/开关长条全 KEEP，浏览器与原生共用同一份
 判定实现；网页端默认 AutoPlay，正式游戏的练习/演示模式可以直接复用 `Sim::new_autoplay`；
- 曲包契约（`song.json` + 谱面 JSON + 可选音频/封面）由两端导入器共同消费，
 `rbchart::SongManifest` 提供解析与路径校验；
- 曲目音频经 WebAudio `AudioBuffer` 播放，谱面时间由 `AudioContext.currentTime` 推导；打击音按
 `rbsim` 判定日志增量触发，headless 下可用 `tick` 验证；
- 播放条的密度时间轴由 `Playback::note_density` 生成，与渲染/判定使用同一份 runtime 表；拖动
 seek、A–B 循环与调速不改变判定日志；
- HI-SPEED（流速）几何管线：`rbsim::Geo` 按整数档位计算流速偏移，对方半场线系、上下边框与
 MISS 通过线随之移动；`Runtime::build_with_speed` / `Options::hi_speed` / `Scene.geo` / wasm
 `set_options` 是同一条链，wasm 与原生判定哈希在 ×2.0 下一致。正式游戏可直接复用该
 模型做流速设置。

## 4. 尚未验证

- Android 真机的呈现延迟、触摸上报时间戳、AAudio 时钟抖动/重启；
- 音频与谱面的**设备级**同步延迟数据；
- 对手 Just Reflec 的随机决策与链继承细节；
- 多指幽灵点（不模拟）。
