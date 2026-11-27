#!/usr/bin/env bash
# Build, then serve ReflecBeat Viewer with the canonical RecollectBeat data root.
#
#   scripts/dev.sh
#   RB_DATA_DIR=/path/to/recollectbeat PORT=8787 scripts/dev.sh
set -euo pipefail
cd "$(dirname "$0")/.."

DATA_DIR="${RB_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat}"
CHART_VERSION="${RB_CHART_VERSION:-MBR-J-A-A-2019121100}"
export RB_DATA_DIR="$DATA_DIR"
export RB_CHART_VERSION="$CHART_VERSION"
export RB_CHART_DIR="${RB_CHART_DIR:-$RB_DATA_DIR/charts/$RB_CHART_VERSION/community}"
export RB_SKIN_DIR="${RB_SKIN_DIR:-$RB_DATA_DIR/skin}"
export RB_LIBRARY_DIR="${RB_LIBRARY_DIR:-$RB_DATA_DIR}"
export RB_FUMENS_DIR="${RB_FUMENS_DIR:-$RB_LIBRARY_DIR/fumens}"
export RB_SFX_DIR="${RB_SFX_DIR:-$RB_LIBRARY_DIR/sfx}"
export RB_LIBRARY_MANIFEST="${RB_LIBRARY_MANIFEST:-$RB_LIBRARY_DIR/library.json}"
export RB_SERVER_ROOT="${RB_SERVER_ROOT:-www}"
export RB_VIEWER_PORT="${RB_VIEWER_PORT:-${PORT:-8787}}"

scripts/build.sh

ARGS=(--root "$RB_SERVER_ROOT" --port "$RB_VIEWER_PORT")
if [[ -d "$RB_CHART_DIR" ]]; then
  ARGS+=(--charts "$RB_CHART_DIR")
else
  ARGS+=(--charts "")
  echo "chart directory not found: $RB_CHART_DIR (starting without the flat chart list)" >&2
fi
if [[ -d "$RB_SKIN_DIR" ]]; then
  ARGS+=(--skin "$RB_SKIN_DIR")
else
  ARGS+=(--skin "")
  echo "skin directory not found: $RB_SKIN_DIR (starting with geometry only)" >&2
fi
if [[ -d "$RB_LIBRARY_DIR" ]]; then
  ARGS+=(--library "$RB_LIBRARY_DIR")
else
  ARGS+=(--library "")
  echo "data root not found: $RB_LIBRARY_DIR (starting without the package library)" >&2
fi
if [[ -f "$RB_LIBRARY_MANIFEST" ]]; then
  ARGS+=(--manifest "$RB_LIBRARY_MANIFEST")
else
  ARGS+=(--manifest "")
fi
if [[ -d "$RB_FUMENS_DIR" ]]; then
  ARGS+=(--fumens "$RB_FUMENS_DIR")
else
  ARGS+=(--fumens "")
fi
if [[ -d "$RB_SFX_DIR" ]]; then
  ARGS+=(--sfx "$RB_SFX_DIR")
else
  ARGS+=(--sfx "")
fi
exec python3 -I scripts/serve.py "${ARGS[@]}"
