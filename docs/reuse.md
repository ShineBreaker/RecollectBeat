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
| 皮肤/贴图 | `scripts/export_skin.py` + atlas/roles + wgpu 纹理绑定 | 同一 atlas/manifest 格式，Vulkan/GLES 纹理 | 导出脚本、atlas 格式、角色映射、采样管线原样；资源由正式工程自行导出/打包 |
| 时间 | 浏览器 `performance.now()` / `audio.currentTime` | AAudio + `AChoreographer`，音频为权威时钟 | 只复用接口形状：调用方给时间，核心换算步 |
| 输入 | 无（播放验证） | 触摸事件时间戳 → 逻辑步 | 待正式工程实现 |
| UI | DOM | 原生/自绘 UI | 不复用 |
| 开发服务器 | `scripts/serve.py` | 无 | 不复用 |

`rbviewer-core` 的约束是“不读墙钟、不碰设备、不依赖平台库”；这正是正式工程要求的模拟核心形态。
时间轴由 JS 传入，核心只做 `time -> logic step -> scene`，因此 60/120/165 Hz、丢帧、暂停、拖动都不会
改变判定结果。浏览器测试用同一份合成谱面在 60/90/120/144/165 Hz 采样下得到同一哈希（`cargo test`）。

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
- 网页端未判定对象的运动与原版 run4 + run1a 采样在路线级上 0 条无法解释；run1a 覆盖滑、顶部、
  链、反弹和随机 lane；
- 原版 note / 判定线贴图可以从本机 IFS 解出并加载，贴图管线与正式工程皮肤层同形。

## 4. 本工具不验证什么

- Android 真机的呈现延迟、触摸上报时间戳、AAudio 时钟抖动/重启；
- 音频与谱面的实际同步（Web 端只用外部音频文件做时钟演示，不解析 `.2dx`）；
- 原版皮肤/贴图/布局的**像素级**还原：长条 body 长度是 viewer 估计值，slide 复用 normal note 贴图，
  没有做逐帧绘制矩形比对；
- 反弹入场点的精确命中位置（源对象命中位置 vs 谱面目标点，25px 级近似）；
- 命中后弹回路线（模拟核心移除判定对象）和 type 4 的实测机制；
- 输入判定与计分的完整对拍（本工具不注入本地触摸；原生 `rbsim` 已有独立的注入回放测试）；
- 多指幽灵点（用户已决定不模拟）。

这些留给正式工程的 M5/M6 和真机验收。
