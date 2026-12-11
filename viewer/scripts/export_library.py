#!/usr/bin/env python3
"""Export the arcade song library as self-contained song packages.

The local game carries a static 945-record MusicInfo table inside ``reflecbeat.dll`` (title,
artist, chart stem, per-difficulty levels and jacket ID). The community chart corpus provides the
playable JSON files, and ``data/sound`` provides the original ``.2dx`` audio. This script joins
them into the community-standard package layout:

    fumens/<song title>/
        song.json                 metadata (id/title/artist/levels/chart map)
        cover.png                 original jacket
        audio.ogg                 original song audio, transcoded with ffmpeg
        notes_basic.json
        notes_medium.json
        notes_hard.json
        notes_special.json        only when the chart exists
        notes_white_hard.json

Everything is written **outside the repository** (default:
``${XDG_DATA_HOME:-$HOME/.local/share}/recollectbeat``):

    library.json                 generated index consumed by the viewer
    fumens/<song>/...            the packages
    sfx/<sys_shot_*.ogg>         hit sounds transcoded to OGG

Chart files and covers are hard-linked when possible so the full library does not duplicate the
800 MB chart corpus. Song audio is transcoded from the original ``.2dx`` ADPCM into OGG (about
1.9 GB for the full 666-song library); ``--copy`` materializes chart copies for packaging onto a
different filesystem.

The repository only ships this exporter; no game data or art is committed.

    python3 -I scripts/export_library.py
    # or with explicit paths:
    python3 -I scripts/export_library.py \
        --dll ~/Games/Reflecbeat/contents/modules/reflecbeat.dll \
        --charts ~/.local/share/recollectbeat/charts/MBR-J-A-A-2019121100/community \
        --jackets ~/Games/Reflecbeat/contents/data/graphics_jacket2 \
        --out ~/.local/share/recollectbeat
"""

from __future__ import annotations

import argparse
import concurrent.futures
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from arcade_ifs import decode_ifs, load_decoder  # noqa: E402
from config import chart_root, library_root  # noqa: E402

REPO = Path(__file__).resolve().parents[1]
DATA_VERSION = "MBR:J:A:A:2019121100"

# MusicInfo table in reflecbeat.dll. See RecollectBeat's knowledge ledger K10 and the static table
# dump: base 0x101b4198, 0x3b1 records, stride 0x22c.
TABLE_BASE = 0x101B4198
TABLE_COUNT = 0x3B1
TABLE_STRIDE = 0x22C

DIFFICULTIES = ("b", "m", "h", "s", "w")
DIFFICULTY_NAMES = {
    "b": "BASIC",
    "m": "MEDIUM",
    "h": "HARD",
    "s": "SPECIAL",
    "w": "WHITE HARD",
}
DIFFICULTY_FILES = {
    "b": "notes_basic.json",
    "m": "notes_medium.json",
    "h": "notes_hard.json",
    "s": "notes_special.json",
    "w": "notes_white_hard.json",
}
# Generation and genre names have one source, shared with the Android client.
TAXONOMY = json.loads(
    (Path(__file__).resolve().parents[2] / "player/app/src/main/assets/taxonomy.json")
    .read_text(encoding="utf-8")
)
# Indexed by `version` (0 = unknown): the arcade's own version list.
GENERATION_NAMES: list[str] = TAXONOMY["generations"]
# Indexed by `genre_id`. The genre bits come from static MusicInfo +0x00c (ledger K213); the
# names are inferred from each genre's members, not read from the cabinet.
GENRE_NAMES: list[str] = TAXONOMY["genres"]
CHART_FILE = re.compile(r"^(?P<stem>.+)_(?P<diff>[bmhsw])\.json$", re.IGNORECASE)
# `startbpm` is the third key of a chart, ahead of the note arrays: the head of the file is enough.
CHART_HEAD_BYTES = 8192
START_BPM = re.compile(rb'"startbpm"\s*:\s*(-?\d+(?:\.\d+)?)')
SHOT_FILE = re.compile(r"^sys_shot_(?P<stem>.+)\.sd9$")


class PE:
    """Minimal PE32 reader: VA -> file offset through the section table."""

    def __init__(self, path: Path):
        self.path = path
        self.data = path.read_bytes()
        d = self.data
        if len(d) < 0x40:
            raise SystemExit(f"not a PE file: {path}")
        pe = struct.unpack_from("<I", d, 0x3C)[0]
        if d[pe : pe + 4] != b"PE\0\0":
            raise SystemExit(f"not a PE file: {path}")
        sections = struct.unpack_from("<H", d, pe + 6)[0]
        opt_size = struct.unpack_from("<H", d, pe + 20)[0]
        opt = pe + 24
        magic = struct.unpack_from("<H", d, opt)[0]
        if magic == 0x10B:
            self.image_base = struct.unpack_from("<I", d, opt + 28)[0]
        elif magic == 0x20B:
            self.image_base = struct.unpack_from("<Q", d, opt + 24)[0]
        else:
            raise SystemExit(f"unsupported PE optional header 0x{magic:x}: {path}")
        self.sections = []
        so = opt + opt_size
        for i in range(sections):
            _, vsize, vaddr, rsize, raddr = struct.unpack_from("<8sIIII", d, so + 40 * i)
            self.sections.append((vaddr, vsize, raddr, rsize))

    def offset(self, va: int) -> int:
        rva = va - self.image_base
        for vaddr, vsize, raddr, rsize in self.sections:
            if vaddr <= rva < vaddr + max(vsize, rsize):
                if rva - vaddr < rsize:
                    return raddr + (rva - vaddr)
                break
        raise SystemExit(f"VA 0x{va:08x} is not backed by file data in {self.path}")

    def read(self, va: int, size: int) -> bytes:
        start = self.offset(va)
        return self.data[start : start + size]

    def cstr(self, va: int, size: int) -> bytes:
        raw = self.read(va, size)
        end = raw.find(b"\0")
        return raw[: end if end >= 0 else size]


def decode_cp932(raw: bytes) -> str:
    try:
        return raw.decode("cp932").strip()
    except UnicodeDecodeError:
        return raw.decode("latin1").strip()


def records_from_dll(path: Path) -> list[dict[str, object]]:
    pe = PE(path)
    records: list[dict[str, object]] = []
    for index in range(TABLE_COUNT):
        va = TABLE_BASE + index * TABLE_STRIDE

        def u32(offset: int) -> int:
            return struct.unpack("<I", pe.read(va + offset, 4))[0]

        records.append(
            {
                "index": index,
                "music_id": u32(0x000),
                "id": pe.cstr(va + 0x018, 0x20).decode("latin1"),
                "title": decode_cp932(pe.cstr(va + 0x038, 0x80)),
                "artist": decode_cp932(pe.cstr(va + 0x0B8, 0x80)),
                "difficulty_ids": [
                    pe.cstr(va + 0x140 + 0x20 * k, 0x20).decode("latin1") for k in range(4)
                ],
                "levels": list(pe.read(va + 0x1CC, 4)),
                "skill_coefficients": dict(zip(("b", "m", "h", "w"),
                    struct.unpack("<4i", pe.read(0x102427C0 + index * 16, 16)))),
                "chart_stem": pe.cstr(va + 0x1E5, 0x20).decode("latin1"),
                "audio_stem": pe.cstr(va + 0x205, 0x20).decode("latin1"),
                # +0x00c: exactly one bit set, naming the song's genre (ledger K213).
                "genre_bits": pe.read(va + 0x00C, 1)[0],
            }
        )
    return records


def records_from_json(path: Path) -> list[dict[str, object]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    records = data.get("records") if isinstance(data, dict) else None
    if not isinstance(records, list):
        raise SystemExit(f"{path}: expected a static_music_table.json with a records array")
    # dump_static_music_table.py names the raw fields by offset; line the genre bits up with
    # records_from_dll.
    return [{**record, "genre_bits": record.get("field_0x00c")} for record in records]


def scan_charts(root: Path) -> dict[str, dict[str, str]]:
    """Return stem -> {difficulty suffix: relative path} for the corpus."""
    stems: dict[str, dict[str, str]] = {}
    for path in sorted(root.rglob("*.json")):
        match = CHART_FILE.match(path.name)
        if not match:
            continue
        relative = path.relative_to(root).as_posix()
        stems.setdefault(match.group("stem"), {})[match.group("diff").lower()] = relative
    return stems


def fallback_title(stem: str) -> str:
    tail = stem.split("_", 1)[1] if "_" in stem else stem
    return tail.replace("_", " ").strip() or stem


def find_audio(audio_root: Path, stems: list[str]) -> dict[str, str] | None:
    for stem in dict.fromkeys(stems):
        if not stem:
            continue
        for sub in ("2dx2", "2dx"):
            if (audio_root / sub / f"{stem}.2dx").is_file():
                return {"stem": stem, "path": f"{sub}/{stem}.2dx"}
    return None


def load_type4(path: Path | None) -> set[str]:
    if path is None or not path.is_file():
        return set()
    return {
        line.strip()
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip().endswith(".json")
    }


def read_start_bpm(root: Path, relative: str) -> float | None:
    """`startbpm` of a chart, read from the head of the file only."""
    with (root / relative).open("rb") as chart:
        match = START_BPM.search(chart.read(CHART_HEAD_BYTES))
    return float(match.group(1)) if match else None


def build_songs(
    records: list[dict[str, object]],
    corpus: dict[str, dict[str, str]],
    jacket_dir: Path,
    type4: set[str],
    audio_root: Path,
    charts_root: Path,
) -> list[dict[str, object]]:
    by_stem = {
        str(record.get("chart_stem", "")): record
        for record in records
        if record.get("chart_stem")
    }
    songs: list[dict[str, object]] = []
    for stem, charts in corpus.items():
        record = by_stem.get(stem)
        if record is None:
            music_id = None
            song_id = stem.split("_", 1)[0]
            title = fallback_title(stem)
            artist = ""
            levels = [None] * len(DIFFICULTIES)
            jacket = None
            title_source = "chart_stem"
            version = int(song_id[0]) if song_id[:1].isdigit() else 0
            genre_bits = 0
            audio = find_audio(audio_root, [stem])
        else:
            music_id = int(record.get("music_id", 0))
            song_id = str(record.get("id") or stem.split("_", 1)[0])
            raw_title = str(record.get("title") or "").strip()
            title = raw_title or fallback_title(stem)
            title_source = "music_table" if raw_title else "chart_stem"
            artist = str(record.get("artist") or "").strip()
            raw_levels = list(record.get("levels") or [255, 255, 255, 255])
            levels = [None if int(level) == 0xFF else int(level) for level in raw_levels[:4]]
            levels.insert(3, None)  # SPECIAL has no level in the static table
            levels += [None] * (5 - len(levels))
            jacket_ids = list(record.get("difficulty_ids") or [])
            jacket = next(
                (
                    str(name)
                    for name in ([*jacket_ids[:1], song_id])
                    if name and (jacket_dir / f"{name}.ifs").is_file()
                ),
                None,
            )
            version = int(song_id[0]) if song_id[:1].isdigit() else 0
            genre_bits = int(record.get("genre_bits") or 0)
            audio = find_audio(
                audio_root,
                [str(record.get("audio_stem") or "").strip(), stem, song_id],
            )

        genre_id = genre_bits.bit_length() - 1 if genre_bits else None
        if genre_id is not None and genre_id >= len(GENRE_NAMES):
            genre_id = None
        # One BPM per song, for sorting and filtering: HARD's startbpm, else the first
        # difficulty there is. The difficulties agree for all but two songs of the corpus.
        bpm = read_start_bpm(charts_root, charts.get("h") or next(iter(charts.values())))

        chart_entries = {
            suffix: {
                "path": charts[suffix],
                "level": levels[DIFFICULTIES.index(suffix)],
                "type4": charts[suffix] in type4,
                "skill_coefficient": (record or {}).get("skill_coefficients", {}).get(suffix),
            }
            for suffix in DIFFICULTIES
            if suffix in charts
        }
        songs.append(
            {
                "id": song_id,
                "music_id": music_id,
                "title": title,
                "artist": artist,
                "title_source": title_source,
                "version": version,
                "version_name": (
                    GENERATION_NAMES[version]
                    if 0 < version < len(GENERATION_NAMES)
                    else "unknown"
                ),
                "genre_id": genre_id,
                "genre": GENRE_NAMES[genre_id] if genre_id is not None else None,
                "bpm": bpm,
                "jacket": jacket,
                "audio_source": audio,
                "charts": chart_entries,
            }
        )
    songs.sort(
        key=lambda song: (
            song["music_id"] is None,
            song["music_id"] if song["music_id"] is not None else 0,
            song["id"],
        )
    )
    return songs


def export_jackets(
    songs: list[dict[str, object]],
    jacket_dir: Path,
    out_dir: Path,
    decoder,
    force: bool,
) -> tuple[int, int, list[str]]:
    names = sorted({str(song["jacket"]) for song in songs if song.get("jacket")})
    written = 0
    skipped = 0
    failures: list[str] = []
    for name in names:
        source = jacket_dir / f"{name}.ifs"
        target = out_dir / f"{name}.png"
        if (
            not force
            and target.is_file()
            and target.stat().st_mtime >= source.stat().st_mtime
        ):
            skipped += 1
            continue
        try:
            images = decode_ifs(source, [name], decoder)
        except SystemExit:
            images = {}
        if not images:
            failures.append(name)
            continue
        image = next(iter(images.values()))
        image.save(target, "PNG", optimize=True)
        written += 1
    return written, skipped, failures


def extract_wav(data: bytes) -> bytes:
    """Return the embedded RIFF/WAVE payload from a 2DX/SD9 container."""
    start = data.find(b"RIFF")
    if start < 0:
        raise ValueError("no RIFF payload")
    size = struct.unpack_from("<I", data, start + 4)[0]
    end = start + 8 + size
    if end > len(data):
        raise ValueError("truncated RIFF payload")
    return data[start:end]


def convert_2dx_to_ogg(source: Path, target: Path, ffmpeg: str, force: bool) -> bool:
    if not force and target.is_file() and target.stat().st_mtime >= source.stat().st_mtime:
        return True
    try:
        wav = extract_wav(source.read_bytes())
    except ValueError as exc:
        print(f"skip {source.name}: {exc}", file=sys.stderr)
        return False
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp_wav = None
    tmp_out = target.with_suffix(".tmp.ogg")
    try:
        with tempfile.NamedTemporaryFile(
            dir=target.parent, suffix=".in.wav", delete=False
        ) as handle:
            handle.write(wav)
            tmp_wav = Path(handle.name)
        subprocess.run(
            [
                ffmpeg,
                "-v",
                "error",
                "-y",
                "-i",
                str(tmp_wav),
                "-c:a",
                "libvorbis",
                "-q:a",
                "4",
                str(tmp_out),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
        )
        os.replace(tmp_out, target)
        return True
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f"skip {source.name}: {exc}", file=sys.stderr)
        if tmp_out.exists():
            tmp_out.unlink()
        return False
    finally:
        if tmp_wav is not None and tmp_wav.exists():
            tmp_wav.unlink()


def export_sfx(source_dir: Path, out_dir: Path, ffmpeg: str, force: bool) -> dict[str, object]:
    """Convert sys_shot_*.sd9 into PCM16 WAVs and group them by sound set."""
    out_dir.mkdir(parents=True, exist_ok=True)
    sets: dict[str, dict[str, str]] = {}
    special: dict[str, str] = {}
    converted = 0
    for source in sorted(source_dir.glob("sys_shot_*.sd9")):
        match = SHOT_FILE.match(source.name)
        if not match:
            continue
        stem = match.group("stem")
        target = out_dir / f"{source.stem}.ogg"
        if not convert_2dx_to_ogg(source, target, ffmpeg, force):
            continue
        converted += 1
        name = target.name

        if stem == "electro2just":
            sets.setdefault("electro2", {})["just"] = name
            continue
        kind = None
        for candidate in ("long_on", "long_loop", "long_end", "just", "great", "good", "rival"):
            if stem.endswith("_" + candidate):
                kind = candidate
                base = stem[: -(len(candidate) + 1)]
                break
        if kind is None:
            special[stem] = name
            continue
        if kind == "rival":
            sets.setdefault(base, {})["rival"] = name
        elif base.endswith("_bigbang"):
            special[stem] = name
        else:
            sets.setdefault(base, {})[kind] = name

    sets = {
        name: sounds
        for name, sounds in sorted(sets.items())
        if {"just", "great", "good"} <= sounds.keys()
    }

    # Android contract (docs/assets.md): hit families live in sfx/hit/<family>/ with the
    # grade variants as bare stems; the family directory name is what the picker shows.
    hit_root = out_dir / "hit"
    for name, sounds in sets.items():
        family_dir = hit_root / name
        family_dir.mkdir(parents=True, exist_ok=True)
        for kind, file_name in sounds.items():
            source = out_dir / file_name
            target = family_dir / f"{kind}.ogg"
            if source.is_file() and not target.exists():
                try:
                    os.link(source, target)
                except OSError:
                    shutil.copy2(source, target)

    print(f"sfx: {converted} OGG, {len(sets)} sets")
    return {"sets": sets, "special": special}


# Logical UI key -> original sd9 stem (approximation by filename semantics; docs/assets.md).
UI_SOUND_MAP = {
    "select": "sys_common_cursor",
    "confirm": "sys_common_ok",
    "back": "sys_common_cancel",
    "error": "sys_common_ng",
    "open": "sys_window_open",
    "close": "sys_window_close",
    "decide": "sys_decide_music",
    "countdown": "sys_stage_count",
    "result_in": "sys_vox_resultclear1",
}


def export_ui_sfx(source_dir: Path, out_dir: Path, ffmpeg: str, force: bool) -> dict[str, object]:
    """Convert the original UI/system sd9 sounds: the logical keys land in sfx/ui/,
    everything else in sfx/ref/ so users can rewire overrides by hand (docs/assets.md)."""
    ui_dir = out_dir / "ui"
    ref_dir = out_dir / "ref"
    ui_dir.mkdir(parents=True, exist_ok=True)
    ref_dir.mkdir(parents=True, exist_ok=True)
    mapped: dict[str, str] = {}
    converted = 0
    inverse = {stem: key for key, stem in UI_SOUND_MAP.items()}
    for source in sorted(source_dir.glob("sys_*.sd9")):
        if source.name.startswith("sys_shot_"):
            continue  # hit sounds are handled by export_sfx
        stem = source.stem
        target = ui_dir / f"{inverse[stem]}.ogg" if stem in inverse else ref_dir / f"{stem}.ogg"
        if convert_2dx_to_ogg(source, target, ffmpeg, force):
            converted += 1
            if stem in inverse:
                mapped[inverse[stem]] = stem
    print(f"ui sfx: {converted} OGG ({len(mapped)} logical keys, rest in ref/)")
    return {"mapped": mapped, "converted": converted}


def safe_folder(title: str, song_id: str, used: set[str]) -> str:
    base = title.replace("/", "／").replace("\\", "＼")
    base = re.sub(r'[<>:"|?*\x00-\x1f]', "_", base)
    base = re.sub(r"\s+", " ", base).strip().strip(".")
    if not base:
        base = song_id
    if len(base) > 72:
        base = base[:72].rstrip()
    candidate = base
    suffix = 2
    while candidate.casefold() in used:
        candidate = f"{base} ({song_id})" if suffix == 2 else f"{base} ({song_id}-{suffix})"
        suffix += 1
    used.add(candidate.casefold())
    return candidate


def place(src: Path, dst: Path, copy: bool, counts: dict[str, int]) -> None:
    if dst.exists():
        counts["exists"] += 1
        return
    dst.parent.mkdir(parents=True, exist_ok=True)
    if copy:
        shutil.copy2(src, dst)
        counts["copy"] += 1
        return
    try:
        os.link(src, dst)
        counts["link"] += 1
    except OSError:
        # Hard-linking is impossible across filesystems. Copy instead of symlinking: the dev
        # server resolves symlinks and would have to trust an escape target, which weakens the
        # package whitelist.
        shutil.copy2(src, dst)
        counts["copy"] += 1


def materialize_song(
    song: dict[str, object],
    folder: Path,
    charts_root: Path,
    jacket_cache: Path,
    counts: dict[str, int],
    copy: bool,
) -> tuple[dict[str, str], str | None, Path | None]:
    chart_files: dict[str, str] = {}
    for suffix, chart in song["charts"].items():
        source = charts_root / chart["path"]
        if not source.is_file():
            raise SystemExit(f"chart file missing: {source}")
        name = DIFFICULTY_FILES[suffix]
        place(source, folder / name, copy, counts)
        chart["path"] = f"{folder.name}/{name}"
        chart_files[suffix] = name

    cover_name = None
    if song.get("jacket"):
        source = jacket_cache / f"{song['jacket']}.png"
        if source.is_file():
            place(source, folder / "cover.png", copy, counts)
            cover_name = "cover.png"

    audio_source = None
    source_info = song.get("audio_source")
    if source_info:
        candidate = Path(source_info["root"]) / source_info["path"]
        if candidate.is_file():
            audio_source = candidate

    song["dir"] = folder.name
    song["cover"] = f"{folder.name}/{cover_name}" if cover_name else None
    song["audio"] = None
    return chart_files, cover_name, audio_source


def write_song_manifest(
    song: dict[str, object],
    folder: Path,
    chart_files: dict[str, str],
    cover_name: str | None,
    audio_name: str | None,
) -> None:
    manifest = {
        "format": 1,
        "id": song["id"],
        "title": song["title"],
        "artist": song["artist"],
        "version": song["version"],
        "version_name": song["version_name"],
        "levels": {suffix: song["charts"][suffix]["level"] for suffix in chart_files},
        "type4": {suffix: song["charts"][suffix]["type4"] for suffix in chart_files},
        "skill_coefficients": {key: chart["skill_coefficient"] for key, chart in song["charts"].items()
                              if key in chart_files and (chart.get("skill_coefficient") or 0) > 0},
        "charts": chart_files,
        "cover": cover_name,
        "audio": audio_name,
    }
    # Optional metadata (docs/chart-format.md §2.6): only a package that has it carries it.
    if song.get("genre_id") is not None:
        manifest["genre_id"] = song["genre_id"]
        manifest["genre"] = song["genre"]
    if song.get("bpm") is not None:
        manifest["bpm"] = song["bpm"]
    (folder / "song.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def main() -> int:
    home = Path.home()
    default_game = home / "Games/Reflecbeat"
    default_charts = chart_root()
    default_out = library_root()

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--dll",
        type=Path,
        default=default_game / "contents/modules/reflecbeat.dll",
        help="reflecbeat.dll carrying the static MusicInfo table",
    )
    parser.add_argument(
        "--music-table",
        type=Path,
        help="use an existing static_music_table.json instead of parsing the DLL",
    )
    parser.add_argument("--charts", type=Path, default=default_charts, help="community chart corpus")
    parser.add_argument(
        "--type4-list",
        type=Path,
        help="optional list of type-4 chart paths (default: <charts>/../type4-charts.txt)",
    )
    parser.add_argument(
        "--jackets",
        type=Path,
        default=default_game / "contents/data/graphics_jacket2",
        help="original graphics_jacket2 directory",
    )
    parser.add_argument(
        "--audio",
        type=Path,
        default=default_game / "contents/data/sound",
        help="original sound directory (2dx2/, 2dx/, sys_sd_rb6/)",
    )
    parser.add_argument(
        "--ifs-decoder",
        type=Path,
        default=REPO.parent / ".agents/workfile/scout/ifs-decoder",
        help="local IFS decoder directory",
    )
    parser.add_argument("--out", type=Path, default=default_out, help="output library directory")
    parser.add_argument("--no-jackets", action="store_true", help="skip jacket decoding")
    parser.add_argument("--no-sfx", action="store_true", help="skip hit sound export")
    parser.add_argument("--copy", action="store_true", help="copy charts/audio instead of hard-linking")
    parser.add_argument("--force", action="store_true", help="re-export existing assets")
    parser.add_argument("--ffmpeg", default=shutil.which("ffmpeg"), help="ffmpeg executable")
    parser.add_argument(
        "--audio-jobs",
        type=int,
        default=min(8, os.cpu_count() or 4),
        help="parallel ffmpeg jobs for song audio (default: 8)",
    )
    args = parser.parse_args()

    out = args.out.resolve()
    try:
        out.relative_to(REPO)
    except ValueError:
        pass
    else:
        raise SystemExit(f"refusing to write the library inside the repository: {out}")
    if not args.charts.is_dir():
        raise SystemExit(f"chart corpus not found: {args.charts}")
    if not args.no_jackets and not args.jackets.is_dir():
        raise SystemExit(f"jacket directory not found: {args.jackets}")
    if not args.audio.is_dir():
        raise SystemExit(f"sound directory not found: {args.audio}")

    if args.music_table:
        records = records_from_json(args.music_table)
        table_source = str(args.music_table)
    else:
        if not args.dll.is_file():
            raise SystemExit(f"reflecbeat.dll not found: {args.dll}")
        records = records_from_dll(args.dll)
        table_source = str(args.dll)

    type4_path = args.type4_list or (args.charts.parent / "type4-charts.txt")
    type4 = load_type4(type4_path)
    corpus = scan_charts(args.charts)
    songs = build_songs(records, corpus, args.jackets, type4, args.audio, args.charts)
    out.mkdir(parents=True, exist_ok=True)

    written = skipped = 0
    failures: list[str] = []
    jackets_cache = Path(tempfile.mkdtemp(prefix=".jacket-cache-", dir=out))
    try:
        if not args.no_jackets:
            decoder = load_decoder(args.ifs_decoder)
            written, skipped, failures = export_jackets(
                songs, args.jackets, jackets_cache, decoder, args.force
            )
        else:
            written = skipped = 0
            failures = []

        sfx: dict[str, object] = {"sets": {}, "special": {}}
        if not args.no_sfx:
            if not args.ffmpeg:
                print("ffmpeg not found: skipping hit sounds", file=sys.stderr)
            else:
                sfx = export_sfx(
                    args.audio / "sys_sd_rb6", out / "sfx", args.ffmpeg, args.force
                )
                sfx["ui"] = export_ui_sfx(
                    args.audio / "sys_sd_rb6", out / "sfx", args.ffmpeg, args.force
                )

        fumens_root = out / "fumens"
        fumens_root.mkdir(parents=True, exist_ok=True)
        used: set[str] = set()
        counts = {"link": 0, "symlink": 0, "copy": 0, "exists": 0}
        pending: list[tuple[dict[str, object], Path, dict[str, str], str | None, Path | None]] = []
        for song in songs:
            folder_name = safe_folder(str(song["title"]), str(song["id"]), used)
            folder = fumens_root / folder_name
            folder.mkdir(parents=True, exist_ok=True)
            audio = song.get("audio_source")
            if audio:
                audio["root"] = str(args.audio.resolve())
            chart_files, cover_name, audio_source = materialize_song(
                song, folder, args.charts, jackets_cache, counts, args.copy
            )
            pending.append((song, folder, chart_files, cover_name, audio_source))

        audio_jobs = [
            (song, folder, source)
            for song, folder, _charts, _cover, source in pending
            if source is not None
        ]
        audio_converted = 0
        audio_failed = 0
        if audio_jobs and args.ffmpeg:
            workers = max(1, min(args.audio_jobs, len(audio_jobs)))
            print(f"audio: converting {len(audio_jobs)} songs to OGG with {workers} workers…")
            with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
                futures = {
                    pool.submit(
                        convert_2dx_to_ogg,
                        source,
                        folder / "audio.ogg",
                        args.ffmpeg,
                        args.force,
                    ): (song, folder)
                    for song, folder, source in audio_jobs
                }
                for index, future in enumerate(concurrent.futures.as_completed(futures), 1):
                    song, folder = futures[future]
                    try:
                        ok = future.result()
                    except Exception as exc:  # noqa: BLE001 - one bad file must not stop the export
                        print(f"audio failed: {folder.name}: {exc}", file=sys.stderr)
                        ok = False
                    if ok:
                        song["audio"] = f"{folder.name}/audio.ogg"
                        audio_converted += 1
                    else:
                        audio_failed += 1
                    if index % 50 == 0:
                        print(f"  {index}/{len(audio_jobs)}")
        elif audio_jobs:
            print("ffmpeg not found: songs will have no audio.ogg", file=sys.stderr)

        for song, folder, chart_files, cover_name, _source in pending:
            audio_name = "audio.ogg" if song["audio"] else None
            write_song_manifest(song, folder, chart_files, cover_name, audio_name)
            song.pop("audio_source", None)

        library = {
            "schema": 2,
            "data_version": DATA_VERSION,
            "generated_at_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "source": {
                "music_table": table_source,
                "charts": str(args.charts.resolve()),
                "jackets": str(args.jackets.resolve()),
                "audio": str(args.audio.resolve()),
                "type4_list": str(type4_path.resolve()) if type4_path.is_file() else None,
            },
            "fumens": "fumens",
            "songs": songs,
            "sfx": sfx,
        }
        (out / "library.json").write_text(
            json.dumps(library, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
        )

        titled = sum(1 for song in songs if song["title_source"] == "music_table")
        with_jacket = sum(1 for song in songs if song["cover"])
        with_audio = sum(1 for song in songs if song["audio"])
        print(f"library: {out / 'library.json'}")
        print(
            f"songs: {len(songs)} · titled {titled} · fallback {len(songs) - titled} · "
            f"covers {with_jacket} · audio {with_audio}"
        )
        print(
            f"charts: {sum(len(song['charts']) for song in songs)} files · "
            f"type4 {sum(1 for song in songs for chart in song['charts'].values() if chart['type4'])}"
        )
        print(
            "placement: "
            + ", ".join(f"{key} {value}" for key, value in counts.items() if value)
        )
        if not args.no_jackets:
            print(f"jacket export: {written} written, {skipped} up to date, {len(failures)} failed")
            if failures:
                print("failed jackets:", ", ".join(failures[:20]), file=sys.stderr)
        if audio_jobs:
            print(f"audio export: {audio_converted} OGG, {audio_failed} failed")
        print(f"packages: {fumens_root}")
        print("run scripts/dev.sh; it picks this directory up automatically")
        return 0
    finally:
        shutil.rmtree(jackets_cache, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
