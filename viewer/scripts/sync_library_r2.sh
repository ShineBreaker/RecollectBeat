#!/usr/bin/env bash
# Mirror the external library to the private R2 bucket that .github/workflows/deploy.yml
# downloads from. Run this after exporting or changing charts, audio, art or hit sounds.
#
# Required environment:
#   CLOUDFLARE_ACCOUNT_ID  R2_ACCESS_KEY_ID  R2_SECRET_ACCESS_KEY  R2_BUCKET
#
# rclone must be on PATH; without a global install:
#   guix shell rclone -- viewer/scripts/sync_library_r2.sh
set -euo pipefail

DATA_ROOT="${RB_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat}"
: "${CLOUDFLARE_ACCOUNT_ID:?set CLOUDFLARE_ACCOUNT_ID}"
: "${R2_ACCESS_KEY_ID:?set R2_ACCESS_KEY_ID}"
: "${R2_SECRET_ACCESS_KEY:?set R2_SECRET_ACCESS_KEY}"
: "${R2_BUCKET:?set R2_BUCKET}"

export RCLONE_CONFIG_R2_TYPE=s3
export RCLONE_CONFIG_R2_PROVIDER=Cloudflare
export RCLONE_CONFIG_R2_ACCESS_KEY_ID="$R2_ACCESS_KEY_ID"
export RCLONE_CONFIG_R2_SECRET_ACCESS_KEY="$R2_SECRET_ACCESS_KEY"
export RCLONE_CONFIG_R2_ENDPOINT="https://${CLOUDFLARE_ACCOUNT_ID}.r2.cloudflarestorage.com"

if [ ! -f "$DATA_ROOT/library.json" ]; then
  echo "missing $DATA_ROOT/library.json; run scripts/export_library.py first" >&2
  exit 1
fi

rclone copyto "$DATA_ROOT/library.json" "r2:$R2_BUCKET/library.json" --progress
for part in fumens sfx skin; do
  if [ ! -d "$DATA_ROOT/$part" ]; then
    echo "missing $DATA_ROOT/$part" >&2
    exit 1
  fi
  # sync keeps the bucket a mirror: songs removed locally are removed from R2 too.
  rclone sync "$DATA_ROOT/$part" "r2:$R2_BUCKET/$part" \
    --fast-list --transfers 16 --progress
done

echo "synced $DATA_ROOT to r2:$R2_BUCKET"
