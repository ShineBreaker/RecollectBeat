#!/usr/bin/env bash
# Build the wasm module and generate the JS bindings under www/pkg/.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

TARGET=wasm32-unknown-unknown
cargo build -p rbviewer-web --target "$TARGET" --profile wasm-release

WASM_BINDGEN="${WASM_BINDGEN:-$(command -v wasm-bindgen || true)}"
CACHE_ROOT="${XDG_CACHE_HOME:-$HOME/.cache}/recollectbeat/wasm-bindgen"
if [[ -z "${WASM_BINDGEN}" ]]; then
  for candidate in \
    "${CARGO_HOME:-$HOME/.local/share/cargo}/bin/wasm-bindgen" \
    "$HOME/.cargo/bin/wasm-bindgen" \
    "$CACHE_ROOT/bin/wasm-bindgen"; do
    if [[ -x "$candidate" ]]; then
      WASM_BINDGEN="$candidate"
      break
    fi
  done
fi
if [[ -z "${WASM_BINDGEN}" ]]; then
  # The CLI version must match the wasm-bindgen crate, so it cannot come from a distro
  # package. Install it into the per-user cache instead of the global cargo prefix.
  echo "wasm-bindgen not found. Install it without touching the global cargo prefix:" >&2
  echo "  cargo install --root \"$CACHE_ROOT\" wasm-bindgen-cli --version 0.2.130 --locked" >&2
  echo "  export WASM_BINDGEN=\"$CACHE_ROOT/bin/wasm-bindgen\"" >&2
  exit 1
fi

mkdir -p viewer/www/pkg
"$WASM_BINDGEN" --target web --out-dir viewer/www/pkg --out-name rbviewer \
  "target/$TARGET/wasm-release/rbviewer_web.wasm"

echo "built viewer/www/pkg/ (wasm $(du -h viewer/www/pkg/rbviewer_bg.wasm | cut -f1))"
