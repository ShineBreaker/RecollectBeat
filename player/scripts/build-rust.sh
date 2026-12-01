#!/usr/bin/env bash
# Build the Rust JNI library (crates/rbandroid) for player/ and place it where Gradle expects it:
#   player/app/build/generated/jniLibs/<abi>/librecollectbeat_player.so
#
# Linkers come from the NDK; minSdk is 31 (user decision, 2026-12-01). The release profile is
# built with panic=abort because a panic must never unwind across JNI.
#
# Environment:
#   RB_ANDROID_PROFILE   cargo profile (default: release)
#   RB_ANDROID_ABIS      space-separated Android targets (default: both 64-bit ABIs, Waydroid needs x86_64)
# Extra arguments are passed to every `cargo build`.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

# The repository-local toolchain (git-ignored) isolates rustup/cargo from $HOME; fall back to the
# ambient one on machines without it.
# shellcheck disable=SC1091
[[ -f "$ROOT/.agents/workfile/toolchain/env.sh" ]] && source "$ROOT/.agents/workfile/toolchain/env.sh"

API=31
PROFILE="${RB_ANDROID_PROFILE:-release}"
TARGETS="${RB_ANDROID_ABIS:-aarch64-linux-android x86_64-linux-android}"
OUT="$ROOT/player/app/build/generated/jniLibs"

# Locate the NDK: ANDROID_NDK_HOME, else the newest ndk/ under ANDROID_HOME.
if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
  [[ -n "${ANDROID_HOME:-}" ]] || { echo "ANDROID_HOME or ANDROID_NDK_HOME must be set" >&2; exit 2; }
  ANDROID_NDK_HOME="$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1)"
fi
TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
[[ -x "$TOOLCHAIN/clang" ]] || { echo "NDK toolchain not found at $TOOLCHAIN" >&2; exit 2; }

# Guix leaks host include/library paths into the NDK clang (it then resolves glibc headers and
# fails on gnu/stubs-*.h); strip them for this build only.
unset C_INCLUDE_PATH CPLUS_INCLUDE_PATH LIBRARY_PATH CPATH OBJC_INCLUDE_PATH

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android$API-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$TOOLCHAIN/x86_64-linux-android$API-clang"
export CARGO_PROFILE_RELEASE_PANIC=abort

for target in $TARGETS; do
  case "$target" in
    aarch64-linux-android) abi=arm64-v8a ;;
    x86_64-linux-android) abi=x86_64 ;;
    *) echo "unsupported target: $target" >&2; exit 2 ;;
  esac
  cargo build -p rbandroid --target "$target" --profile "$PROFILE" "$@"
  mkdir -p "$OUT/$abi"
  "$TOOLCHAIN/llvm-strip" "$ROOT/target/$target/$PROFILE/librecollectbeat_player.so" \
    -o "$OUT/$abi/librecollectbeat_player.so"
  echo "built $abi <- $target ($PROFILE)"
done
