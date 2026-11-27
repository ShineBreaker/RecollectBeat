# RecollectBeat

REFLEC BEAT 悠久のリフレシア 的纯玩法模拟器（对标 AstroDX 之于 maimai），以及配套的网页端谱面预览器。
判定、计分、对象运动按原版引擎行为重写；谱面采用自制谱社区的 JSON 格式，玩家导入自己的谱面。

仓库分两部分：

- **模拟核心**（`crates/rbchart`、`crates/rbsim`）：平台无关的谱面模型与 60 Hz 定步长模拟，不读墙钟、
  不碰设备，同一份输入产生同一份判定日志。目标平台是 Android 10+（API 29）。
- **网页端预览器**（`crates/rbviewer-*`、`viewer/`）：复用同一份核心，在浏览器里播放谱面并对拍原版
  街机采样，用来提前暴露渲染与运动问题。默认 AutoPlay，支持谱面拖放、播放条、A–B 循环与调速。

## 仓库结构

| 路径 | 内容 |
|---|---|
| `crates/rbchart` | 谱面模型、社区 JSON（serde）、校验与展开视图 |
| `crates/rbsim` | 玩法模拟核心：60 Hz 定步长、装载、运动、判定、计分、对手 |
| `crates/rbtools` | 开发工具 CLI：`ply2json` / `verify` / `golden` / `batch` / `stats` |
| `crates/rbviewer-core` | 网页端与原生共用的播放核心：场景提取、布局变换、街机比对 |
| `crates/rbviewer-web` | wasm 绑定与 wgpu 渲染（平台依赖只在 wasm32 下编译） |
| `viewer/www` | 网页静态资产；`www/pkg/` 为 wasm 构建产物，不入库 |
| `viewer/scripts` | 本地服务 `serve.py` 与素材导出器 `export_*.py`（只写仓库外） |
| `viewer/tests` | 浏览器端到端测试与合成谱面 fixture |
| `viewer/docs` | 网页端复用边界、逐帧对拍方法与长条渲染说明 |
| `docs/` | 原版技术画像、谱面规范、素材清单 |

完整说明见 [viewer/README.md](viewer/README.md)。

## 构建与测试

环境用 direnv + guix 管理（`.envrc` / `.denv`），进入目录后 `direnv allow` 一次即可。

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                                  # 无游戏数据时 real-data 测试自动跳过

# 真数据 golden（数据版本固定，指纹不匹配会显式失败）
RB_ARCADE_PLY_DIR=/path/to/data/sound/ply2 cargo test

# 网页端
viewer/scripts/build.sh                     # 需要 wasm32-unknown-unknown 与 wasm-bindgen 0.2.130
cargo test -p rbviewer-core
viewer/scripts/dev.sh                       # 构建并启动 http://127.0.0.1:8787/
```

浏览器端到端测试与逐帧对拍命令见 [viewer/AGENTS.md](viewer/AGENTS.md) 与
[viewer/docs/verification.md](viewer/docs/verification.md)。

## 数据与版权

仓库**不含**任何原版贴图、曲绘、音频、字体或反编译产物，也不含参考项目 `rbsimulator` 的代码。
原版数据一律由环境变量指向本机目录（`RB_ARCADE_PLY_DIR`、`RB_CHART_DIR`、`RB_SKIN_DIR`、
`RB_LIBRARY_DIR` 等），没有数据时测试自动跳过、网页回退到几何示意。

网页端需要哪些素材、各自什么规格、缺失时如何降级、如何用自制素材替代，见
[docs/assets.md](docs/assets.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [docs/tech-profile.md](docs/tech-profile.md) | 原版技术画像：程序结构、格式、游玩规则、测量结果、未解问题 |
| [docs/chart-format.md](docs/chart-format.md) | 谱面规范：社区 JSON 字段、`.ply` 字节布局、校验与全量验证 |
| [docs/assets.md](docs/assets.md) | 素材清单与自制要求 |
| [docs/reference-alignment.md](docs/reference-alignment.md) | 与参考项目的行为对齐记录 |
| [viewer/docs/verification.md](viewer/docs/verification.md) | 与原版街机采样的逐帧对拍方法、统计与结论 |
| [viewer/docs/reuse.md](viewer/docs/reuse.md) | 网页端与正式 Android 工程的复用边界 |
| [viewer/docs/hold-rendering.md](viewer/docs/hold-rendering.md) | 长条与开关长条的渲染规则 |

## 许可

代码以 MIT OR Apache-2.0 发布。原版游戏素材的版权归其权利人所有，不在本仓库的分发范围内。
