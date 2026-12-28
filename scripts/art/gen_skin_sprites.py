#!/usr/bin/env python3
"""Generate all 98 playfield skin sprite SVGs under assets/skin/sprites/ (v2).

v2 Design: Modern Flat (85%) x iOS 27 Liquid Glass x Smartisan Precision (15%).
Zero bulky gray-metal bezels, zero plastic white ovals; clean optical rims,
translucent glass depth, and sharp legibility at high scroll speeds.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "scripts/art"))

import tokens as T  # noqa: E402

SPRITES_DIR = REPO / "assets/skin/sprites"


def write_sprite(name: str, content: str) -> None:
    (SPRITES_DIR / f"{name}.svg").write_text(content, encoding="utf-8", newline="\n")


def glass_ring_grad(gid: str, c_hi: str, c_mid: str, c_lo: str) -> str:
    return (
        f'<linearGradient id="{gid}" x1="0.15" y1="0.05" x2="0.85" y2="0.95">'
        f'<stop offset="0" stop-color="{c_hi}"/>'
        f'<stop offset="0.48" stop-color="{c_mid}"/>'
        f'<stop offset="1" stop-color="{c_lo}"/>'
        f'</linearGradient>'
    )


def glass_rim_grad(gid: str, tint: str) -> str:
    return (
        f'<linearGradient id="{gid}" x1="0.15" y1="0.05" x2="0.85" y2="0.95">'
        f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.92"/>'
        f'<stop offset="0.38" stop-color="{tint}" stop-opacity="0.40"/>'
        f'<stop offset="0.72" stop-color="{tint}" stop-opacity="0.12"/>'
        f'<stop offset="1" stop-color="#FFFFFF" stop-opacity="0.56"/>'
        f'</linearGradient>'
    )


# ---------------------------------------------------------------------------
# 1. Core Note Heads (72x72) — iOS 27 Liquid Glass
# ---------------------------------------------------------------------------

def gen_tap(name: str, pal: dict[str, str], gold_ring: bool = False, emblem: str | None = None) -> None:
    ring_pal = T.PAL_GOLD if gold_ring else pal
    defs = "\n".join([
        glass_ring_grad("ring_g", ring_pal["spec"], ring_pal["core"], ring_pal["rim"]),
        glass_rim_grad("rim_g", pal["light"]),
        f'<linearGradient id="core_g" x1="0.18" y1="0.08" x2="0.82" y2="0.94">'
        f'<stop offset="0" stop-color="{pal["light"]}"/>'
        f'<stop offset="0.52" stop-color="{pal["core"]}"/>'
        f'<stop offset="1" stop-color="{pal["deep"]}"/>'
        f'</linearGradient>',
        f'<radialGradient id="inner_g" cx="0.36" cy="0.32" r="0.62">'
        f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.28"/>'
        f'<stop offset="0.6" stop-color="{pal["light"]}" stop-opacity="0.08"/>'
        f'<stop offset="1" stop-color="{pal["deep"]}" stop-opacity="0"/>'
        f'</radialGradient>',
    ])
    gold_inner = (
        f'<circle cx="36" cy="36" r="26.4" fill="none" stroke="{T.GOLD_98}" stroke-width="1.2" opacity="0.82"/>'
        if gold_ring else ""
    )
    badge = emblem if emblem is not None else T.original_r_emblem(36, 36.2, scale=0.96, stroke="#FFFFFF", opacity=0.92)
    body = f"""  <!-- Flat Liquid Glass outer collar -->
  <circle cx="36" cy="36" r="34.2" fill="url(#ring_g)" stroke="{ring_pal['deep']}" stroke-width="0.9"/>
  <circle cx="36" cy="36" r="33.2" fill="none" stroke="#FFFFFF" stroke-width="0.9" opacity="0.52"/>
  <circle cx="36" cy="36" r="27.2" fill="{pal['deep']}" fill-opacity="0.55"/>
  {gold_inner}
  <!-- Translucent glass core -->
  <circle cx="36" cy="36" r="25.0" fill="url(#core_g)"/>
  <circle cx="36" cy="36" r="25.0" fill="url(#inner_g)"/>
  <circle cx="36" cy="36" r="24.1" fill="none" stroke="url(#rim_g)" stroke-width="1.4"/>
  {badge}"""
    write_sprite(name, T.svg_doc(72, 72, body, defs))


def gen_top_note(name: str, pal: dict[str, str]) -> None:
    defs = "\n".join([
        glass_ring_grad("top_ring", T.PAL_TOP["spec"], T.PAL_TOP["core"], T.PAL_TOP["rim"]),
        glass_rim_grad("rim_g", T.PAL_TOP["light"]),
        f'<linearGradient id="tri_l" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{pal["spec"]}"/><stop offset="0.45" stop-color="{pal["light"]}"/><stop offset="1" stop-color="{pal["core"]}"/>'
        f'</linearGradient>',
        f'<linearGradient id="tri_r" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{pal["light"]}"/><stop offset="0.55" stop-color="{pal["core"]}"/><stop offset="1" stop-color="{pal["rim"]}"/>'
        f'</linearGradient>',
    ])
    # Smartisan dual-facet precision crystal triangle inside flat-glass emerald ring
    body = f"""  <circle cx="36" cy="36" r="34.2" fill="url(#top_ring)" stroke="{T.PAL_TOP['deep']}" stroke-width="0.9"/>
  <circle cx="36" cy="36" r="33.2" fill="none" stroke="url(#rim_g)" stroke-width="1.1"/>
  <circle cx="36" cy="36" r="26.5" fill="#0B2413"/>
  <circle cx="36" cy="36" r="25.2" fill="none" stroke="{T.PAL_TOP['light']}" stroke-width="0.9" opacity="0.45"/>
  <!-- Dual-facet prism triangle -->
  <path d="M 20.5 25 L 36 25 L 36 53 Z" fill="url(#tri_l)"/>
  <path d="M 36 25 L 51.5 25 L 36 53 Z" fill="url(#tri_r)"/>
  <path d="M 20.5 25 L 51.5 25 L 36 53 Z" fill="none" stroke="#FFFFFF" stroke-width="1.3" stroke-linejoin="round" opacity="0.9"/>
  <line x1="36" y1="25.5" x2="36" y2="51.5" stroke="#FFFFFF" stroke-width="0.8" opacity="0.35"/>"""
    write_sprite(name, T.svg_doc(72, 72, body, defs))


def gen_long_head(name: str, pal: dict[str, str], top: bool = False, emblem: str | None = None) -> None:
    ring_pal = T.PAL_TOP if top else pal
    defs = "\n".join([
        glass_ring_grad("cradle", ring_pal["spec"], ring_pal["core"], ring_pal["rim"]),
        glass_rim_grad("rim_g", pal["light"]),
        f'<linearGradient id="core" x1="0.2" y1="0.1" x2="0.8" y2="0.9">'
        f'<stop offset="0" stop-color="{pal["light"]}"/><stop offset="0.55" stop-color="{pal["core"]}"/><stop offset="1" stop-color="{pal["deep"]}"/>'
        f'</linearGradient>',
    ])
    cradle = (
        f'<path d="M 2 36 A 34 34 0 0 0 70 36 L 64 36 A 28 28 0 0 1 8 36 Z" '
        f'fill="url(#cradle)" stroke="{ring_pal["deep"]}" stroke-width="0.8"/>'
        f'<path d="M 3.2 36 A 32.8 32.8 0 0 0 68.8 36" fill="none" stroke="#FFFFFF" stroke-width="0.9" opacity="0.55"/>'
    )
    if top:
        center = (
            f'<path d="M 20.5 25 L 51.5 25 L 36 53 Z" fill="url(#core)" stroke="#FFFFFF" stroke-width="1.3" stroke-linejoin="round"/>'
            + T.four_point_star(36, 33, 4.4, 1.1, "#FFFFFF", 0.90)
        )
    else:
        badge = emblem if emblem is not None else (
            f'<path d="M 29 37.5 L 37.2 25.5 L 35.8 34 L 43 34 L 34.5 46.5 L 36 37.5 Z" fill="#FFFFFF" opacity="0.94"/>'
        )
        center = (
            f'<circle cx="36" cy="36" r="23.8" fill="url(#core)" stroke="{pal["deep"]}" stroke-width="0.8"/>'
            f'<circle cx="36" cy="36" r="22.8" fill="none" stroke="url(#rim_g)" stroke-width="1.3"/>'
            + badge
        )
    write_sprite(name, T.svg_doc(72, 72, cradle + "\n  " + center, defs))


def gen_long_tail(name: str, pal: dict[str, str], is_bg: bool = False) -> None:
    if is_bg:
        defs = (
            f'<linearGradient id="fill" x1="0" y1="0" x2="1" y2="0">'
            f'<stop offset="0" stop-color="{pal["rim"]}" stop-opacity="0.72"/>'
            f'<stop offset="0.5" stop-color="{pal["core"]}" stop-opacity="0.88"/>'
            f'<stop offset="1" stop-color="{pal["rim"]}" stop-opacity="0.72"/>'
            f'</linearGradient>'
        )
        body = f'<path d="M 5 36 A 31 31 0 0 1 67 36 Z" fill="url(#fill)"/>'
        write_sprite(name, T.svg_doc(72, 72, body, defs))
        return

    defs = glass_ring_grad("cap", pal["spec"], pal["core"], pal["rim"])
    body = (
        f'<path d="M 2 36 A 34 34 0 0 1 70 36 L 64 36 A 28 28 0 0 0 8 36 Z" '
        f'fill="url(#cap)" stroke="{pal["deep"]}" stroke-width="0.8"/>'
        f'<path d="M 3.2 36 A 32.8 32.8 0 0 1 68.8 36" fill="none" stroke="#FFFFFF" stroke-width="1.0" opacity="0.65"/>'
    )
    write_sprite(name, T.svg_doc(72, 72, body, defs))


def gen_long_body(name: str, pal: dict[str, str], striped: bool = False) -> None:
    # Sleek translucent satin ribbon (no clunky 3 white stripes)
    defs = (
        f'<linearGradient id="beam" x1="0" y1="0" x2="1" y2="0">'
        f'<stop offset="0" stop-color="{pal["core"]}" stop-opacity="0"/>'
        f'<stop offset="0.14" stop-color="{pal["rim"]}" stop-opacity="0.38"/>'
        f'<stop offset="0.21" stop-color="{pal["light"]}" stop-opacity="0.86"/>'
        f'<stop offset="0.34" stop-color="{pal["core"]}" stop-opacity="0.52"/>'
        f'<stop offset="0.50" stop-color="{pal["spec"]}" stop-opacity="0.62"/>'
        f'<stop offset="0.66" stop-color="{pal["core"]}" stop-opacity="0.52"/>'
        f'<stop offset="0.79" stop-color="{pal["light"]}" stop-opacity="0.86"/>'
        f'<stop offset="0.86" stop-color="{pal["rim"]}" stop-opacity="0.38"/>'
        f'<stop offset="1" stop-color="{pal["core"]}" stop-opacity="0"/>'
        f'</linearGradient>'
    )
    parts = [
        '<rect x="0" y="0" width="92" height="312" fill="url(#beam)"/>',
        '<rect x="19" y="0" width="1.8" height="312" fill="#FFFFFF" opacity="0.62"/>',
        '<rect x="71.2" y="0" width="1.8" height="312" fill="#FFFFFF" opacity="0.62"/>',
    ]
    if striped:
        for rx in (32, 46, 60):
            parts.append(f'<rect x="{rx - 0.75}" y="0" width="1.5" height="312" fill="{pal["spec"]}" opacity="0.32"/>')
    write_sprite(name, T.svg_doc(92, 312, "\n  ".join(parts), defs))


# ---------------------------------------------------------------------------
# 1B. Vertical Object (VO) & Slider Object (SO) — Liquid Glass Playfield
# ---------------------------------------------------------------------------


def _rounded_poly(points: list[tuple[float, float]], trims: list[float]) -> str:
    parts: list[str] = []
    n = len(points)
    for i in range(n):
        ax, ay = points[i - 1]
        bx, by = points[i]
        cx, cy = points[(i + 1) % n]
        v1x, v1y = ax - bx, ay - by
        v2x, v2y = cx - bx, cy - by
        l1, l2 = math.hypot(v1x, v1y), math.hypot(v2x, v2y)
        d = min(trims[i], 0.42 * l1, 0.42 * l2)
        sx, sy = bx + v1x / l1 * d, by + v1y / l1 * d
        ex, ey = bx + v2x / l2 * d, by + v2y / l2 * d
        parts.append(f"{'M' if i == 0 else 'L'} {sx:.2f} {sy:.2f} Q {bx:.2f} {by:.2f} {ex:.2f} {ey:.2f}")
    return " ".join(parts) + " Z"


def vo_emblem(pal: dict[str, str]) -> str:
    """Long, low-profile rounded V arrow badge with dual optical facets."""
    outline_d = _rounded_poly(
        [(-17.2, -9.6), (-6.2, -4.8), (0, -3.0), (6.2, -4.8), (17.2, -9.6), (0, 16.4)],
        [3.6, 2.4, 2.6, 2.4, 3.6, 4.2],
    )
    return f"""<g transform="translate(36 36)">
    <defs>
      <linearGradient id="vo_fl" x1="0.1" y1="0" x2="0.85" y2="1">
        <stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="{pal['spec']}"/>
      </linearGradient>
      <linearGradient id="vo_fr" x1="0" y1="0" x2="0.7" y2="1">
        <stop offset="0" stop-color="{pal['spec']}" stop-opacity="0.55"/><stop offset="1" stop-color="{pal['light']}" stop-opacity="0.62"/>
      </linearGradient>
      <clipPath id="vo_c"><path d="{outline_d}"/></clipPath>
    </defs>
    <path d="{outline_d}" transform="translate(0 1.3)" fill="{pal['deep']}" opacity="0.30"/>
    <path d="{outline_d}" fill="url(#vo_fl)"/>
    <rect x="0" y="-24" width="30" height="52" fill="url(#vo_fr)" clip-path="url(#vo_c)"/>
    <path d="{outline_d}" fill="none" stroke="#FFFFFF" stroke-width="1.45" stroke-linejoin="round" opacity="0.96"/>
    <path d="M 0.8 -2.0 L 0.8 11.8" stroke="{pal['deep']}" stroke-width="1.0" opacity="0.20" stroke-linecap="round"/>
    <path d="M 0 -2.5 L 0 12.8" stroke="#FFFFFF" stroke-width="1.05" opacity="0.90" stroke-linecap="round"/>
    <path d="M -12.6 -7.8 L -7.2 -5.5" fill="none" stroke="#FFFFFF" stroke-width="1.4" stroke-linecap="round" opacity="0.88"/>
  </g>"""


def gen_slider_arrow(name: str, pal: dict[str, str], direction: str) -> None:
    angle = {"left": 0, "right": 180, "up": 90}[direction]
    cuts = "\n      ".join(
        f'<line x1="6" y1="{36 + i * 6.5:.2f}" x2="66" y2="{36 + i * 6.5:.2f}" stroke="{pal["light"]}" stroke-width="1.25" opacity="0.10"/>'
        for i in range(-5, 6)
    )
    defs = "\n".join([
        glass_ring_grad("ring_g", pal["light"], pal["core"], pal["rim"]),
        glass_rim_grad("rim_g", pal["light"]),
        f'<linearGradient id="disc_g" x1="0.15" y1="0.08" x2="0.85" y2="0.92">'
        f'<stop offset="0" stop-color="{pal["deep"]}"/><stop offset="1" stop-color="{T.NOCTURNE_DEEP}"/>'
        f'</linearGradient>',
        glass_ring_grad("tail_g", pal["light"], pal["core"], pal["rim"]),
        glass_ring_grad("tip_g", T.PAL_GOLD["light"], T.PAL_GOLD["core"], T.PAL_GOLD["rim"]),
        f'<clipPath id="disc_clip"><circle cx="36" cy="36" r="26.4"/></clipPath>',
    ])
    arrow = f"""<g transform="translate(36 36)">
      <g transform="rotate({angle})">
        <path d="M -18 1.6 L 18 -13.9 L 18 17.1 Z" fill="#000000" opacity="0.24"/>
        <path d="M -18 0 L 18 -15.5 L 18 15.5 Z" fill="url(#tail_g)"/>
        <path d="M -18 0 L -3.6 -6.2 L -3.6 6.2 Z" fill="url(#tip_g)"/>
        <path d="M -15.8 -0.9 L 15.4 -13.9" stroke="#FFFFFF" stroke-width="0.85" stroke-linecap="round" opacity="0.38"/>
        <line x1="-14.5" y1="0" x2="15.8" y2="0" stroke="#FFFFFF" stroke-width="1.0" stroke-linecap="round" opacity="0.56"/>
        <path d="M -18 0 L 18 -15.5 L 18 15.5 Z" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linejoin="round"/>
      </g>
    </g>"""
    body = f"""  <circle cx="36" cy="36" r="34.2" fill="url(#ring_g)" stroke="{pal['deep']}" stroke-width="0.9"/>
  <circle cx="36" cy="36" r="33.2" fill="none" stroke="#FFFFFF" stroke-width="1.0" opacity="0.62"/>
  <circle cx="36" cy="36" r="27.2" fill="{pal['deep']}" fill-opacity="0.72"/>
  <circle cx="36" cy="36" r="26.4" fill="url(#disc_g)"/>
  <g clip-path="url(#disc_clip)">
    <g transform="rotate(-45 36 36)">
      {cuts}
    </g>
  </g>
  <circle cx="36" cy="36" r="25.2" fill="none" stroke="url(#rim_g)" stroke-width="1.2" opacity="0.92"/>
  {arrow}"""
    write_sprite(name, T.svg_doc(72, 72, body, defs))


def gen_slider_body() -> None:
    g = T.PAL_GOLD
    # Warm amber-gold metallic ribbon: dark-amber bevels -> rich gold -> sunlit amber -> champagne specular -> mirror.
    # No pale white-grey center; reads as warm gold on dark playfield and matches slider_end_*.
    defs = (
        f'<linearGradient id="beam" x1="0" y1="0" x2="1" y2="0">'
        f'<stop offset="0" stop-color="{g["deep"]}" stop-opacity="0"/>'
        f'<stop offset="0.0625" stop-color="{g["rim"]}" stop-opacity="0.22"/>'
        f'<stop offset="0.0694" stop-color="{g["rim"]}" stop-opacity="0.92"/>'
        f'<stop offset="0.1042" stop-color="{g["core"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.22" stop-color="{g["light"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.38" stop-color="{g["core"]}" stop-opacity="0.96"/>'
        f'<stop offset="0.50" stop-color="#FFF0B8" stop-opacity="0.96"/>'
        f'<stop offset="0.62" stop-color="{g["core"]}" stop-opacity="0.96"/>'
        f'<stop offset="0.78" stop-color="{g["light"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.8958" stop-color="{g["core"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.9306" stop-color="{g["rim"]}" stop-opacity="0.92"/>'
        f'<stop offset="0.9375" stop-color="{g["rim"]}" stop-opacity="0.22"/>'
        f'<stop offset="1" stop-color="{g["deep"]}" stop-opacity="0"/>'
        f'</linearGradient>'
    )
    parts = [
        # Main ribbon: 57px gold core (x=7.5..64.5) with dark-amber bevels (x=5.0..7.5 / 64.5..67.0).
        '<rect x="4.5" y="0" width="63" height="312" rx="0.5" fill="url(#beam)"/>',
        # Subtle dark-amber inner rim shading matching the cap join.
        f'<rect x="5.2" y="0" width="2.2" height="312" fill="{g["deep"]}" opacity="0.16"/>',
        f'<rect x="64.6" y="0" width="2.2" height="312" fill="{g["deep"]}" opacity="0.16"/>',
        f'<line x1="7.8" y1="0" x2="7.8" y2="312" stroke="{g["deep"]}" stroke-width="0.8" opacity="0.20"/>',
        f'<line x1="64.2" y1="0" x2="64.2" y2="312" stroke="{g["deep"]}" stroke-width="0.8" opacity="0.20"/>',
        # Narrow champagne specular ribbon (not white).
        '<rect x="31.5" y="0" width="9" height="312" fill="#FFF0B8" opacity="0.10"/>',
    ]
    write_sprite("slider_body", T.svg_doc(72, 312, "\n  ".join(parts), defs))


def gen_slider_end(name: str, pal: dict[str, str]) -> None:
    g = T.PAL_GOLD
    defs = "\n".join([
        glass_ring_grad("end_ring", pal["light"], pal["core"], pal["rim"]),
        # Same horizontal amber-gold gradient as slider_body for a seamless join.
        f'<linearGradient id="fan_g" x1="0" y1="0" x2="1" y2="0">'
        f'<stop offset="0" stop-color="{g["deep"]}" stop-opacity="0"/>'
        f'<stop offset="0.0625" stop-color="{g["rim"]}" stop-opacity="0.22"/>'
        f'<stop offset="0.0694" stop-color="{g["rim"]}" stop-opacity="0.92"/>'
        f'<stop offset="0.1042" stop-color="{g["core"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.22" stop-color="{g["light"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.38" stop-color="{g["core"]}" stop-opacity="0.96"/>'
        f'<stop offset="0.50" stop-color="#FFF0B8" stop-opacity="0.96"/>'
        f'<stop offset="0.62" stop-color="{g["core"]}" stop-opacity="0.96"/>'
        f'<stop offset="0.78" stop-color="{g["light"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.8958" stop-color="{g["core"]}" stop-opacity="0.98"/>'
        f'<stop offset="0.9306" stop-color="{g["rim"]}" stop-opacity="0.92"/>'
        f'<stop offset="0.9375" stop-color="{g["rim"]}" stop-opacity="0.22"/>'
        f'<stop offset="1" stop-color="{g["deep"]}" stop-opacity="0"/>'
        f'</linearGradient>',
        # Subtle top highlight to give the semicircle cap liquid-glass depth.
        f'<radialGradient id="fan_glow" cx="0.5" cy="0.18" r="0.72">'
        f'<stop offset="0" stop-color="#FFF0B8" stop-opacity="0.28"/>'
        f'<stop offset="1" stop-color="#FFF0B8" stop-opacity="0"/>'
        f'</radialGradient>',
        # Clip inner shading to the gold semicircle.
        f'<clipPath id="fan_clip"><path d="M 7.5 36 A 28.5 28.5 0 0 1 64.5 36 Z"/></clipPath>',
    ])
    body = (
        f'<path d="M 1.8 36 A 34.2 34.2 0 0 1 70.2 36 L 64 36 A 28 28 0 0 0 8 36 Z" '
        f'fill="url(#end_ring)" stroke="{pal["deep"]}" stroke-width="0.8"/>'
        f'<path d="M 3.2 36 A 32.8 32.8 0 0 1 68.8 36" fill="none" stroke="#FFFFFF" stroke-width="1.0" opacity="0.68"/>'
        f'<path d="M 7.5 36 A 28.5 28.5 0 0 1 64.5 36 Z" fill="url(#fan_g)"/>'
        f'<path d="M 7.5 36 A 28.5 28.5 0 0 1 64.5 36 Z" fill="url(#fan_glow)"/>'
        # Matching dark-amber inner rim shading at the join edges (clipped to semicircle).
        f'<g clip-path="url(#fan_clip)">'
        f'<rect x="5.2" y="6" width="2.2" height="30" fill="{g["deep"]}" opacity="0.16"/>'
        f'<rect x="64.6" y="6" width="2.2" height="30" fill="{g["deep"]}" opacity="0.16"/>'
        f'<line x1="7.8" y1="8" x2="7.8" y2="36" stroke="{g["deep"]}" stroke-width="0.8" opacity="0.20"/>'
        f'<line x1="64.2" y1="8" x2="64.2" y2="36" stroke="{g["deep"]}" stroke-width="0.8" opacity="0.20"/>'
        f'</g>'
        f'<path d="M 8.8 36 A 27.2 27.2 0 0 1 63.2 36" fill="none" stroke="#FFFFFF" stroke-width="0.9" opacity="0.45"/>'
    )
    write_sprite(name, T.svg_doc(72, 72, body, defs))


def gen_vo_and_slider_sprites() -> None:
    for tag, pal in (("local", T.PAL_LOCAL), ("opponent", T.PAL_OPPONENT)):
        gen_tap(f"vo_{tag}", pal, gold_ring=False, emblem=vo_emblem(pal))
        gen_tap(f"vo_gold_{tag}", pal, gold_ring=True, emblem=vo_emblem(pal))
        gen_long_head(f"long_head_vo_{tag}", pal, top=False, emblem=vo_emblem(pal))
        for direction in ("left", "right", "up"):
            gen_slider_arrow(f"slider_{direction}_{tag}", pal, direction)
        gen_slider_end(f"slider_end_{tag}", pal)
    gen_slider_body()

# ---------------------------------------------------------------------------
# 2. Switch Sprites
# ---------------------------------------------------------------------------

def gen_switch_sprites() -> None:
    for fname, pal, txt, fsz in [
        ("swich_on", T.PAL_GOLD, "ON", 18.5),
        ("swich_off_00", T.PAL_AMETHYST, "OFF", 15.5),
    ]:
        defs = "\n".join([
            glass_ring_grad("ring_g", pal["spec"], pal["core"], pal["rim"]),
            glass_rim_grad("rim_g", pal["light"]),
            f'<linearGradient id="core_g" x1="0.18" y1="0.08" x2="0.82" y2="0.94">'
            f'<stop offset="0" stop-color="{pal["light"]}"/><stop offset="0.52" stop-color="{pal["core"]}"/><stop offset="1" stop-color="{pal["deep"]}"/>'
            f'</linearGradient>',
        ])
        body = f"""  <circle cx="36" cy="36" r="34.2" fill="url(#ring_g)" stroke="{pal['deep']}" stroke-width="0.9"/>
  <circle cx="36" cy="36" r="33.2" fill="none" stroke="#FFFFFF" stroke-width="0.9" opacity="0.52"/>
  <circle cx="36" cy="36" r="27.0" fill="{pal['deep']}" fill-opacity="0.45"/>
  <circle cx="36" cy="36" r="24.8" fill="url(#core_g)"/>
  <circle cx="36" cy="36" r="23.9" fill="none" stroke="url(#rim_g)" stroke-width="1.4"/>
  <text x="36" y="42.2" text-anchor="middle" font-family='{T.SERIF_STACK}' font-weight="bold" font-size="{fsz}"
    fill="#FFFFFF" stroke="{pal['deep']}" stroke-width="1.8" stroke-linejoin="round" paint-order="stroke" letter-spacing="0.4">{txt}</text>"""
        write_sprite(fname, T.svg_doc(72, 72, body, defs))

    # swich_off_01 (72x72) - Smartisan fine brushed-gold lock cross
    defs_cage = glass_ring_grad("bevel", T.GOLD_98, T.GOLD_80, T.GOLD_40)
    body_cage = f"""  <circle cx="36" cy="36" r="34" fill="none" stroke="url(#bevel)" stroke-width="2.4"/>
  <path d="M 12 12 L 60 60 M 60 12 L 12 60" stroke="url(#bevel)" stroke-width="2.2" stroke-linecap="round"/>
  <circle cx="36" cy="36" r="4.2" fill="{T.GOLD_80}" stroke="{T.GOLD_40}" stroke-width="1.0"/>"""
    write_sprite("swich_off_01", T.svg_doc(72, 72, body_cage, defs_cage))

    # swich_eff_on (64x64)
    defs_eon = (
        f'<radialGradient id="halo" cx="0.5" cy="0.5" r="0.5">'
        f'<stop offset="0.68" stop-color="{T.PAL_GOLD["light"]}" stop-opacity="0"/>'
        f'<stop offset="0.86" stop-color="{T.PAL_GOLD["spec"]}" stop-opacity="0.92"/>'
        f'<stop offset="1" stop-color="{T.PAL_GOLD["core"]}" stop-opacity="0"/>'
        f'</radialGradient>'
    )
    write_sprite("swich_eff_on", T.svg_doc(64, 64,
        f'<circle cx="32" cy="32" r="31" fill="url(#halo)"/>\n  '
        f'<circle cx="32" cy="32" r="27.5" fill="none" stroke="{T.PAL_GOLD["light"]}" stroke-width="2.6"/>', defs_eon))

    # swich_eff (64x64)
    defs_gl = (
        '<linearGradient id="shine" x1="0" y1="0" x2="1" y2="0">'
        '<stop offset="0" stop-color="#000000" stop-opacity="0"/>'
        '<stop offset="0.24" stop-color="#E8D29B" stop-opacity="0.55"/>'
        '<stop offset="0.50" stop-color="#FFFFFF" stop-opacity="0.95"/>'
        '<stop offset="0.76" stop-color="#E8D29B" stop-opacity="0.55"/>'
        '<stop offset="1" stop-color="#000000" stop-opacity="0"/>'
        '</linearGradient>'
    )
    body_gl = (
        '<path d="M 7 15 A 30 30 0 0 1 57 15 L 54 17.8 A 26 26 0 0 0 10 17.8 Z" fill="url(#shine)"/>'
        '<path d="M 7 49 A 30 30 0 0 0 57 49 L 54 46.2 A 26 26 0 0 1 10 46.2 Z" fill="url(#shine)"/>'
    )
    write_sprite("swich_eff", T.svg_doc(64, 64, body_gl, defs_gl))

    gen_long_body("swich_long_body_on", T.PAL_GOLD, striped=True)
    gen_long_body("swich_long_body_off", T.PAL_AMETHYST, striped=True)
    gen_long_tail("long_tail_switch", T.PAL_GOLD, is_bg=False)
    gen_long_tail("long_tail_bg_switch", T.PAL_GOLD, is_bg=True)


# ---------------------------------------------------------------------------
# 3. Wide / BigBang Bars & Collection Frames — Sleek Liquid Glass Pills
# ---------------------------------------------------------------------------

def gen_wide(name: str, width: int, pal: dict[str, str]) -> None:
    h = 72
    cx, cy = width / 2, h / 2
    defs = "\n".join([
        glass_ring_grad("gold_trim", T.GOLD_98, T.GOLD_60, T.GOLD_40),
        f'<linearGradient id="bar_fill" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{pal["light"]}"/><stop offset="0.52" stop-color="{pal["core"]}"/><stop offset="1" stop-color="{pal["deep"]}"/>'
        f'</linearGradient>',
        glass_rim_grad("bar_rim", pal["light"]),
    ])
    end_x_l = 28
    end_x_r = width - 28
    font_size = 22 if width >= 300 else 15.5
    text_y = 43 if width >= 300 else 41
    letter_spacing = "0.8" if width >= 300 else "0.2"
    body = f"""  <rect x="4" y="8" width="{width - 8}" height="56" rx="28" fill="url(#bar_fill)" stroke="url(#gold_trim)" stroke-width="2.0"/>
  <rect x="6" y="10" width="{width - 12}" height="52" rx="26" fill="none" stroke="url(#bar_rim)" stroke-width="1.3"/>
  <!-- Minimal precision end finials -->
  <circle cx="{end_x_l}" cy="{cy}" r="11" fill="{pal['deep']}" fill-opacity="0.45" stroke="url(#gold_trim)" stroke-width="1.2"/>
  <circle cx="{end_x_r}" cy="{cy}" r="11" fill="{pal['deep']}" fill-opacity="0.45" stroke="url(#gold_trim)" stroke-width="1.2"/>
  {T.four_point_star(end_x_l, cy, 5.5, 1.4, "#FFFFFF", 0.92)}
  {T.four_point_star(end_x_r, cy, 5.5, 1.4, "#FFFFFF", 0.92)}
  <text x="{cx}" y="{text_y}" text-anchor="middle" font-family='{T.SERIF_STACK}' font-style="italic" font-weight="bold"
    font-size="{font_size}" letter-spacing="{letter_spacing}"
    fill="#FFFFFF" stroke="{pal['deep']}" stroke-width="1.6" stroke-linejoin="round" paint-order="stroke">Recollect Beat</text>"""
    write_sprite(name, T.svg_doc(width, h, body, defs))


def gen_collection_sprites() -> None:
    defs = glass_ring_grad("gold_ring", T.GOLD_98, T.GOLD_60, T.PAL_LOCAL["light"])
    stars = "\n  ".join([
        T.four_point_star(44 + 38 * math.cos(math.radians(a)), 44 + 38 * math.sin(math.radians(a)),
                          4.4 if i % 2 == 0 else 2.8, 1.1, T.GOLD_98, 0.92)
        for i, a in enumerate(range(0, 360, 45))
    ])
    body = f"""  <circle cx="44" cy="44" r="38" fill="none" stroke="url(#gold_ring)" stroke-width="2.4" stroke-dasharray="14 7"/>
  <circle cx="44" cy="44" r="34.5" fill="none" stroke="{T.PAL_LOCAL['light']}" stroke-width="1.0" opacity="0.65"/>
  {stars}"""
    write_sprite("collection_ring", T.svg_doc(88, 88, body, defs))

    for kind, w in [("big", 280), ("small", 196)]:
        for idx in range(3):
            name = f"collection_wide_{kind}_{idx}"
            h = 70
            phase = idx / 3.0
            sx1 = w * (0.18 + 0.30 * phase)
            sx2 = w * (0.82 - 0.30 * phase)
            defs_cw = (
                f'<radialGradient id="gl_gold"><stop offset="0" stop-color="{T.GOLD_98}"/>'
                f'<stop offset="0.45" stop-color="{T.PAL_GOLD["light"]}" stop-opacity="0.72"/>'
                f'<stop offset="1" stop-color="{T.PAL_GOLD["core"]}" stop-opacity="0"/></radialGradient>'
                f'<radialGradient id="gl_rose"><stop offset="0" stop-color="#FFFFFF"/>'
                f'<stop offset="0.45" stop-color="{T.PAL_LOCAL["light"]}" stop-opacity="0.72"/>'
                f'<stop offset="1" stop-color="{T.PAL_LOCAL["core"]}" stop-opacity="0"/></radialGradient>'
            )
            dash_offset = idx * 14
            body_cw = f"""  <rect x="4" y="4" width="{w - 8}" height="62" rx="31" fill="none" stroke="{T.PAL_GOLD['light']}" stroke-width="2.0" stroke-dasharray="16 12" stroke-dashoffset="{dash_offset}"/>
  <rect x="4" y="4" width="{w - 8}" height="62" rx="31" fill="none" stroke="#FFFFFF" stroke-width="1.1" stroke-dasharray="6 36" stroke-dashoffset="{dash_offset}"/>
  <ellipse cx="{sx1:.1f}" cy="6" rx="30" ry="10" fill="url(#gl_gold)"/>
  <ellipse cx="{sx2:.1f}" cy="64" rx="30" ry="10" fill="url(#gl_rose)"/>
  {T.four_point_star(sx1, 6, 4.8, 1.2, T.GOLD_98, 0.95)}
  {T.four_point_star(sx2, 64, 4.5, 1.2, "#FFFFFF", 0.9)}"""
            write_sprite(name, T.svg_doc(w, h, body_cw, defs_cw))


# ---------------------------------------------------------------------------
# 4. Chain, Douji Rings, Lines, Top Rings & Assist
# ---------------------------------------------------------------------------

def gen_chain(name: str, pal: dict[str, str]) -> None:
    defs = (
        f'<linearGradient id="shaft" x1="0" y1="0" x2="1" y2="0">'
        f'<stop offset="0" stop-color="{pal["rim"]}" stop-opacity="0"/>'
        f'<stop offset="0.3" stop-color="{pal["core"]}"/>'
        f'<stop offset="0.5" stop-color="#FFFFFF"/>'
        f'<stop offset="0.7" stop-color="{pal["core"]}"/>'
        f'<stop offset="1" stop-color="{pal["rim"]}" stop-opacity="0"/>'
        f'</linearGradient>'
    )
    body = (
        '<rect x="6" y="4" width="12" height="38" rx="6" fill="url(#shaft)"/>'
        f'<circle cx="12" cy="7" r="2.6" fill="{pal["spec"]}"/>'
        f'<circle cx="12" cy="39" r="2.6" fill="{pal["spec"]}"/>'
    )
    write_sprite(name, T.svg_doc(24, 46, body, defs))


def gen_douji_sprites() -> None:
    defs_n = glass_ring_grad("gold_band", T.GOLD_98, T.PAL_GOLD["light"], T.PAL_GOLD["core"])
    body_n = f"""  <circle cx="51" cy="51" r="43.5" fill="none" stroke="{T.GOLD_20}" stroke-width="8.5" opacity="0.35"/>
  <circle cx="51" cy="51" r="43.5" fill="none" stroke="url(#gold_band)" stroke-width="6.5"/>
  <circle cx="51" cy="51" r="43.5" fill="none" stroke="#FFFFFF" stroke-width="1.3" opacity="0.88"/>"""
    write_sprite("eff_douji_normal", T.svg_doc(102, 102, body_n, defs_n))

    # eff_douji_classic (136x136)
    w = h = 136
    yy, xx = np.mgrid[0:h, 0:w]
    dx = xx - 67.5
    dy = yy - 67.5
    r = np.hypot(dx, dy)
    ang = np.arctan2(dy, dx)
    rays = 0.55 + 0.25 * np.cos(16 * ang) + 0.14 * np.cos(32 * ang + 0.7) + 0.08 * np.cos(48 * ang - 0.3)
    ring = np.exp(-((r - 39.5) / 2.2) ** 2)
    dr_out = np.maximum(0.0, r - 37.5)
    outward = np.where(r >= 37.5, np.exp(-((dr_out / (20.0 * rays)) ** 1.45)), np.exp(-((37.5 - r) / 2.4) ** 2))
    intensity = np.clip(ring * 1.0 + outward * 0.90, 0.0, 1.0)
    rgb = np.zeros((h, w, 4), dtype=np.uint8)
    rgb[..., 0] = np.clip(intensity * 255, 0, 255).astype(np.uint8)
    rgb[..., 1] = np.clip((intensity ** 1.12) * 230, 0, 255).astype(np.uint8)
    rgb[..., 2] = np.clip((intensity ** 1.7) * 148, 0, 255).astype(np.uint8)
    rgb[..., 3] = np.clip(intensity * 255, 0, 255).astype(np.uint8)
    write_sprite("eff_douji_classic", T.embed_pil_as_svg(Image.fromarray(rgb, "RGBA"), w, h,
                 "procedurally synthesized golden corona v2"))

    for side, pal in [("red", T.PAL_LOCAL), ("blue", T.PAL_OPPONENT)]:
        defs_d = "\n".join([
            glass_ring_grad("top_arc", T.PAL_TOP["spec"], T.PAL_TOP["light"], T.PAL_TOP["core"]),
            glass_ring_grad("side_arc", pal["spec"], pal["light"], pal["core"]),
        ])
        body_d = f"""  <circle cx="51" cy="51" r="44" fill="none" stroke="{T.NOCTURNE_DEEP}" stroke-width="8" opacity="0.5"/>
  <path d="M 14 27 A 44 44 0 0 1 88 27" fill="none" stroke="url(#top_arc)" stroke-width="5.5" stroke-linecap="round"/>
  <path d="M 88 27 A 44 44 0 1 1 14 27" fill="none" stroke="url(#side_arc)" stroke-width="5.5" stroke-linecap="round"/>
  <circle cx="51" cy="51" r="44" fill="none" stroke="#FFFFFF" stroke-width="1.1" opacity="0.72"/>"""
        write_sprite(f"douji_ring_diagonal_{side}", T.svg_doc(102, 102, body_d, defs_d))


def gen_lines_and_rings() -> None:
    for side, pal in [("red", T.PAL_LOCAL), ("blue", T.PAL_OPPONENT)]:
        defs_l = (
            f'<linearGradient id="ln" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset="0" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'<stop offset="0.24" stop-color="{pal["light"]}" stop-opacity="0.88"/>'
            f'<stop offset="0.46" stop-color="#FFFFFF"/>'
            f'<stop offset="0.54" stop-color="#FFFFFF"/>'
            f'<stop offset="0.76" stop-color="{pal["light"]}" stop-opacity="0.88"/>'
            f'<stop offset="1" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'</linearGradient>'
        )
        write_sprite(f"line_{side}", T.svg_doc(798, 12, '<rect width="798" height="12" fill="url(#ln)"/>', defs_l))

        defs_bg = (
            f'<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset="0" stop-color="{pal["core"]}" stop-opacity="0.54"/>'
            f'<stop offset="0.16" stop-color="{pal["rim"]}" stop-opacity="0.10"/>'
            f'<stop offset="0.42" stop-color="{pal["core"]}" stop-opacity="0.34"/>'
            f'<stop offset="0.50" stop-color="{pal["light"]}" stop-opacity="0.48"/>'
            f'<stop offset="0.58" stop-color="{pal["core"]}" stop-opacity="0.34"/>'
            f'<stop offset="0.84" stop-color="{pal["rim"]}" stop-opacity="0.10"/>'
            f'<stop offset="1" stop-color="{pal["core"]}" stop-opacity="0.54"/>'
            f'</linearGradient>'
        )
        write_sprite(f"line_{side}_bg", T.svg_doc(798, 72, '<rect width="798" height="72" fill="url(#bg)"/>', defs_bg))

        defs_t = (
            f'<linearGradient id="tln" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset="0" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'<stop offset="0.28" stop-color="{pal["light"]}"/>'
            f'<stop offset="0.5" stop-color="#FFFFFF"/>'
            f'<stop offset="0.72" stop-color="{pal["light"]}"/>'
            f'<stop offset="1" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'</linearGradient>'
        )
        write_sprite(f"line_top_{side}", T.svg_doc(74, 12, '<rect x="5" y="1" width="64" height="10" rx="5" fill="url(#tln)"/>', defs_t))

        for who, pts in [("you", "M 20 25 H 54 L 37 56 Z"), ("rival", "M 20 49 H 54 L 37 18 Z")]:
            body_m = (
                f'<circle cx="37" cy="37" r="31" fill="none" stroke="{T.PAL_TOP["core"]}" stroke-width="6.5" opacity="0.38"/>'
                f'<path d="{pts}" fill="{pal["core"]}" fill-opacity="0.16" stroke="{pal["light"]}" stroke-width="2.4" stroke-linejoin="round"/>'
                f'<path d="{pts}" fill="none" stroke="#FFFFFF" stroke-width="0.9" stroke-linejoin="round" opacity="0.72"/>'
            )
            write_sprite(f"line_top_{side}_mark_{who}", T.svg_doc(74, 74, body_m))

    write_sprite("line_top_parts", T.svg_doc(74, 74,
        '<circle cx="37" cy="37" r="35.2" fill="none" stroke="#FFFFFF" stroke-width="1.8" opacity="0.92"/>'))

    w = h = 74
    yy, xx = np.mgrid[0:h, 0:w]
    dx = xx - 36.5
    dy = yy - 36.5
    r = np.hypot(dx, dy)
    ang = np.arctan2(dy, dx)
    ring_w = np.exp(-((r - 33.0) / 2.5) ** 2)
    sweep = (0.5 + 0.5 * np.cos(ang)) ** 2.2 + 0.45 * (0.5 + 0.5 * np.cos(ang + np.pi)) ** 3.0
    val = np.clip(ring_w * sweep * 1.12, 0.0, 1.0)
    rgba = np.zeros((h, w, 4), dtype=np.uint8)
    rgba[..., 0] = np.clip(val * 225, 0, 255).astype(np.uint8)
    rgba[..., 1] = np.clip(val * 255, 0, 255).astype(np.uint8)
    rgba[..., 2] = np.clip(val * 215, 0, 255).astype(np.uint8)
    rgba[..., 3] = np.clip(val * 240, 0, 255).astype(np.uint8)
    write_sprite("line_top_eff", T.embed_pil_as_svg(Image.fromarray(rgba, "RGBA"), w, h,
                 "procedurally synthesized rotating top-ring glow v2"))

    defs_sub = (
        '<linearGradient id="sub" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0" stop-color="#FFFFFF" stop-opacity="0"/>'
        f'<stop offset="0.5" stop-color="{T.GOLD_98}" stop-opacity="0.65"/>'
        '<stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/>'
        '</linearGradient>'
    )
    write_sprite("sub_line", T.svg_doc(798, 8, '<rect width="798" height="8" fill="url(#sub)"/>', defs_sub))

    for name, pal, pts in [
        ("sub_ring_up_blue", T.PAL_OPPONENT, "M 24 9 L 36 29 L 12 29 Z"),
        ("sub_ring_down_red", T.PAL_LOCAL, "M 24 39 L 12 19 L 36 19 Z"),
    ]:
        defs_sr = (
            f'<linearGradient id="neon" x1="0" y1="0" x2="1" y2="0">'
            f'<stop offset="0" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'<stop offset="0.2" stop-color="{pal["light"]}" stop-opacity="0.65"/>'
            f'<stop offset="0.5" stop-color="#FFFFFF"/>'
            f'<stop offset="0.8" stop-color="{pal["light"]}" stop-opacity="0.65"/>'
            f'<stop offset="1" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'</linearGradient>'
        )
        body_sr = (
            f'<circle cx="24" cy="24" r="21" fill="{T.NOCTURNE_DEEP}" fill-opacity="0.72" stroke="#EEF5F0" stroke-width="1.5"/>'
            f'<circle cx="24" cy="24" r="18.8" fill="none" stroke="{T.PAL_TOP["core"]}" stroke-opacity="0.45" stroke-width="1.0"/>'
            f'<path d="{pts}" fill="{pal["deep"]}" stroke="{pal["light"]}" stroke-width="1.1" stroke-linejoin="round" opacity="0.88"/>'
            '<rect x="3" y="21.8" width="42" height="4.4" fill="url(#neon)"/>'
            '<rect x="3" y="23.3" width="42" height="1.4" fill="#FFFFFF" opacity="0.9"/>'
        )
        write_sprite(name, T.svg_doc(48, 48, body_sr, defs_sr))

    defs_abg = (
        f'<linearGradient id="abg_x" x1="0" y1="0" x2="1" y2="0">'
        f'<stop offset="0" stop-color="{T.PAL_TOP["core"]}" stop-opacity="0"/>'
        f'<stop offset="0.22" stop-color="{T.PAL_TOP["core"]}" stop-opacity="0.52"/>'
        f'<stop offset="0.50" stop-color="{T.PAL_TOP["light"]}" stop-opacity="0.78"/>'
        f'<stop offset="0.78" stop-color="{T.PAL_TOP["core"]}" stop-opacity="0.52"/>'
        f'<stop offset="1" stop-color="{T.PAL_TOP["core"]}" stop-opacity="0"/>'
        f'</linearGradient>'
        '<linearGradient id="abg_y" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0" stop-color="#FFFFFF" stop-opacity="0"/>'
        '<stop offset="0.22" stop-color="#FFFFFF" stop-opacity="0.95"/>'
        '<stop offset="0.78" stop-color="#FFFFFF" stop-opacity="0.95"/>'
        '<stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/>'
        '</linearGradient>'
        '<mask id="abg_m"><rect width="74" height="200" fill="url(#abg_y)"/></mask>'
    )
    write_sprite("top_assist_bg", T.svg_doc(74, 200, '<rect width="74" height="200" fill="url(#abg_x)" mask="url(#abg_m)"/>', defs_abg))

    defs_al = glass_ring_grad("arrow_g", T.PAL_TOP["spec"], T.PAL_TOP["light"], T.PAL_TOP["core"])
    body_al = (
        '<path d="M 34 12 L 34 54" fill="none" stroke="url(#arrow_g)" stroke-width="7.5" stroke-linecap="round"/>'
        '<path d="M 9 32 L 34 9 L 59 32" fill="none" stroke="url(#arrow_g)" stroke-width="8.0" stroke-linecap="round" stroke-linejoin="round"/>'
    )
    write_sprite("top_assist_line", T.svg_doc(68, 62, body_al, defs_al))


# ---------------------------------------------------------------------------
# 5. Procedural VFX Particle Sheets (NumPy + Pillow, exact grid preservation)
# ---------------------------------------------------------------------------

def add_sparkle(canvas: np.ndarray, cx: float, cy: float, radius: float,
                color: tuple[float, float, float], alpha: float = 1.0, aspect: float = 0.22) -> None:
    h, w, _ = canvas.shape
    pad = int(math.ceil(radius * 1.4)) + 2
    x0, x1 = max(0, int(cx) - pad), min(w, int(cx) + pad + 1)
    y0, y1 = max(0, int(cy) - pad), min(h, int(cy) + pad + 1)
    if x0 >= x1 or y0 >= y1:
        return
    yy, xx = np.mgrid[y0:y1, x0:x1]
    dx = np.abs(xx - cx)
    dy = np.abs(yy - cy)
    r = np.hypot(dx, dy)
    star = np.exp(-((dx / (radius * aspect + 0.4)) ** 1.3 + (dy / (radius + 0.4)) ** 1.3)) + \
           np.exp(-((dy / (radius * aspect + 0.4)) ** 1.3 + (dx / (radius + 0.4)) ** 1.3))
    halo = 0.48 * np.exp(-((r / (radius * 0.40 + 0.5)) ** 2))
    val = np.clip((star * 0.85 + halo) * alpha, 0.0, 1.0)
    patch = canvas[y0:y1, x0:x1]
    patch[..., 0] = np.clip(patch[..., 0] + val * color[0], 0.0, 1.0)
    patch[..., 1] = np.clip(patch[..., 1] + val * color[1], 0.0, 1.0)
    patch[..., 2] = np.clip(patch[..., 2] + val * color[2], 0.0, 1.0)
    patch[..., 3] = np.clip(patch[..., 3] + val, 0.0, 1.0)


def add_ring(canvas: np.ndarray, cx: float, cy: float, radius: float, thickness: float,
             color: tuple[float, float, float], alpha: float) -> None:
    h, w, _ = canvas.shape
    yy, xx = np.mgrid[0:h, 0:w]
    r = np.hypot(xx - cx, yy - cy)
    val = np.exp(-((r - radius) / max(0.8, thickness)) ** 2) * alpha
    canvas[..., 0] = np.clip(canvas[..., 0] + val * color[0], 0.0, 1.0)
    canvas[..., 1] = np.clip(canvas[..., 1] + val * color[1], 0.0, 1.0)
    canvas[..., 2] = np.clip(canvas[..., 2] + val * color[2], 0.0, 1.0)
    canvas[..., 3] = np.clip(canvas[..., 3] + val, 0.0, 1.0)


def to_rgba_image(buf: np.ndarray) -> Image.Image:
    return Image.fromarray(np.clip(buf * 255.0, 0, 255).astype(np.uint8), "RGBA")


def gen_vfx_sheets() -> None:
    gold = (1.0, 0.90, 0.48)
    white = (1.0, 0.99, 0.96)
    rose = (1.0, 0.48, 0.74)
    emerald = (0.48, 0.95, 0.56)
    amethyst = (0.80, 0.50, 1.0)

    sheet = np.zeros((228, 720, 4), dtype=np.float32)
    rng = np.random.default_rng(202612)
    pts = [(rng.uniform(0, 2 * math.pi), rng.uniform(0.55, 1.0), rng.uniform(3.2, 6.0)) for _ in range(14)]
    for age in range(30):
        col, row = age % 10, age // 10
        cell = np.zeros((76, 72, 4), dtype=np.float32)
        t = age / 29.0
        fade = (1.0 - t) ** 1.35
        if age < 14:
            rt = age / 13.0
            add_ring(cell, 36.0, 38.0, 8.0 + 24.0 * rt, 2.0 * (1.0 - rt * 0.5), gold, (1.0 - rt) * 0.85)
        if age < 8:
            add_sparkle(cell, 36.0, 38.0, 20.0 * (1.0 - age / 8.0) + 4.0, white, (1.0 - age / 8.0) * 0.92)
        for ang, spd, sz in pts:
            dist = (6.0 + 27.0 * (t ** 0.72)) * spd
            add_sparkle(cell, 36.0 + dist * math.cos(ang), 38.0 + dist * math.sin(ang),
                        sz * (1.0 - 0.45 * t), gold if spd > 0.75 else emerald, fade * 0.88)
        sheet[row * 76:(row + 1) * 76, col * 72:(col + 1) * 72] = cell
    write_sprite("hit_sparks", T.embed_pil_as_svg(to_rgba_image(sheet), 720, 228, "v2 hit sparks 10x3"))

    yy, xx = np.mgrid[0:106, 0:64]
    xw = np.exp(-((xx - 31.5) / 13.5) ** 2)
    yw = ((yy / 105.0) ** 1.45) * np.sin(np.clip(105.0 - yy, 0, 14) / 14.0 * (math.pi / 2))
    val = np.clip(xw * yw, 0.0, 1.0)
    col_buf = np.zeros((106, 64, 4), dtype=np.float32)
    col_buf[..., 0] = val * 0.96
    col_buf[..., 1] = val * 1.00
    col_buf[..., 2] = val * 0.68
    col_buf[..., 3] = val * 0.84
    write_sprite("hit_column", T.embed_pil_as_svg(to_rgba_image(col_buf), 64, 106, "v2 hit column"))

    hsheet = np.zeros((500, 600, 4), dtype=np.float32)
    orbit_pts = [(i * 2 * math.pi / 12, 22 + (i % 3) * 8, 4.2 + (i % 2) * 2.2) for i in range(12)]
    for age in range(30):
        col, row = age % 6, age // 6
        cell = np.zeros((100, 100, 4), dtype=np.float32)
        t = age / 30.0
        for idx, (a0, base_r, sz) in enumerate(orbit_pts):
            phase = (t + idx / 12.0) % 1.0
            a = a0 + t * math.pi
            r = base_r + 14.0 * phase
            fade = math.sin(phase * math.pi)
            add_sparkle(cell, 50.0 + r * math.cos(a), 50.0 + r * math.sin(a),
                        sz * (0.7 + 0.5 * fade), gold if idx % 2 == 0 else white, fade * 0.85)
        hsheet[row * 100:(row + 1) * 100, col * 100:(col + 1) * 100] = cell
    write_sprite("hold_loop_sparks", T.embed_pil_as_svg(to_rgba_image(hsheet), 600, 500, "v2 hold loop sparks 6x5"))

    defs_hr = (
        '<linearGradient id="hr" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{T.PAL_GOLD["spec"]}" stop-opacity="0.92"/>'
        f'<stop offset="0.48" stop-color="{T.PAL_OPPONENT["light"]}" stop-opacity="0.68"/>'
        f'<stop offset="1" stop-color="{T.PAL_GOLD["core"]}" stop-opacity="0.08"/>'
        '</linearGradient>'
    )
    write_sprite("hold_loop_ring", T.svg_doc(180, 180, '<circle cx="90" cy="90" r="78" fill="none" stroke="url(#hr)" stroke-width="4.2"/>', defs_hr))

    defs_hg = (
        '<radialGradient id="hg" cx="0.5" cy="0.5" r="0.5">'
        '<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.90"/>'
        f'<stop offset="0.4" stop-color="{T.PAL_OPPONENT["light"]}" stop-opacity="0.50"/>'
        f'<stop offset="1" stop-color="{T.PAL_OPPONENT["core"]}" stop-opacity="0"/>'
        '</radialGradient>'
    )
    write_sprite("hold_loop_glow", T.svg_doc(120, 120, '<circle cx="60" cy="60" r="58" fill="url(#hg)"/>', defs_hg))

    for side, pal in [("red", T.PAL_LOCAL), ("blue", T.PAL_OPPONENT)]:
        defs_tl = (
            f'<radialGradient id="tg" cx="0.5" cy="0.5" r="0.5">'
            f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.92"/>'
            f'<stop offset="0.34" stop-color="{pal["light"]}" stop-opacity="0.68"/>'
            f'<stop offset="0.72" stop-color="{pal["core"]}" stop-opacity="0.20"/>'
            f'<stop offset="1" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'</radialGradient>'
        )
        body_tl = f'<circle cx="65" cy="65" r="60" fill="url(#tg)"/>\n  {T.four_point_star(65, 65, 32, 4.0, "#FFFFFF", 0.85)}'
        write_sprite(f"hold_tail_light_{side}", T.svg_doc(130, 130, body_tl, defs_tl))

    ssheet = np.zeros((144, 640, 4), dtype=np.float32)
    for pose in range(60):
        col, row = pose % 10, pose // 10
        cell = np.zeros((24, 64, 4), dtype=np.float32)
        t = pose / 60.0
        for i in range(5):
            phase = (t + i / 5.0) % 1.0
            px = 6.0 + 52.0 * phase
            py = 12.0 + 4.5 * math.sin(phase * 2 * math.pi + i)
            fade = math.sin(phase * math.pi)
            add_sparkle(cell, px, py, 4.2 + 1.8 * fade, gold if i % 2 == 0 else white, fade * 0.92)
        ssheet[row * 24:(row + 1) * 24, col * 64:(col + 1) * 64] = cell
    write_sprite("slide_sparks", T.embed_pil_as_svg(to_rgba_image(ssheet), 640, 144, "v2 slide sparks 10x6"))

    osheet = np.zeros((128, 448, 4), dtype=np.float32)
    for pose in range(14):
        col, row = pose % 7, pose // 7
        cell = np.zeros((64, 64, 4), dtype=np.float32)
        t = pose / 13.0
        r = 10.0 + 18.0 * t
        fade = (1.0 - t * 0.8) * min(1.0, (pose + 1) / 2.0)
        add_ring(cell, 32.0, 32.0, r, 2.0 * (1.0 - 0.35 * t), gold, fade * 0.95)
        add_ring(cell, 32.0, 32.0, r * 0.72, 1.2, white, fade * 0.50)
        osheet[row * 64:(row + 1) * 64, col * 64:(col + 1) * 64] = cell
    write_sprite("slide_burst_orbit", T.embed_pil_as_svg(to_rgba_image(osheet), 448, 128, "v2 slide burst orbit 7x2"))

    esheet = np.zeros((128, 240, 4), dtype=np.float32)
    for pose in range(12):
        col, row = pose % 6, pose // 6
        cell = np.zeros((64, 40, 4), dtype=np.float32)
        t = pose / 11.0
        fade = 1.0 - t
        for i in range(6):
            px = 20.0 + 11.0 * math.sin(i * 1.9 + t * 3.0) * (0.4 + 0.6 * t)
            py = 56.0 - 44.0 * ((t + i * 0.12) % 1.0)
            add_sparkle(cell, px, py, 4.8 * (1.0 - 0.3 * t), gold if i % 2 == 0 else rose, fade * 0.90)
        esheet[row * 64:(row + 1) * 64, col * 40:(col + 1) * 40] = cell
    write_sprite("slide_burst_embers", T.embed_pil_as_svg(to_rgba_image(esheet), 240, 128, "v2 slide burst embers 6x2"))

    fbuf = np.zeros((120, 160, 4), dtype=np.float32)
    add_sparkle(fbuf, 80.0, 60.0, 50.0, gold, 0.95, aspect=0.19)
    add_sparkle(fbuf, 80.0, 60.0, 30.0, white, 0.95, aspect=0.17)
    write_sprite("slide_burst_flash", T.embed_pil_as_svg(to_rgba_image(fbuf), 160, 120, "v2 slide burst flash"))

    cbuf = np.zeros((106, 64, 4), dtype=np.float32)
    cbuf[..., 0] = val * 1.00
    cbuf[..., 1] = val * 0.88
    cbuf[..., 2] = val * 0.44
    cbuf[..., 3] = val * 0.90
    write_sprite("slide_burst_column", T.embed_pil_as_svg(to_rgba_image(cbuf), 64, 106, "v2 slide burst column"))

    sbuf = np.zeros((225, 50, 4), dtype=np.float32)
    yy2, xx2 = np.mgrid[0:225, 0:50]
    yfade = np.sin(yy2 / 224.0 * math.pi) ** 0.7
    streaks = np.zeros((225, 50), dtype=np.float32)
    for sx, amp in [(9, 0.55), (16, 0.85), (25, 1.0), (34, 0.85), (41, 0.55)]:
        streaks += amp * np.exp(-((xx2 - sx) / 1.4) ** 2)
    streaks = np.clip(streaks * yfade, 0.0, 1.0)
    sbuf[..., 0] = streaks * 1.00
    sbuf[..., 1] = streaks * 0.90
    sbuf[..., 2] = streaks * 0.48
    sbuf[..., 3] = streaks
    write_sprite("slide_burst_streaks", T.embed_pil_as_svg(to_rgba_image(sbuf), 50, 225, "v2 slide burst streaks"))

    msheet = np.zeros((224, 784, 4), dtype=np.float32)
    for pose in range(14):
        col, row = pose % 7, pose // 7
        cell = np.zeros((112, 112, 4), dtype=np.float32)
        t = pose / 13.0
        fade = (1.0 - t) ** 1.15
        for i in range(12):
            ang = i * 2 * math.pi / 12.0 + 0.15
            dist = 10.0 + 40.0 * (t ** 0.75)
            add_sparkle(cell, 56.0 + dist * math.cos(ang), 56.0 + dist * math.sin(ang),
                        5.6 * (1.0 - 0.35 * t), amethyst if i % 2 == 0 else gold, fade * 0.90)
        msheet[row * 112:(row + 1) * 112, col * 112:(col + 1) * 112] = cell
    write_sprite("miss_sparks", T.embed_pil_as_svg(to_rgba_image(msheet), 784, 224, "v2 miss sparks 7x2"))

    mbuf = np.zeros((180, 180, 4), dtype=np.float32)
    add_ring(mbuf, 90.0, 90.0, 46.0, 5.5, amethyst, 0.72)
    add_sparkle(mbuf, 90.0, 90.0, 58.0, gold, 0.82, aspect=0.22)
    write_sprite("miss_flare", T.embed_pil_as_svg(to_rgba_image(mbuf), 180, 180, "v2 miss flare"))

    for side, pal in [("red", T.PAL_LOCAL), ("blue", T.PAL_OPPONENT)]:
        defs_dmg = (
            f'<linearGradient id="dmg_y" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset="0" stop-color="{pal["core"]}" stop-opacity="0"/>'
            f'<stop offset="0.58" stop-color="{pal["rim"]}" stop-opacity="0.26"/>'
            f'<stop offset="0.90" stop-color="{pal["core"]}" stop-opacity="0.68"/>'
            f'<stop offset="1" stop-color="{pal["light"]}" stop-opacity="0.92"/>'
            f'</linearGradient>'
            '<linearGradient id="dmg_x" x1="0" y1="0" x2="1" y2="0">'
            '<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.15"/>'
            '<stop offset="0.5" stop-color="#FFFFFF" stop-opacity="1"/>'
            '<stop offset="1" stop-color="#FFFFFF" stop-opacity="0.15"/>'
            '</linearGradient>'
            '<mask id="dmg_m"><rect width="798" height="140" fill="url(#dmg_x)"/></mask>'
        )
        write_sprite(f"damage_eff_{side}", T.svg_doc(798, 140, '<rect width="798" height="140" fill="url(#dmg_y)" mask="url(#dmg_m)"/>', defs_dmg))


# ---------------------------------------------------------------------------
# 6. Playfield HUD Fonts (Clean smooth two-tone gradients, restrained stroke)
# ---------------------------------------------------------------------------

def gen_hud_fonts() -> None:
    rows_pal = [
        ("r0", "#FFFFFF", T.PAL_LOCAL["light"], T.PAL_LOCAL["core"], T.PAL_LOCAL["deep"]),
        ("r1", "#FFFFFF", T.PAL_OPPONENT["light"], T.PAL_OPPONENT["core"], T.PAL_OPPONENT["deep"]),
        ("r2", "#FFFFFF", "#F4F6FA", "#C8D0DE", "#242A3B"),
        ("r3", "#FFFFFF", T.PAL_GOLD["light"], T.PAL_GOLD["core"], T.GOLD_20),
    ]
    defs_parts = []
    text_parts = []
    for r_idx, (gid, c0, c1, c2, stroke_c) in enumerate(rows_pal):
        defs_parts.append(
            f'<linearGradient id="{gid}" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset="0" stop-color="{c0}"/>'
            f'<stop offset="0.30" stop-color="{c1}"/>'
            f'<stop offset="1" stop-color="{c2}"/>'
            f'</linearGradient>'
        )
        cy = r_idx * 106 + 53
        for d in range(10):
            cx = d * 84 + 42
            text_parts.append(
                f'<text x="{cx}" y="{cy + 30}" text-anchor="middle" '
                f'font-family=\'{T.SERIF_STACK}\' font-weight="bold" font-style="italic" font-size="88" '
                f'fill="url(#{gid})" stroke="{stroke_c}" stroke-width="2.4" stroke-linejoin="round" paint-order="stroke">{d}</text>'
            )
    write_sprite("hud_digits", T.svg_doc(840, 424, "\n  ".join(text_parts), "\n  ".join(defs_parts)))

    cells_hl = [
        (0, 0, "YOUR SCORE", T.PAL_LOCAL["light"], T.PAL_LOCAL["deep"], 14),
        (1, 0, "YOUR SCORE", T.PAL_OPPONENT["light"], T.PAL_OPPONENT["deep"], 14),
        (2, 0, "RIVAL SCORE", T.PAL_LOCAL["light"], T.PAL_LOCAL["deep"], 13.5),
        (0, 1, "RIVAL SCORE", T.PAL_OPPONENT["light"], T.PAL_OPPONENT["deep"], 13.5),
        (1, 1, "COMBO", "#FFFFFF", "#242A3B", 18),
        (2, 1, "COMBO", T.PAL_GOLD["light"], T.GOLD_20, 18),
    ]
    hl_parts = []
    for col, row, txt, fill_c, stroke_c, fsz in cells_hl:
        cx = col * 128 + 64
        cy = row * 24 + 17
        hl_parts.append(
            f'<text x="{cx}" y="{cy}" text-anchor="middle" font-family=\'{T.SERIF_STACK}\' font-weight="bold" '
            f'font-size="{fsz}" letter-spacing="0.6" fill="{fill_c}" stroke="{stroke_c}" stroke-width="1.5" '
            f'paint-order="stroke">{txt}</text>'
        )
    write_sprite("hud_labels", T.svg_doc(384, 48, "\n  ".join(hl_parts)))

    cells_ll = [
        (0, "YOUR HP", T.PAL_LOCAL["light"], T.PAL_LOCAL["deep"]),
        (1, "YOUR HP", T.PAL_OPPONENT["light"], T.PAL_OPPONENT["deep"]),
        (2, "RIVAL HP", T.PAL_LOCAL["light"], T.PAL_LOCAL["deep"]),
        (3, "RIVAL HP", T.PAL_OPPONENT["light"], T.PAL_OPPONENT["deep"]),
    ]
    ll_parts = []
    for col, txt, fill_c, stroke_c in cells_ll:
        cx = col * 100 + 50
        ll_parts.append(
            f'<text x="{cx}" y="11" text-anchor="middle" font-family=\'{T.SERIF_STACK}\' font-weight="bold" '
            f'font-size="11.5" letter-spacing="0.5" fill="{fill_c}" stroke="{stroke_c}" stroke-width="1.2" '
            f'paint-order="stroke">{txt}</text>'
        )
    write_sprite("life_labels", T.svg_doc(400, 14, "\n  ".join(ll_parts)))

    defs_dg = (
        '<linearGradient id="dg" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0" stop-color="#FFE4D6"/>'
        '<stop offset="0.45" stop-color="#FF5942"/>'
        '<stop offset="1" stop-color="#C91A28"/>'
        '</linearGradient>'
    )
    body_dg = f"""  <text x="152" y="40" text-anchor="middle" font-family='{T.SERIF_STACK}' font-weight="bold" font-style="italic"
    font-size="40" letter-spacing="3.2" fill="url(#dg)" stroke="#38080A" stroke-width="2.2" stroke-linejoin="round"
    paint-order="stroke">DANGER!</text>"""
    write_sprite("danger_font", T.svg_doc(304, 52, body_dg, defs_dg))


def main() -> int:
    SPRITES_DIR.mkdir(parents=True, exist_ok=True)
    gen_tap("tap_local", T.PAL_LOCAL, gold_ring=False)
    gen_tap("tap_opponent", T.PAL_OPPONENT, gold_ring=False)
    gen_tap("gold_local", T.PAL_LOCAL, gold_ring=True)
    gen_tap("gold_opponent", T.PAL_OPPONENT, gold_ring=True)
    gen_top_note("top_local", T.PAL_LOCAL)
    gen_top_note("top_opponent", T.PAL_OPPONENT)

    gen_long_head("long_head_local", T.PAL_LOCAL, top=False)
    gen_long_head("long_head_opponent", T.PAL_OPPONENT, top=False)
    gen_long_head("long_head_top_local", T.PAL_LOCAL, top=True)
    gen_long_head("long_head_top_opponent", T.PAL_OPPONENT, top=True)
    gen_long_body("long_body_local", T.PAL_LOCAL)
    gen_long_body("long_body_opponent", T.PAL_OPPONENT)
    gen_long_body("long_body_top", T.PAL_TOP)
    gen_long_tail("long_tail_local", T.PAL_LOCAL, is_bg=False)
    gen_long_tail("long_tail_opponent", T.PAL_OPPONENT, is_bg=False)
    gen_long_tail("long_tail_top", T.PAL_TOP, is_bg=False)
    gen_long_tail("long_tail_bg_local", T.PAL_LOCAL, is_bg=True)
    gen_long_tail("long_tail_bg_opponent", T.PAL_OPPONENT, is_bg=True)
    gen_long_tail("long_tail_bg_top", T.PAL_TOP, is_bg=True)
    gen_vo_and_slider_sprites()

    gen_switch_sprites()
    gen_wide("wide_big_local", 360, T.PAL_LOCAL)
    gen_wide("wide_big_opponent", 360, T.PAL_OPPONENT)
    gen_wide("wide_small_local", 240, T.PAL_LOCAL)
    gen_wide("wide_small_opponent", 240, T.PAL_OPPONENT)
    gen_collection_sprites()

    gen_chain("chain_local", T.PAL_LOCAL)
    gen_chain("chain_opponent", T.PAL_OPPONENT)
    gen_douji_sprites()
    gen_lines_and_rings()

    gen_vfx_sheets()
    gen_hud_fonts()
    print(f"Generated 98 v2 sprites -> {SPRITES_DIR}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
