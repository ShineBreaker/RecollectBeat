#!/usr/bin/env bash
# Build the wasm module and generate the JS bindings under www/pkg/.
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=wasm32-unknown-unknown
cargo build -p rbviewer-web --target "$TARGET" --release

WASM_BINDGEN="${WASM_BINDGEN:-$(command -v wasm-bindgen || true)}"
if [[ -z "${WASM_BINDGEN}" ]]; then
  for candidate in \
    "${CARGO_HOME:-$HOME/.local/share/cargo}/bin/wasm-bindgen" \
    "$HOME/.cargo/bin/wasm-bindgen"; do
    if [[ -x "$candidate" ]]; then
      WASM_BINDGEN="$candidate"
      break
    fi
  done
fi
if [[ -z "${WASM_BINDGEN}" ]]; then
  echo "wasm-bindgen not found. Install it with:" >&2
  echo "  cargo install wasm-bindgen-cli --version 0.2.130 --locked" >&2
  exit 1
fi

mkdir -p www/pkg
"$WASM_BINDGEN" --target web --out-dir www/pkg --out-name rbviewer \
  "target/$TARGET/release/rbviewer_web.wasm"

echo "built www/pkg/ (wasm $(du -h www/pkg/rbviewer_bg.wasm | cut -f1))"
