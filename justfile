# RecollectBeat developer recipes. Mirrors the commands in AGENTS.md
# ("构建与测试"); run `just --list` to see everything.
#
# The repo-local toolchain env (git-ignored, see .agents/workfile/toolchain/)
# is sourced when present so cargo/gradle/NDK resolve the same way as a manual
# shell. Without it, recipes run on the direnv+guix toolchain of manifest.scm.

set shell := ["bash", "-cu"]

# Source the optional local toolchain env before a command line runs.
env_setup := "[ -f .agents/workfile/toolchain/env.sh ] && source .agents/workfile/toolchain/env.sh; "

default:
    @just --list

# Format the workspace (writes files).
fmt:
    {{env_setup}}cargo fmt

# Check formatting without writing.
fmt-check:
    {{env_setup}}cargo fmt --check

# Host clippy with warnings denied.
clippy:
    {{env_setup}}cargo clippy --all-targets -- -D warnings

# Android-target clippy for rbandroid (jni_bridge only compiles there).
clippy-android:
    {{env_setup}}for abi in aarch64-linux-android x86_64-linux-android; do scripts/rustup-cargo.sh "$abi" -- clippy -p rbandroid --target $abi --all-targets -- -D warnings || exit 1; done

# Full gate: format check + host clippy + android clippy + tests.
check: fmt-check clippy clippy-android test

# Workspace tests. Pass a chart/fixture dir to enable the fixture-gated tests:
#   just test charts=/path/to/charts fixtures=/path/to/fixtures
test charts="" fixtures="":
    {{env_setup}}{{ if charts != "" { "RB_CHART_DIR='" + charts + "' " } else { "" } }}{{ if fixtures != "" { "RB_FIXTURE_DIR='" + fixtures + "' " } else { "" } }}cargo test

# Build the Rust JNI libraries into player jniLibs (see player/scripts/build-rust.sh).
#   just build-rust profile=debug abi=aarch64-linux-android
build-rust profile="release" abi="":
    {{env_setup}}RB_ANDROID_PROFILE="{{profile}}" {{ if abi != "" { "RB_ANDROID_ABIS='" + abi + "'" } else { "" } }} player/scripts/build-rust.sh

# Compile Kotlin only (fast type check for player changes).
build-kotlin:
    {{env_setup}}cd player && ./gradlew :app:compileDebugKotlin -q

# Build an installable signed release APK (player/scripts/build-apk.sh:
# release key when present, otherwise a generated local signing identity).
build-apk:
    player/scripts/build-apk.sh

# Build the web viewer wasm bundle into viewer/www/pkg/ (not committed).
viewer-build:
    {{env_setup}}viewer/scripts/build.sh

# Serve the viewer locally at http://127.0.0.1:8787/
viewer-dev:
    viewer/scripts/dev.sh

# Node test suites (viewer/README.md "验证" list, without the browser test).
viewer-tests:
    cd viewer && node tests/analysis.mjs
    cd viewer && node tests/library.mjs
    cd viewer && node tests/audio.mjs
    cd viewer && node tests/skin.mjs
    cd viewer && node tests/viewer.mjs
    cd viewer && node tests/timeline.mjs
    cd viewer && node tests/options.mjs
    cd viewer && node tests/mods.mjs
    cd viewer && node tests/url.mjs
    cd viewer && node tests/loop.mjs
    cd viewer && node tests/transport.mjs
    cd viewer && node tests/difficulty.mjs
    cd viewer && node tests/cards.mjs
    cd viewer && node tests/keyboard.mjs
    cd viewer && node tests/files.mjs
    cd viewer && node tests/library-view.mjs
    cd viewer && node tests/audio-view.mjs
    cd viewer && node tests/timing-view.mjs
    cd viewer && node tests/options-view.mjs
    cd viewer && node tests/layout-view.mjs
    cd viewer && node tests/file-input-view.mjs
    cd viewer && node tests/playback-view.mjs
    cd viewer && node tests/skin-view.mjs
    cd viewer && node tests/playback-controls-view.mjs
    cd viewer && node tests/playfield-input.mjs
    cd viewer && node tests/visual-settings-view.mjs
    cd viewer && node tests/importer.mjs
    cd viewer && node tests/import-store.mjs
    cd viewer && node tests/i18n.mjs
    cd viewer && node tests/architecture.mjs

# Browser end-to-end test (needs viewer-build first; set RB_ANGLE=gl on
# machines whose SwiftShader lacks a WebGL2 context).
viewer-browser-test:
    node viewer/tests/browser.mjs
    node viewer/tests/skin-browser.mjs

# Release precheck: the gate above plus changelog extraction for the tag.
#   just release-check v1.3.0
release-check tag: fmt-check clippy test
    python3 player/scripts/extract-changelog.py {{tag}} /tmp/body.md && head -n 5 /tmp/body.md
