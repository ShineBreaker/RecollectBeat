#!/usr/bin/env python3
"""Rasterize the hand-drawn select-screen SVGs into the Android assets.

Canonical replacement for the ad-hoc rasterization behind commit 690c3e0:

    guix shell rsvg-convert python-pillow -- python3 player/scripts/rasterize-ui.py

Reads every ``*.svg`` in ``viewer/www/ui/``, rasterizes with rsvg-convert, writes
``player/app/src/main/assets/ui/<name>.png`` and refreshes ``assets/ui-select/MANIFEST.json``
with sizes and SHA-256. The geometry contract with the original arcade textures is documented
in docs/assets.md: both skins share the same fractional layout, so one set of Compose offsets
fits either.
"""

from __future__ import annotations

import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SVG_DIR = REPO / "viewer/www/ui"
OUT_DIR = REPO / "player/app/src/main/assets/ui"
MANIFEST = REPO / "assets/ui-select/MANIFEST.json"
SCALE = 2.0


def rasterize(svg: Path, png: Path) -> tuple[int, int]:
    # The music card uses the replacement bitmap's dimensions as layout units (K152).
    scale = 1.0 if svg.stem.startswith("match_card_rank_") else SCALE
    result = subprocess.run(
        ["rsvg-convert", "-z", str(scale), "-f", "png", "-o", str(png), str(svg)],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise SystemExit(f"rsvg-convert failed for {svg.name}: {result.stderr.strip()}")
    from PIL import Image

    with Image.open(png) as image:
        return image.width, image.height


def main() -> int:
    svgs = sorted(SVG_DIR.glob("*.svg"))
    if not svgs:
        raise SystemExit(f"no SVGs under {SVG_DIR}")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    files = []
    for svg in svgs:
        png = OUT_DIR / f"{svg.stem}.png"
        width, height = rasterize(svg, png)
        digest = hashlib.sha256(png.read_bytes()).hexdigest()
        files.append({
            "source_svg": str(svg.relative_to(REPO)),
            "output": str(png.relative_to(REPO)),
            "raster_width": width,
            "raster_height": height,
            "sha256": digest,
            "bytes": png.stat().st_size,
        })
    manifest = {
        "version": 1,
        "purpose": "RecollectBeat Android select-screen textures rasterized from viewer/www/ui; "
                   "regenerate with player/scripts/rasterize-ui.py.",
        "source_dir": "viewer/www/ui",
        "output_dir": "player/app/src/main/assets/ui",
        "scale": SCALE,
        "scale_overrides": {"match_card_rank_*": 1.0},
        "files": files,
    }
    MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    MANIFEST.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")
    print(f"rasterized {len(files)} ui textures -> {OUT_DIR}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
