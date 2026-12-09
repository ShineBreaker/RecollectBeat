# AGENTS.md — RecollectBeat

## 概述

REFLEC BEAT 悠久のリフレシア 的 Android 纯玩法模拟器（对标 AstroDX 之于 maimai）：应用自带皮肤与选曲层，
玩家导入自制谱；判定、计分、对象运动按原版引擎的行为重写。目标 Android 12+（minSdk 31），先做 1P。
谱面源文件采用自制谱社区的 JSON 格式（与参考项目 `rbsimulator` 的 `fumens/*.json` 对齐），
仓库内的 `rbtools` 负责把游戏内 `.ply` 无损转换过去。同一 workspace 还带一个网页端预览器
（`crates/rbviewer-*` + `viewer/`），复用 `rbsim` 在浏览器里验证谱面与渲染。

## 仓库结构

| 路径 | 内容 |
|---|---|
| `crates/rbchart` | 谱面模型、社区 JSON（serde）、校验与展开视图 |
| `crates/rbtools` | 开发工具 CLI：`ply2json` / `verify` / `golden` / `batch` / `stats` |
| `crates/rbsim` | 玩法模拟核心：60Hz 定步长、装载、运动、判定、计分、对手 |
| `crates/rbviewer-core` | 网页端/原生共用的播放核心：场景提取、布局变换、街机比对 |
| `crates/rbrender` | 平台无关的 wgpu 渲染管线（WGSL、实例、皮肤 atlas），web 与 Android 共用；只换 surface |
| `crates/rbviewer-web` | wasm 绑定与 canvas surface；平台依赖只在 wasm32 下编译，管线本体在 `rbrender` |
| `crates/rbtime` | 时钟模型：音频 DAC 锚点（CLOCK_MONOTONIC ↔ 帧）→ 谱面时间，EMA 平滑、流重启重定基；不碰设备 |
| `crates/rbaudio` | 音频层：Vorbis/WAV 解码、歌曲+打击音混音、cpal 输出（Android 为 AAudio）与锚点上报 |
| `crates/rbandroid` | Android JNI 壳：`AChoreographer` 渲染线程上跑游玩会话（曲包加载、时钟驱动、`AMotionEvent` 纳秒触摸注入、音频 sink）；`session`/`song` 可移植有主机测试 |
| `player/` | Android 客户端（Kotlin + Compose，Material 3 Expressive）；构建见 `player/AGENTS.md`，Rust 侧由 `player/scripts/build-rust.sh` 产出 `jniLibs` |
| `viewer/www` | 网页静态资产（HTML/CSS/JS）；`www/pkg/` 是 wasm 构建产物，不入库 |
| `viewer/scripts` | 本地服务 `serve.py` 与素材导出器 `export_*.py`（只写仓库外） |
| `viewer/tests` | 浏览器端到端测试与合成谱面 fixture |
| `viewer/docs` | viewer 的复用边界、逐帧对拍方法与长条渲染说明 |
| `docs/tech-profile.md` | 原版技术画像：程序结构、格式、游玩规则、测量结果、未解问题 |
| `docs/chart-format.md` | 谱面规范：社区 JSON 字段、`.ply` 字节布局、校验与全量验证 |
| `docs/assets.md` | 素材清单：仓库外素材的种类、规格、替代实现要求与缺失降级 |
| `docs/` 其余内容 | 只放事实类参考文档；计划、任务契约、进度与工作记录一律放 `.agents/workfile/`（不入库） |

`.agents/workfile/` 是本地工作区（知识台账、采样日志、计划与脚本），**不入库**；`.agents/skills/` 放项目技能。

## 硬性边界

1. **不搬运**：仓库里不得出现原版贴图 / 音频 / 字体 / 反编译产物，也不得出现 `rbsimulator` 的代码。
   它没有 LICENSE，只作为只读参考（谱面格式与公开行为的对齐对象），不得复制其实现。
2. **游戏数据不进库**：测试用的原版数据一律从环境变量指向的本机目录读取（如 `RB_ARCADE_PLY_DIR`）；
   没有数据时测试跳过，不内置任何游戏数据。
3. **不提交生成物**：`target/`、`.direnv/`、`.agents/workfile/`、`viewer/www/pkg/`、
   `viewer/tests/output/`、日志与本地配置都不入库。
4. **不执行 `sudo`**：环境里 sudo 被冻结；需要提权时优先改走不需要提权的等价路径（用户态工具、
   distrobox 内已有权限、已封装的脚本），不得因此停下。只有确实无法绕开且会破坏当前环境时才记录
   该外部依赖，并继续处理不依赖它的可验证项。

## 执行节奏

- 阶段报告、提交、Waydroid 重启、会话切换、上下文轮换、单个实验失败都只是执行状态，不是结束条件。
- 不得把“等用户试玩”“等用户确认”“等重启”“等外部状态”写成验收门禁或暂停条件；发现这类措辞
  就改写成自动验证优先，并继续推进。
- 每个可独立验收的功能板块完成后立即提交，提交后立即进入下一项；不得把提交、测试通过或阶段总结
  当作回合终点。全部普通模式 1P/2P 动画与外部动画导入验收完成前，不得只汇报进度就结束，也不得
  把任务或 goal 标记为完成。
- 单个实验失败、REA 调用超时或某条逆向路径暂时走不通时，记录证据并换路径继续；不得以“重试次数
  用完”“需要用户决定”“先报告一下”为由停止。

## 构建与测试

环境用 direnv + guix 管理（`.envrc` / `.denv`），进入目录后 `direnv allow` 一次即可。

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                                  # 无游戏数据时 real-data 测试自动跳过；主机会原生编译 wgpu（rbrender）
RB_ARCADE_PLY_DIR=/path/to/data/sound/ply2 cargo test   # 真数据 golden（数据版本固定）

# 网页端（wasm 构建需要 wasm32-unknown-unknown 与 wasm-bindgen 0.2.130）
viewer/scripts/build.sh                     # 产物写入 viewer/www/pkg/，不入库
cargo test -p rbviewer-core
viewer/scripts/dev.sh                       # 本地服务 http://127.0.0.1:8787/
```

浏览器端到端测试与逐帧对拍命令见 `viewer/AGENTS.md`；素材规格与缺失降级见 `docs/assets.md`。

真数据测试带数据版本指纹（2315 张、1,818,146 个对象、FNV-1a），换数据版本会显式失败而不是悄悄通过。
模拟核心的真实数据测试用 `RB_FIXTURE_DIR` 指向本地导出的 fixture 目录（同样不入库）。

全量谱面语料（不入库）：`${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat/charts/MBR-J-A-A-2019121100/community`，
由 `rbtools batch <ply2> <corpus>` 生成；全量装载测试用
`RB_CHART_DIR=<corpus> cargo test -p rbsim --test all_charts`。语料目录同级的 `manifest.json`
记录数量、指纹与双端读取结果。

网页查看器与正式导入器共用的曲包根目录为 `${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat`，其中
`library.json`、`fumens/`、`sfx/` 和 `skin/` 分别保存曲库索引、歌曲包、OGG 打击音和 atlas；曲包
校验用 `RB_LIBRARY_DIR=<data-root> cargo test -p rbchart`。

## 代码约定

- **逻辑与帧率解耦**（契约 F17）：核心只按调用方给定的固定步长推进，不读墙钟、刷新率或渲染帧率。
  同一份输入必须产生同一份判定日志。
- **不猜**：未知行为在注释和文档里显式标注为未知，不用“看起来合理”的默认值填坑（契约 F12/F20）。
- **引用证据**：实现原版行为时，注释给出知识台账编号（K…）或函数地址；文档里保持单源/双源标记。
- 注释、标识符用英文；文档用中文。沿用现有模块分层与命名，不引入无必要依赖。
- JSON 序列化必须保留 `serde_json` 的 `float_roundtrip` feature：去掉它会让谱面浮点值回读不一致，
  golden 测试会变红。
- 谱面 `side` 是谱面半侧，**不是**屏幕侧，也不等于“本地侧”：本地打哪一侧由 play request 的
  `player_side` 决定（`+0x148 = chart side != player_side`，0 为本地）。不要把它写死成 1。

## 调试原版时的纪律

原版运行在容器内的私有桌面，脚本在 `.agents/workfile/main/runtime/`，验收记录见本地 `task-contract.md`。
三条硬规则：

- 对运行中的游戏做有副作用的调用前，先对照源码确认参数形状；`touch.write` 必须是 `[[id,x,y],…]`，
  平铺参数曾把游戏弄崩。
- 用 `env -i` 启动时，`DXVK_CONFIG_FILE` 必须显式列入白名单，否则 60fps 限速会静默失效。
- 不要用“边读边写同一路径”的一行脚本改文件；改文件用编辑工具，或用脚本时先读入变量再写回。

## 提交

- 每完成一个可独立验收的功能板块即单独提交；提交前必须跑 `cargo fmt --check`、`clippy`、`test`。
- 一个提交只做一件事；`docs/` 与代码同步更新，知识台账留在 `.agents/workfile` 不进提交。
