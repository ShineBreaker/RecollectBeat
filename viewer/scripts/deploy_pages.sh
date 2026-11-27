#!/usr/bin/env bash
# Build the static site and publish it to Cloudflare Pages.
#
# The first run needs a Pages project and a logged-in Wrangler:
#   wrangler login
#   wrangler pages project create recollectbeat --production-branch main
#
# Override PAGES_PROJECT / PAGES_OUT to use another project or output directory.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DATA_ROOT="${RB_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat}"
OUT="${PAGES_OUT:-$DATA_ROOT/.pages/site}"
PROJECT="${PAGES_PROJECT:-recollectbeat}"

# A skeleton build must never overwrite the full site's library index.
for arg in "$@"; do
  if [[ "$arg" == "--skeleton" ]]; then
    OUT="${PAGES_OUT:-$ROOT/viewer/dist/site}"
    break
  fi
done

python3 -I "$ROOT/viewer/scripts/build_site.py" --out "$OUT" "$@"

if command -v wrangler >/dev/null 2>&1; then
  WRANGLER=(wrangler)
elif command -v npx >/dev/null 2>&1; then
  # Run Wrangler from the npm cache instead of requiring a global install.
  WRANGLER=(npx --yes wrangler@4)
else
  echo "wrangler/npx not found. Run inside 'guix shell node' or install Node." >&2
  exit 1
fi

if ! "${WRANGLER[@]}" whoami >/dev/null 2>&1; then
  echo "wrangler is not logged in; run '${WRANGLER[*]} login' once, then retry." >&2
  exit 1
fi

"${WRANGLER[@]}" pages deploy "$OUT" \
  --project-name "$PROJECT" \
  --branch main \
  --commit-dirty=true
