#!/usr/bin/env python3
"""Unified original-asset exporter — the single import pipeline for arcade textures.

Two modes, both writing **outside the repository** (original art never enters git):

Curated (default): every texture the runtime skins can consume, decoded by semantic role into
the shared skin layout the web viewer and the Android player both understand:

    <skin>/
        atlas.png / atlas.json        playfield note/judgement sprite atlas (roles)
        ui/<name>.png                 select/frame/customize/result chrome, flat namespace
        ui/ui.json                    per-sprite size manifest + source-archive fingerprints
        assets-manifest.json          pipeline-level index: categories, counts, fingerprints

Full dump (``--full``): every decodable texture of every graphics archive, one directory per
archive, for reference and reverse engineering. Nothing in the runtime consumes this tree:

    <data-root>/arcade-export/<archive-stem>/<texture>.png
    <data-root>/arcade-export/manifest.json

The two curated exporters ``export_skin.py`` / ``export_ui.py`` forward here; prefer running
this script directly:

    python3 -I viewer/scripts/export_assets.py            # curated
    python3 -I viewer/scripts/export_assets.py --full     # reference dump
    python3 -I viewer/scripts/export_assets.py --all      # both
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from arcade_ifs import decode_ifs, load_decoder  # noqa: E402
from config import data_root, skin_root  # noqa: E402

REPO = Path(__file__).resolve().parents[2]

# ---------------------------------------------------------------------------
# Curated texture table: archive → texture names. This is the single source of truth for what
# the runtime skins cover; the docs table in docs/assets.md is generated from it.
# ---------------------------------------------------------------------------

# Playfield sprites go into the role atlas (same list as the legacy export_skin.py).
GM_OBJECT_TEXTURES = [
    "obj_normal_red", "obj_normal_blue", "obj_gold_red", "obj_gold_blue",
    "obj_top_red", "obj_top_blue",
    "obj_bigbang_small_red", "obj_bigbang_small_blue", "obj_bigbang_big_red", "obj_bigbang_big_blue",
    *[f"eff_bt_{pose:02}" for pose in range(60)],
    "long_head_red", "long_head_blue", "long_head_top_red", "long_head_top_blue",
    "long_head_bg_red", "long_head_bg_blue", "long_head_bg_top",
    "long_body_red", "long_body_blue", "long_body_top",
    "long_tail_red", "long_tail_blue", "long_tail_top",
    "long_tail_bg_red", "long_tail_bg_blue", "long_tail_bg_top",
    "long_tail_switch", "long_tail_bg_switch",
    "eff_chain_red", "eff_chain_blue",
    "eff_douji_normal", "eff_douji_classic", "eff_douji_naname_red", "eff_douji_naname_blue",
    "eff_just_red_00", "eff_just_red_01", "eff_just_red_02",
    "eff_just_blue_00", "eff_just_blue_01", "eff_just_blue_02",
    *[f"ef_jr_{family}_{pose:02}" for family in ("a", "b") for pose in range(31)],
    "eff_loop_31", "eff_loop_32",
    "eff_just_head_red", "eff_just_head_blue",
    "eff_long_tail_red", "eff_long_tail_blue", "eff_long_tail_switch",
    "ef_jc_ring",
    *[f"ef_jc_bigbang_{size}{pose:02d}" for size in ("", "s_") for pose in range(3)],
    "swich_on", "swich_off_00", "swich_off_01", "swich_eff", "swich_eff_on", "swich_eff_off",
    "swich_long_body_on", "swich_long_body_off",
    "top_assist_bg", "top_assist_line",
]

GM_PARTS_TEXTURES = [
    "line_normal_red", "line_normal_blue",
    "line_normal_red_bg", "line_normal_blue_bg",
    "line_top_red", "line_top_blue", "line_top_eff", "line_top_parts",
    "line_top_red_mark_you", "line_top_red_mark_rival",
    "line_top_blue_mark_you", "line_top_blue_mark_rival",
    # HUD digit/label sprites: score, combo, judgement words, gauges.
    "score_you_red", "score_you_blue", "score_rival_red", "score_rival_blue",
    "combo_big_white", "combo_big_yellow", "combo_small_white", "combo_small_yellow",
    "judge_just_00", "judge_just_01", "judge_just_02", "judge_just_03",
    "judge_great", "judge_good", "judge_keep", "judge_miss",
    "cl_gauge", "cl_gauge_base_you", "cl_gauge_base_rival", "cl_gauge_line", "cl_gauge_judge_ar",
    *[f"cl_gauge_judge_{grade}" for grade in ("just", "great", "good", "keep", "miss")],
    *[f"cl_gauge_judge_as_{n:02d}" for n in range(10)],
    *[f"cl_gauge_ar_as_white_{n:02d}" for n in range(10)],
    *[f"cl_gauge_ars_as_white_{n:02d}" for n in range(10)],
    "cl_gauge_ar_per_white",
    "hard_gauge", "hard_gauge_line",
    "jr_gauge_tubu_red", "jr_gauge_tubu_blue",
    "reflesia_gauge_base_you", "reflesia_life_gauge_line",
    "reflesia_life_gauge_you", "reflesia_life_gauge_rival",
    "fullcombo_line_red", "fullcombo_line_blue", "fullcombo_line_green",
    "fullcombo_line_purple", "fullcombo_line_yellow",
    "danger_font", "failed_base_00", "failed_base_01",
    "ready_text_00", "ready_text_01", "ready_text_02", "ready_text_03",
    "ready_text_all_00", "ready_text_all_01",
    # Score/combo digits: 10 per size and colour.
    *[f"score_as_small_red_{n:02d}" for n in range(10)],
    *[f"score_as_small_blue_{n:02d}" for n in range(10)],
    *[f"combo_big_as_white_{n:02d}" for n in range(10)],
    *[f"combo_big_as_yellow_{n:02d}" for n in range(10)],
    *[f"combo_small_as_white_{n:02d}" for n in range(10)],
    *[f"combo_small_as_yellow_{n:02d}" for n in range(10)],
    *[f"life_as_red_{n:02d}" for n in range(10)],
    *[f"life_as_yellow_{n:02d}" for n in range(10)],
    "life_you_red", "life_you_blue", "life_rival_red", "life_rival_blue",
    "player_you_red", "player_you_blue", "player_rival_red", "player_rival_blue",
    "damage_eff_red", "damage_eff_blue",
    "danger_eff_00", "danger_eff_01", "danger_eff_02", "danger_eff_03",
]

# UI chrome sorted by archive. Texture names are the flat ui/ namespace keys.
UI_TEXTURES = {
    "music.ifs": [
        "card_base_b", "card_base_m", "card_base_h", "card_base_wh",
        "card_base_light", "card_base_sdw", "card_select",
        "card_select_eff_00", "card_select_eff_01",
        "card_dif_base_b", "card_dif_base_m", "card_dif_base_h", "card_dif_base_wh",
        "main_base", "main_decide_bt_base", "main_decide_bt_base_sdw", "main_dif_select",
        "main_dif_base_b", "main_dif_base_m", "main_dif_base_h", "main_dif_base_wh",
        "main_dif_title_b", "main_dif_title_m", "main_dif_title_h", "main_dif_title_wh",
        "main_dif_b", "main_dif_m", "main_dif_h", "main_dif_wh",
        "main_kazari_ball_b", "main_kazari_ball_m", "main_kazari_ball_h", "main_kazari_ball_wh",
        "main_mj_base_b", "main_mj_base_m", "main_mj_base_h", "main_mj_base_wh",
        *[f"main_difas_{d}_{n:02d}" for d in "bmh" for n in range(16)],
        *[f"main_difas_wh_{n:02d}" for n in range(16)],
        # Skill-rate digits live next to the level orbs on the detail panel.
        *[f"main_skillas_{s}_{d}_{n:02d}" for s in "ab" for d in "bmh" for n in range(10)],
        *[f"main_skillas_{s}_wh_{n:02d}" for s in "ab" for n in range(10)],
        # Filter / sort / navigation chrome.
        "sort_base", "sort_select_base", "info_base", "position_base", "position_point",
        "shibori_bt_select_00", "shibori_bt_select_01", "shibori_bt_select_02",
        "shibori_bt_as_00", "shibori_bt_as_01", "shibori_bt_as_02", "shibori_bt_as_03",
        "shibori_bt_sdwb", "shibori_bt_sdwc",
        "music_memory_base", "music_memory_stone",
        # BPM digits shown on the detail panel.
        *[f"bpm_as_{n:02d}" for n in range(11)],
    ],
    "gmframe_00.ifs": [
        # In-game wooden frame: top bar (round/difficulty/gauge slots) and bottom score bar.
        "frame_up", "frame_down", "vs_text",
        "frame_dif_b", "frame_dif_m", "frame_dif_h", "frame_dif_wh",
        *[f"frame_round_{n:02d}" for n in range(7)],
        "orb_red", "orb_blue",
    ],
    "customize.ifs": [
        # Settings (カスタマイズ) parchment panels, buttons, checkboxes, sliders.
        "a_base_bg_00", "a_base_bg_01", "b_base_bg_00",
        "select_close_bt", "c_bt_sel", "c_ar_bt_sel", "icon_sel",
        "b_check_back", "b_check_front", "b_torina_sel",
        "a_slider", "a_volume_line", "a_volume_base",
        *[f"a_volume_{n:02d}" for n in range(2)],
        "c_object", "c_object_slider",
        *[f"a_as_{n:02d}" for n in range(10)],
    ],
    "result.ifs": [
        # Result screen chrome: reuse of the select panel pieces plus result-specific art.
        "main_base", "main_decide_bt_base",
        "clear_font_00", "clear_font_01", "clear_font_02", "clear_font_all",
        "failed_font_00", "failed_font_01", "failed_font_02", "failed_font_all",
        "mark_win", "mark_lose", "mark_draw",
        # AR (achievement rate) digits incl. percent/dot/plus and the S/SS variants.
        *[f"card_ar_as_{n:02d}" for n in range(10)],
        "card_ar_as_dot", "card_ar_as_per", "card_ar_as_s_plus",
        *[f"card_ar_as_s{n:02d}" for n in range(10)],
        *[f"card_ar_as_ss_{n:02d}" for n in range(10)],
        "card_ar_as_ss_per",
        # CULSpriteNumber2 uses separate images for score, counters and tenths (K181).
        *[f"result_sc_{n:02d}" for n in range(10)],
        "sc_ti_just_03", "sc_ti_jr_03", "friend_card_waku_00",
        "result_you_red", "result_you_blue", "result_rival_red", "result_rival_blue",
        *[f"result_as_a_{n:02d}" for n in range(10)],
        *[f"result_as_a_s_{n:02d}" for n in range(10)],
        *[f"result_as_{color}{size}_{n:02d}" for color in ("r", "bl") for size in ("", "_s") for n in range(10)],
        "sc_jc_up_r", "sc_jc_up_bl",
        *[f"result_as_b{size}_{n:02d}" for size in ("", "_s") for n in range(10)],
        "result_as_b_10", "result_as_r_10",
        *[f"sc_newrecord_{n:02d}" for n in range(4)],
        *[f"result_rank_l_{n:02d}" for n in range(7)],
        "clear_star",
    ],
    "cmn.ifs": [
        # Shared pieces: jacket placeholders and the touch-feedback ripple.
        "mj_none", "mjs_none",
        *[f"eff_touch_{n:02d}" for n in range(30)],
    ],
}

# Full-screen opaque backgrounds are exported as JPEG: the PNG encode is eight times larger
# with no visible difference on a background layer.
BACKGROUND_TEXTURES = {
    "bg_00.ifs": {"bg_01": "bg_select.jpg"},
    "gmbg_00.ifs": {"gmbg_00": "bg_play.jpg"},
}

# The arcade long-body textures are colour-keyed sprites: decoded pixels carry opaque alpha
# even though the near-black gutters are discarded by the game's sprite material.
COLOUR_KEYED_SPRITES = {
    "long_body_red", "long_body_blue", "long_body_top",
    "swich_long_body_on", "swich_long_body_off",
}

def apply_colour_key(images):
    for name in COLOUR_KEYED_SPRITES & images.keys():
        image = images[name].convert("RGBA")
        pixels = image.load()
        for y in range(image.height):
            for x in range(image.width):
                red, green, blue, alpha = pixels[x, y]
                if max(red, green, blue) <= 4:
                    pixels[x, y] = (red, green, blue, 0)
        images[name] = image


def pack(images, width: int, padding: int = 2):
    names = sorted(images, key=lambda name: (-images[name].height, -images[name].width, name))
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
    atlas_height = 1
    while atlas_height < height:
        atlas_height *= 2
    from PIL import Image

    atlas = Image.new("RGBA", (width, atlas_height), (0, 0, 0, 0))
    for name, (px, py) in placed.items():
        atlas.alpha_composite(images[name], (px, py))
    return atlas, placed


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def export_atlas(graphics: Path, skin: Path, decoder) -> dict:
    """Pack field sprites and the individual layers of both no-miss finishes."""
    images = {}
    images.update(decode_ifs(graphics / "gmobject.ifs", GM_OBJECT_TEXTURES, decoder))
    images.update(decode_ifs(graphics / "gmparts.ifs", GM_PARTS_TEXTURES, decoder))
    effect_archive = graphics / "gmexp_effect.ifs"
    if effect_archive.is_file():
        labels = [f"fullcombo_text_{i:02}" for i in range(7)] + [f"exc_text_{i:02}" for i in range(4)]
        burst = ["fullcombo_eff_red", "eff_line_00", "full_ef_02", "full_ef_b02", "full_ef_b03",
                 "onpu_02", "onpu_04", "onpu_05", "onpu_06"]
        burst.extend(f"ef_tone_{pose:02d}" for pose in range(28))
        images.update(decode_ifs(effect_archive, labels + burst, decoder))
    apply_colour_key(images)

    # The 28 dust poses would push a 1024-wide atlas past an 8192px GPU limit.
    width = 1280 if "ef_tone_00" in images else 1024
    atlas, placed = pack(images, width)
    sprites = {
        name: {"x": px, "y": py, "w": images[name].width, "h": images[name].height}
        for name, (px, py) in sorted(placed.items())
    }
    # Roles are the semantic names the renderer queries (this table is the canonical contract,
    # documented in docs/assets.md); sprite names are the arcade's own. Roles whose texture is
    # absent are dropped so the renderer falls back to primitives instead of dead references.
    roles_all = {
        "tap_local": "obj_normal_red",
        "tap_opponent": "obj_normal_blue",
        "wide_small_local": "obj_bigbang_small_red",
        "wide_small_opponent": "obj_bigbang_small_blue",
        "wide_big_local": "obj_bigbang_big_red",
        "wide_big_opponent": "obj_bigbang_big_blue",
        # Round heads cover the opponent half. Playable slides select the four plate roles above (K162).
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
        "douji_ring": "eff_douji_normal",
        "douji_ring_classic": "eff_douji_classic",
        "douji_ring_diagonal_red": "eff_douji_naname_red",
        "douji_ring_diagonal_blue": "eff_douji_naname_blue",
        "judge_line_local": "line_normal_red",
        "judge_line_opponent": "line_normal_blue",
        "judge_bg_local": "line_normal_red_bg",
        "judge_bg_opponent": "line_normal_blue_bg",
        "collection_ring": "ef_jc_ring",
        **{
            f"collection_wide_{size}_{pose}": f"ef_jc_bigbang_{prefix}{pose:02d}"
            for size, prefix in (("big", ""), ("small", "s_"))
            for pose in range(3)
        },
        "top_assist_bg": "top_assist_bg",
        "top_assist_line": "top_assist_line",
    }
    roles = {role: name for role, name in roles_all.items() if name in images}
    skin.mkdir(parents=True, exist_ok=True)
    atlas.save(skin / "atlas.png")
    manifest = {
        "version": 2,
        "atlas": {"width": atlas.width, "height": atlas.height},
        "roles": roles,
        "sprites": sprites,
        "source": {
            archive: sha256(graphics / archive)
            for archive in ("gmobject.ifs", "gmparts.ifs", "gmexp_effect.ifs")
            if (graphics / archive).is_file()
        },
    }
    (skin / "atlas.json").write_text(json.dumps(manifest, indent=2) + "\n")
    return {"sprites": len(sprites), "roles": len(roles), "file": "atlas.png"}


def export_ui(graphics: Path, skin: Path, decoder) -> dict:
    """Curated chrome textures into the flat ui/ namespace."""
    out = skin / "ui"
    out.mkdir(parents=True, exist_ok=True)
    images: dict[str, object] = {}
    missing: list[str] = []
    archive_of: dict[str, str] = {}
    archives = dict(UI_TEXTURES)
    if (graphics / "result_ja.ifs").is_file():
        archives["result_ja.ifs"] = ["result_base", "result_base_01"]
    if (graphics / "characard_s_00.ifs").is_file():
        archives["characard_s_00.ifs"] = ["characard_s_000", "characard_s_008"]
    for archive, wanted in archives.items():
        decoded = decode_ifs(graphics / archive, wanted, decoder)
        for name, image in decoded.items():
            images.setdefault(name, image)
            archive_of.setdefault(name, archive)
        missing.extend(name for name in wanted if name not in decoded)

    sprites: dict[str, object] = {}
    for name, image in sorted(images.items()):
        image.save(out / f"{name}.png")
        sprites[name] = {"w": image.width, "h": image.height, "file": f"{name}.png",
                         "archive": archive_of.get(name, "")}

    for archive, mapping in BACKGROUND_TEXTURES.items():
        decoded = decode_ifs(graphics / archive, list(mapping), decoder)
        for texture, filename in mapping.items():
            image = decoded.get(texture)
            if image is None:
                missing.append(texture)
                continue
            image.convert("RGB").save(out / filename, quality=82)
            sprites[filename[: -len(".jpg")]] = {
                "w": image.width, "h": image.height, "file": filename, "archive": archive,
            }

    manifest = {
        "version": 2,
        "sprites": sprites,
        "source": {
            archive: sha256(graphics / archive)
            for archive in list(archives) + list(BACKGROUND_TEXTURES)
            if (graphics / archive).is_file()
        },
    }
    (out / "ui.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")
    return {"sprites": len(sprites), "missing": missing, "dir": "ui/"}


def export_full(graphics: Path, dump: Path, decoder) -> dict:
    """Reference dump of every decodable texture per graphics archive."""
    archives = sorted(graphics.glob("*.ifs"))
    manifest: dict[str, object] = {"version": 1, "archives": {}}
    total = 0
    for archive_path in archives:
        stem = archive_path.stem
        out = dump / stem
        out.mkdir(parents=True, exist_ok=True)
        try:
            ifs = decoder.IFS(archive_path.read_bytes())
            tl = ifs._decode_binxml_bytes(ifs.read_file("tex/texturelist.xml"))
        except Exception as exc:  # binxml variants differ per archive; skip undecodable ones
            manifest["archives"][stem] = {"error": str(exc)}
            continue
        names = []
        for tex in tl.children:
            if tex.name != "texture":
                continue
            for img in tex.children:
                if img.name == "image":
                    n = img.attr("name")
                    names.append(n.decode() if isinstance(n, bytes) else n)
        decoded = decode_ifs(archive_path, names, decoder)
        entry = {"textures": 0, "skipped": len(names) - len(decoded),
                 "sha256": sha256(archive_path)}
        for name, image in sorted(decoded.items()):
            image.save(out / f"{name}.png")
            total += 1
        entry["textures"] = len(decoded)
        manifest["archives"][stem] = entry
    dump.mkdir(parents=True, exist_ok=True)
    (dump / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    return {"textures": total, "archives": len(manifest["archives"])}


def main() -> int:
    home = Path.home()
    default_game = home / "Games/Reflecbeat/contents/data/graphics_rb6"
    default_decoder = REPO / ".agents/workfile/scout/ifs-decoder"

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graphics", type=Path, default=default_game, help="graphics_rb6 directory")
    parser.add_argument("--ifs-decoder", type=Path, default=default_decoder)
    parser.add_argument("--skin", type=Path, default=skin_root())
    parser.add_argument("--dump", type=Path, default=data_root() / "arcade-export")
    parser.add_argument("--full", action="store_true", help="reference dump only")
    parser.add_argument("--all", action="store_true", help="curated export plus reference dump")
    args = parser.parse_args()

    skin = args.skin.resolve()
    dump = args.dump.resolve()
    for out in (skin, dump):
        try:
            out.relative_to(REPO)
        except ValueError:
            pass
        else:
            raise SystemExit(f"refusing to write original art inside the repository: {out}")

    decoder = load_decoder(args.ifs_decoder)
    curated = not args.full or args.all
    full = args.full or args.all

    report: dict[str, object] = {"version": 1}
    if curated:
        report["atlas"] = export_atlas(args.graphics, skin, decoder)
        report["ui"] = export_ui(args.graphics, skin, decoder)
        print(f"atlas: {report['atlas']['sprites']} sprites, {report['atlas']['roles']} roles")
        print(f"ui: {report['ui']['sprites']} sprites -> {skin / 'ui'}")
        missing = report["ui"]["missing"]
        if missing:
            print("missing textures:", ", ".join(missing), file=sys.stderr)
    if full:
        report["full"] = export_full(args.graphics, dump, decoder)
        print(f"full dump: {report['full']['textures']} textures "
              f"from {report['full']['archives']} archives -> {dump}")

    if curated:
        (skin / "assets-manifest.json").write_text(json.dumps(report, indent=2) + "\n")
    return 0 if curated and not report.get("ui", {}).get("missing") else 1


if __name__ == "__main__":
    raise SystemExit(main())
