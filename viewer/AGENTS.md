# AGENTS.md — ReflecBeat Viewer

## 概述

REFLEC BEAT 悠久のリフレシア 的网页端谱面播放验证器。正式游戏的计划栈是 Rust + wgpu；viewer 用
同一份 `rbchart` / `rbsim` 核心和同一套 wgpu 渲染管线，在浏览器里先验证谱面解析、装载、对象运动、
60 Hz 步进与帧率无关性，并与原版街机采样逐帧对拍。网页端默认 AutoPlay，带全量原版曲库、原版
曲绘/贴图/曲目音频/打击音、密度时间轴与 A–B/调速播放条；设置收在右下角悬浮面板里。曲库按
`fumens/<歌曲>/{song.json, cover.png, audio.ogg, notes_<难度>.json}` 排布，与正式游戏导入格式一致。

## 依赖边界

- `rbchart`、`rbsim` 与 `rbviewer-*` 同属根 workspace，通过 `../rbchart` 这类路径依赖引用。核心
  变更应在 `crates/` 完成并跑根 workspace 测试；viewer 不复制它们的实现。
- 仓库不得出现原版贴图/音频/字体/反编译产物，也不得出现参考项目 `rbsimulator` 的代码。
- 例外：`viewer/www/ui/` 的 SVG 是参考原版视觉体系**重新手绘**的自制界面皮肤（羊皮纸/金饰/
  宝珠/按钮），不含任何原版字节，按 `docs/assets.md` §2.1 的命名映射与原版 PNG 一一对应，
  可以入库；原版 PNG 导出物仍只能从仓库外加载，叠在 SVG 之上做 A/B 对照。
- 原版采样与真实谱面语料一律通过环境变量指向本机目录（`RB_FIXTURE_DIR`、`RB_CHART_DIR`）；没有
  数据时测试跳过。`tests/fixtures/synthetic.json` 是自制数据。
- 原版贴图由 `scripts/export_skin.py` 从本机 `gmobject.ifs` / `gmparts.ifs` 导出到仓库外
  （默认 `~/.local/share/recollectbeat/skin`，或 `RB_SKIN_DIR`）；仓库只保留加载器和映射。
- 曲包/曲绘/音频/打击音由 `scripts/export_library.py` 从本机 `reflecbeat.dll` 静态表、社区谱面
  语料、`graphics_jacket2`、`sound/2dx*` 与 `sys_sd_rb6` 导出到仓库外（默认
  `~/.local/share/recollectbeat`，或 `RB_DATA_DIR` / `RB_LIBRARY_DIR`）；canonical root 只保留
  `library.json`、`fumens/`、`sfx/`，曲绘解码缓存使用临时目录。仓库只保留导出器和服务端白名单，
  不写入任何游戏数据。音频必须转成 OGG 后再放进曲包。
- 不执行 `sudo`；不做 `rm -rf` / `git clean -fd` / `git checkout HEAD -- .` 这类全量破坏操作。

## 构建与测试

以下命令在 `viewer/` 目录运行（cargo 会向上找到根 workspace）：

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

# 可选：导出原版贴图/曲库（只写仓库外），然后带贴图跑浏览器测试
python3 -I scripts/export_skin.py
python3 -I scripts/export_library.py
scripts/build.sh
RB_DATA_DIR=/path/to/recollectbeat RB_FIXTURE_DIR=/path/to/fixtures node tests/browser.mjs

# 任意 AFP 场景检查器（服务端归档或本地 .anim.json + PNG）
scripts/dev.sh
# 打开 http://127.0.0.1:8787/anim.html
node tests/anim-preview.mjs
```

`docs/verification.md` 钉死了 run4 的路线级/同帧统计和 run1a 的滞后/路线改写 note 统计。修改
`rbviewer-core` 的播放、场景或比对逻辑后，必须重跑原生与浏览器两份 arcade 测试；数字变化要查明
原因并同步文档。

## 代码约定

- `rbviewer-core` 不读墙钟、不碰设备、不依赖 wasm；时间由调用方传入。
- 平台相关依赖（wasm-bindgen、web-sys）只放在 `target.'cfg(target_arch = "wasm32")'` 下；wgpu 管线在
  `rbrender` 里平台无关（web 用 webgl feature，原生用 vulkan/gles），`cargo test` 在主机会原生编译它。
- 谱面 `side` 是谱面半侧；本地侧由 `player_side` 决定，不要写死。
- Web 默认 AutoPlay 是前端默认值；`rbviewer-core` 的 `Options::default` 仍是 Game，不要为了
  页面默认值改核心默认值（原生 helper 和 arcade 测试依赖 Game）。
- 游玩区默认用仓库内自制 SVG atlas（`viewer/www/ui/atlas.svg`）；note/判定线原版贴图只能从
  仓库外加载，有导出时优先。界面皮肤用仓库内自制 SVG
  （`viewer/www/ui/`），不要把它改回纯色降级。「原版贴图」开关在原版 PNG 与自制 SVG 两个
  atlas 之间切换，几何色块只是双 atlas 都缺失时的兜底，不要把它做成用户可达的状态。
- 修改普通 hold 的长度、首步或收尾时，按 `docs/hold-rendering.md` 的 run4 和 run1a 样本核对头尾。switch 的分段和可玩侧 slide 的素材也见该文档。
- 曲库的谱面路径相对 `fumens/`，封面/音频按 `library.json` 的 `dir` 白名单提供；没有索引时由
  `song.json` 生成同样的白名单；不要允许任意 `/library/` 路径读取。音频用 WebAudio `AudioBuffer` +
  `AudioContext.currentTime` 做权威时钟，不要退回 `<audio>.currentTime`（headless/无声设备会停住）。
- `song.json` 的结构与校验以 `crates/rbchart/src/package.rs` 和
  `docs/chart-format.md` §2.6 为准；曲包里的谱面文件名固定为 `notes_<难度>.json`。
- 部署侧（`deploy/_worker.js`、`scripts/build_site.py`）只做静态映射，URL 契约必须与
  `scripts/serve.py` 一致；改前端请求路径时要同步 `serve.py`、`_worker.js` 与
  `docs/verification.md` 的接口说明。
- 浏览器测试用 Node 自带 WebSocket/fetch，不引入 npm 依赖；默认 ANGLE/SwiftShader 跑 WebGL2；
  SwiftShader 拿不到上下文时（本机 Chromium 156 实测）加 `RB_ANGLE=gl`。
- 每完成一个可独立验收的功能板块即单独提交，提交前按根目录要求运行检查。

## 参考

版本化事实见 `docs/verification.md`、`docs/reuse.md`。更上游的原版技术画像与谱面格式在
仓库根的 `docs/`。
