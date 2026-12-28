#!/usr/bin/env python3
"""Pack the hand-authored RecollectBeat skin into a deterministic atlas.

The renderer consumes the same atlas.json shape as the reference exporter:
1024px-wide RGBA atlas, row-packed with a 1px margin, plus semantic roles.
"""

from __future__ import annotations

import json
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont


ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[1]
SPRITE_DIR = ROOT / "sprites"
WEB_UI_DIR = REPO / "viewer/www/ui"
ATLAS_WIDTH = 1024
PAD = 1

# Sprite names and the exact logical sizes required by the renderer.
SPRITES = {
    "wide_big_local": (360, 72),
    "wide_big_opponent": (360, 72),
    "wide_small_local": (240, 72),
    "wide_small_opponent": (240, 72),
    "slide_burst_orbit": (448, 128),
    "slide_burst_embers": (240, 128),
    "slide_burst_flash": (160, 120),
    "slide_burst_column": (64, 106),
    "slide_burst_streaks": (50, 225),
    "slide_sparks": (640, 144),
    "hud_digits": (840, 424),
    "hud_labels": (384, 48),
    "life_labels": (400, 14),
    "danger_font": (304, 52),
    "tap_local": (72, 72),
    "tap_opponent": (72, 72),
    "top_local": (72, 72),
    "top_opponent": (72, 72),
    "gold_local": (72, 72),
    "gold_opponent": (72, 72),
    "long_head_local": (72, 72),
    "long_head_opponent": (72, 72),
    "long_head_top_local": (72, 72),
    "long_head_top_opponent": (72, 72),
    "long_body_local": (92, 312),
    "long_body_opponent": (92, 312),
    "long_body_top": (92, 312),
    "long_tail_local": (72, 72),
    "long_tail_opponent": (72, 72),
    "long_tail_top": (72, 72),
    "long_tail_bg_local": (72, 72),
    "long_tail_bg_opponent": (72, 72),
    "long_tail_bg_top": (72, 72),
    "long_tail_switch": (72, 72),
    "long_tail_bg_switch": (72, 72),
    "vo_local": (72, 72),
    "vo_opponent": (72, 72),
    "vo_gold_local": (72, 72),
    "vo_gold_opponent": (72, 72),
    "long_head_vo_local": (72, 72),
    "long_head_vo_opponent": (72, 72),
    "slider_left_local": (72, 72),
    "slider_left_opponent": (72, 72),
    "slider_right_local": (72, 72),
    "slider_right_opponent": (72, 72),
    "slider_up_local": (72, 72),
    "slider_up_opponent": (72, 72),
    "slider_body": (72, 312),
    "slider_end_local": (72, 72),
    "slider_end_opponent": (72, 72),
    "swich_on": (72, 72),
    "swich_off_00": (72, 72),
    "swich_off_01": (72, 72),
    "swich_eff_on": (64, 64),
    "swich_eff": (64, 64),
    "hold_tail_light_red": (130, 130),
    "hold_tail_light_blue": (130, 130),
    "hold_loop_sparks": (600, 500),
    "hold_loop_ring": (180, 180),
    "hold_loop_glow": (120, 120),
    "damage_eff_red": (798, 140),
    "damage_eff_blue": (798, 140),
    "miss_sparks": (784, 224),
    "miss_flare": (180, 180),
    "hit_sparks": (720, 228),
    "hit_column": (64, 106),
    "swich_long_body_on": (92, 312),
    "swich_long_body_off": (92, 312),
    "chain_local": (24, 46),
    "chain_opponent": (24, 46),
    "line_red": (798, 12),
    "line_blue": (798, 12),
    "line_red_bg": (798, 72),
    "line_blue_bg": (798, 72),
    "line_top_blue": (74, 12),
    "line_top_blue_mark_rival": (74, 74),
    "line_top_blue_mark_you": (74, 74),
    "line_top_eff": (74, 74),
    "line_top_parts": (74, 74),
    "line_top_red": (74, 12),
    "line_top_red_mark_rival": (74, 74),
    "line_top_red_mark_you": (74, 74),
    "sub_line": (798, 8),
    "sub_ring_up_blue": (48, 48),
    "sub_ring_down_red": (48, 48),
    "eff_douji_normal": (102, 102),
    "eff_douji_classic": (136, 136),
    "douji_ring_diagonal_red": (102, 102),
    "douji_ring_diagonal_blue": (102, 102),
    "top_assist_bg": (74, 200),
    "top_assist_line": (68, 62),
    "collection_ring": (88, 88),
    "collection_wide_big_0": (280, 70),
    "collection_wide_big_1": (280, 70),
    "collection_wide_big_2": (280, 70),
    "collection_wide_small_0": (196, 70),
    "collection_wide_small_1": (196, 70),
    "collection_wide_small_2": (196, 70),
}

# Complete role table from docs/assets.md section 1.2. None means that this
# hand-authored set intentionally has no matching sprite yet.
ROLE_SOURCES: dict[str, str | None] = {
    "hud_digits": "hud_digits",
    "hud_labels": "hud_labels",
    "life_labels": "life_labels",
    "danger_font": "danger_font",
    "tap_local": "tap_local",
    "tap_opponent": "tap_opponent",
    "slide_local": "tap_local",
    "slide_opponent": "tap_opponent",
    "top_local": "top_local",
    "top_opponent": "top_opponent",
    "gold_local": "gold_local",
    "gold_opponent": "gold_opponent",
    "wide_small_local": "wide_small_local",
    "wide_small_opponent": "wide_small_opponent",
    "wide_big_local": "wide_big_local",
    "wide_big_opponent": "wide_big_opponent",
    "long_head_local": "long_head_local",
    "long_head_opponent": "long_head_opponent",
    "long_head_top_local": "long_head_top_local",
    "long_head_top_opponent": "long_head_top_opponent",
    "long_body_local": "long_body_local",
    "long_body_opponent": "long_body_opponent",
    "long_body_top": "long_body_top",
    "long_tail_local": "long_tail_local",
    "long_tail_opponent": "long_tail_opponent",
    "long_tail_top": "long_tail_top",
    "long_tail_bg_local": "long_tail_bg_local",
    "long_tail_bg_opponent": "long_tail_bg_opponent",
    "long_tail_bg_top": "long_tail_bg_top",
    "vo_local": "vo_local",
    "vo_opponent": "vo_opponent",
    "vo_gold_local": "vo_gold_local",
    "vo_gold_opponent": "vo_gold_opponent",
    "long_head_vo_local": "long_head_vo_local",
    "long_head_vo_opponent": "long_head_vo_opponent",
    "slider_left_local": "slider_left_local",
    "slider_left_opponent": "slider_left_opponent",
    "slider_right_local": "slider_right_local",
    "slider_right_opponent": "slider_right_opponent",
    "slider_up_local": "slider_up_local",
    "slider_up_opponent": "slider_up_opponent",
    "slider_body": "slider_body",
    "slider_end_local": "slider_end_local",
    "slider_end_opponent": "slider_end_opponent",
    "switch_tail_local": "long_tail_switch",
    "switch_tail_opponent": "long_tail_switch",
    "switch_tail_top": "long_tail_switch",
    "switch_tail_bg_local": "long_tail_bg_switch",
    "switch_tail_bg_opponent": "long_tail_bg_switch",
    "switch_tail_bg_top": "long_tail_bg_switch",
    "switch_head_on": "swich_on",
    "switch_head_off": "swich_off_00",
    "switch_head_on_highlight": "swich_eff_on",
    "switch_head_off_overlay": "swich_off_01",
    "switch_head_glint": "swich_eff",
    "hold_tail_light_red": "hold_tail_light_red",
    "hold_tail_light_blue": "hold_tail_light_blue",
    "hold_loop_sparks": "hold_loop_sparks",
    "hold_loop_ring": "hold_loop_ring",
    "hold_loop_glow": "hold_loop_glow",
    "miss_sparks": "miss_sparks",
    "damage_eff_red": "damage_eff_red",
    "damage_eff_blue": "damage_eff_blue",
    "miss_flare": "miss_flare",
    "hit_sparks": "hit_sparks",
    "slide_burst_orbit": "slide_burst_orbit",
    "slide_burst_embers": "slide_burst_embers",
    "slide_burst_flash": "slide_burst_flash",
    "slide_burst_column": "slide_burst_column",
    "slide_burst_streaks": "slide_burst_streaks",
    "slide_sparks": "slide_sparks",
    "hit_column": "hit_column",
    "switch_body_on": "swich_long_body_on",
    "switch_body_off": "swich_long_body_off",
    "chain_local": "chain_local",
    "chain_opponent": "chain_opponent",
    "douji_ring": "eff_douji_normal",
    "douji_ring_classic": "eff_douji_classic",
    "douji_ring_diagonal_red": "douji_ring_diagonal_red",
    "douji_ring_diagonal_blue": "douji_ring_diagonal_blue",
    "judge_line_local": "line_red",
    "judge_line_opponent": "line_blue",
    "judge_bg_local": "line_red_bg",
    "judge_bg_opponent": "line_blue_bg",
    "sub_line": "sub_line",
    "sub_ring_up": "sub_ring_up_blue",
    "sub_ring_down": "sub_ring_down_red",
    "top_assist_bg": "top_assist_bg",
    "top_assist_line": "top_assist_line",
    "collection_ring": "collection_ring",
    "collection_wide_big_0": "collection_wide_big_0",
    "collection_wide_big_1": "collection_wide_big_1",
    "collection_wide_big_2": "collection_wide_big_2",
    "collection_wide_small_0": "collection_wide_small_0",
    "collection_wide_small_1": "collection_wide_small_1",
    "collection_wide_small_2": "collection_wide_small_2",
}


def check_svg_header(path: Path, expected: tuple[int, int]) -> None:
    root = ET.parse(path).getroot()
    width = root.attrib.get("width")
    height = root.attrib.get("height")
    view_box = root.attrib.get("viewBox")
    expected_width, expected_height = expected
    if width != str(expected_width) or height != str(expected_height):
        raise SystemExit(
            f"{path.name}: expected width/height {expected_width}x{expected_height}, "
            f"got {width}x{height}"
        )
    if view_box is None:
        raise SystemExit(f"{path.name}: missing viewBox")
    values = view_box.replace(",", " ").split()
    if values != ["0", "0", str(expected_width), str(expected_height)]:
        raise SystemExit(f"{path.name}: unexpected viewBox {view_box!r}")


def render_sprite(path: Path, width: int, height: int, output: Path) -> Image.Image:
    result = subprocess.run(
        [
            "rsvg-convert",
            "-w",
            str(width),
            "-h",
            str(height),
            "-o",
            str(output),
            str(path),
        ],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise SystemExit(
            f"rsvg-convert failed for {path.name}:\n{result.stderr.strip()}"
        )
    with Image.open(output) as opened:
        image = opened.convert("RGBA")
    if image.size != (width, height):
        raise SystemExit(
            f"{path.name}: rendered {image.width}x{image.height}, expected {width}x{height}"
        )
    return image


def shelf_layout(names: list[str], images: dict[str, Image.Image]) -> tuple[dict[str, tuple[int, int]], int]:
    placements: dict[str, tuple[int, int]] = {}
    x = PAD
    y = PAD
    row_height = 0
    for name in names:
        width = images[name].width
        height = images[name].height
        if x + width > ATLAS_WIDTH - PAD:
            x = PAD
            y += row_height + PAD
            row_height = 0
        placements[name] = (x, y)
        x += width + PAD
        row_height = max(row_height, height)
    needed_height = y + row_height + PAD
    atlas_height = 1
    while atlas_height < needed_height:
        atlas_height *= 2
    return placements, atlas_height


def build_atlas(images: dict[str, Image.Image]) -> tuple[Image.Image, dict[str, dict[str, int]], int]:
    names = sorted(images, key=lambda name: (-images[name].height, -images[name].width, name))
    placements, atlas_height = shelf_layout(names, images)
    atlas = Image.new("RGBA", (ATLAS_WIDTH, atlas_height), (0, 0, 0, 0))
    rectangles: dict[str, dict[str, int]] = {}
    for name in names:
        image = images[name]
        x, y = placements[name]
        atlas.alpha_composite(image, dest=(x, y))
        rectangles[name] = {
            "x": x,
            "y": y,
            "w": image.width,
            "h": image.height,
        }
    return atlas, rectangles, atlas_height


def build_preview(images: dict[str, Image.Image]) -> Image.Image:
    margin = 16
    gap = 10
    label_height = 16
    names = sorted(images, key=lambda name: (-images[name].height, -images[name].width, name))
    font = ImageFont.load_default()
    measure = ImageDraw.Draw(Image.new("RGB", (1, 1)))
    placements: dict[str, tuple[int, int]] = {}
    label_widths = {
        name: measure.textbbox((0, 0), name, font=font)[2] for name in names
    }
    x = margin
    y = margin
    row_height = 0
    for name in names:
        image = images[name]
        cell_width = max(image.width, label_widths[name])
        if x + cell_width > ATLAS_WIDTH - margin:
            x = margin
            y += row_height + gap
            row_height = 0
        placements[name] = (x, y)
        x += cell_width + gap
        row_height = max(row_height, image.height + label_height)

    preview_height = y + row_height + margin
    preview = Image.new("RGB", (ATLAS_WIDTH, preview_height), (18, 19, 24))
    draw = ImageDraw.Draw(preview)
    for name in names:
        image = images[name]
        x, y = placements[name]
        cell_width = max(image.width, label_widths[name])
        image_x = x + (cell_width - image.width) // 2
        label_x = x + (cell_width - label_widths[name]) // 2
        draw.rounded_rectangle(
            (x - 3, y - 3, x + cell_width + 2, y + image.height + label_height + 1),
            radius=4,
            fill=(28, 30, 38),
            outline=(54, 58, 70),
        )
        preview.paste(image, (image_x, y), image)
        draw.text(
            (label_x, y + image.height + 2),
            name,
            fill=(218, 222, 235),
            font=font,
        )
    return preview


def build_web_atlas_svg(
    rectangles: dict[str, dict[str, int]],
    atlas_height: int,
) -> str:
    """Assemble all 98 sprite SVGs into one namespace-isolated web atlas.svg."""
    SVG_NS = "http://www.w3.org/2000/svg"
    XLINK_NS = "http://www.w3.org/1999/xlink"
    ET.register_namespace("", SVG_NS)
    ET.register_namespace("xlink", XLINK_NS)

    root_defs: list[str] = []
    layers: list[str] = []
    url_re = re.compile(r"url\(#([^)]+)\)")

    for name in sorted(rectangles):
        rect = rectangles[name]
        svg_path = SPRITE_DIR / f"{name}.svg"
        tree = ET.parse(svg_path)
        sp_root = tree.getroot()
        prefix = f"sp_{name}__"

        # Collect every id defined in this sprite so only local ids get prefixed.
        local_ids: set[str] = set()
        for el in sp_root.iter():
            el_id = el.attrib.get("id")
            if el_id:
                local_ids.add(el_id)

        def rewrite_elem(el: ET.Element) -> None:
            for k, v in list(el.attrib.items()):
                if k == "id" and v in local_ids:
                    el.attrib[k] = prefix + v
                elif k in ("href", f"{{{XLINK_NS}}}href") and v.startswith("#"):
                    ref = v[1:]
                    if ref in local_ids:
                        el.attrib[k] = "#" + prefix + ref
                else:
                    if "url(#" in v:
                        el.attrib[k] = url_re.sub(
                            lambda m: f"url(#{prefix}{m.group(1)})" if m.group(1) in local_ids else m.group(0),
                            v,
                        )
            for child in el:
                rewrite_elem(child)

        rewrite_elem(sp_root)

        def strip_ns(xml_str: str) -> str:
            xml_str = re.sub(r'\s+xmlns(?::ns\d+)?="[^"]+"', "", xml_str)
            xml_str = re.sub(r"<(/?)ns\d+:", r"<\1", xml_str)
            return xml_str

        sprite_body: list[str] = []
        for child in list(sp_root):
            tag = child.tag.split("}", 1)[-1]
            if tag == "defs":
                for def_child in list(child):
                    root_defs.append(strip_ns(ET.tostring(def_child, encoding="unicode")))
            else:
                sprite_body.append(strip_ns(ET.tostring(child, encoding="unicode")))

        layers.append(
            f'<g id="sprite_{name}" transform="translate({rect["x"]} {rect["y"]})">\n'
            + "\n".join(sprite_body)
            + "\n</g>"
        )

    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
        f'width="{ATLAS_WIDTH}" height="{atlas_height}" viewBox="0 0 {ATLAS_WIDTH} {atlas_height}">\n'
        f"<defs>\n" + "\n".join(root_defs) + "\n</defs>\n"
        + "\n".join(layers)
        + "\n</svg>\n"
    )


def main() -> int:
    actual = sorted(path.name for path in SPRITE_DIR.glob("*.svg"))
    expected = sorted(f"{name}.svg" for name in SPRITES)
    if actual != expected:
        missing = sorted(set(expected) - set(actual))
        extra = sorted(set(actual) - set(expected))
        if missing:
            print("missing sprites:", ", ".join(missing))
        if extra:
            print("unexpected sprites:", ", ".join(extra))
        return 1

    with tempfile.TemporaryDirectory(prefix="recollectbeat-skin-") as temporary:
        temporary_dir = Path(temporary)
        images: dict[str, Image.Image] = {}
        for name in sorted(SPRITES):
            width, height = SPRITES[name]
            svg_path = SPRITE_DIR / f"{name}.svg"
            check_svg_header(svg_path, (width, height))
            png_path = temporary_dir / f"{name}.png"
            images[name] = render_sprite(svg_path, width, height, png_path)

    atlas, rectangles, atlas_height = build_atlas(images)
    atlas.save(ROOT / "atlas.png", format="PNG", compress_level=9)

    roles = {
        role: sprite
        for role, sprite in ROLE_SOURCES.items()
        if sprite is not None and sprite in rectangles
    }
    missing_roles = sorted(
        role
        for role, sprite in ROLE_SOURCES.items()
        if sprite is None or sprite not in rectangles
    )
    manifest = {
        "version": 1,
        "atlas": {"width": ATLAS_WIDTH, "height": atlas_height},
        "sprites": {name: rectangles[name] for name in sorted(rectangles)},
        "roles": {role: roles[role] for role in sorted(roles)},
    }
    with (ROOT / "atlas.json").open("w", encoding="utf-8", newline="\n") as output:
        json.dump(manifest, output, ensure_ascii=False, indent=2)
        output.write("\n")

    if WEB_UI_DIR.is_dir():
        (WEB_UI_DIR / "atlas.svg").write_text(
            build_web_atlas_svg(rectangles, atlas_height),
            encoding="utf-8",
            newline="\n",
        )
        with (WEB_UI_DIR / "atlas.json").open("w", encoding="utf-8", newline="\n") as output:
            json.dump(manifest, output, ensure_ascii=False, indent=2)
            output.write("\n")

    preview = build_preview(images)
    preview.save(ROOT / "preview.png", format="PNG", compress_level=9)

    print(f"atlas: {ATLAS_WIDTH}x{atlas_height}, {len(images)} sprites, {len(roles)} roles")
    print(f"preview: {preview.width}x{preview.height}")
    if missing_roles:
        print("missing roles:", ", ".join(missing_roles))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
