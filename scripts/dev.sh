#!/usr/bin/env bash
# Build, then serve the viewer with a read-only chart-library endpoint.
#
#   RB_CHART_DIR=/path/to/community scripts/dev.sh
#   PORT=8787 scripts/dev.sh
set -euo pipefail
cd "$(dirname "$0")/.."

scripts/build.sh

CHART_DIR="${RB_CHART_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat/charts/MBR-J-A-A-2019121100/community}"
ARGS=(--root www --port "${PORT:-8787}")
if [[ -d "$CHART_DIR" ]]; then
  ARGS+=(--charts "$CHART_DIR")
else
  echo "chart directory not found: $CHART_DIR (starting without the library list)" >&2
fi
exec python3 -I scripts/serve.py "${ARGS[@]}"
