#!/usr/bin/env python3
"""Generate and pack the built-in Bar Notes v2 skin pack (`builtin-bar`).

Design: Modern Flat (85%) x iOS 27 Liquid Glass x Smartisan Precision (15%),
matching DESIGN.md v2 and scripts/art/tokens.py, adapted to a crisp horizontal
bar silhouette (72x28 logical px, rendered at 2x DPI = 144x56 px).

Outputs:
  * assets/skin/sprites/bar/*.svg        (source SVGs, ignored by APK aapt)
  * assets/skin/packs/builtin-bar/       (v2 skin pack: skin.json + atlas.png)
  * assets/skin/packs/index.json         (bundled pack list for Android/Web)
  * assets/skin/preview-bar.png          (visual inspection sheet, ignored by APK)
  * viewer/www/ui/packs/index.json       (synced for Web static deployment)
  * viewer/www/ui/packs/builtin-bar/     (synced skin.json + atlas.png)
"""

from __future__ import annotations

import json
import math
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "scripts/art"))

import tokens as T  # noqa: E402

PACK_ID = "builtin-bar"
SPRITES_DIR = REPO / "assets/skin/sprites/bar"
PACKS_ROOT = REPO / "assets/skin/packs"
PACK_DIR = PACKS_ROOT / PACK_ID
PREVIEW_PATH = REPO / "assets/skin/preview-bar.png"
WEB_PACKS_ROOT = REPO / "viewer/www/ui/packs"
WEB_PACK_DIR = WEB_PACKS_ROOT / PACK_ID

ATLAS_WIDTH = 1024
PAD = 2

# Standard bar dimensions at 2x DPI (logical 72x28 -> 144x56).
BAR_W, BAR_H = 144, 56
# Visible glass bar inside BAR_W x BAR_H: 136x44 @2x -> 68x22 logical (3.09:1).
BX, BY, BW, BH, BR = 4.0, 6.0, 136.0, 44.0, 5.5
# Inner translucent core inset by 4.5px @2x (2.25 logical collar).
IX, IY, IW, IH, IR = 8.5, 10.5, 127.0, 35.0, 3.0


def write_sprite(name: str, content: str) -> None:
    (SPRITES_DIR / f"{name}.svg").write_text(content, encoding="utf-8", newline="\n")


def glass_grad(gid: str, c_hi: str, c_mid: str, c_lo: str, vertical: bool = False) -> str:
    coords = 'x1="0" y1="0" x2="0" y2="1"' if vertical else 'x1="0.12" y1="0.04" x2="0.88" y2="0.96"'
    return (
        f'<linearGradient id="{gid}" {coords}>'
        f'<stop offset="0" stop-color="{c_hi}"/>'
        f'<stop offset="0.48" stop-color="{c_mid}"/>'
        f'<stop offset="1" stop-color="{c_lo}"/>'
        f'</linearGradient>'
    )


def glass_rim_grad(gid: str, tint: str) -> str:
    return (
        f'<linearGradient id="{gid}" x1="0.10" y1="0.0" x2="0.90" y2="1.0">'
        f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.95"/>'
        f'<stop offset="0.34" stop-color="{tint}" stop-opacity="0.44"/>'
        f'<stop offset="0.68" stop-color="{tint}" stop-opacity="0.14"/>'
        f'<stop offset="1" stop-color="#FFFFFF" stop-opacity="0.62"/>'
        f'</linearGradient>'
    )


def bar_base_defs(pal: dict[str, str], collar_pal: dict[str, str]) -> str:
    return "\n".join([
        glass_grad("collar_g", collar_pal["spec"], collar_pal["core"], collar_pal["rim"]),
        glass_rim_grad("rim_g", pal["light"]),
        f'<linearGradient id="core_g" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{pal["spec"]}"/>'
        f'<stop offset="0.22" stop-color="{pal["light"]}"/>'
        f'<stop offset="0.68" stop-color="{pal["core"]}"/>'
        f'<stop offset="1" stop-color="{pal["rim"]}"/>'
        f'</linearGradient>',
        f'<linearGradient id="lumen_g" x1="0" y1="0" x2="1" y2="0">'
        f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.0"/>'
        f'<stop offset="0.14" stop-color="#FFFFFF" stop-opacity="0.34"/>'
        f'<stop offset="0.50" stop-color="#FFFFFF" stop-opacity="0.48"/>'
        f'<stop offset="0.86" stop-color="#FFFFFF" stop-opacity="0.34"/>'
        f'<stop offset="1" stop-color="#FFFFFF" stop-opacity="0.0"/>'
        f'</linearGradient>',
        f'<radialGradient id="halo_g" cx="0.5" cy="0.5" r="0.54">'
        f'<stop offset="0.72" stop-color="{collar_pal["light"]}" stop-opacity="0.26"/>'
        f'<stop offset="1" stop-color="{collar_pal["core"]}" stop-opacity="0"/>'
        f'</radialGradient>',
    ])


def bar_shell(pal: dict[str, str], collar_pal: dict[str, str], gold_ring: bool = False) -> str:
    gold_line = (
        f'  <rect x="{IX - 1.2:.1f}" y="{IY - 1.2:.1f}" width="{IW + 2.4:.1f}" height="{IH + 2.4:.1f}" '
        f'rx="{IR + 0.8:.1f}" fill="none" stroke="{T.GOLD_98}" stroke-width="1.6" opacity="0.88"/>\n'
        if gold_ring else ""
    )
    return (
        f'  <!-- Subtle optical perimeter bloom -->\n'
        f'  <rect x="{BX - 2.0:.1f}" y="{BY - 2.0:.1f}" width="{BW + 4.0:.1f}" height="{BH + 4.0:.1f}" '
        f'rx="{BR + 2.0:.1f}" fill="url(#halo_g)"/>\n'
        f'  <!-- Liquid Glass chamfered collar -->\n'
        f'  <rect x="{BX:.1f}" y="{BY:.1f}" width="{BW:.1f}" height="{BH:.1f}" rx="{BR:.1f}" '
        f'fill="url(#collar_g)" stroke="{collar_pal["deep"]}" stroke-width="1.5"/>\n'
        f'  <rect x="{BX + 1.4:.1f}" y="{BY + 1.4:.1f}" width="{BW - 2.8:.1f}" height="{BH - 2.8:.1f}" '
        f'rx="{BR - 1.0:.1f}" fill="none" stroke="#FFFFFF" stroke-width="1.1" opacity="0.58"/>\n'
        f'  <!-- Inner recessed shadow bed -->\n'
        f'  <rect x="{IX - 1.0:.1f}" y="{IY - 1.0:.1f}" width="{IW + 2.0:.1f}" height="{IH + 2.0:.1f}" '
        f'rx="{IR + 0.6:.1f}" fill="{pal["deep"]}" fill-opacity="0.48"/>\n'
        f'{gold_line}'
        f'  <!-- Translucent luminous glass core -->\n'
        f'  <rect x="{IX:.1f}" y="{IY:.1f}" width="{IW:.1f}" height="{IH:.1f}" rx="{IR:.1f}" fill="url(#core_g)"/>\n'
        f'  <!-- Fine top refraction ribbon (not a plastic oval) -->\n'
        f'  <rect x="{IX + 3.0:.1f}" y="{IY + 2.0:.1f}" width="{IW - 6.0:.1f}" height="4.0" rx="2.0" fill="url(#lumen_g)"/>\n'
        f'  <!-- Directional specular rim hairline -->\n'
        f'  <rect x="{IX + 1.0:.1f}" y="{IY + 1.0:.1f}" width="{IW - 2.0:.1f}" height="{IH - 2.0:.1f}" '
        f'rx="{IR - 0.6:.1f}" fill="none" stroke="url(#rim_g)" stroke-width="1.8"/>'
    )


def bar_end_ticks(color: str = "#FFFFFF", opacity: float = 0.72) -> str:
    return (
        f'  <line x1="18" y1="22" x2="18" y2="34" stroke="{color}" stroke-width="1.8" stroke-linecap="round" opacity="{opacity:.2f}"/>\n'
        f'  <line x1="126" y1="22" x2="126" y2="34" stroke="{color}" stroke-width="1.8" stroke-linecap="round" opacity="{opacity:.2f}"/>'
    )


# ---------------------------------------------------------------------------
# 1. Core Bar Heads (144x56 @2x -> 72x28 logical)
# ---------------------------------------------------------------------------

def gen_tap(name: str, pal: dict[str, str], gold_ring: bool = False, emblem: str | None = None) -> None:
    collar_pal = T.PAL_GOLD if gold_ring else pal
    defs = bar_base_defs(pal, collar_pal)
    if emblem is None:
        if gold_ring:
            gold_stroke = f'stroke="{T.PAL_GOLD["deep"]}" stroke-width="1.1"'
            emblem = (
                bar_end_ticks(T.GOLD_98, 0.85) + "\n"
                + f'  <line x1="30" y1="28" x2="56" y2="28" stroke="{T.GOLD_98}" stroke-width="1.5" stroke-linecap="round" opacity="0.65"/>\n'
                + f'  <line x1="88" y1="28" x2="114" y2="28" stroke="{T.GOLD_98}" stroke-width="1.5" stroke-linecap="round" opacity="0.65"/>\n'
                + f'  {T.four_point_star(72, 28, 12.5, 3.2, T.GOLD_98, 0.96, gold_stroke)}'
            )
        else:
            emblem = (
                bar_end_ticks("#FFFFFF", 0.68) + "\n"
                + '  <line x1="28" y1="28" x2="116" y2="28" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" opacity="0.46"/>\n'
                + '  <rect x="64" y="25.5" width="16" height="5.0" rx="2.5" fill="#FFFFFF" opacity="0.88"/>'
            )
    body = bar_shell(pal, collar_pal, gold_ring=gold_ring) + "\n" + emblem
    write_sprite(name, T.svg_doc(BAR_W, BAR_H, body, defs))


def gen_top_bar(name: str, pal: dict[str, str]) -> None:
    defs = "\n".join([
        glass_grad("top_collar", T.PAL_TOP["spec"], T.PAL_TOP["core"], T.PAL_TOP["rim"]),
        glass_rim_grad("rim_g", T.PAL_TOP["light"]),
        f'<linearGradient id="bed_g" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="#133D20"/><stop offset="1" stop-color="#081E0F"/>'
        f'</linearGradient>',
        f'<linearGradient id="gem_l" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{pal["spec"]}"/><stop offset="0.5" stop-color="{pal["light"]}"/><stop offset="1" stop-color="{pal["core"]}"/>'
        f'</linearGradient>',
        f'<linearGradient id="gem_r" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{pal["light"]}"/><stop offset="0.55" stop-color="{pal["core"]}"/><stop offset="1" stop-color="{pal["rim"]}"/>'
        f'</linearGradient>',
        f'<radialGradient id="halo_g" cx="0.5" cy="0.5" r="0.54">'
        f'<stop offset="0.72" stop-color="{T.PAL_TOP["light"]}" stop-opacity="0.28"/>'
        f'<stop offset="1" stop-color="{T.PAL_TOP["core"]}" stop-opacity="0"/>'
        f'</radialGradient>',
    ])
    # Dual-facet precision crystal diamond flanked by emerald wings (symmetric for horizontal TOP bar)
    body = f"""  <rect x="{BX - 2.0:.1f}" y="{BY - 2.0:.1f}" width="{BW + 4.0:.1f}" height="{BH + 4.0:.1f}" rx="{BR + 2.0:.1f}" fill="url(#halo_g)"/>
  <rect x="{BX:.1f}" y="{BY:.1f}" width="{BW:.1f}" height="{BH:.1f}" rx="{BR:.1f}" fill="url(#top_collar)" stroke="{T.PAL_TOP['deep']}" stroke-width="1.5"/>
  <rect x="{BX + 1.4:.1f}" y="{BY + 1.4:.1f}" width="{BW - 2.8:.1f}" height="{BH - 2.8:.1f}" rx="{BR - 1.0:.1f}" fill="none" stroke="url(#rim_g)" stroke-width="1.4"/>
  <rect x="{IX:.1f}" y="{IY:.1f}" width="{IW:.1f}" height="{IH:.1f}" rx="{IR:.1f}" fill="url(#bed_g)" stroke="{T.PAL_TOP['light']}" stroke-width="1.1" stroke-opacity="0.55"/>
  <!-- Side emerald precision bars -->
  <rect x="16" y="25.5" width="32" height="5.0" rx="2.5" fill="{T.PAL_TOP['light']}" opacity="0.65"/>
  <rect x="96" y="25.5" width="32" height="5.0" rx="2.5" fill="{T.PAL_TOP['light']}" opacity="0.65"/>
  <!-- Dual-facet prism crystal -->
  <path d="M 55 28 L 72 14.5 L 72 41.5 Z" fill="url(#gem_l)"/>
  <path d="M 72 14.5 L 89 28 L 72 41.5 Z" fill="url(#gem_r)"/>
  <path d="M 55 28 L 72 14.5 L 89 28 L 72 41.5 Z" fill="none" stroke="#FFFFFF" stroke-width="1.7" stroke-linejoin="round" opacity="0.95"/>
  <line x1="72" y1="15.5" x2="72" y2="40.5" stroke="#FFFFFF" stroke-width="1.0" opacity="0.45"/>"""
    write_sprite(name, T.svg_doc(BAR_W, BAR_H, body, defs))


def vo_chevron_emblem(pal: dict[str, str]) -> str:
    """Wide, crisp dual-facet downward V-chevron tailored for a 144x56 bar."""
    d = "M 42 17 L 72 24.5 L 102 17 L 72 40.5 Z"
    return f"""  <g>
    <defs>
      <linearGradient id="vo_fl" x1="0.1" y1="0" x2="0.85" y2="1">
        <stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="{pal['spec']}"/>
      </linearGradient>
      <linearGradient id="vo_fr" x1="0" y1="0" x2="0.8" y2="1">
        <stop offset="0" stop-color="{pal['spec']}" stop-opacity="0.55"/>
        <stop offset="1" stop-color="{pal['light']}" stop-opacity="0.65"/>
      </linearGradient>
      <clipPath id="vo_c"><path d="{d}"/></clipPath>
    </defs>
    {bar_end_ticks("#FFFFFF", 0.65)}
    <path d="{d}" transform="translate(0 1.8)" fill="{pal['deep']}" opacity="0.34"/>
    <path d="{d}" fill="url(#vo_fl)"/>
    <rect x="72" y="12" width="40" height="34" fill="url(#vo_fr)" clip-path="url(#vo_c)"/>
    <path d="{d}" fill="none" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round" opacity="0.96"/>
    <line x1="72" y1="24.5" x2="72" y2="39.0" stroke="#FFFFFF" stroke-width="1.2" opacity="0.82"/>
  </g>"""


def gen_long_head(name: str, pal: dict[str, str], top: bool = False, vo: bool = False) -> None:
    collar_pal = T.PAL_TOP if top else pal
    defs = bar_base_defs(pal, collar_pal)
    if top:
        emblem = (
            f'  <rect x="16" y="25.5" width="30" height="5.0" rx="2.5" fill="{T.PAL_TOP["spec"]}" opacity="0.62"/>\n'
            f'  <rect x="98" y="25.5" width="30" height="5.0" rx="2.5" fill="{T.PAL_TOP["spec"]}" opacity="0.62"/>\n'
            f'  <path d="M 56 17 L 88 17 L 72 41 Z" fill="{pal["spec"]}" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round"/>\n'
            f'  {T.four_point_star(72, 24.5, 5.5, 1.5, T.PAL_TOP["core"], 0.92)}'
        )
    elif vo:
        emblem = vo_chevron_emblem(pal)
    else:
        emblem = (
            bar_end_ticks("#FFFFFF", 0.78) + "\n"
            + '  <path d="M 60 31 L 75 15 L 72.5 26 L 84 26 L 69 41 L 71.5 31 Z" fill="#FFFFFF" opacity="0.96"/>'
        )
    # Subtle top-edge dock notch indicating the hold body joins seamlessly above the bar
    dock = (
        f'  <rect x="26" y="{BY:.1f}" width="92" height="4.2" rx="2.1" fill="#FFFFFF" opacity="0.72"/>'
    )
    body = bar_shell(pal, collar_pal, gold_ring=False) + "\n" + dock + "\n" + emblem
    write_sprite(name, T.svg_doc(BAR_W, BAR_H, body, defs))


def gen_long_tail(name: str, pal: dict[str, str], is_bg: bool = False) -> None:
    """Upper-half chamfered bar end-cap (y=6..28 in 144x56); y=28 is the exact join seam."""
    if is_bg:
        defs = (
            f'<linearGradient id="fill" x1="0" y1="0" x2="1" y2="0">'
            f'<stop offset="0" stop-color="{pal["rim"]}" stop-opacity="0.72"/>'
            f'<stop offset="0.5" stop-color="{pal["core"]}" stop-opacity="0.90"/>'
            f'<stop offset="1" stop-color="{pal["rim"]}" stop-opacity="0.72"/>'
            f'</linearGradient>'
        )
        # Strictly inside y=8..28 so flipping 180deg at the head never sticks out past y=50.
        body = (
            '  <path d="M 10 28 L 10 13 Q 10 8 15 8 L 129 8 Q 134 8 134 13 L 134 28 Z" fill="url(#fill)"/>'
        )
        write_sprite(name, T.svg_doc(BAR_W, BAR_H, body, defs))
        return

    defs = glass_grad("cap", pal["spec"], pal["core"], pal["rim"], vertical=True)
    body = (
        f'  <path d="M 4 28 L 4 11.5 Q 4 6 9.5 6 L 134.5 6 Q 140 6 140 11.5 L 140 28 '
        f'L 131 28 L 131 15 Q 131 13 129 13 L 15 13 Q 13 13 13 15 L 13 28 Z" '
        f'fill="url(#cap)" stroke="{pal["deep"]}" stroke-width="1.4" stroke-linejoin="round"/>\n'
        f'  <path d="M 7.5 11.5 Q 7.5 8.2 10.8 8.2 L 133.2 8.2 Q 136.5 8.2 136.5 11.5" '
        f'fill="none" stroke="#FFFFFF" stroke-width="1.5" opacity="0.78" stroke-linecap="round"/>'
    )
    write_sprite(name, T.svg_doc(BAR_W, BAR_H, body, defs))


def gen_long_body(name: str, pal: dict[str, str], striped: bool = False) -> None:
    """92x312 bar-matched satin glass ribbon; bright rails at x=13..79 (66px, tucked inside 68px bar)."""
    defs = (
        f'<linearGradient id="beam" x1="0" y1="0" x2="1" y2="0">'
        f'<stop offset="0" stop-color="{pal["core"]}" stop-opacity="0"/>'
        f'<stop offset="0.09" stop-color="{pal["rim"]}" stop-opacity="0.34"/>'
        f'<stop offset="0.145" stop-color="{pal["light"]}" stop-opacity="0.88"/>'
        f'<stop offset="0.25" stop-color="{pal["core"]}" stop-opacity="0.54"/>'
        f'<stop offset="0.50" stop-color="{pal["spec"]}" stop-opacity="0.64"/>'
        f'<stop offset="0.75" stop-color="{pal["core"]}" stop-opacity="0.54"/>'
        f'<stop offset="0.855" stop-color="{pal["light"]}" stop-opacity="0.88"/>'
        f'<stop offset="0.91" stop-color="{pal["rim"]}" stop-opacity="0.34"/>'
        f'<stop offset="1" stop-color="{pal["core"]}" stop-opacity="0"/>'
        f'</linearGradient>'
    )
    parts = [
        '  <rect x="0" y="0" width="92" height="312" fill="url(#beam)"/>',
        '  <rect x="13.0" y="0" width="1.9" height="312" fill="#FFFFFF" opacity="0.72"/>',
        '  <rect x="77.1" y="0" width="1.9" height="312" fill="#FFFFFF" opacity="0.72"/>',
    ]
    if striped:
        for rx in (30, 46, 62):
            parts.append(f'  <rect x="{rx - 0.85}" y="0" width="1.7" height="312" fill="{pal["spec"]}" opacity="0.38"/>')
    write_sprite(name, T.svg_doc(92, 312, "\n".join(parts), defs))


# ---------------------------------------------------------------------------
# 2. Switch Bar Sprites
# ---------------------------------------------------------------------------

def gen_switch_sprites() -> None:
    for fname, pal, txt, fsz in [
        ("switch_head_on", T.PAL_GOLD, "ON", 28),
        ("switch_head_off", T.PAL_AMETHYST, "OFF", 25),
    ]:
        defs = bar_base_defs(pal, pal)
        emblem = (
            bar_end_ticks("#FFFFFF", 0.72) + "\n"
            + f'  <text x="72" y="37.5" text-anchor="middle" font-family=\'{T.SERIF_STACK}\' font-weight="bold" '
            + f'font-size="{fsz}" letter-spacing="1.6" fill="#FFFFFF" stroke="{pal["deep"]}" stroke-width="2.6" '
            + f'stroke-linejoin="round" paint-order="stroke">{txt}</text>'
        )
        write_sprite(fname, T.svg_doc(BAR_W, BAR_H, bar_shell(pal, pal) + "\n" + emblem, defs))

    # switch_head_off_overlay (144x56): brushed-gold rectangular lock cage (stationary)
    defs_cage = glass_grad("bevel", T.GOLD_98, T.GOLD_80, T.GOLD_40)
    body_cage = f"""  <rect x="5" y="7" width="134" height="42" rx="5" fill="none" stroke="url(#bevel)" stroke-width="3.6"/>
  <path d="M 18 11 L 126 45 M 126 11 L 18 45" stroke="url(#bevel)" stroke-width="3.2" stroke-linecap="round"/>
  <rect x="66" y="22" width="12" height="12" rx="2.5" transform="rotate(45 72 28)" fill="{T.GOLD_80}" stroke="{T.GOLD_40}" stroke-width="1.6"/>"""
    write_sprite("switch_head_off_overlay", T.svg_doc(BAR_W, BAR_H, body_cage, defs_cage))

    # switch_head_on_highlight (144x56): additive golden bar rim bloom (stationary)
    defs_eon = (
        f'<linearGradient id="halo" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{T.PAL_GOLD["spec"]}" stop-opacity="0.95"/>'
        f'<stop offset="0.5" stop-color="{T.PAL_GOLD["light"]}" stop-opacity="0.45"/>'
        f'<stop offset="1" stop-color="{T.PAL_GOLD["spec"]}" stop-opacity="0.95"/>'
        f'</linearGradient>'
    )
    body_eon = (
        f'  <rect x="2.5" y="4.5" width="139" height="47" rx="7" fill="none" stroke="{T.PAL_GOLD["light"]}" stroke-width="4.5" opacity="0.55"/>\n'
        f'  <rect x="5.5" y="7.5" width="133" height="41" rx="5" fill="none" stroke="url(#halo)" stroke-width="3.0"/>'
    )
    write_sprite("switch_head_on_highlight", T.svg_doc(BAR_W, BAR_H, body_eon, defs_eon))

    # switch_head_glint (56x56 @2x -> 28x28 logical): compact circular sparkle because switch.rs rotates it 360deg
    defs_gl = (
        '<radialGradient id="gl_r" cx="0.5" cy="0.5" r="0.5">'
        '<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.95"/>'
        '<stop offset="0.38" stop-color="#E8D29B" stop-opacity="0.55"/>'
        '<stop offset="1" stop-color="#000000" stop-opacity="0"/>'
        '</radialGradient>'
    )
    body_gl = (
        '  <circle cx="28" cy="28" r="24" fill="url(#gl_r)"/>\n'
        f'  {T.four_point_star(28, 28, 23, 3.6, "#FFFFFF", 0.92)}'
    )
    write_sprite("switch_head_glint", T.svg_doc(56, 56, body_gl, defs_gl))

    gen_long_body("switch_body_on", T.PAL_GOLD, striped=True)
    gen_long_body("switch_body_off", T.PAL_AMETHYST, striped=True)
    gen_long_tail("switch_tail", T.PAL_GOLD, is_bg=False)
    gen_long_tail("switch_tail_bg", T.PAL_GOLD, is_bg=True)


# ---------------------------------------------------------------------------
# 3. Slider Bar Sprites
# ---------------------------------------------------------------------------

def gen_slider_arrow(name: str, pal: dict[str, str], direction: str) -> None:
    defs = "\n".join([
        glass_grad("collar_g", pal["spec"], pal["core"], pal["rim"]),
        glass_rim_grad("rim_g", pal["light"]),
        f'<linearGradient id="bed_g" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{pal["deep"]}"/><stop offset="1" stop-color="{T.NOCTURNE_DEEP}"/>'
        f'</linearGradient>',
        glass_grad("tail_g", pal["light"], pal["core"], pal["rim"]),
        glass_grad("tip_g", T.PAL_GOLD["spec"], T.PAL_GOLD["core"], T.PAL_GOLD["rim"]),
        f'<clipPath id="bed_clip"><rect x="{IX:.1f}" y="{IY:.1f}" width="{IW:.1f}" height="{IH:.1f}" rx="{IR:.1f}"/></clipPath>',
    ])
    cuts = "\n    ".join(
        f'<line x1="{-20 + i * 16}" y1="0" x2="{20 + i * 16}" y2="56" stroke="{pal["light"]}" stroke-width="1.6" opacity="0.11"/>'
        for i in range(10)
    )
    if direction == "left":
        arrow = (
            '  <path d="M 38 28 L 96 15.5 L 86 28 L 96 40.5 Z" fill="url(#tail_g)" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round"/>\n'
            '  <path d="M 38 28 L 62 22.8 L 57.8 28 L 62 33.2 Z" fill="url(#tip_g)"/>\n'
            '  <line x1="43" y1="28" x2="85" y2="28" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" opacity="0.68"/>'
        )
    elif direction == "right":
        arrow = (
            '  <path d="M 106 28 L 48 15.5 L 58 28 L 48 40.5 Z" fill="url(#tail_g)" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round"/>\n'
            '  <path d="M 106 28 L 82 22.8 L 86.2 28 L 82 33.2 Z" fill="url(#tip_g)"/>\n'
            '  <line x1="101" y1="28" x2="59" y2="28" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" opacity="0.68"/>'
        )
    else:  # up
        arrow = (
            '  <path d="M 72 13 L 106 39 L 72 32.5 L 38 39 Z" fill="url(#tail_g)" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round"/>\n'
            '  <path d="M 72 13 L 86 23.8 L 72 21.2 L 58 23.8 Z" fill="url(#tip_g)"/>\n'
            '  <line x1="72" y1="16" x2="72" y2="32" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" opacity="0.68"/>'
        )
    body = f"""  <rect x="{BX:.1f}" y="{BY:.1f}" width="{BW:.1f}" height="{BH:.1f}" rx="{BR:.1f}" fill="url(#collar_g)" stroke="{pal['deep']}" stroke-width="1.5"/>
  <rect x="{BX + 1.4:.1f}" y="{BY + 1.4:.1f}" width="{BW - 2.8:.1f}" height="{BH - 2.8:.1f}" rx="{BR - 1.0:.1f}" fill="none" stroke="#FFFFFF" stroke-width="1.1" opacity="0.60"/>
  <rect x="{IX:.1f}" y="{IY:.1f}" width="{IW:.1f}" height="{IH:.1f}" rx="{IR:.1f}" fill="url(#bed_g)"/>
  <g clip-path="url(#bed_clip)">
    {cuts}
  </g>
  <rect x="{IX + 1.0:.1f}" y="{IY + 1.0:.1f}" width="{IW - 2.0:.1f}" height="{IH - 2.0:.1f}" rx="{IR - 0.6:.1f}" fill="none" stroke="url(#rim_g)" stroke-width="1.6"/>
{arrow}"""
    write_sprite(name, T.svg_doc(BAR_W, BAR_H, body, defs))


def gen_slider_end(name: str, pal: dict[str, str]) -> None:
    """Upper-half rectangular golden-filled slider end cap (y=6..28 in 144x56)."""
    g = T.PAL_GOLD
    defs = "\n".join([
        glass_grad("end_ring", pal["spec"], pal["core"], pal["rim"], vertical=True),
        # Aligned to slider_body's 92px ribbon at 2x (184px centered on 144px -> x=-20..164)
        f'<linearGradient id="fan_g" gradientUnits="userSpaceOnUse" x1="-20" y1="0" x2="164" y2="0">'
        f'<stop offset="0" stop-color="{g["core"]}" stop-opacity="0"/>'
        f'<stop offset="0.09" stop-color="{g["rim"]}" stop-opacity="0.34"/>'
        f'<stop offset="0.145" stop-color="{g["light"]}" stop-opacity="0.88"/>'
        f'<stop offset="0.25" stop-color="{g["core"]}" stop-opacity="0.54"/>'
        f'<stop offset="0.50" stop-color="{g["spec"]}" stop-opacity="0.64"/>'
        f'<stop offset="0.75" stop-color="{g["core"]}" stop-opacity="0.54"/>'
        f'<stop offset="0.855" stop-color="{g["light"]}" stop-opacity="0.88"/>'
        f'<stop offset="0.91" stop-color="{g["rim"]}" stop-opacity="0.34"/>'
        f'<stop offset="1" stop-color="{g["core"]}" stop-opacity="0"/>'
        f'</linearGradient>',
    ])
    body = (
        '  <path d="M 10 28 L 10 13 Q 10 9 14 9 L 130 9 Q 134 9 134 13 L 134 28 Z" fill="url(#fan_g)"/>\n'
        '  <path d="M 8 28 L 8 12.5 Q 8 10 10.5 10 L 133.5 10 Q 136 10 136 12.5 L 136 28" '
        'fill="none" stroke="#FFFFFF" stroke-width="2.0" opacity="0.62"/>\n'
        f'  <path d="M 4 28 L 4 11.5 Q 4 6 9.5 6 L 134.5 6 Q 140 6 140 11.5 L 140 28 '
        f'L 131 28 L 131 15 Q 131 13 129 13 L 15 13 Q 13 13 13 15 L 13 28 Z" '
        f'fill="url(#end_ring)" stroke="{pal["deep"]}" stroke-width="1.4" stroke-linejoin="round"/>\n'
        '  <path d="M 7.5 11.5 Q 7.5 8.2 10.8 8.2 L 133.2 8.2 Q 136.5 8.2 136.5 11.5" '
        'fill="none" stroke="#FFFFFF" stroke-width="1.5" opacity="0.78" stroke-linecap="round"/>'
    )
    write_sprite(name, T.svg_doc(BAR_W, BAR_H, body, defs))


# ---------------------------------------------------------------------------
# 4. Wide / BigBang Bars (720x88 & 480x88 @2x -> 360x44 & 240x44 logical)
# ---------------------------------------------------------------------------

def gen_wide_bar(name: str, width: int, pal: dict[str, str]) -> None:
    h = 88
    cx, cy = width / 2, h / 2
    defs = "\n".join([
        glass_grad("gold_trim", T.GOLD_98, T.GOLD_60, T.GOLD_40),
        f'<linearGradient id="bar_fill" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{pal["spec"]}"/>'
        f'<stop offset="0.18" stop-color="{pal["light"]}"/>'
        f'<stop offset="0.62" stop-color="{pal["core"]}"/>'
        f'<stop offset="1" stop-color="{pal["deep"]}"/>'
        f'</linearGradient>',
        glass_rim_grad("bar_rim", pal["light"]),
    ])
    end_x_l = 42
    end_x_r = width - 42
    font_size = 38 if width >= 600 else 28
    text_y = 56 if width >= 600 else 53
    letter_spacing = "1.6" if width >= 600 else "0.6"
    body = f"""  <rect x="6" y="8" width="{width - 12}" height="{h - 16}" rx="10" fill="url(#bar_fill)" stroke="url(#gold_trim)" stroke-width="3.6"/>
  <rect x="10" y="12" width="{width - 20}" height="{h - 24}" rx="7" fill="none" stroke="url(#bar_rim)" stroke-width="2.2"/>
  <rect x="20" y="15" width="{width - 40}" height="5" rx="2.5" fill="#FFFFFF" opacity="0.28"/>
  <!-- Chamfered diamond end finials -->
  <rect x="{end_x_l - 12}" y="{cy - 12}" width="24" height="24" rx="4" transform="rotate(45 {end_x_l} {cy})" fill="{pal['deep']}" fill-opacity="0.48" stroke="url(#gold_trim)" stroke-width="2.0"/>
  <rect x="{end_x_r - 12}" y="{cy - 12}" width="24" height="24" rx="4" transform="rotate(45 {end_x_r} {cy})" fill="{pal['deep']}" fill-opacity="0.48" stroke="url(#gold_trim)" stroke-width="2.0"/>
  {T.four_point_star(end_x_l, cy, 9.5, 2.4, "#FFFFFF", 0.94)}
  {T.four_point_star(end_x_r, cy, 9.5, 2.4, "#FFFFFF", 0.94)}
  <text x="{cx}" y="{text_y}" text-anchor="middle" font-family='{T.SERIF_STACK}' font-style="italic" font-weight="bold"
    font-size="{font_size}" letter-spacing="{letter_spacing}"
    fill="#FFFFFF" stroke="{pal['deep']}" stroke-width="3.0" stroke-linejoin="round" paint-order="stroke">Recollect Beat</text>"""
    write_sprite(name, T.svg_doc(width, h, body, defs))


# ---------------------------------------------------------------------------
# 5. Simultaneous-Hit Rectangular Halos (note.modifiers)
# ---------------------------------------------------------------------------

def gen_douji_bars() -> None:
    # douji_ring (196x96 @2x -> 98x48 logical): frames a 72x28 bar cleanly
    w, h = 196, 96
    defs = glass_grad("gold_band", T.GOLD_98, T.PAL_GOLD["light"], T.PAL_GOLD["core"])
    body = f"""  <rect x="13" y="13" width="{w - 26}" height="{h - 26}" rx="12" fill="none" stroke="{T.GOLD_20}" stroke-width="14" opacity="0.36"/>
  <rect x="13" y="13" width="{w - 26}" height="{h - 26}" rx="12" fill="none" stroke="url(#gold_band)" stroke-width="10"/>
  <rect x="13" y="13" width="{w - 26}" height="{h - 26}" rx="12" fill="none" stroke="#FFFFFF" stroke-width="2.2" opacity="0.90"/>"""
    write_sprite("douji_ring", T.svg_doc(w, h, body, defs))

    # douji_ring_diagonal_red / blue (196x96 @2x -> 98x48 logical): top emerald rail + bottom side rail
    for suffix, pal in (("red", T.PAL_LOCAL), ("blue", T.PAL_OPPONENT)):
        defs_d = "\n".join([
            glass_grad("top_rail", T.PAL_TOP["spec"], T.PAL_TOP["light"], T.PAL_TOP["core"]),
            glass_grad("side_rail", pal["spec"], pal["light"], pal["core"]),
        ])
        body_d = f"""  <rect x="13" y="13" width="{w - 26}" height="{h - 26}" rx="12" fill="none" stroke="{T.NOCTURNE_DEEP}" stroke-width="14" opacity="0.50"/>
  <path d="M 13 48 L 13 25 Q 13 13 25 13 L {w - 25} 13 Q {w - 13} 13 {w - 13} 25 L {w - 13} 48" fill="none" stroke="url(#top_rail)" stroke-width="9.5" stroke-linecap="round"/>
  <path d="M {w - 13} 48 L {w - 13} {h - 25} Q {w - 13} {h - 13} {w - 25} {h - 13} L 25 {h - 13} Q 13 {h - 13} 13 {h - 25} L 13 48" fill="none" stroke="url(#side_rail)" stroke-width="9.5" stroke-linecap="round"/>
  <rect x="13" y="13" width="{w - 26}" height="{h - 26}" rx="12" fill="none" stroke="#FFFFFF" stroke-width="2.0" opacity="0.78"/>"""
        write_sprite(f"douji_ring_diagonal_{suffix}", T.svg_doc(w, h, body_d, defs_d))

    # douji_ring_classic (240x124 @2x -> 120x62 logical): soft additive rectangular bloom + star ticks
    cw, ch = 240, 124
    defs_c = "\n".join([
        f'<linearGradient id="c_glow" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{T.GOLD_98}" stop-opacity="0.92"/>'
        f'<stop offset="0.5" stop-color="{T.PAL_GOLD["light"]}" stop-opacity="0.76"/>'
        f'<stop offset="1" stop-color="{T.PAL_AMETHYST["light"]}" stop-opacity="0.82"/>'
        f'</linearGradient>',
    ])
    stars = "\n  ".join([
        T.four_point_star(22, 22, 11, 2.5, "#FFFFFF", 0.90),
        T.four_point_star(cw - 22, 22, 11, 2.5, "#FFFFFF", 0.90),
        T.four_point_star(22, ch - 22, 11, 2.5, "#FFFFFF", 0.90),
        T.four_point_star(cw - 22, ch - 22, 11, 2.5, "#FFFFFF", 0.90),
        T.four_point_star(cw / 2, 14, 9, 2.2, T.GOLD_98, 0.85),
        T.four_point_star(cw / 2, ch - 14, 9, 2.2, T.GOLD_98, 0.85),
    ])
    body_c = f"""  <rect x="20" y="20" width="{cw - 40}" height="{ch - 40}" rx="16" fill="none" stroke="{T.PAL_GOLD['light']}" stroke-width="18" opacity="0.24"/>
  <rect x="20" y="20" width="{cw - 40}" height="{ch - 40}" rx="16" fill="none" stroke="url(#c_glow)" stroke-width="8.5" opacity="0.86"/>
  <rect x="20" y="20" width="{cw - 40}" height="{ch - 40}" rx="16" fill="none" stroke="#FFFFFF" stroke-width="2.4" opacity="0.94"/>
  {stars}"""
    write_sprite("douji_ring_classic", T.svg_doc(cw, ch, body_c, defs_c))


# ---------------------------------------------------------------------------
# Sprite Manifest & Deterministic Atlas Packing
# ---------------------------------------------------------------------------

SPRITE_SPECS: dict[str, tuple[int, int, int]] = {
    # (width, height, dpi_scale)
    "tap_local": (BAR_W, BAR_H, 2),
    "tap_opponent": (BAR_W, BAR_H, 2),
    "gold_local": (BAR_W, BAR_H, 2),
    "gold_opponent": (BAR_W, BAR_H, 2),
    "top_local": (BAR_W, BAR_H, 2),
    "top_opponent": (BAR_W, BAR_H, 2),
    "vo_local": (BAR_W, BAR_H, 2),
    "vo_opponent": (BAR_W, BAR_H, 2),
    "vo_gold_local": (BAR_W, BAR_H, 2),
    "vo_gold_opponent": (BAR_W, BAR_H, 2),
    "long_head_local": (BAR_W, BAR_H, 2),
    "long_head_opponent": (BAR_W, BAR_H, 2),
    "long_head_top_local": (BAR_W, BAR_H, 2),
    "long_head_top_opponent": (BAR_W, BAR_H, 2),
    "long_head_vo_local": (BAR_W, BAR_H, 2),
    "long_head_vo_opponent": (BAR_W, BAR_H, 2),
    "long_body_local": (92, 312, 1),
    "long_body_opponent": (92, 312, 1),
    "long_body_top": (92, 312, 1),
    "long_tail_local": (BAR_W, BAR_H, 2),
    "long_tail_opponent": (BAR_W, BAR_H, 2),
    "long_tail_top": (BAR_W, BAR_H, 2),
    "long_tail_bg_local": (BAR_W, BAR_H, 2),
    "long_tail_bg_opponent": (BAR_W, BAR_H, 2),
    "long_tail_bg_top": (BAR_W, BAR_H, 2),
    "switch_head_on": (BAR_W, BAR_H, 2),
    "switch_head_off": (BAR_W, BAR_H, 2),
    "switch_head_on_highlight": (BAR_W, BAR_H, 2),
    "switch_head_off_overlay": (BAR_W, BAR_H, 2),
    "switch_head_glint": (56, 56, 2),
    "switch_body_on": (92, 312, 1),
    "switch_body_off": (92, 312, 1),
    "switch_tail": (BAR_W, BAR_H, 2),
    "switch_tail_bg": (BAR_W, BAR_H, 2),
    "slider_left_local": (BAR_W, BAR_H, 2),
    "slider_left_opponent": (BAR_W, BAR_H, 2),
    "slider_right_local": (BAR_W, BAR_H, 2),
    "slider_right_opponent": (BAR_W, BAR_H, 2),
    "slider_up_local": (BAR_W, BAR_H, 2),
    "slider_up_opponent": (BAR_W, BAR_H, 2),
    "slider_body": (92, 312, 1),
    "slider_end_local": (BAR_W, BAR_H, 2),
    "slider_end_opponent": (BAR_W, BAR_H, 2),
    "wide_big_local": (720, 88, 2),
    "wide_big_opponent": (720, 88, 2),
    "wide_small_local": (480, 88, 2),
    "wide_small_opponent": (480, 88, 2),
    "douji_ring": (196, 96, 2),
    "douji_ring_diagonal_red": (196, 96, 2),
    "douji_ring_diagonal_blue": (196, 96, 2),
    "douji_ring_classic": (240, 124, 2),
}


def render_svg(svg_path: Path, width: int, height: int, png_path: Path) -> Image.Image:
    res = subprocess.run(
        ["rsvg-convert", "-w", str(width), "-h", str(height), "-o", str(png_path), str(svg_path)],
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        raise SystemExit(f"rsvg-convert failed for {svg_path.name}:\n{res.stderr.strip()}")
    with Image.open(png_path) as opened:
        im = opened.convert("RGBA")
    if im.size != (width, height):
        raise SystemExit(f"{svg_path.name}: got {im.size}, expected {(width, height)}")
    return im


def pack_atlas(images: dict[str, Image.Image]) -> tuple[Image.Image, dict[str, dict[str, int]]]:
    names = sorted(images, key=lambda n: (-images[n].height, -images[n].width, n))
    placements: dict[str, tuple[int, int]] = {}
    x = PAD
    y = PAD
    row_h = 0
    for name in names:
        w, h = images[name].size
        if x + w > ATLAS_WIDTH - PAD:
            x = PAD
            y += row_h + PAD
            row_h = 0
        placements[name] = (x, y)
        x += w + PAD
        row_h = max(row_h, h)
    needed_h = y + row_h + PAD
    atlas = Image.new("RGBA", (ATLAS_WIDTH, needed_h), (0, 0, 0, 0))
    rects: dict[str, dict[str, int]] = {}
    for name in names:
        px, py = placements[name]
        im = images[name]
        atlas.alpha_composite(im, dest=(px, py))
        rects[name] = {"x": px, "y": py, "w": im.width, "h": im.height}
    return atlas, rects


def build_preview(images: dict[str, Image.Image]) -> Image.Image:
    margin, gap, label_h = 16, 12, 16
    names = sorted(images, key=lambda n: (-images[n].height, -images[n].width, n))
    font = ImageFont.load_default()
    measure = ImageDraw.Draw(Image.new("RGB", (1, 1)))
    lw = {n: measure.textbbox((0, 0), n, font=font)[2] for n in names}
    x, y, row_h = margin, margin, 0
    pos: dict[str, tuple[int, int]] = {}
    for name in names:
        im = images[name]
        cw = max(im.width, lw[name])
        if x + cw > ATLAS_WIDTH - margin:
            x = margin
            y += row_h + gap
            row_h = 0
        pos[name] = (x, y)
        x += cw + gap
        row_h = max(row_h, im.height + label_h)
    out = Image.new("RGB", (ATLAS_WIDTH, y + row_h + margin), (16, 21, 40))
    draw = ImageDraw.Draw(out)
    for name in names:
        im = images[name]
        px, py = pos[name]
        cw = max(im.width, lw[name])
        draw.rounded_rectangle(
            (px - 4, py - 4, px + cw + 3, py + im.height + label_h + 2),
            radius=5,
            fill=(24, 31, 56),
            outline=(58, 70, 104),
        )
        out.paste(im, (px + (cw - im.width) // 2, py), im)
        draw.text((px + (cw - lw[name]) // 2, py + im.height + 2), name, fill=(224, 232, 248), font=font)
    return out


def build_manifest(rects: dict[str, dict[str, int]], atlas_size: tuple[int, int]) -> dict:
    def sp(sprite_name: str, extra: dict | None = None) -> dict:
        r = rects[sprite_name]
        dpi = SPRITE_SPECS[sprite_name][2]
        entry: dict = {
            "src": "atlas.png",
            "rect": [r["x"], r["y"], r["w"], r["h"]],
            "source_size": [atlas_size[0], atlas_size[1]],
            "dpi_scale": dpi,
        }
        if extra:
            entry.update(extra)
        return entry

    components = [
        {
            "id": "tap",
            "slot": "note.tap",
            "name": "扁条 · 普通与金球",
            "params": {"rotate_with_angle": False},
            "sprites": {
                "tap_local": sp("tap_local"),
                "tap_opponent": sp("tap_opponent"),
                "slide_local": sp("tap_local"),
                "slide_opponent": sp("tap_opponent"),
                "gold_local": sp("gold_local"),
                "gold_opponent": sp("gold_opponent"),
            },
        },
        {
            "id": "top",
            "slot": "note.top",
            "name": "扁条 · TOP",
            "params": {"rotate_with_angle": False},
            "sprites": {
                "top_local": sp("top_local"),
                "top_opponent": sp("top_opponent"),
            },
        },
        {
            "id": "vo",
            "slot": "note.vo",
            "name": "扁条 · 垂直音符",
            "sprites": {
                "vo_local": sp("vo_local"),
                "vo_opponent": sp("vo_opponent"),
                "vo_gold_local": sp("vo_gold_local"),
                "vo_gold_opponent": sp("vo_gold_opponent"),
            },
        },
        {
            "id": "hold",
            "slot": "note.hold",
            "name": "扁条 · 普通长按",
            "sprites": {
                "long_head_local": sp("long_head_local"),
                "long_head_opponent": sp("long_head_opponent"),
                "long_head_top_local": sp("long_head_top_local"),
                "long_head_top_opponent": sp("long_head_top_opponent"),
                "long_head_vo_local": sp("long_head_vo_local"),
                "long_head_vo_opponent": sp("long_head_vo_opponent"),
                "long_body_local": sp("long_body_local"),
                "long_body_opponent": sp("long_body_opponent"),
                "long_body_top": sp("long_body_top"),
                "long_tail_local": sp("long_tail_local"),
                "long_tail_opponent": sp("long_tail_opponent"),
                "long_tail_top": sp("long_tail_top"),
                "long_tail_bg_local": sp("long_tail_bg_local"),
                "long_tail_bg_opponent": sp("long_tail_bg_opponent"),
                "long_tail_bg_top": sp("long_tail_bg_top"),
            },
        },
        {
            "id": "switch-long",
            "slot": "note.switch_long",
            "name": "扁条 · 切换长按",
            "sprites": {
                "switch_head_on": sp("switch_head_on"),
                "switch_head_off": sp("switch_head_off"),
                "switch_head_on_highlight": sp("switch_head_on_highlight"),
                "switch_head_off_overlay": sp("switch_head_off_overlay"),
                "switch_head_glint": sp("switch_head_glint"),
                "switch_body_on": sp("switch_body_on"),
                "switch_body_off": sp("switch_body_off"),
                "switch_tail_local": sp("switch_tail"),
                "switch_tail_opponent": sp("switch_tail"),
                "switch_tail_top": sp("switch_tail"),
                "switch_tail_bg_local": sp("switch_tail_bg"),
                "switch_tail_bg_opponent": sp("switch_tail_bg"),
                "switch_tail_bg_top": sp("switch_tail_bg"),
            },
        },
        {
            "id": "slider",
            "slot": "note.slider",
            "name": "扁条 · 折线滑键",
            "sprites": {
                "slider_left_local": sp("slider_left_local"),
                "slider_left_opponent": sp("slider_left_opponent"),
                "slider_right_local": sp("slider_right_local"),
                "slider_right_opponent": sp("slider_right_opponent"),
                "slider_up_local": sp("slider_up_local"),
                "slider_up_opponent": sp("slider_up_opponent"),
                "slider_body": sp("slider_body"),
                "slider_end_local": sp("slider_end_local"),
                "slider_end_opponent": sp("slider_end_opponent"),
            },
        },
        {
            "id": "slide-wide",
            "slot": "note.slide_wide",
            "name": "扁条 · 宽滑键",
            "sprites": {
                "wide_big_local": sp("wide_big_local"),
                "wide_big_opponent": sp("wide_big_opponent"),
                "wide_small_local": sp("wide_small_local"),
                "wide_small_opponent": sp("wide_small_opponent"),
            },
        },
        {
            "id": "modifiers",
            "slot": "note.modifiers",
            "name": "扁条 · 同时押光框",
            "sprites": {
                "douji_ring": sp("douji_ring"),
                "douji_ring_diagonal_red": sp("douji_ring_diagonal_red"),
                "douji_ring_diagonal_blue": sp("douji_ring_diagonal_blue"),
                "douji_ring_classic": sp("douji_ring_classic", {"blend": "add"}),
            },
        },
    ]

    return {
        "schema_version": 2,
        "id": PACK_ID,
        "name": "内置 · 扁条音符",
        "description": "原创 MD3E × Liquid Glass 风格的水平扁条音符套件，完整适配普通、金球、TOP、垂直、长按、切换、滑键、宽滑键与同时押光框。",
        "author": "RecollectBeat",
        "version": "1.0.0",
        "components": components,
        "presets": [
            {
                "id": "bar-notes",
                "name": "扁条音符",
                "slots": {c["slot"]: f"@self#{c['id']}" for c in components},
            }
        ],
    }


def generate_svgs() -> None:
    SPRITES_DIR.mkdir(parents=True, exist_ok=True)
    for tag, pal in (("local", T.PAL_LOCAL), ("opponent", T.PAL_OPPONENT)):
        gen_tap(f"tap_{tag}", pal, gold_ring=False)
        gen_tap(f"gold_{tag}", pal, gold_ring=True)
        gen_top_bar(f"top_{tag}", pal)
        gen_tap(f"vo_{tag}", pal, gold_ring=False, emblem=vo_chevron_emblem(pal))
        gen_tap(f"vo_gold_{tag}", pal, gold_ring=True, emblem=vo_chevron_emblem(pal))
        gen_long_head(f"long_head_{tag}", pal, top=False, vo=False)
        gen_long_head(f"long_head_top_{tag}", pal, top=True, vo=False)
        gen_long_head(f"long_head_vo_{tag}", pal, top=False, vo=True)
        gen_long_body(f"long_body_{tag}", pal, striped=False)
        gen_long_tail(f"long_tail_{tag}", pal, is_bg=False)
        gen_long_tail(f"long_tail_bg_{tag}", pal, is_bg=True)
        for direction in ("left", "right", "up"):
            gen_slider_arrow(f"slider_{direction}_{tag}", pal, direction)
        gen_slider_end(f"slider_end_{tag}", pal)
        gen_wide_bar(f"wide_big_{tag}", 720, pal)
        gen_wide_bar(f"wide_small_{tag}", 480, pal)
    gen_long_body("long_body_top", T.PAL_TOP, striped=False)
    gen_long_tail("long_tail_top", T.PAL_TOP, is_bg=False)
    gen_long_tail("long_tail_bg_top", T.PAL_TOP, is_bg=True)
    gen_long_body("slider_body", T.PAL_GOLD, striped=False)
    gen_switch_sprites()
    gen_douji_bars()


def main() -> int:
    generate_svgs()
    with tempfile.TemporaryDirectory(prefix="rb-bar-notes-") as tmp:
        tmp_dir = Path(tmp)
        images: dict[str, Image.Image] = {}
        for name, (w, h, _) in sorted(SPRITE_SPECS.items()):
            svg = SPRITES_DIR / f"{name}.svg"
            if not svg.is_file():
                raise SystemExit(f"missing generated SVG: {svg}")
            images[name] = render_svg(svg, w, h, tmp_dir / f"{name}.png")

    atlas, rects = pack_atlas(images)
    PACK_DIR.mkdir(parents=True, exist_ok=True)
    atlas_path = PACK_DIR / "atlas.png"
    atlas.save(atlas_path, format="PNG", compress_level=9)

    manifest = build_manifest(rects, atlas.size)
    manifest_text = json.dumps(manifest, ensure_ascii=False, indent=2) + "\n"
    (PACK_DIR / "skin.json").write_text(manifest_text, encoding="utf-8", newline="\n")

    index_text = json.dumps({"packs": [PACK_ID]}, ensure_ascii=False, indent=2) + "\n"
    (PACKS_ROOT / "index.json").write_text(index_text, encoding="utf-8", newline="\n")

    if WEB_PACKS_ROOT.parent.is_dir():
        WEB_PACK_DIR.mkdir(parents=True, exist_ok=True)
        (WEB_PACKS_ROOT / "index.json").write_text(index_text, encoding="utf-8", newline="\n")
        (WEB_PACK_DIR / "skin.json").write_text(manifest_text, encoding="utf-8", newline="\n")
        shutil.copyfile(atlas_path, WEB_PACK_DIR / "atlas.png")

    preview = build_preview(images)
    preview.save(PREVIEW_PATH, format="PNG", compress_level=9)

    print(
        f"{PACK_ID}: {atlas.width}x{atlas.height} ({atlas_path.stat().st_size / 1024:.1f} KiB), "
        f"{len(images)} sprites, {len(manifest['components'])} components"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
