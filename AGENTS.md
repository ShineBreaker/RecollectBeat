# AGENTS.md — RecollectBeat Viewer

## 概述

REFLEC BEAT 悠久のリフレシア 的网页端谱面播放验证器。正式游戏的计划栈是 Rust + wgpu；本仓库用
同一份 `rbchart` / `rbsim` 核心和同一套 wgpu 渲染管线，在浏览器里先验证谱面解析、装载、对象运动、
60 Hz 步进与帧率无关性，并与原版街机采样逐帧对拍。

## 依赖边界

- `rbchart`、`rbsim` 通过 `../RecollectBeat/crates/...` 路径依赖引用。核心变更应在主仓库完成并跑
  主仓库测试；本仓库不复制它们的实现。
- 仓库不得出现原版贴图/音频/字体/反编译产物，也不得出现参考项目 `rbsimulator` 的代码。
- 原版采样与真实谱面语料一律通过环境变量指向本机目录（`RB_FIXTURE_DIR`、`RB_CHART_DIR`）；没有
  数据时测试跳过。`tests/fixtures/synthetic.json` 是自制数据。
- 原版贴图由 `scripts/export_skin.py` 从本机 `gmobject.ifs` / `gmparts.ifs` 导出到仓库外
  （默认 `~/.local/share/recollectbeat/viewer-skin`，或 `RB_SKIN_DIR`）；仓库只保留加载器和映射。
- 不执行 `sudo`；不做 `rm -rf` / `git clean -fd` / `git checkout HEAD -- .` 这类全量破坏操作。

## 构建与测试

```sh
cargo fmt --all --check
cargo clippy -p rbviewer-core --all-targets -- -D warnings
cargo clippy -p rbviewer-web --target wasm32-unknown-unknown -- -D warnings
cargo test

# 真实谱面（3 张）
RB_CHART_DIR=/path/to/community cargo test -p rbviewer-core --test playback

# 原版 run4 逐帧对拍
RB_FIXTURE_DIR=/path/to/fixtures cargo test -p rbviewer-core --test arcade -- --nocapture

# run1a 扩展覆盖（滑/顶部/链/反弹/随机 lane）
RB_FIXTURE_DIR=/path/to/fixtures cargo test -p rbviewer-core --test arcade_run1 -- --nocapture

# 可选：导出原版贴图（只写仓库外），然后带贴图跑浏览器测试
python3 -I scripts/export_skin.py
scripts/build.sh
RB_FIXTURE_DIR=/path/to/fixtures RB_SKIN_DIR=/path/to/skin node tests/browser.mjs
```

`docs/verification.md` 钉死了 run4 的路线级/同帧统计和 run1a 的滞后/反弹 note 统计。修改
`rbviewer-core` 的播放、场景或比对逻辑后，必须重跑原生与浏览器两份 arcade 测试；数字变化要查明
原因并同步文档。

## 代码约定

- `rbviewer-core` 不读墙钟、不碰设备、不依赖 wasm；时间由调用方传入。
- 平台相关依赖（wasm-bindgen、wgpu、web-sys）只放在 `target.'cfg(target_arch = "wasm32")'` 下，
  `cargo test` 在主机上不编译 wgpu。
- 谱面 `side` 是谱面半侧；本地侧由 `player_side` 决定，不要写死。
- 默认用几何示意；原版贴图只能从仓库外加载，不要把素材或近似贴图放进仓库。长条 body 长度是
  viewer 估计值，slide 复用 normal note 贴图，文档已注明；不要把它们说成逐像素还原。
- 浏览器测试用 Node 自带 WebSocket/fetch，不引入 npm 依赖；Chromium 用 SwiftShader，保证无 GPU
  的环境也能跑 WebGL2。
- 提交信息一个提交只做一件事；未经用户明确要求不要提交。

## 参考

版本化事实见 `docs/verification.md`、`docs/reuse.md`。更上游的原版技术画像与谱面格式在
`../RecollectBeat/docs/`。
