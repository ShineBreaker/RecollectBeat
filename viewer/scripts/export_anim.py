#!/usr/bin/env python3
"""Animation IR exporter - compile original AFP timelines into the open animation IR.

Writes **outside the repository** into the shared data root:

    <data-root>/anim/<archive-stem>.anim.json        one file per archive
    <data-root>/anim/textures/<archive-stem>/<name>.png   textures referenced by shapes
    <data-root>/anim/manifest.json                   counts, scene list, source fingerprints

The IR is the runtime-independent, animation-faithful serialization of an AFP scene graph
(frames, tags, nested sprites, place/update/remove/do_action records, geo shapes, texture
bindings). It is consumed by the `rbafp` runtime crate, which reproduces the engine semantics
reverse-engineered from libafp-win32.dll with REA (see docs/anim-format.md). Original art and
data never enter git; this script is read-only against the local game install.

    python3 -I viewer/scripts/export_anim.py                     # gameplay regression corpus
    python3 -I viewer/scripts/export_anim.py --all               # discover every AFP archive
    python3 -I viewer/scripts/export_anim.py --archive gmparts   # single archive
    python3 -I viewer/scripts/export_anim.py --no-textures       # structure only
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))
import arcade_afp  # noqa: E402
from arcade_ifs import crop_bgra  # noqa: E402
from config import data_root  # noqa: E402
from ifs_decode import IFS  # noqa: E402

# Archives whose scenes belong to the play experience (play, vs intro, effects, backgrounds).
GAMEPLAY_ARCHIVES = [
    "gmobject",
    "gmparts",
    "gmframe_00",
    "gmframe_01",
    "gmframe_02",
    "gmframe_03",
    "gmframe_04",
    "gmframe_05",
    "gmvs",
    "gmexp_00",
    "gmexp_01",
    "gmexp_effect",
    "gmbg_00",
    "gmbg_01",
    "gmbg_02",
]

DATA_DIR = Path.home() / "Games" / "Reflecbeat" / "contents" / "data" / "graphics_rb6"


def action_ir(payload, strings):
    if len(payload) < 2 or payload[0] != 0xff or payload[1] not in (0, 1):
        raise ValueError("unsupported action header")
    action = {"bytecode_hex": payload.hex()}
    if payload[1]:
        count, = struct.unpack_from("<H", payload, 2)
        offsets = struct.unpack_from(f"<{count}H", payload, 4)
        action["constants"] = [strings[offset] if offset else "" for offset in offsets]
    return action


def load_triggers(triggers, strings):
    actions = []
    for group in triggers:
        entries = bytes.fromhex(group["bytecode_hex"])
        if len(entries) < 8:
            raise ValueError("truncated clip event table")
        first_offset, = struct.unpack_from("<H", entries, 6)
        if first_offset < 8 or first_offset % 8 or first_offset >= len(entries):
            raise ValueError("invalid clip event offset")
        starts = []
        flags = []
        for entry in range(0, first_offset, 8):
            mask, _, offset = struct.unpack_from("<IHH", entries, entry)
            starts.append(entry + offset)
            flags.append(mask)
        for mask, start, end in zip(flags, starts, starts[1:] + [len(entries)]):
            if not first_offset <= start < end <= len(entries):
                raise ValueError("invalid clip action range")
            actions.append({"event_flags": mask, "event_size": end - start,
                            **action_ir(entries[start:end], strings)})
    return actions


def tag_ir(tag, strings, depth=0):
    """Serialize one parsed AFP tag into IR form, recursing into sprites."""
    extra = tag.extra
    node = {
        "kind": tag.kind,
        "tag_id": tag.tag_id,
        "index": extra.get("index"),
    }
    if tag.kind == "shape":
        node["shape_id"] = extra["shape_id"]
        node["reference"] = extra["reference"]
    elif tag.kind == "define_sprite":
        node["sprite_id"] = extra["sprite_id"]
        node["frames"] = extra["frames"]
        node["labels"] = extra["labels"]
        node["tags"] = [tag_ir(t, strings, depth + 1) for t in extra["tags"]]
    elif tag.kind == "place_object":
        for key in (
            "object_id", "depth", "update", "source_tag_id", "label_name", "movie_name",
            "blend", "transform", "matrix_parts", "color_parts", "rotation_origin",
            "projection", "mult_color", "add_color",
            "color_present", "has_transform", "has_color", "has_blend", "has_rotation_origin",
            "unhandled_flags", "basis3d",
        ):
            node[key] = extra.get(key)
        # A new AP2 display object has a zero pivot (libafp 0x10024170).
        # Write it explicitly for readers of the centred v1 authoring format.
        if not node["update"] and node["rotation_origin"] is None:
            node["rotation_origin"] = [0.0, 0.0]
            node["has_rotation_origin"] = True
        if extra.get("triggers"):
            node["triggers"] = load_triggers(extra["triggers"], strings)
    elif tag.kind == "remove_object":
        node["object_id"] = extra["object_id"]
        node["depth"] = extra["depth"]
    elif tag.kind == "do_action":
        node.update(action_ir(bytes.fromhex(extra["bytecode_hex"]), strings))
    elif tag.kind == "place_camera":
        node.update({key: extra[key] for key in ("depth", "position", "focal_length")})
    else:
        raise ValueError(f"unsupported AFP tag {tag.tag_id:#x}")
    if depth > 12:
        raise ValueError("sprite nesting deeper than 12")
    return node


def collect_shapes(node, acc):
    if node["kind"] == "shape":
        acc.add(node["shape_id"])
    for child in node.get("tags") or []:
        collect_shapes(child, acc)


def collect_unhandled(node, acc):
    if node.get("unhandled_flags"):
        acc.add((node["kind"], node["unhandled_flags"]))
    for child in node.get("tags") or []:
        collect_unhandled(child, acc)


def export_geometry(data, regions):
    shape = arcade_afp.parse_geo(data)
    endian = "<" if data[:4] == b"D2EG" else ">"
    render_offset, = struct.unpack_from(endian + "I", data, 48)
    for index, param in enumerate(shape["render_params"]):
        indices_offset, = struct.unpack_from(endian + "I", data, render_offset + 16 * index + 12)
        param["indices"] = struct.unpack_from(endian + f"{param['tri_count']}H", data, indices_offset)
        if param["texture"]:
            points = shape["tex_points"]
            if param["flags"] & 0x40:
                param["local_uv"] = points
            else:
                _, size, _, rect = regions[param["texture"]]
                param["local_uv"] = [
                    [(coord * size[axis] * 2 - rect[axis * 2]) /
                     (rect[axis * 2 + 1] - rect[axis * 2]) for axis, coord in enumerate(point)]
                    for point in points
                ]
    return shape


def export_scene(ifs, name, regions):
    afp = arcade_afp.AFP(ifs, name)
    tags = [tag_ir(t, afp.strings) for t in afp.tags]
    shape_ids = set()
    unhandled = set()
    for t in tags:
        collect_shapes(t, shape_ids)
        collect_unhandled(t, unhandled)

    shapes = {}
    for sid in sorted(shape_ids):
        geo_name = "geo/%s_shape%d" % (afp.exported_name, sid)
        if geo_name not in ifs.files:
            geo_name = "geo/shape%d" % sid
        if geo_name in ifs.files:
            shapes[str(sid)] = export_geometry(ifs.read_file(geo_name), regions)
        else:
            raise ValueError(f"{name}: missing geometry {geo_name}")

    return {
        "name": name,
        "exported_name": afp.exported_name,
        "fps": afp.fps,
        "rect": list(afp.rect),
        "width": afp.rect[1] - afp.rect[0],
        "height": afp.rect[3] - afp.rect[2],
        "background_color": afp.background_color,
        "labels": afp.labels,
        "frames": afp.frames,
        "tags": tags,
        "shapes": shapes,
        "unhandled": sorted(unhandled),
        "imported_tags": {str(k): list(v) for k, v in afp.imported_tags.items()},
        "exported_tags": {str(k): v for k, v in afp.exported_tags.items()},
    }


def texture_regions(ifs):
    if "tex/texturelist.xml" not in ifs.files:
        return {}
    root = ifs._decode_binxml_bytes(ifs.read_file("tex/texturelist.xml"))
    if root is None or root.name != "texturelist":
        raise ValueError("unreadable texture list")
    regions = {}
    for texture in root.children:
        if texture.name != "texture":
            continue
        size = struct.unpack(">2H", texture.child("size").value)
        fmt = texture.attr("format")
        for image in texture.children:
            if image.name == "image":
                name = image.attr("name")
                if isinstance(name, bytes):
                    name = name.decode()
                if Path(name).name != name or name in {"", ".", ".."}:
                    raise ValueError(f"invalid texture name {name!r}")
                imgrect = struct.unpack(">4H", image.child("imgrect").value)
                uvrect = struct.unpack(">4H", image.child("uvrect").value)
                regions[name] = (fmt, size, imgrect, uvrect)
    return regions


def export_textures(sources, regions, names, outdir):
    outdir.mkdir(parents=True, exist_ok=True)
    for name in sorted(names):
        fmt, _, imgrect, uvrect = regions[name]
        if fmt not in ("argb8888rev", b"argb8888rev"):
            raise ValueError(f"unsupported texture format {fmt!r}")
        archive, image_name = sources[name]
        image = crop_bgra(archive.read_file(f"tex/{image_name}"), imgrect, uvrect)
        image.save(outdir / f"{name}.png")


def export_archive(path, locale, staging, no_textures, discovery, partial_textures=False):
    raw = path.read_bytes()
    ifs = IFS(raw)
    names = sorted(n[4:] for n in ifs.files
                   if n.startswith("afp/") and "/" not in n[4:] and n != "afp/afplist.xml")
    if not names:
        if discovery:
            return None
        raise ValueError("archive contains no AFP scenes")
    stem = path.stem
    digest = hashlib.sha256(raw).hexdigest()
    regions = texture_regions(ifs)
    sources = {name: (ifs, name) for name in regions}
    fingerprints = {stem: digest}
    companion = path.with_stem(f"{stem}_{locale}")
    if companion.exists():
        raw = companion.read_bytes()
        localized = IFS(raw)
        fingerprints[companion.stem] = hashlib.sha256(raw).hexdigest()
        for name, region in texture_regions(localized).items():
            if name not in regions:
                regions[name] = region
                sources[name] = (localized, name)
    scenes = []
    for name in names:
        try:
            scenes.append(export_scene(ifs, name, regions))
        except (ValueError, KeyError, IndexError, struct.error) as error:
            raise ValueError(f"{name}: {error}") from error
    textures = {p["texture"] for scene in scenes for shape in scene["shapes"].values()
                for p in shape["render_params"] if p["texture"]}
    if stem == "gmparts" and "damage_eff_red" in textures:
        textures.add("damage_eff_blue")  # Runtime palette replacement at 0x10150750.
    if stem == "matching":
        # 0x1011e6c0 selects one of seven textures independently of the AFP template.
        textures.update(f"match_card_rank_{rank:02d}" for rank in range(7))
        textures.add("match_card_rank_base")
    if stem in {"music", "result"}:
        # K189: The difficulty widget binds these by name after the template loads.
        for family in ("b", "m", "h", "wh"):
            textures.update((f"main_dif_base_{family}", f"main_dif_title_{family}"))
            textures.update(f"main_difas_{family}_{i:02d}" for i in range(16))
    if stem in {f"gmframe_{i:02}" for i in range(6)}:
        # K134: the cabinet attaches these bitmaps to gmframe's named locators.
        textures.update(("frame_round_00", "frame_dif_m", "frame_dif_h", "frame_dif_wh",
                         "player_you_blue", "player_rival_blue", "orb_blue"))
    # K122: these GEO bindings use image-local UVs. The music clear mark
    # constructor loads the matching package's two animated marks (0x101237a0)
    # and selects the static mark by grade (0x10123620). All eight source
    # quads and UVs match. Rank art uses different-sized, program-placed sprites.
    music_marks = ["card_clear_00", *(f"card_clear_03_{n:02}" for n in range(3)),
                   *(f"card_clear_04_{n:02}" for n in range(4))]
    providers = {
        "tutorial": ("gmobject", {n: n for n in ("obj_gold_red", "obj_top_red", "swich_eff")}),
        "result": ("characard_r_00", {"characard_r_000": "characard_r_000"}),
        "music": ("matching", {n: "match_" + n for n in music_marks}),
    }
    shared_images = {}
    if stem in providers:
        provider, shared = providers[stem]
        wanted = (textures - sources.keys()) & shared.keys()
        donor = path.with_stem(provider)
        if wanted and donor.is_file():
            donor_raw = donor.read_bytes()
            donor_ifs = IFS(donor_raw)
            donor_regions = texture_regions(donor_ifs)
            found = {name for name in wanted if shared[name] in donor_regions}
            if found:
                fingerprints[provider] = hashlib.sha256(donor_raw).hexdigest()
                for name in found:
                    image_name = shared[name]
                    sources[name] = (donor_ifs, image_name)
                    regions[name] = donor_regions[image_name]
                    shared_images[name] = f"{provider}/{image_name}"
    missing = textures - sources.keys()
    if missing and not (no_textures or partial_textures):
        raise ValueError(f"unresolved texture bindings: {', '.join(sorted(missing))}")
    count = sum(len(s["unhandled"]) for s in scenes)
    if count:
        raise ValueError(f"{count} unhandled place flags")
    package = {"ir_version": 1, "archive": stem, "source_sha256": digest, "scenes": scenes}
    (staging / f"{stem}.anim.json").write_text(json.dumps(package, ensure_ascii=False, separators=(",", ":")))
    if not no_textures:
        export_textures(sources, regions, textures - missing, staging / "textures" / stem)
    return {"sha256": digest, "sources": fingerprints, "scenes": len(scenes), "names": names,
            "textures_written": 0 if no_textures else len(textures - missing),
            "shared_images": shared_images, "unresolved_textures": sorted(missing), "warnings": []}


def main(argv=None):
    parser = argparse.ArgumentParser()
    selection = parser.add_mutually_exclusive_group()
    selection.add_argument("--archive", action="append", help="restrict to archive stem(s)")
    selection.add_argument("--all", action="store_true", help="read every archive in the graphics directory")
    parser.add_argument("--locale", choices=["ja", "ka"], default="ja")
    images = parser.add_mutually_exclusive_group()
    images.add_argument("--no-textures", action="store_true")
    images.add_argument("--partial-textures", action="store_true",
                        help="write available images and list unresolved texture slots in the manifest")
    parser.add_argument("--data-dir", type=Path, default=DATA_DIR)
    args = parser.parse_args(argv)

    outroot = (data_root() / "anim").resolve()
    if outroot.is_relative_to(Path(__file__).resolve().parents[2]):
        parser.error("animation exports require a data root outside the repository")
    outroot.mkdir(parents=True, exist_ok=True)

    archives = sorted(p.stem for p in args.data_dir.glob("*.ifs")) if args.all else args.archive or GAMEPLAY_ARCHIVES
    if not archives:
        parser.error(f"no IFS archives in {args.data_dir}")
    index = outroot / "manifest.json"
    manifest = json.loads(index.read_bytes()) if index.exists() else {"version": 1, "archives": {}}
    failed = False
    total_scenes = 0
    for stem in archives:
        if Path(stem).name != stem or stem in ("", ".", ".."):
            parser.error(f"invalid archive stem {stem!r}")
        path = args.data_dir / f"{stem}.ifs"
        with TemporaryDirectory(dir=outroot) as scratch:
            staging = Path(scratch)
            try:
                row = export_archive(path, args.locale, staging, args.no_textures, args.all,
                                     args.partial_textures)
            except (OSError, ValueError, KeyError, IndexError, struct.error) as error:
                print(f"{stem}: {error}", file=sys.stderr)
                failed = True
                continue
            if row is None:
                continue
            for entry in sorted(staging.rglob("*.png")):
                dest = outroot / entry.relative_to(staging)
                dest.parent.mkdir(parents=True, exist_ok=True)
                entry.replace(dest)
            package = staging / f"{stem}.anim.json"
            package.replace(outroot / package.name)
            manifest["archives"][stem] = row
            (staging / index.name).write_text(json.dumps(manifest, ensure_ascii=False, indent=1))
            (staging / index.name).replace(index)
            total_scenes += row["scenes"]
            print(f"{stem}: {row['scenes']} scenes, {row['textures_written']} textures")
            if args.partial_textures and row["unresolved_textures"]:
                print(f"{stem}: unresolved texture slots: {', '.join(row['unresolved_textures'])}",
                      file=sys.stderr)
    print(f"total {total_scenes} scenes -> {outroot}")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
