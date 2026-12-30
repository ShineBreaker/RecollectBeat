<div align="center">

<img src="viewer/www/favicon.svg" width="96" height="96" alt="RecollectBeat" />

# RecollectBeat

**An open-source ReflecBeat rhythm gameplay simulator powered by a deterministic Rust core and `wgpu`.**  
Import your own chart packs, skins, and sound effects — play natively on Android or preview frame-by-frame in any browser.

<p>
  <a href="https://github.com/ShineBreaker/RecollectBeat/releases"><img src="https://img.shields.io/github/v/release/ShineBreaker/RecollectBeat?style=flat-square&color=A43CE0&label=Release" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-C99B3B?style=flat-square" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Core-Rust%20%2B%20wgpu-F22B8E?style=flat-square" alt="Rust + wgpu" />
  <img src="https://img.shields.io/badge/Android-12%2B%20(minSdk%2031)-2EA346?style=flat-square" alt="Android 12+" />
  <img src="https://img.shields.io/badge/Web-WebAssembly%20Static-1898F0?style=flat-square" alt="WebAssembly Static Viewer" />
</p>

**[English](README.md)** · **[简体中文](README.zh-CN.md)**

[Highlights](#-highlights) · [Getting Started](#-getting-started) · [Architecture](#-architecture) · [Documentation](#-documentation) · [License](#-license)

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

## ✨ Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>🎯 Deterministic 60 Hz Gameplay Core</h3>
      <p>
        Judgement, scoring, object motion, and the versus CPU live inside a fixed-step Rust simulation
        (<code>rbsim</code>) decoupled from display refresh rate. Identical inputs always yield
        bit-identical judgement logs across Android and Web, supporting Tap, Long, TOP, Switch,
        and BigBang objects alongside Just Reflec.
      </p>
    </td>
    <td width="50%" valign="top">
      <h3>📱 Touch-Native on Android 12+</h3>
      <p>
        Nanosecond-resolution <code>AMotionEvent</code> timestamps feed straight into the Rust engine,
        paired with AAudio DAC clock anchoring (<code>rbtime</code> + <code>rbaudio</code>) and Kotlin
        Compose (Material 3 Expressive). Supports 1P play, two-halves dual mode, and adjustable
        judgement-zone overlays (50%–150%).
      </p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>🌐 Zero-Backend Web Previewer</h3>
      <p>
        The exact same Rust core and <code>wgpu</code> WGSL pipeline compile to WebAssembly for a
        100% static browser viewer. Inspect charts with <b>AutoPlay</b>, <b>Game</b>, and
        <b>Preview</b> modes, density timeline scrubbing, A–B looping, and <code>0.25×–2×</code> speed
        control. Everything stays locally in IndexedDB — nothing is uploaded.
      </p>
    </td>
    <td width="50%" valign="top">
      <h3>🎨 Original Aesthetic &amp; Hot Skinnability</h3>
      <p>
        Ships out of the box with a complete, self-drawn visual system blending Material 3 Expressive
        surfaces with nocturnal gem notes and pastoral parchment chrome (see <a href="DESIGN.md">DESIGN.md</a>).
        Drop in your own skin, sound, or animation ZIP archive to re-skin live without restarting.
      </p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>📚 Folder Library &amp; Rich Filtering</h3>
      <p>
        Organize community JSON chart packs into folders (with automatic sorting by tag or
        artist), preview audio on selection, and filter by playability, level range, BPM
        range, clear status, or rank.
      </p>
    </td>
    <td width="50%" valign="top">
      <h3>🎛️ Precision Feel Tuning</h3>
      <p>
        Dial in your setup with <code>0.1×</code>-step HI-SPEED, judgement-caption size and vertical
        offset sliders, selectable hit-sound families, judgement vocals, explosion styles, and
        per-device audio offset calibration.
      </p>
    </td>
  </tr>
</table>

---

## 🚀 Getting Started

### For Players

- **Android (12+, `minSdk 31`)**: Download the latest signed APK from [GitHub Releases](https://github.com/ShineBreaker/RecollectBeat/releases) and import your chart packs, skins, or SFX packs directly from **Settings → Import** (folder or `.zip`).
- **Web Previewer**: Build the static `viewer/www` bundle following [viewer/README.md](viewer/README.md) and open it locally or host it on any static web server. Import packs via drag-and-drop or the top **Import** button.

<details>
<summary><b>📦 Expected Chart &amp; Skin Pack Layout</b></summary>

A **song pack** is a folder (or a folder inside a `.zip`) matching `crates/rbchart::SongManifest`:

```text
<song-pack>/
├── song.json            # Required: id, title, artist, bpm, levels, charts, tags, preview
├── notes_<diff>.json    # Chart file(s) referenced by song.json's charts map
├── audio.<ext>          # Optional audio track (Vorbis / WAV / etc.)
└── cover.<ext>          # Optional jacket artwork
```

A **skin pack (`.zip`)** uses the v2 `skin.json` component format. Import a pack ZIP in the Android **Skin Workshop** to mix components across packs, tune parameters, drag-edit per-screen layouts, and export presets as `.rbpreset.zip` (the web previewer imports and switches skins/presets for verification, without drag editing). The app ships a built-in optional `builtin-bar` pack (flat bar notes) that can be mixed or selected as a whole. Unprovided roles fall back per role: *Imported → Built-in Art → Procedural Geometry*.

```text
<skin-pack>.zip
├── skin.json            # v2 manifest: components, presets, theme & layout references
├── <assets>             # PNG/WebP sprites & sheets, backgrounds, UI, fonts, audio
├── theme.json           # Optional UI color / font / opacity tokens
└── layouts/<name>.json  # Optional per-screen, per-orientation HUD layouts
```

See [docs/skin-format.md](docs/skin-format.md) for the package, preset and layout format, and [docs/skin-authoring.md](docs/skin-authoring.md) for the slot/parameter/layout authoring guide and recipes. Legacy v1 `atlas.png`/`atlas.json` packs (with `ui/` and `anim/`) remain importable.

</details>

### For Developers

The repository uses `direnv` + `guix` (`.envrc` / `.denv`) for reproducible toolchains: the complete host toolchain is declared in the committed `manifest.scm`, so a fresh clone builds and tests with zero private local data. Authorize the directory of a fresh clone before `direnv allow`:

```sh
echo "$PWD" >> ~/.config/guix/shell-authorized-directories
direnv allow
```

Android and wasm32 cross builds run on rustup stable (the Guix `rust` ships neither target). On other systems the host gate needs rustup stable plus ALSA development files, `pkg-config` and a C linker (on Ubuntu, `libasound2-dev pkg-config build-essential`).

```sh
# Rust workspace checks & tests (external fixture tests skip cleanly when unset)
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# Web previewer (requires wasm32-unknown-unknown & wasm-bindgen 0.2.130)
viewer/scripts/build.sh
viewer/scripts/dev.sh      # Serves locally at http://127.0.0.1:8787/
```

See [player/AGENTS.md](player/AGENTS.md) for Android NDK + Gradle build instructions (`player/scripts/build-rust.sh`), and [DESIGN.md](DESIGN.md) for the deterministic asset-generation pipeline under `scripts/art/`.

---

## 🧩 Architecture

One shared Rust core guarantees identical timing, physics, and rendering across both platforms — only the window surface, audio sink, and native UI shell differ:

```mermaid
flowchart LR
  subgraph Core["Shared Rust Core"]
    rbchart["rbchart<br/>Chart JSON &amp; Packs"]
    rbsim["rbsim<br/>60 Hz Fixed-Step Sim"]
    rbafp["rbafp<br/>Animation IR"]
    rbtime["rbtime<br/>DAC Clock Model"]
    rvcore["rbviewer-core<br/>Scene &amp; Timeline"]
    rbrender["rbrender<br/>wgpu WGSL Pipeline"]

    rbchart --> rbsim
    rbsim --> rvcore
    rbafp --> rbrender
    rvcore --> rbrender
  end

  subgraph Android["Android Client (minSdk 31)"]
    rbaudio["rbaudio<br/>AAudio + Mixer"]
    rbandroid["rbandroid<br/>JNI &amp; Choreographer"]
    compose["player/<br/>Kotlin + Compose MD3E"]

    rbtime --> rbandroid
    rbaudio --> rbandroid
    rbrender --> rbandroid
    rbandroid --> compose
  end

  subgraph Web["Static Web Previewer"]
    rbweb["rbviewer-web<br/>WASM + WebGL2"]
    www["viewer/www/<br/>IndexedDB + WebAudio"]

    rbrender --> rbweb
    rbweb --> www
  end
```

---

## 📖 Documentation

| Document | Contents |
| :--- | :--- |
| [DESIGN.md](DESIGN.md) | Global visual guidelines (MD3E × Reflesia), color tokens, shapes & asset pipeline |
| [AGENTS.md](AGENTS.md) | Repository layout, build & test commands, hard boundaries, contribution rules |
| [docs/assets.md](docs/assets.md) | Asset inventory, import contracts, 3-tier lookup & fallback matrix |
| [docs/anim-format.md](docs/anim-format.md) | External animation archive IR (`.anim.json`) specification |
| [docs/skin-format.md](docs/skin-format.md) | Skin Workshop package, preset & layout format (v2 `skin.json` components) |
| [docs/skin-authoring.md](docs/skin-authoring.md) | Skin authoring guide: slots, parameters, layouts & recipes |
| [docs/ui-design.md](docs/ui-design.md) | Client screen layouts & gameplay HUD design decisions |
| [viewer/README.md](viewer/README.md) | Web previewer: build, local server, static deployment & E2E tests |
| [player/AGENTS.md](player/AGENTS.md) | Android client: Compose UI, JNI surface & APK build guide |
| [CHANGELOG.md](CHANGELOG.md) | Release history and feature changelog |

---

## 📄 License

Source code is released under the [MIT License](LICENSE). Bundled third-party assets retain their respective licenses:

- **UI Sound Effects** (`assets/sfx/ui/`): Kenney assets (CC0-1.0), see [assets/sfx/CREDITS.md](assets/sfx/CREDITS.md).
- **UI Serif Font** (`player/app/src/main/res/font/`): LXGW Neo ZhiSong under IPA Font License 1.0, see [IPA-LXGWNeoZhiSong.txt](player/app/src/main/assets/fonts/IPA-LXGWNeoZhiSong.txt).
- **Visual Skin & Synthesized Game SFX**: Original self-drawn SVGs and procedurally synthesized audio owned by this repository.

> **Disclaimer**: RecollectBeat is an unofficial fan-made simulator and is not affiliated with or endorsed by KONAMI. No third-party proprietary game textures, charts, audio, or binaries are distributed in this repository.
