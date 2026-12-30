# AGENTS.md — RecollectBeat

## 概述

开源节奏游戏玩法模拟器（对标 AstroDX 之于 maimai）：应用自带皮肤与选曲层，玩家导入自制谱，
在 Android 与浏览器里游玩。判定、计分、对象运动由确定性固定步长核心实现，与渲染帧率解耦。
目标 Android 12+（minSdk 31），先做 1P。谱面源文件采用自制谱社区的 JSON 格式
（`crates/rbchart` 的模型与校验）。同一 workspace 还带一个网页端预览器
（`crates/rbviewer-*` + `viewer/`），复用 `rbsim` 在浏览器里验证谱面与渲染；网页版为静态构建，
曲包/皮肤/音效在页面内本地导入，不预置任何曲库数据。

## 仓库结构

| 路径 | 内容 |
|---|---|
| `crates/rbchart` | 谱面模型、社区 JSON（serde）、校验与展开视图、曲包清单 |
| `crates/rbskin` | 多包与预设解析、图集合成和跨端布局求解。修改皮肤、HUD 或导入格式时先读 `docs/skin-format.md` |
| `crates/rbtools` | 开发工具 CLI：谱面校验、分析和统计，皮肤目录 `skin validate` / `skin inspect` |
| `crates/rbsim` | 玩法模拟核心：60Hz 定步长、装载、运动、判定、计分、对手 |
| `crates/rbafp` | 导入动画（`.anim.json`）IR 与求值运行时 |
| `crates/rbviewer-core` | 网页端/原生共用的播放核心：场景提取、布局变换 |
| `crates/rbrender` | 平台无关的 wgpu 渲染管线（WGSL、实例、皮肤 atlas），web 与 Android 共用；只换 surface |
| `crates/rbviewer-web` | wasm 绑定与 canvas surface；平台依赖只在 wasm32 下编译，管线本体在 `rbrender` |
| `crates/rbtime` | 时钟模型：音频 DAC 锚点（CLOCK_MONOTONIC ↔ 帧）→ 谱面时间，EMA 平滑、流重启重定基；不碰设备 |
| `crates/rbaudio` | 音频层：Vorbis/WAV 解码、歌曲+打击音混音、cpal 输出（Android 为 AAudio）与锚点上报 |
| `crates/rbandroid` | Android JNI 壳：`AChoreographer` 渲染线程上跑游玩会话（曲包加载、时钟驱动、`AMotionEvent` 纳秒触摸注入、音频 sink）；`session`/`song` 可移植有主机测试 |
| `player/` | Android 客户端（Kotlin + Compose，Material 3 Expressive）；构建见 `player/AGENTS.md`，Rust 侧由 `player/scripts/build-rust.sh` 产出 `jniLibs` |
| `viewer/www` | 网页静态资产（HTML/CSS/JS）；`www/pkg/` 是 wasm 构建产物，不入库 |
| `viewer/scripts` | 本地服务 `serve.py` 与构建脚本（只写本机忽略目录） |
| `viewer/tests` | 浏览器端到端测试与合成谱面 fixture |
| `viewer/docs` | viewer 的复用边界说明 |
| `manifest.scm` | 主机门禁的整套工具链声明（Rust、ALSA、pkg-config、bash、just），由 `.envrc` 的 `use guix` 加载 |
| `scripts/rustup-cargo.sh` | 交叉构建入口：校验 rustup 与所需 target，按路径调用 rustup 的 cargo 与 rustc（Android、wasm32 target 不在 Guix 的 `rust` 里） |
| `docs/assets.md` | 素材清单与契约：仓库内自制来源、玩家导入格式、运行时加载顺序、缺失降级、分发边界 |
| `docs/anim-format.md` | 导入动画归档格式（`.anim.json` IR） |
| `docs/skin-format.md` | 皮肤工坊包格式、预设与布局（v2 `skin.json` 组件包，权威格式定义） |
| `docs/skin-authoring.md` | 皮肤作者指南：槽位、参数、布局与配方的实践说明 |
| `docs/ui-design.md` | 客户端界面设计决策 |
| `docs/` 其余内容 | 只放事实类参考文档；计划、任务契约、进度与工作记录一律放 `.agents/workfile/`（不入库） |

`.agents/workfile/` 是本地工作区（计划与脚本），**不入库**；`.agents/skills/` 放项目技能。

## 硬性边界

1. **不搬运**：仓库里不得出现第三方游戏的贴图 / 音频 / 字体 / 反编译产物，也不得复制
 无许可证项目的代码。参考实现只读、不抄。
2. **游戏数据不进库**：玩家内容一律运行时导入（设备私有目录 / 浏览器本地存储）；测试用的
 外部夹具通过环境变量指向本机目录（如 `RB_FIXTURE_DIR`、`RB_CHART_DIR`、`RB_LIBRARY_DIR`），
 没有数据时测试跳过，仓库只内置合成谱面 fixture，不内置任何玩家曲库。
3. **不提交生成物**：`target/`、`.direnv/`、`.agents/workfile/`、`tmp/`（本地数据根）、
 `viewer/www/pkg/`、`viewer/tests/output/`、日志与本地配置都不入库。
4. **不执行 `sudo`**：环境里 sudo 被冻结；需要提权时优先改走不需要提权的等价路径（用户态工具、
 distrobox 内已有权限、已封装的脚本），不得因此停下。只有确实无法绕开且会破坏当前环境时才记录
 该外部依赖，并继续处理不依赖它的可验证项。

## 协作（只用 Git，自包含）

- 全新克隆即可构建与测试：不要把任何本机私有数据、本地绝对路径或未入库资料写成
 构建/测试/运行的硬依赖；需要外部夹具的功能在缺数据时优雅降级或跳过测试。
- 代码注释只陈述可验证的行为契约，不引用不可公开的内部编号、地址或私有工作区路径。
- 仓库文档不得出现未公开部署的站点链接；网页部署只写通用静态构建方法（见 `viewer/README.md`）。
- `.agents/workfile/` 仅本机使用，不随 Git 分发；如需与协作者共享，只分发文档描述本身。

## 执行节奏

- 阶段报告、提交、真机重启、会话切换、上下文轮换、单个实验失败都只是执行状态，不是结束条件。
- 每个可独立验收的功能板块完成后立即提交，提交后立即进入下一项；不得把提交、测试通过或
 阶段总结当作回合终点。
- 单个实验失败或某条路径暂时走不通时，记录证据并换路径继续；不得以“需要用户决定”“先报告一下”
 为由停止（破坏性操作与版权范围变更除外，先问再做）。

## 构建与测试

环境用 direnv + guix 管理（`.envrc` / `.denv`），主机门禁的整套工具链（Rust、clippy、rustfmt、
ALSA、pkg-config、bash、just）声明在入库的 `manifest.scm`。新克隆后先授权目录再 `direnv allow`：
guix 只自动加载已授权目录的 manifest。

```sh
echo "$PWD" >> ~/.config/guix/shell-authorized-directories
direnv allow
```

交叉构建（Android、wasm32）与 CI 用 rustup stable：Guix 的 `rust` 只带 x86_64-unknown-linux-gnu
target，固定版本的 wasm-bindgen CLI 也只有 rustup 能装。交叉构建一律经 `scripts/rustup-cargo.sh`
（`player/scripts/build-rust.sh`、`viewer/scripts/build.sh`、`just clippy-android`）按路径调用 rustup
的 cargo 与 rustc，不受 direnv 前置的 Guix 工具链影响。

常用开发指令已用 just 包装在根目录 `justfile`（`just --list` 查看，如 `just check` 全量门禁、`just viewer-tests`）；下面是等价的裸命令。
内置音效（`assets/sfx/**` 的 wav/ogg）在 Git LFS 里，克隆后先 `git lfs pull` 拉取，
否则 APK 会把指针文件当音效打包。

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test # 无外部夹具时相关测试自动跳过；主机会原生编译 wgpu（rbrender）
RB_CHART_DIR=/path/to/charts cargo test # 带本机谱面夹具（跳过逻辑见各测试文件头）
RB_FIXTURE_DIR=/path/to/fixtures cargo test # 帧级夹具测试（无夹具时跳过）

# 网页端（wasm 构建需要 wasm32-unknown-unknown 与 wasm-bindgen 0.2.130）
viewer/scripts/build.sh # 产物写入 viewer/www/pkg/，不入库
cargo test -p rbviewer-core
viewer/scripts/dev.sh # 本地服务 http://127.0.0.1:8787/
```

- 曲包契约：`song.json` + `notes_<难度>.json`（+ 可选 audio/cover），曲包校验模型在
 `crates/rbchart::SongManifest`；带曲库夹具的校验用 `RB_LIBRARY_DIR=<data-root> cargo test -p rbchart`。
- 本地数据根（可选、被忽略）：`tmp/recollectbeat/`（或 `RB_DATA_DIR`），布局见 `docs/assets.md` §4。
- 网页静态部署：构建 `viewer/www` 后部署到任意静态托管，内容由页面内导入提供，不嵌入曲库。

浏览器端到端测试命令见 `viewer/AGENTS.md`；素材规格与缺失降级见 `docs/assets.md`。

## 代码约定

- **逻辑与帧率解耦**：核心只按调用方给定的固定步长推进，不读墙钟、刷新率或渲染帧率。
 同一份输入必须产生同一份判定日志。
- **不猜**：未知行为在注释和文档里显式标注为未知，不用“看起来合理”的默认值填坑。
- 注释、标识符用英文；文档用中文。沿用现有模块分层与命名，不引入无必要依赖。
- JSON 序列化必须保留 `serde_json` 的 `float_roundtrip` feature：去掉它会让谱面浮点值回读不一致，
 测试会变红。
- 谱面 `side` 是谱面半侧，**不是**屏幕侧，也不等于“本地侧”：本地打哪一侧由 play request 的
 `player_side` 决定。不要把它写死成 1。

## 提交

- 每完成一个可独立验收的功能板块即单独提交；提交前必须跑 `cargo fmt --check`、`clippy`、`test`。
- 一个提交只做一件事；`docs/` 与代码同步更新，本地工作记录留在 `.agents/workfile` 不进提交。

## 发版

- 版本号只在 `player/app/build.gradle.kts`：`versionCode` 递增 1，`versionName` 与 tag 去掉 `v` 后一致；
 Cargo workspace 的 `version` 不随发版变动。
- `versionName` 遵循 Semantic Versioning（`MAJOR.MINOR.PATCH`）：向后兼容的新功能递增 MINOR
 （如 `1.3.2 → 1.4.0`），仅修 bug 递增 PATCH，破坏性变更递增 MAJOR。
- `CHANGELOG.md` 顶部加一节 `## [vX.Y.Z] - YYYY-MM-DD`，方括号内与 tag 逐字相同；CI 用
 `player/scripts/extract-changelog.py` 按 tag 精确匹配该节作为 Release 正文，缺节直接失败。
- 发布顺序：功能与文档先各自提交 → 单独一个 `chore(player): bump to vX.Y.Z with the changelog`
 提交（只含 `CHANGELOG.md` 与 `build.gradle.kts`）→ 在要发布的默认分支提交上打 annotated tag
 （`git tag -a vX.Y.Z -m "vX.Y.Z: <一句话>"`）→ push 分支与 tag。
- push tag 触发 `.github/workflows/android-release.yml`：构建 Rust JNI 库 → 产出 debug 与 release
 APK → 校验 release 包签名 → 按 tag 提取 CHANGELOG 节 → 发布 GitHub Release（APK 附件，非草稿）。
 签名 secrets 见 `player/AGENTS.md`；缺任一 secret 时 CI 失败，不发布未签名包。
- 重跑：`workflow_dispatch` 输入已存在的 tag，从默认分支重新构建并发布同名 Release。
- 本地预检：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`；
 `python3 player/scripts/extract-changelog.py vX.Y.Z /tmp/body.md` 能提取正文；素材改动需重跑
 生成脚本后工作区干净（见 `docs/assets.md`）。
