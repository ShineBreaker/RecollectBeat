#!/usr/bin/env python3
"""Export the original arcade music-select / frame UI textures for the web skin.

Like ``export_skin.py`` the output goes **outside the repository** (into the skin directory's
``ui/`` subfolder) and the repository only keeps this loader. The web page decorates its song
select and stage chrome with these PNGs; missing files fall back to plain CSS.

    python3 -I scripts/export_ui.py
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from arcade_ifs import decode_ifs, load_decoder  # noqa: E402

REPO = Path(__file__).resolve().parents[1]

# Music-select chrome (music.ifs) and the in-game frame (gmframe_00.ifs). Button labels such as
# frame_dif_* are baked into the textures, so text-bearing pieces are exported for reference but
# the web UI draws its own text where it needs localisation or dynamic content.
UI_TEXTURES = {
    "music.ifs": [
        # Song cards, one parchment frame per difficulty plus the selection highlight.
        "card_base_b", "card_base_m", "card_base_h", "card_base_wh",
        "card_base_light", "card_base_sdw", "card_select",
        "card_dif_base_b", "card_dif_base_m", "card_dif_base_h", "card_dif_base_wh",
        # Detail panel and its decoration. ``main_dif_title_*`` is the small BASIC/MEDIUM/HARD
        # banner above each orb, ``main_dif_<x>`` the large difficulty name in the top strip and
        # ``main_difas_<x>_NN`` the colored level digits inside the orbs.
        "main_base", "main_decide_bt_base", "main_dif_select",
        "main_dif_base_b", "main_dif_base_m", "main_dif_base_h", "main_dif_base_wh",
        "main_dif_title_b", "main_dif_title_m", "main_dif_title_h", "main_dif_title_wh",
        "main_dif_b", "main_dif_m", "main_dif_h", "main_dif_wh",
        "main_kazari_ball_b", "main_kazari_ball_m", "main_kazari_ball_h", "main_kazari_ball_wh",
        *[f"main_difas_{d}_{n:02d}" for d in "bmh" for n in range(16)],
        *[f"main_difas_wh_{n:02d}" for n in range(16)],
        # Filter / sort chrome.
        "sort_base", "sort_select_base", "info_base", "position_base", "position_point",
        "shibori_bt_select_00", "shibori_bt_select_01", "shibori_bt_select_02",
    ],
    "gmframe_00.ifs": [
        # In-game wooden frame pieces: the top bar carries the round/difficulty slots and the
        # golden gauge, the bottom bar the score area.
        "frame_up", "frame_down",
    ],
    "customize.ifs": [
        # Settings (カスタマイズ) overlay: plain parchment panels, the blue ornate close button,
        # option-card selection frames, checkbox marks and the object-size slider pieces.
        "a_base_bg_00", "a_base_bg_01", "b_base_bg_00",
        "select_close_bt", "c_bt_sel", "c_ar_bt_sel", "icon_sel",
        "b_check_back", "b_check_front", "b_torina_sel",
        "c_object", "c_object_slider", "a_slider", "a_volume_line",
    ],
    "cmn.ifs": [
        # Fallback jacket placeholder shown for songs without cover art.
        "mj_none", "mjs_none",
    ],
}

# The music-select background painting (bg_00.ifs) is a full-screen opaque landscape; it is
# exported as a JPEG because the PNG encode is eight times larger with no visible difference.
BACKGROUND_TEXTURES = {"bg_00.ifs": {"bg_01": "bg_select.jpg"}}


def main() -> int:
    home = Path.home()
    data_root = Path(
        os.environ.get("RB_DATA_DIR")
        or Path(os.environ.get("XDG_DATA_HOME", home / ".local/share")) / "recollectbeat"
    )
    default_game = home / "Games/Reflecbeat/contents/data/graphics_rb6"
    default_decoder = REPO.parent / "RecollectBeat/.agents/workfile/scout/ifs-decoder"
    default_out = Path(os.environ.get("RB_SKIN_DIR") or data_root / "skin") / "ui"

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graphics", type=Path, default=default_game, help="graphics_rb6 directory")
    parser.add_argument("--ifs-decoder", type=Path, default=default_decoder)
    parser.add_argument("--out", type=Path, default=default_out)
    args = parser.parse_args()

    out = args.out.resolve()
    try:
        out.relative_to(REPO)
    except ValueError:
        pass
    else:
        raise SystemExit(f"refusing to write original art inside the repository: {out}")

    decoder = load_decoder(args.ifs_decoder)
    images: dict[str, object] = {}
    missing: list[str] = []
    for archive, wanted in UI_TEXTURES.items():
        images.update(decode_ifs(args.graphics / archive, wanted, decoder))
        missing.extend(name for name in wanted if name not in images)

    out.mkdir(parents=True, exist_ok=True)
    manifest: dict[str, object] = {"version": 1, "sprites": {}}
    sprites: dict[str, object] = {}
    for name, image in sorted(images.items()):
        image.save(out / f"{name}.png")
        sprites[name] = {"w": image.width, "h": image.height, "file": f"{name}.png"}
    for archive, mapping in BACKGROUND_TEXTURES.items():
        decoded = decode_ifs(args.graphics / archive, list(mapping), decoder)
        for texture, filename in mapping.items():
            image = decoded.get(texture)
            if image is None:
                missing.append(texture)
                continue
            image.convert("RGB").save(out / filename, quality=82)
            sprites[filename[: -len(".jpg")]] = {"w": image.width, "h": image.height, "file": filename}
    manifest["sprites"] = sprites
    manifest["source"] = {
        archive: hashlib.sha256((args.graphics / archive).read_bytes()).hexdigest()
        for archive in UI_TEXTURES
        if (args.graphics / archive).is_file()
    }
    (out / "ui.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")

    print(f"ui skin: {out} ({len(images)} sprites)")
    for name in sorted(sprites):
        size = sprites[name]
        print(f"  {name:26s} {size['w']}x{size['h']}")
    if missing:
        print("missing textures:", ", ".join(missing), file=sys.stderr)
    return 0 if not missing else 1


if __name__ == "__main__":
    raise SystemExit(main())
