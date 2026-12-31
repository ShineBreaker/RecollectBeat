#!/usr/bin/env python3
"""Generate the built-in HUD glyph atlas and its metric table from the bundled serif face.

The renderer's behind-notes HUD draws its text natively from a single atlas texture.  Earlier
revisions baked a 5x7 / 12x12 pixel grid into that atlas and let the GPU upscale it 4-7x, which is
what made the HUD read as blurred and washed out.  This script rasterises the same characters
straight from `player/app/src/main/res/font/game_serif.ttf` (the face the Compose HUD uses) at
exact target pixel sizes, one tier per rendered cap height, and writes:

  * `hud_font.png`  — RGBA8 straight-alpha white ink (`H` is one tier's cap height in pixels).
  * `../src/renderer/hud_font_atlas.rs` — metrics (advance, bearings, per-tier cell rects).

Both files are checked in; the renderer embeds them, so nothing here runs at build or play time.
Re-run only when the character set, the face or the tier ladder changes:

    python3 crates/rbrender/assets/gen_hud_font.py

Requires Pillow and fontTools (the repository already builds its skin atlas with Pillow).
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
from pathlib import Path

from fontTools.ttLib import TTFont
from PIL import Image, ImageFont

ROOT = Path(__file__).resolve()
ASSETS = ROOT.parent
REPO = ASSETS.parents[2]
FACE = REPO / "player/app/src/main/res/font/game_serif.ttf"
ATLAS_PNG = ASSETS / "hud_font.png"
METRICS_RS = ASSETS.parent / "src/renderer/hud_font_atlas.rs"

# Characters the behind-notes HUD can emit.  Order matches `ORDER` / `CJK_ORDER` in `hud_font.rs`:
# the metric tables are indexed by this order, so appending characters is safe and reordering is not.
LATIN = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ.:-+%/=·"
CJK = "早晚对手偏差平均遅相ずれ"

# CJK glyphs share the Latin em square, matching the Compose HUD (`fontSize.sp` for both scripts):
# a Han glyph then reads about 1.2x the Latin cap height without a hand-tuned scale factor.

# One atlas tier per rendered Latin cap height in pixels.  `hud_font.rs` picks the smallest tier
# that still covers the requested ink height, so glyphs are only ever shrunk (never upscaled) on
# normal phone densities; the ladder spans 14..112 px, which covers 10sp labels through the 46sp
# combo readout from 1.5x to 4x screen densities.
TIERS = (14, 20, 28, 40, 56, 80, 112)

# CJK labels only ever appear at label sizes, so they stop at the 56 px tier instead of paying for
# two extra large copies; digits reach the 112 px tier for the combo readout.  `0` caps a character
# at that tier.
TIER_CAP = {"cjk": 56, "digit": 112, "latin": 80}

# Transparent margin baked around every glyph: one texel keeps bilinear sampling of a scaled quad
# from bleeding into the neighbouring cell.
PAD = 1

# Synthetic bold: the face ships a single weight while the Compose HUD asks for `FontWeight.Bold`,
# which Skia fakes by emboldening.  One texel of emboldening per 48 px of em tracks that look
# closely enough while staying rasterised by FreeType (no separate stroke pass at draw time).
BOLD_EM_DIVISOR = 48

# Shelf packing width.  The atlas must stay a power-of-two texture other devices can bind without
# a row-pitch surprise; the renderer uploads `width * 4` bytes per row.
ATLAS_WIDTH = 1024

# One analytic anti-aliased disc below the glyph shelf backs every rounded bar end and circular
# marker the native HUD draws, so those keep needing no second texture binding.
DISC_SIZE = 32


def cap_ratio(face: TTFont) -> float:
    """Cap height as a fraction of the em square; `H` matches the OS/2 value in this face."""
    return face["OS/2"].sCapHeight / face["head"].unitsPerEm


def advance_ratio(face: TTFont, ch: str, cap: float) -> float:
    """Horizontal pen advance per unit of requested ink height."""
    units = face["head"].unitsPerEm
    name = face.getBestCmap()[ord(ch)]
    return face["hmtx"][name][0] / (cap * units)


def raster(ch: str, cap_px: int, cap: float) -> tuple[Image.Image, int, int]:
    """Rasterises one glyph and returns `(alpha mask, left offset, top offset)` in pixels.

    Offsets are relative to the glyph origin (pen position on the baseline), so they encode the
    real bearing of the face instead of a centred bitmap cell.
    """
    em = cap_px / cap
    size = max(4, round(em))
    font = ImageFont.truetype(str(FACE), size=size)
    stroke = round(size / BOLD_EM_DIVISOR)
    # 加粗时保留笔画内部的填充；只画轮廓会在粗笔画中间留下透明缝。
    core, (offset_x, offset_y) = font.getmask2(
        ch, mode="L", anchor="ls", stroke_width=stroke, stroke_filled=True
    )
    # `getmask2` hands back a bare FreeType bitmap wrapper; wrap it so it can be pasted.
    return Image.Image()._new(core), offset_x, offset_y


def max_tier(ch: str) -> int:
    if ch in CJK:
        return TIER_CAP["cjk"]
    if ch.isdigit():
        return TIER_CAP["digit"]
    return TIER_CAP["latin"]


def stamp_disc(atlas: Image.Image, top: int) -> None:
    """Analytic anti-aliased disc: a one pixel coverage ramp keeps rounded ends smooth."""
    radius = DISC_SIZE * 0.5 - 0.5
    center = DISC_SIZE * 0.5
    for y in range(DISC_SIZE):
        for x in range(DISC_SIZE):
            distance = ((x + 0.5 - center) ** 2 + (y + 0.5 - center) ** 2) ** 0.5
            coverage = min(max(radius + 0.5 - distance, 0.0), 1.0)
            if coverage <= 0.0:
                continue
            atlas.putpixel((x, top + y), (255, 255, 255, round(coverage * 255)))


def build() -> tuple[Image.Image, dict]:
    chars = LATIN + CJK
    face = TTFont(str(FACE))
    cap = cap_ratio(face)
    advances = [advance_ratio(face, ch, cap) for ch in chars]
    space_advance = face["hmtx"][face.getBestCmap()[0x20]][0] / (
        cap * face["head"].unitsPerEm
    )

    # (tier index, char index) -> (x, y, w, h, left, up); missing cells stay None.  `left` is the
    # cell's left bearing from the pen position and `up` its top extent above the baseline, both
    # in atlas pixels, so the renderer never has to guess a centred bitmap cell.
    cells: dict[tuple[int, int], tuple[int, int, int, int, int, int]] = {}
    shelf = ATLAS_WIDTH
    x = 0
    y = 0
    row_height = 0
    placed: list[tuple[int, int, int, int, Image.Image]] = []
    # Largest tier first: shelf packing keeps the tall rows at the top and wastes less padding.
    for tier in reversed(TIERS):
        for index, ch in enumerate(chars):
            if tier > max_tier(ch):
                continue
            mask, offset_x, offset_y = raster(ch, tier, cap)
            mask_w, mask_h = mask.size
            width = mask_w + PAD * 2
            height = mask_h + PAD * 2
            if x + width > shelf:
                x = 0
                y += row_height
                row_height = 0
            cells[(TIERS.index(tier), index)] = (
                x,
                y,
                width,
                height,
                offset_x - PAD,
                PAD - offset_y,
            )
            placed.append((x + PAD, y + PAD, tier, index, mask))
            x += width
            row_height = max(row_height, height)
    disc_top = y + row_height
    atlas_height = disc_top + DISC_SIZE
    # Round the height up to a multiple of 4 so every row keeps the 256-byte pitch alignment the
    # renderer uploads with (`ATLAS_WIDTH * 4 % 256 == 0`).
    atlas_height = (atlas_height + 3) // 4 * 4

    atlas = Image.new("RGBA", (ATLAS_WIDTH, atlas_height), (255, 255, 255, 0))
    for px, py, _tier, _index, mask in placed:
        atlas.paste((255, 255, 255, 255), (px, py, px + mask.size[0], py + mask.size[1]), mask)
    stamp_disc(atlas, disc_top)

    metrics = {
        "chars": chars,
        "advances": advances,
        "space_advance": space_advance,
        "cells": cells,
        "height": atlas_height,
        "disc_top": disc_top,
    }
    return atlas, metrics


def write_metrics(atlas_height: int, metrics: dict) -> None:
    chars: str = metrics["chars"]
    advances: list[float] = metrics["advances"]
    cells = metrics["cells"]
    lines = [
        "//! Generated by `crates/rbrender/assets/gen_hud_font.py`; do not edit by hand.",
        "//!",
        "//! Per-tier cells of the built-in HUD glyph atlas (`assets/hud_font.png`) plus the advance of",
        "//! every character, measured from `player/app/src/main/res/font/game_serif.ttf`.",
        "",
        f"/// Atlas texture width in pixels (`ATLAS_WIDTH * 4` keeps wgpu's 256-byte row pitch).",
        "pub(super) const ATLAS_WIDTH: u32 = 1024;",
        "",
        "/// Atlas texture height in pixels.",
        f"pub(super) const ATLAS_HEIGHT: u32 = {atlas_height};",
        "",
        "/// Rendered Latin cap height of each tier, smallest first.",
        "pub(super) const TIERS: [u16; 7] = ["
        + ", ".join(str(tier) for tier in TIERS)
        + "];",
        "",
        "/// Characters in atlas order: the 44 Latin entries then the 12 CJK entries.",
        f'pub(super) const CHARS: &str = "{chars}";',
        "",
        "/// Horizontal advance per unit of requested ink height, indexed like [`CHARS`].",
        "pub(super) const ADVANCE: [f32; 56] = [",
    ]
    for start in range(0, len(advances), 8):
        lines.append("    " + ", ".join(f"{v:.5}" for v in advances[start:start + 8]) + ",")
    lines += [
        "];",
        "",
        "/// Advance of a blank glyph (space) per unit of requested ink height.",
        f"pub(super) const SPACE_ADVANCE: f32 = {metrics['space_advance']:.5};",
        "",
        "/// Top row of the analytic anti-aliased disc the rounded bars crop from.",
        f"pub(super) const DISC_TOP: u32 = {metrics['disc_top']};",
        "",
        "/// One glyph cell: `[x, y, width, height, left, up]` in atlas pixels; `left` is the cell's",
        "/// left bearing from the pen position and `up` its top extent above the baseline.",
        "/// `width == 0` marks a tier that carries no copy of that character (large CJK entries).",
        "pub(super) const CELL: [[[i16; 6]; 56]; 7] = [",
    ]
    for tier_index, tier in enumerate(TIERS):
        lines.append(f"    // tier {tier}px cap")
        lines.append("    [")
        for index in range(len(chars)):
            cell = cells.get((tier_index, index))
            if cell is None:
                lines.append("        [0, 0, 0, 0, 0, 0],")
            else:
                body = ", ".join(str(value) for value in cell)
                lines.append(f"        [{body}],")
        lines.append("    ],")
    lines.append("];")
    lines.append("")
    METRICS_RS.write_text("\n".join(lines), encoding="utf-8")
    # The generated source is checked in, so keep it exactly `cargo fmt` clean.
    rustfmt = shutil.which("rustfmt")
    if rustfmt is None:
        print("note: rustfmt not found; run `cargo fmt -p rbrender` to normalise the metrics file")
    else:
        subprocess.run([rustfmt, "--edition", "2021", str(METRICS_RS)], check=True)


def preview(path: Path, atlas: Image.Image, metrics: dict, cap: float) -> None:
    """Renders the reported HUD text at a 720x1600 phone density for eyeballing the result."""
    screen = Image.new("RGBA", (720, 400), (18, 22, 36, 255))
    chars: str = metrics["chars"]
    cells = metrics["cells"]
    pen_y = 24
    runs = [
        (43.0, ["C"]),
        (14.4, list("AR 25.00%")),
        (14.4, ["J", "R"]),
        (66.0, list("1234")),
        (14.4, ["早", "晚"] + list("UR 12.3")),
        (14.4, list("JUST 12 GREAT 45 GOOD 6 KEEP 0 MISS 0")),
        (29.0, list("CLEAR 0%")),
    ]
    for ink, text in runs:
        want = next((t for t, value in enumerate(TIERS) if value >= ink), len(TIERS) - 1)
        pen_x = 16.0
        for ch in text:
            if ch == " ":
                pen_x += metrics["space_advance"] * ink
                continue
            index = chars.index(ch)
            tier = want
            while tier > 0 and cells.get((tier, index)) is None:
                tier -= 1
            cell = cells.get((tier, index))
            if cell is None:
                continue
            x, y, width, height, left, top = cell
            scale = ink / TIERS[tier]
            box = atlas.crop((x, y, x + width, y + height))
            target = (max(1, round(width * scale)), max(1, round(height * scale)))
            sample = box.resize(target, Image.LANCZOS)
            screen.alpha_composite(
                sample,
                (round(pen_x + left * scale), round(pen_y - top * scale)),
            )
            pen_x += metrics["advances"][index] * ink
        pen_y += round(ink * 1.6) + 6
    screen.save(path)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--preview", type=Path, help="write a sample render to this PNG")
    args = parser.parse_args()

    atlas, metrics = build()
    atlas.save(ATLAS_PNG, optimize=True)
    write_metrics(metrics["height"], metrics)
    face = TTFont(str(FACE))
    cap = cap_ratio(face)
    size = ATLAS_PNG.stat().st_size
    print(f"atlas {ATLAS_WIDTH}x{metrics['height']} -> {ATLAS_PNG.relative_to(REPO)} ({size // 1024} KiB)")
    if args.preview:
        preview(args.preview, atlas, metrics, cap)
        print(f"preview -> {args.preview}")


if __name__ == "__main__":
    main()
