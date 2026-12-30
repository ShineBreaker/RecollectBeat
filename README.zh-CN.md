<div align="center">

<img src="viewer/www/favicon.svg" width="96" height="96" alt="RecollectBeat" />

# RecollectBeat

**基于确定性 Rust 核心与 `wgpu` 渲染管线的开源 ReflecBeat 玩法模拟器**  
自由导入自制谱曲包、自定义皮肤与打击音效——在 Android 手机上畅打，或在浏览器中逐帧预览谱面。

<p>
  <a href="https://github.com/ShineBreaker/RecollectBeat/releases"><img src="https://img.shields.io/github/v/release/ShineBreaker/RecollectBeat?style=flat-square&color=A43CE0&label=Release" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-C99B3B?style=flat-square" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Core-Rust%20%2B%20wgpu-F22B8E?style=flat-square" alt="Rust + wgpu" />
  <img src="https://img.shields.io/badge/Android-12%2B%20(minSdk%2031)-2EA346?style=flat-square" alt="Android 12+" />
  <img src="https://img.shields.io/badge/Web-WebAssembly%20Static-1898F0?style=flat-square" alt="WebAssembly Static Viewer" />
</p>

**[English](README.md)** · **[简体中文](README.zh-CN.md)**

[核心特性](#-核心特性) · [快速上手](#-快速上手) · [跨平台架构](#-跨平台架构) · [文档索引](#-文档索引) · [开源许可与声明](#-开源许可与声明)

<br />

<p>
  <img src="assets/skin/sprites/tap_local.svg" width="44" height="44" alt="Local Tap" />&nbsp;
  <img src="assets/skin/sprites/top_local.svg" width="44" height="44" alt="TOP Note" />&nbsp;
  <img src="assets/skin/sprites/gold_local.svg" width="44" height="44" alt="Gold Tap" />&nbsp;
  <img src="assets/skin/sprites/wide_big_local.svg" height="44" alt="Recollect Beat BigBang Local" />&nbsp;
  <img src="assets/skin/sprites/swich_on.svg" width="44" height="44" alt="Switch ON" />&nbsp;
  <img src="assets/skin/sprites/wide_big_opponent.svg" height="44" alt="Recollect Beat BigBang Opponent" />&nbsp;
  <img src="assets/skin/sprites/tap_opponent.svg" width="44" height="44" alt="Opponent Tap" />
</p>

</div>

---

## ✨ 核心特性

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>🎯 确定性 60 Hz 玩法核心</h3>
      <p>
        判定、计分、物件轨迹与对战 CPU 均运行于与屏幕刷新率完全解耦的固定步长 Rust 核心
        （<code>rbsim</code>）。同一份输入在 Android 与浏览器两端产生逐位一致的判定日志，
        完整支持普通、长条、TOP、Switch、BigBang 物件与 Just Reflec。
      </p>
    </td>
    <td width="50%" valign="top">
      <h3>📱 Android 12+ 原生低延迟手感</h3>
      <p>
        <code>AMotionEvent</code> 纳秒级触摸时间戳直通判定核心，搭配 AAudio DAC 时钟锚点平滑同步
        （<code>rbtime</code> + <code>rbaudio</code>）与 Material 3 Expressive（Compose）界面。
        支持 1P 游玩、上下半屏双人模式，以及可调判定区域显示与倍率缩放（50%–150%）。
      </p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>🌐 零后端纯静态 Web 预览器</h3>
      <p>
        同一套 Rust 核心与 <code>wgpu</code> WGSL 管线直接编译为 WebAssembly。无需服务器，
        曲包、皮肤与音效包全部在页面内本地导入并存入浏览器 IndexedDB；支持 <b>AutoPlay</b> /
        <b>Game</b> / <b>Preview</b> 三模式、密度时间轴精确拖动、A–B 循环与 <code>0.25×–2×</code> 调速。
      </p>
    </td>
    <td width="50%" valign="top">
      <h3>🎨 原创全局视觉 &amp; 即时热换肤</h3>
      <p>
        内置一套融合 Material 3 Expressive 层级秩序与高原羊皮纸、琉璃宝石音符美学的完整自绘皮肤
        （规范见 <a href="DESIGN.md">DESIGN.md</a>）。支持运行时导入自定义皮肤/音效/动画 ZIP 包，
        无需重启即刻生效。
      </p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>📚 曲库文件夹整理与多维筛选</h3>
      <p>
        支持曲库文件夹两级浏览与按作品世代、乐曲种类、曲师自动归类整理，选曲时即刻试听音频，
        并支持按可玩难度、等级区间、BPM 区间、成绩评价与游玩状态精准筛选。
      </p>
    </td>
    <td width="50%" valign="top">
      <h3>🎛️ 精细手感与演出微调</h3>
      <p>
        支持 <code>0.1×</code> 步进 HI-SPEED、判定字幕大小与高度调节、多套打击音与判定音色切换、
        同押连线与爆发特效风格选择，以及面向单台设备的音频偏移校准。
      </p>
    </td>
  </tr>
</table>

---

## 🚀 快速上手

### 玩家上手

- **Android 客户端（Android 12+，`minSdk 31`）**：前往 [GitHub Releases](https://github.com/ShineBreaker/RecollectBeat/releases) 下载最新 APK，在游戏内 **设置 → 导入** 直接导入曲包目录或 `.zip` 压缩包（支持曲包、皮肤与音效包）。
- **网页端预览器**：按 [viewer/README.md](viewer/README.md) 构建纯静态站点 `viewer/www` 并本地运行或部署到任意静态托管，通过页面内拖放或顶部 **导入** 按钮加载资源。

<details>
<summary><b>📦 曲包与皮肤包格式一览</b></summary>

**曲包**为一个目录（或 `.zip` 内的单层目录），契约对应 `crates/rbchart::SongManifest`：

```text
<曲包目录>/
├── song.json            # 必需：id、title、artist、bpm、levels、charts 等元数据
├── notes_<难度>.json    # 谱面 JSON（由 song.json 的 charts 字段引用）
├── audio.<ext>          # 可选音频文件（Vorbis / WAV 等）
└── cover.<ext>          # 可选曲绘封面
```

**皮肤包（`.zip`）** 采用 v2 `skin.json` 组件包格式。在 Android 的**皮肤工坊**导入包 ZIP，可跨包混搭组件、调整参数、逐屏拖拽布局，并把预设导出为 `.rbpreset.zip`（网页预览器负责导入与切换皮肤/预设，不提供拖拽编辑）。应用随包附带内置可选 `builtin-bar` 扁条音符包，可单独整组切换或与其他包混搭。未提供的角色按角色逐级回退：*玩家导入 → 内置自绘 → 程序化几何*。

```text
<皮肤包>.zip
├── skin.json            # v2 清单：组件、预设、主题与布局引用
├── <资源>               # PNG/WebP 精灵与帧表、背景、UI、字体与音频
├── theme.json           # 可选：界面颜色 / 字体 / 透明度等 token
└── layouts/<名称>.json  # 可选：逐屏、逐方向的 HUD 布局
```

格式见 [docs/skin-format.md](docs/skin-format.md)，逐槽位、参数与配方的实践说明见 [docs/skin-authoring.md](docs/skin-authoring.md)；旧式 v1 `atlas.png`/`atlas.json`（连同 `ui/`、`anim/`）仍可导入。

</details>

### 开发者构建与测试

仓库使用 `direnv` + `guix`（`.envrc` / `.denv`）管理环境：主机门禁的整套工具链声明在入库的
`manifest.scm`，全新克隆无需任何本机私有数据即可直接构建与测试。新克隆后先授权目录，再
`direnv allow`：

```sh
echo "$PWD" >> ~/.config/guix/shell-authorized-directories
direnv allow
```

Android 与 wasm32 交叉构建用 rustup stable（Guix 的 `rust` 不带这两个 target）。非 Guix 系统跑主机
门禁只需 rustup stable，外加 ALSA 开发文件、`pkg-config` 与 C 链接器（如 Ubuntu 的
`libasound2-dev pkg-config build-essential`）。

```sh
# Rust workspace 格式化、静态检查与测试（缺外部夹具时相关测试自动跳过）
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# 网页端预览器（需要 wasm32-unknown-unknown 与 wasm-bindgen 0.2.130）
viewer/scripts/build.sh
viewer/scripts/dev.sh      # 启动本地服务 http://127.0.0.1:8787/
```

Android 客户端构建（NDK + Gradle + `player/scripts/build-rust.sh`）请见 [player/AGENTS.md](player/AGENTS.md)；全套贴图与图标的确定性生成流水线请见 [DESIGN.md](DESIGN.md)。

---

## 🧩 跨平台架构

同一套 Rust 核心同时驱动 Android 原生端与浏览器 WASM 端，确保两端的谱面解析、模拟步进与图形渲染完全一致——平台间仅替换窗口 surface、音频输出与外围界面：

```mermaid
flowchart LR
  subgraph Core["共享 Rust 核心"]
    rbchart["rbchart<br/>谱面 JSON 与曲包校验"]
    rbsim["rbsim<br/>60 Hz 定步长模拟"]
    rbafp["rbafp<br/>动画 IR 运行时"]
    rbtime["rbtime<br/>DAC 时钟平滑模型"]
    rvcore["rbviewer-core<br/>场景提取与时间轴"]
    rbrender["rbrender<br/>wgpu WGSL 渲染管线"]

    rbchart --> rbsim
    rbsim --> rvcore
    rbafp --> rbrender
    rvcore --> rbrender
  end

  subgraph Android["Android 客户端 (minSdk 31)"]
    rbaudio["rbaudio<br/>AAudio 与打击音混音"]
    rbandroid["rbandroid<br/>JNI 与 Choreographer"]
    compose["player/<br/>Kotlin + Compose MD3E"]

    rbtime --> rbandroid
    rbaudio --> rbandroid
    rbrender --> rbandroid
    rbandroid --> compose
  end

  subgraph Web["纯静态网页预览器"]
    rbweb["rbviewer-web<br/>WASM + WebGL2"]
    www["viewer/www/<br/>IndexedDB + WebAudio"]

    rbrender --> rbweb
    rbweb --> www
  end
```

---

## 📖 文档索引

| 文档 | 内容 |
| :--- | :--- |
| [DESIGN.md](DESIGN.md) | 全局视觉设计准则（MD3E × Reflesia）、颜色 Token、形状规范与贴图再生流水线 |
| [AGENTS.md](AGENTS.md) | 仓库结构、构建与测试命令、硬性边界与贡献约定 |
| [docs/assets.md](docs/assets.md) | 素材清单、玩家导入契约、三级加载顺序与缺失降级矩阵 |
| [docs/anim-format.md](docs/anim-format.md) | 导入动画归档格式（`.anim.json` IR） |
| [docs/skin-format.md](docs/skin-format.md) | 皮肤工坊包格式、预设与布局（v2 `skin.json` 组件包） |
| [docs/skin-authoring.md](docs/skin-authoring.md) | 皮肤作者指南：槽位、参数、布局与配方 |
| [docs/ui-design.md](docs/ui-design.md) | 客户端界面布局与游玩 HUD 实施规格 |
| [viewer/README.md](viewer/README.md) | 网页端预览器：构建、本地开发服务、静态部署与端到端测试 |
| [player/AGENTS.md](player/AGENTS.md) | Android 客户端：Compose 界面、JNI 桥接与 APK 构建指南 |
| [CHANGELOG.md](CHANGELOG.md) | 版本发布与功能更新日志 |

---

## 📄 开源许可与声明

项目源码依据 [MIT License](LICENSE) 开源；内置第三方素材保持其各自许可：

- **界面音效**（`assets/sfx/ui/`）：Kenney 素材包（CC0-1.0），详见 [assets/sfx/CREDITS.md](assets/sfx/CREDITS.md)。
- **界面衬线字体**（`player/app/src/main/res/font/`）：霞鹜新致宋（LXGW Neo ZhiSong，IPA Font License 1.0），许可全文见 [IPA-LXGWNeoZhiSong.txt](player/app/src/main/assets/fonts/IPA-LXGWNeoZhiSong.txt)。
- **游玩区/界面视觉素材与合成打击音**：均为本仓库原创自绘 SVG 与程序化合成音频。

> **免责声明**：本项目为非官方同人开源作品，与 KONAMI 无任何关联；仓库内不预置、不分发任何第三方商业游戏的贴图、谱面、音频或二进制资产。
