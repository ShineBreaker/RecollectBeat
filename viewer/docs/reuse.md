# 与正式 Android 工程的复用边界

> 最后核对：2026-11-24。

viewer 不是正式游戏，唯一的目的是把正式游戏的**核心技术路线**提前放到浏览器里验证。下面的表说明
哪些代码会原样复用、哪些是 Web 专用胶水。

## 1. 分层

| 层 | viewer | 正式 Android 工程 | 复用方式 |
|---|---|---|---|
| 谱面格式/校验 | `crates/rbchart` | 同一 crate | 路径依赖/同 workspace，原样 |
| 装载、路线、判定、计分 | `crates/rbsim` | 同一 crate | 路径依赖/同 workspace，原样 |
| 播放光标、场景提取、布局变换、街机比对 | `rbviewer-core` | 同层 | 原样（不依赖 wasm/设备） |
| 渲染 | `rbrender` 的 wgpu 30.0.2 + WGSL（`rbviewer-web` 只做 canvas surface） | 同一个 `rbrender`，Vulkan/GLES surface | 管线、着色器、实例格式、768×1360 变换原样；surface 创建替换 |
| 皮肤/贴图 | `scripts/export_skin.py` + atlas/roles + wgpu 纹理绑定 | 同一 atlas/manifest 格式，Vulkan/GLES 纹理 | 导出脚本、atlas 格式、角色映射、采样管线原样；资源由正式工程自行导出/打包 |
| 时间 | 浏览器 WebAudio 时钟 / `performance.now()` | AAudio 锚点 + `AChoreographer`，音频为权威时钟 | `rbtime::ClockModel` 已实现（锚点→谱面时间，平滑/重定基），壳只喂锚点与 monotonic 时刻 |
| 音频 | WebAudio `AudioBuffer` 播放、`AudioContext.currentTime` | 解码、混音、AAudio 输出 | `rbaudio`：`decode_file`/`Mixer`/`Output`（DAC 锚点）；打击音按 `rbsim` 判定日志触发 |
| 输入 | 无（播放验证） | 触摸硬件时间戳 → `PointerEvent` → 应生效的逻辑步 → 每步触点集 | `rbviewer-core::PointerTracker` 已实现，`Playback::advance_to_with_input` 原样复用；壳只负责取时间戳与像素→逻辑坐标（`layout::playfield_to_logical`） |
| UI | DOM（曲库、播放条、设置面板） | 原生/自绘 UI | 不复用 |
| 曲包/音频导出 | `scripts/export_library.py` + 本机静态曲表/IFS/2DX | 正式工程自带选曲层与资源包 | `~/.local/share/recollectbeat/{library.json,fumens/,sfx/}` 与 `rbchart::SongManifest` 共享；导出数据只作本机预览 |
| 开发服务器 | `scripts/serve.py` | 无 | 不复用 |

`rbviewer-core` 的约束是“不读墙钟、不碰设备、不依赖平台库”；这正是正式工程要求的模拟核心形态。
时间轴由 JS 传入，核心只做 `time -> logic step -> scene`，因此 60/120/165 Hz、丢帧、暂停、拖动都不会
改变判定结果。浏览器测试用同一份合成谱面在 60/90/120/144/165 Hz 采样下得到同一哈希（`cargo test`）。

高于 60 Hz 的屏幕上同一个逻辑步会占两三帧（165 Hz 按 2/3/3 交替），运动对象在这种分配下出现
肉眼可见的抖动。场景提取为此做**纯渲染层的步内插值**：`Playback::step_fraction` 给出光标在当前
逻辑步内的小数位置，场景把对象头外推到 `x_f + v·frac`（首个移动步按 0x1015b3f0 的双重积分预测
2v），hold 锁定段尾部刚性跟随头部、收缩段按连续 c0 的逐段线性比例移动，生长中的尾部按实测锚在
生长原点不动；switch 链条用连续浮点重算（放弃逐分量整数截断）。判定、输入、事件全部留在整数步
上；精确落在步边界的时间（对拍、测试、逐帧核对）小数部分为零，画面退回到原版的整数像素，
`exact_step_times_keep_the_arcade_integer_positions` 与两条街机对拍钉死这条性质。

## 2. 渲染复用

Web 端为了兼容性使用 wgpu 的 **WebGL2** 后端；Android 端使用 wgpu 的 **Vulkan/GLES** 后端。两者共享：

- `shader.wgsl`：实例化四边形；实心圆角矩形（lane/边界/回退对象）和 atlas 纹理 quad 共用一次
  draw call；
- `Instance`（center/half/color/radius/uv/flags，64 字节）与顶点布局；
- `layout::view_transform` / `playfield_rect`：768×1360 的等比缩放、letterbox 与 scissor；
- 颜色空间处理（sRGB surface 时把 sRGB 颜色转线性，并按 surface 选择 sRGB/线性 atlas 格式）；
- 皮肤 atlas：`gmobject.ifs` / `gmparts.ifs` 的原版 note、判定线贴图由 `scripts/export_skin.py`
  解出，按角色（`tap_local`、`long_head_top_opponent`、`judge_line_local` 等）映射；资源目录在
  仓库外。

需要替换的只有：canvas/window surface 的创建、尺寸来源、帧呈现循环，以及正式工程的皮肤导出/打包。
判定线与槽位的规则几何不变；贴图只决定表现。

## 3. 本工具验证了什么

- `rbchart` + `rbsim` 能被编译到 `wasm32-unknown-unknown`，并在浏览器里装载真实 2,200 对象谱面；
- 同一个核心在原生与 wasm 上产生相同判定哈希（合成谱面、真实大谱面各一组）；
- wgpu + WGSL 在 WebGL2 上可用，渲染管线/实例格式可移植；
- 时间由外部时钟驱动时，60/90/120/144/165 Hz 采样得到同一状态；
- AutoPlay 模式在核心内把双侧全部对象判为 JUST、长条/开关长条全 KEEP，浏览器与原生共用同一份
  判定实现；网页端默认使用 AutoPlay，正式游戏的练习/演示模式可以直接复用 `Sim::new_autoplay`；
- 网页端未判定对象的运动与原版 run4 + run1a 采样在路线级上 0 条无法解释；run1a 覆盖滑、顶部、
  链、反弹和随机 lane；
- 全量曲库可以从本机静态曲表、社区谱面、`graphics_jacket2`、原版 `.2dx` 与 `sys_shot_*` 连接成
  `~/.local/share/recollectbeat/fumens/<歌曲>/{song.json, cover.png, audio.ogg, notes_<难度>.json}`，并把
  `library.json` 与 `sfx/` 放在同一数据根（667 首 / 2,315 张 / 664 张曲绘 / 666 首音频 / 62 个打击音）；
  这是正式游戏导入器要读的同一格式，`rbchart::SongManifest` 已提供解析与路径校验；
- 原版 note / 判定线贴图可以从本机 IFS 解出并加载，贴图管线与正式工程皮肤层同形；
- 曲目音频经 WebAudio `AudioBuffer` 播放，谱面时间由 `AudioContext.currentTime` 推导；打击音按
  `rbsim` 判定日志增量触发，headless 下可用 `tick()` 验证；
- 播放条的密度时间轴由 `Playback::note_density` 生成，与渲染/判定使用同一份 runtime 表；拖动
  seek、A–B 循环与调速不改变判定日志；
- HI-SPEED（流速）几何管线：`rbsim::Geo` 把对方半场作为刚性整体后移 `round(822·(k−1))` px，
  本地半场线系固定、入场线跟随对侧判定线内缩 72 px，runway 恰好 ×k 而时间轴不变；
  `Runtime::build_with_speed` / `Options::hi_speed` / `Scene.geo` / wasm
  `set_options` 第 5 参是同一条链，wasm 与原生判定哈希在 k=2 下一致。正式游戏可直接复用该模型
  做流速设置。

## 4. 本工具不验证什么

- Android 真机的呈现延迟、触摸上报时间戳、AAudio 时钟抖动/重启；
- 音频与谱面的**设备级**同步：Web 端用 WebAudio 解码/时钟验证了流程，但没有 Android 音频设备
  延迟、AAudio 时钟漂移与真机输出延迟的数据；
- 原版每首歌实际使用的打击音色（默认 `default1`；`_rival` 已用于对面，`long_loop` 连续循环未实现）；
- 全场逐像素还原。普通 hold 的整数头尾在 run4 第 110 号的 168 次运动采样均吻合；其他路线与漏击采样范围见 [长条渲染](hold-rendering.md)。
- 对手 Just Reflec 的随机决策和链继承。run1a 第 200、883 号的改线运动已用 278 个原机样本复核。
- HI-SPEED 的原版依据：流速缩放模型是 viewer 扩展，没有任何原版采样背书（原版只有一个 `hi_speed=1`
  几何）；与原版的唯一对应关系是"流速提升时对方判定线后移"这条行为描述；
- AutoPlay 与原版街机自身 AutoPlay（stage+0x5c=1，EDX=1 判定路径）的逐事件对拍；本工具的
  AutoPlay 是共享核心的独立实现，不宣称与原版同一套调度；
- 曲库元数据/曲绘的版权与完整性：它们只从本机原版数据导出到仓库外，供预览使用；正式 Android
  工程必须使用自己的选曲层与授权资源，不把这条导出链路当作产品数据源；
- 命中后弹回路线（模拟核心移除判定对象）和 type 4 的实测机制；
- 输入判定与计分的完整街机对拍。网页 Game 模式从画布接收鼠标与多点触摸，和 Android 共用 `PointerTracker`；自动播放和纯预览独立于本地触摸；
- 多指幽灵点（用户已决定不模拟）。

这些留给正式工程的 M5/M6 和真机验收。
