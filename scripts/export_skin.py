#!/usr/bin/env python3
"""Export the original arcade note/judgement textures into a viewer skin.

The skin is written **outside the repository** (default:
``${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat/viewer-skin``). The repository only contains
this loader; no arcade art is committed.

The IFS decoder is a local RecollectBeat workfile tool
(``RecollectBeat/.agents/workfile/scout/ifs-decoder/ifs_decode.py``). The game data is read
read-only from the installed game.

    python3 -I scripts/export_skin.py
    # or:
    python3 -I scripts/export_skin.py \
        --gmobject ~/Games/Reflecbeat/contents/data/graphics_rb6/gmobject.ifs \
        --gmparts  ~/Games/Reflecbeat/contents/data/graphics_rb6/gmparts.ifs \
        --out      ~/.local/share/recollectbeat/viewer-skin

Output:
    atlas.png    packed RGBA sprites
    atlas.json   sprite rectangles + semantic roles

Texture format: the arcade texturelist entries used here are ``argb8888rev`` (BGRA bytes,
``imgrect``/``uvrect`` in half-pixels), the same layout documented by the IFS decoder report.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
import struct
import sys
from pathlib import Path

from PIL import Image

REPO = Path(__file__).resolve().parents[1]

ROLES = {
    "tap_local": "obj_normal_red",
    "tap_opponent": "obj_normal_blue",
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
    "switch_head_on": "swich_on",
    "switch_head_off": "swich_off_00",
    "switch_body_on": "swich_long_body_on",
    "switch_body_off": "swich_long_body_off",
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
    "long_head_red", "long_head_blue", "long_head_top_red", "long_head_top_blue",
    "long_body_red", "long_body_blue", "long_body_top",
    "long_tail_red", "long_tail_blue", "long_tail_top",
    "swich_on", "swich_off_00", "swich_long_body_on", "swich_long_body_off",
    "top_assist_bg", "top_assist_line",
]
GM_PARTS_TEXTURES = [
    "line_normal_red", "line_normal_blue",
    "line_normal_red_bg", "line_normal_blue_bg",
]


def load_decoder(path: Path):
    sys.path.insert(0, str(path))
    spec = importlib.util.spec_from_file_location("rb_ifs_decode", path / "ifs_decode.py")
    if spec is None or spec.loader is None:
        raise SystemExit(f"cannot load IFS decoder from {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def decode_ifs(path: Path, wanted: list[str], decoder) -> dict[str, Image.Image]:
    if not path.is_file():
        raise SystemExit(f"missing IFS: {path}")
    data = path.read_bytes()
    ifs = decoder.IFS(data)
    texturelist = ifs.read_file("tex/texturelist.xml")
    root = ifs._decode_binxml_bytes(texturelist)
    if root is None or root.name != "texturelist":
        raise SystemExit(f"{path}: texturelist.xml missing or unreadable")

    entries = {}
    for texture in root.children:
        if texture.name != "texture":
            continue
        fmt = texture.attr("format")
        fmt = fmt.decode() if isinstance(fmt, bytes) else fmt
        for image in texture.children:
            if image.name != "image":
                continue
            name = image.attr("name")
            name = name.decode() if isinstance(name, bytes) else name
            if name not in wanted:
                continue

            def rect(child_name):
                child = image.child(child_name)
                value = child.value if child is not None else None
                if not isinstance(value, (bytes, bytearray)) or len(value) < 8:
                    return None
                return struct.unpack(">4H", value[:8])

            imgrect = rect("imgrect")
            uvrect = rect("uvrect")
            if imgrect and uvrect:
                entries[name] = (fmt, imgrect, uvrect)

    images: dict[str, Image.Image] = {}
    for name, (fmt, imgrect, uvrect) in entries.items():
        if fmt != "argb8888rev":
            print(f"skip {name}: unsupported format {fmt}", file=sys.stderr)
            continue
        width = (imgrect[1] - imgrect[0]) // 2
        height = (imgrect[3] - imgrect[2]) // 2
        payload = ifs.read_file("tex/" + name)
        if len(payload) < width * height * 4:
            print(f"skip {name}: short payload {len(payload)} < {width * height * 4}", file=sys.stderr)
            continue
        image = Image.frombytes("RGBA", (width, height), payload[: width * height * 4], "raw", "BGRA")
        x0 = (uvrect[0] - imgrect[0]) // 2
        y0 = (uvrect[2] - imgrect[2]) // 2
        x1 = (uvrect[1] - imgrect[0]) // 2
        y1 = (uvrect[3] - imgrect[2]) // 2
        images[name] = image.crop((x0, y0, x1, y1))
    return images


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
    default_game = home / "Games/Reflecbeat/contents/data/graphics_rb6"
    default_decoder = REPO.parent / "RecollectBeat/.agents/workfile/scout/ifs-decoder"
    default_out = Path(os.environ.get("XDG_DATA_HOME", home / ".local/share")) / "recollectbeat/viewer-skin"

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
