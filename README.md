# RecollectBeat

**[English](README.md) · [简体中文](README.zh-CN.md)**

An open-source rhythm gameplay simulator for the custom-chart community — REFLEC BEAT
悠久のリフレシア reborn on your phone and in your browser. Think AstroDX for maimai, but for
the six-lane ricochet game: bring your own charts and play them anywhere.

## What it does

- **Arcade-faithful gameplay** — judgement, scoring, object motion and the versus CPU are
  reimplemented against the original engine's measured behaviour, verified frame-by-frame
  against arcade captures.
- **Your charts, everywhere** — charts use the community JSON format. Import song folders or
  zip packs right on the device and play immediately.
- **Touch-native on Android** — nanosecond-resolution touch timing straight into the judgement
  engine, plus optional dual mode for the two-thumbs-up, two-halves feel.
- **Web chart previewer** — drop a chart into the browser to inspect its motion and rendering
  with autoplay, scrubbing, A–B looping and speed control. Try the hosted instance at
  **<https://recollectbeat.pages.dev>**.
- **Skinnable** — the original visual layout is recreated from self-drawn assets; drop in your
  own skin zip and the game re-skins on the spot, no restart required.
- **Fine-tuned feel** — HI-SPEED adjustable in the original 0.1 steps, judgement-caption size
  and position sliders, hit-sound families and judgement vocals, per-device audio offset
  calibration.

## Get it

- **Android**: grab the APK from the
  [GitHub releases](https://github.com/ShineBreaker/RecollectBeat/releases) page (Android 12+,
  API 31). Open 设置 → 导入 to import your chart packs.
- **Web**: open <https://recollectbeat.pages.dev> — no install, no account.

The game itself ships **no copyrighted game assets**: no original textures, music, or fonts.
You import your own charts and (optionally) your own skin and sound packs. Everything falls
back to bundled self-drawn replacements where originals are missing.

## For developers

The same Rust core (`rbsim` simulation core + `rbrender` wgpu pipeline) drives both the
Android client and the browser previewer, so behaviour is bit-identical across platforms.
Build instructions, the chart format, the asset contract and the measured arcade-alignment
evidence live in the docs:

| Doc | Contents |
|---|---|
| [AGENTS.md](AGENTS.md) | Repo layout, build & test commands, contribution rules |
| [docs/tech-profile.md](docs/tech-profile.md) | Technical profile of the original game |
| [docs/chart-format.md](docs/chart-format.md) | Community JSON chart format specification |
| [docs/assets.md](docs/assets.md) | Asset inventory, specs and fallback contract |
| [docs/ui-design.md](docs/ui-design.md) | Player UI design decisions |
| [viewer/README.md](viewer/README.md) | Web previewer: build, serve, deploy |
| [viewer/docs/verification.md](viewer/docs/verification.md) | Frame-by-frame arcade verification method |

## License

Code is released under the [MIT license](LICENSE). REFLEC BEAT is a property of KONAMI;
this is an unofficial fan project with no affiliation, and no Konami assets are distributed
with it.
