# 与正式 Android 工程的复用边界

> 最后核对：2026-11-24。

本仓库不是正式游戏，唯一的目的是把正式游戏的**核心技术路线**提前放到浏览器里验证。下面的表说明
哪些代码会原样复用、哪些是 Web 专用胶水。

## 1. 分层

| 层 | 本仓库 | 正式 Android 工程 | 复用方式 |
|---|---|---|---|
| 谱面格式/校验 | `../RecollectBeat/crates/rbchart` | 同一 crate | 路径依赖/同 workspace，原样 |
| 装载、路线、判定、计分 | `../RecollectBeat/crates/rbsim` | 同一 crate | 路径依赖/同 workspace，原样 |
| 播放光标、场景提取、布局变换、街机比对 | `rbviewer-core` | 同层 | 原样（不依赖 wasm/设备） |
| 渲染 | `rbviewer-web` 的 wgpu 30.0.2 + WGSL | 同一套管线，Vulkan/GLES surface | 管线、着色器、实例格式、768×1360 变换原样；surface 创建替换 |
| 时间 | 浏览器 `performance.now()` / `audio.currentTime` | AAudio + `AChoreographer`，音频为权威时钟 | 只复用接口形状：调用方给时间，核心换算步 |
| 输入 | 无（播放验证） | 触摸事件时间戳 → 逻辑步 | 待正式工程实现 |
| UI | DOM | 原生/自绘 UI | 不复用 |
| 开发服务器 | `scripts/serve.py` | 无 | 不复用 |

`rbviewer-core` 的约束是“不读墙钟、不碰设备、不依赖平台库”；这正是正式工程要求的模拟核心形态。
时间轴由 JS 传入，核心只做 `time -> logic step -> scene`，因此 60/120/165 Hz、丢帧、暂停、拖动都不会
改变判定结果。浏览器测试用同一份合成谱面在 60/90/120/144/165 Hz 采样下得到同一哈希（`cargo test`）。

## 2. 渲染复用

Web 端为了兼容性使用 wgpu 的 **WebGL2** 后端；Android 端使用 wgpu 的 **Vulkan/GLES** 后端。两者共享：

- `shader.wgsl`：实例化四边形 + 圆角矩形 SDF，一次 draw call 画完背景、lane、判定线、对象；
- `Instance`（center/half/color/radius，48 字节）与顶点布局；
- `layout::view_transform` / `playfield_rect`：768×1360 的等比缩放、letterbox 与 scissor；
- 颜色空间处理（sRGB surface 时把 sRGB 颜色转线性）。

需要替换的只有：canvas/window surface 的创建、尺寸来源、帧呈现循环。正式工程的皮肤层以后会把
这些几何替换成贴图/图集，但判定线与槽位的规则几何不变。

## 3. 本工具验证了什么

- `rbchart` + `rbsim` 能被编译到 `wasm32-unknown-unknown`，并在浏览器里装载真实 2,200 对象谱面；
- 同一个核心在原生与 wasm 上产生相同判定哈希（合成谱面、真实大谱面各一组）；
- wgpu + WGSL 在 WebGL2 上可用，渲染管线/实例格式可移植；
- 时间由外部时钟驱动时，60/90/120/144/165 Hz 采样得到同一状态；
- 网页端对象运动与原版街机 run4 采样在路线级上逐项一致（0 条无法解释），见
  [verification.md](verification.md)。

## 4. 本工具不验证什么

- Android 真机的呈现延迟、触摸上报时间戳、AAudio 时钟抖动/重启；
- 音频与谱面的实际同步（Web 端只用外部音频文件做时钟演示，不解析 `.2dx`）；
- 原版皮肤/贴图/布局的像素级还原；
- 输入判定与计分的完整对拍（本工具不注入本地触摸；原生 `rbsim` 已有独立的注入回放测试）；
- 多指幽灵点（用户已决定不模拟）。

这些留给正式工程的 M5/M6 和真机验收。
