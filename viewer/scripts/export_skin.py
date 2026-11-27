#!/usr/bin/env python3
"""Export the original arcade note/judgement textures into a viewer skin.

The skin is written **outside the repository** (default:
``${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat/skin``). The repository only contains this
loader; no arcade art is committed.

The IFS decoder is a local RecollectBeat workfile tool
(``RecollectBeat/.agents/workfile/scout/ifs-decoder/ifs_decode.py``). The game data is read
read-only from the installed game.

    python3 -I scripts/export_skin.py
    # or:
    python3 -I scripts/export_skin.py \
        --gmobject ~/Games/Reflecbeat/contents/data/graphics_rb6/gmobject.ifs \
        --gmparts  ~/Games/Reflecbeat/contents/data/graphics_rb6/gmparts.ifs \
        --out      ~/.local/share/recollectbeat/skin

Output:
    atlas.png    packed RGBA sprites
    atlas.json   sprite rectangles + semantic roles

Texture format: the arcade texturelist entries used here are ``argb8888rev`` (BGRA bytes,
``imgrect``/``uvrect`` in half-pixels), the same layout documented by the IFS decoder report.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from arcade_ifs import decode_ifs, load_decoder  # noqa: E402

REPO = Path(__file__).resolve().parents[1]

ROLES = {
    "tap_local": "obj_normal_red",
    "tap_opponent": "obj_normal_blue",
    "wide_small_local": "obj_bigbang_small_red",
    "wide_small_opponent": "obj_bigbang_small_blue",
    "wide_big_local": "obj_bigbang_big_red",
    "wide_big_opponent": "obj_bigbang_big_blue",
    # The slide object reuses the normal note art; no dedicated slide texture was found in
    # gmobject/gmparts/gmvs. The wider hit rectangle is a rule, not a sprite.
    "slide_local": "obj_normal_red",
    "slide_opponent": "obj_normal_blue",
    "top_local": "obj_top_red",
    "top_opponent": "obj_top_blue",
    "gold_local": "obj_gold_red",
    "gold_opponent": "obj_gold_blue",
    "long_head_local": "long_head_red",
    "long_head_opponent": "long_head_blue",
    "long_head_top_local": "long_head_top_red",
    "long_head_top_opponent": "long_head_top_blue",
    "long_body_local": "long_body_red",
    "long_body_opponent": "long_body_blue",
    "long_body_top": "long_body_top",
    "long_tail_local": "long_tail_red",
    "long_tail_opponent": "long_tail_blue",
    "long_tail_top": "long_tail_top",
    "long_tail_bg_local": "long_tail_bg_red",
    "long_tail_bg_opponent": "long_tail_bg_blue",
    "long_tail_bg_top": "long_tail_bg_top",
    "switch_tail_local": "long_tail_switch",
    "switch_tail_opponent": "long_tail_switch",
    "switch_tail_top": "long_tail_switch",
    "switch_tail_bg_local": "long_tail_bg_switch",
    "switch_tail_bg_opponent": "long_tail_bg_switch",
    "switch_tail_bg_top": "long_tail_bg_switch",
    "switch_head_on": "swich_on",
    "switch_head_off": "swich_off_00",
    "switch_body_on": "swich_long_body_on",
    "switch_body_off": "swich_long_body_off",
    "chain_local": "eff_chain_red",
    "chain_opponent": "eff_chain_blue",
    # Simultaneous-hit rings (同時押しエフェクト): the flat gold ring is the スタンダード
    # style, the radiating flare ring is クラシック. The viewer draws one over every object
    # that shares its arrival frame with another object on the same side.
    "douji_ring": "eff_douji_normal",
    "douji_ring_classic": "eff_douji_classic",
    "judge_line_local": "line_normal_red",
    "judge_line_opponent": "line_normal_blue",
    "judge_bg_local": "line_normal_red_bg",
    "judge_bg_opponent": "line_normal_blue_bg",
    "top_assist_bg": "top_assist_bg",
    "top_assist_line": "top_assist_line",
}

GM_OBJECT_TEXTURES = [
    "obj_normal_red", "obj_normal_blue", "obj_top_red", "obj_top_blue",
    "obj_gold_red", "obj_gold_blue",
    "obj_bigbang_small_red", "obj_bigbang_small_blue", "obj_bigbang_big_red", "obj_bigbang_big_blue",
    "long_head_red", "long_head_blue", "long_head_top_red", "long_head_top_blue",
    "long_body_red", "long_body_blue", "long_body_top",
    "long_tail_red", "long_tail_blue", "long_tail_top",
    "long_tail_bg_red", "long_tail_bg_blue", "long_tail_bg_top",
    "long_tail_switch", "long_tail_bg_switch",
    "eff_chain_red", "eff_chain_blue",
    "eff_douji_normal", "eff_douji_classic",
    "swich_on", "swich_off_00", "swich_long_body_on", "swich_long_body_off",
    "top_assist_bg", "top_assist_line",
]
GM_PARTS_TEXTURES = [
    "line_normal_red", "line_normal_blue",
    "line_normal_red_bg", "line_normal_blue_bg",
]

# The arcade long-body textures are colour-keyed sprites.  Their decoded pixels carry opaque
# alpha even though the eight-pixel black gutters are discarded by the game's sprite material.
# Preserve the original rectangle and reproduce that key in the exported RGBA atlas.
COLOUR_KEYED_SPRITES = {
    "long_body_red",
    "long_body_blue",
    "long_body_top",
    "swich_long_body_on",
    "swich_long_body_off",
}

# The classic simultaneous-hit flare ring is drawn additively in the arcade: the decoded pixels
# are opaque with the glow baked on black. The viewer's pipeline only alpha-blends, so convert
# luminance to alpha here — over the dark playfield the result reads as the same additive glow.
ADDITIVE_SPRITES = {"eff_douji_classic"}


def apply_additive_key(images: dict[str, Image.Image]) -> None:
    for name in ADDITIVE_SPRITES & images.keys():
        image = images[name].convert("RGBA")
        pixels = image.load()
        for y in range(image.height):
            for x in range(image.width):
                red, green, blue, _ = pixels[x, y]
                pixels[x, y] = (red, green, blue, max(red, green, blue))
        images[name] = image


def apply_colour_key(images: dict[str, Image.Image]) -> None:
    for name in COLOUR_KEYED_SPRITES & images.keys():
        image = images[name].convert("RGBA")
        pixels = image.load()
        for y in range(image.height):
            for x in range(image.width):
                red, green, blue, alpha = pixels[x, y]
                if max(red, green, blue) <= 4:
                    pixels[x, y] = (red, green, blue, 0)
        images[name] = image


def pack(images: dict[str, Image.Image], width: int, padding: int = 2):
    names = sorted(images, key=lambda name: (-images[name].height, -images[name].width, name))
    shelves: list[dict] = []
    x = padding
    y = padding
    shelf_height = 0
    placed: dict[str, tuple[int, int]] = {}
    for name in names:
        image = images[name]
        if x + image.width + padding > width:
            y += shelf_height + padding
            x = padding
            shelf_height = 0
        placed[name] = (x, y)
        x += image.width + padding
        shelf_height = max(shelf_height, image.height)
    height = y + shelf_height + padding
    # Round the atlas height up to a power of two for clean GPU allocation.
    atlas_height = 1
    while atlas_height < height:
        atlas_height *= 2
    atlas = Image.new("RGBA", (width, atlas_height), (0, 0, 0, 0))
    for name, (px, py) in placed.items():
        atlas.alpha_composite(images[name], (px, py))
    return atlas, placed


def main() -> int:
    home = Path.home()
    data_root = Path(
        os.environ.get("RB_DATA_DIR")
        or Path(os.environ.get("XDG_DATA_HOME", home / ".local/share")) / "recollectbeat"
    )
    default_game = home / "Games/Reflecbeat/contents/data/graphics_rb6"
    default_decoder = REPO.parent / "RecollectBeat/.agents/workfile/scout/ifs-decoder"
    default_out = Path(os.environ.get("RB_SKIN_DIR") or data_root / "skin")

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gmobject", type=Path, default=default_game / "gmobject.ifs")
    parser.add_argument("--gmparts", type=Path, default=default_game / "gmparts.ifs")
    parser.add_argument("--ifs-decoder", type=Path, default=default_decoder)
    parser.add_argument("--out", type=Path, default=default_out)
    parser.add_argument("--atlas-width", type=int, default=1024)
    args = parser.parse_args()

    out = args.out.resolve()
    try:
        out.relative_to(REPO)
    except ValueError:
        pass
    else:
        raise SystemExit(f"refusing to write original art inside the repository: {out}")

    decoder = load_decoder(args.ifs_decoder)
    images: dict[str, Image.Image] = {}
    images.update(decode_ifs(args.gmobject, GM_OBJECT_TEXTURES, decoder))
    images.update(decode_ifs(args.gmparts, GM_PARTS_TEXTURES, decoder))
    apply_colour_key(images)
    apply_additive_key(images)

    missing_roles = {role: name for role, name in ROLES.items() if name not in images}
    roles = {role: name for role, name in ROLES.items() if name in images}

    atlas, placed = pack(images, args.atlas_width)
    out.mkdir(parents=True, exist_ok=True)
    atlas.save(out / "atlas.png")
    manifest = {
        "version": 1,
        "atlas": {"width": atlas.width, "height": atlas.height},
        "sprites": {
            name: {"x": x, "y": y, "w": images[name].width, "h": images[name].height}
            for name, (x, y) in placed.items()
        },
        "roles": roles,
        "source": {
            "gmobject": {"path": str(args.gmobject), "sha256": hashlib.sha256(args.gmobject.read_bytes()).hexdigest()},
            "gmparts": {"path": str(args.gmparts), "sha256": hashlib.sha256(args.gmparts.read_bytes()).hexdigest()},
        },
    }
    (out / "atlas.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")

    print(f"skin: {out}")
    print(f"atlas: {atlas.width}x{atlas.height}, {len(images)} sprites, {len(roles)} roles")
    for role, name in roles.items():
        rect = placed[name]
        print(f"  {role:24s} <- {name:24s} {images[name].width}x{images[name].height} at {rect}")
    if missing_roles:
        print("missing roles:", ", ".join(sorted(missing_roles)), file=sys.stderr)
    print("run the viewer with --skin (scripts/dev.sh picks this directory up automatically)")
    return 0 if not missing_roles else 1


if __name__ == "__main__":
    raise SystemExit(main())
