#!/usr/bin/env python3
"""Static file server plus a read-only song-package API for local development.

The repository never contains charts, audio or art. ``--library`` points at a directory produced
by ``scripts/export_library.py``:

    library.json                 generated index
    fumens/<song>/song.json      package metadata
    fumens/<song>/cover.png      jacket
    fumens/<song>/audio.ogg      song audio
    fumens/<song>/notes_*.json   charts
    sfx/*.ogg                    hit sounds

``--charts`` is the flat community corpus and remains useful for arbitrary chart paths and the
arcade fixtures. No writes, no directory traversal, loopback only.
"""

from __future__ import annotations

import argparse
import json
import mimetypes
import sys
from http import HTTPStatus
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlparse

sys.path.insert(0, str(Path(__file__).resolve().parent))
from config import (  # noqa: E402
    animation_files,
    chart_root,
    env_path,
    fumens_root,
    library_manifest,
    library_root,
    sfx_root,
    skin_root,
)

MIME = {
    ".wasm": "application/wasm",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".html": "text/html; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".ogg": "audio/ogg",
    ".ico": "image/x-icon",
}

CACHE_ASSET = 86400


class Handler(SimpleHTTPRequestHandler):
    root: Path
    charts: Path | None
    skin: Path | None
    library: Path | None
    fumens: Path | None
    sfx_dir: Path | None
    library_data: dict[str, object] | None
    cover_names: frozenset[str]
    audio_names: frozenset[str]
    jacket_names: frozenset[str]
    sfx_files: frozenset[str]
    chart_files: list[dict[str, object]]
    ui_sprites: frozenset[str]

    def __init__(self, *args, **kwargs):
        self._cache_seconds = 0
        super().__init__(*args, directory=str(self.root), **kwargs)

    def end_headers(self):
        if self._cache_seconds:
            self.send_header("Cache-Control", f"public, max-age={self._cache_seconds}")
        else:
            self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def guess_type(self, path):
        suffix = Path(path).suffix.lower()
        if suffix in MIME:
            return MIME[suffix]
        return mimetypes.guess_type(path)[0] or "application/octet-stream"

    def do_GET(self):  # noqa: N802 (http.server API)
        self._cache_seconds = 0
        parsed = urlparse(self.path)
        if parsed.path == "/healthz":
            self.send_text("ok\n")
            return
        if parsed.path == "/api/charts":
            self.send_json({"charts": self.chart_files, "root": str(self.charts) if self.charts else None})
            return
        if parsed.path == "/api/library":
            if self.library_data is None:
                self.send_text("no library configured\n", HTTPStatus.NOT_FOUND)
                return
            self.send_json(
                {
                    **self.library_data,
                    "fumens_root": str(self.fumens) if self.fumens else None,
                    "charts_root": str(self.charts) if self.charts else None,
                }
            )
            return
        if parsed.path == "/api/chart":
            self.send_chart(parse_qs(parsed.query).get("path", [""])[0])
            return
        if parsed.path.startswith("/library/cover/"):
            self.send_cover(unquote(parsed.path[len("/library/cover/"):]))
            return
        if parsed.path.startswith("/library/audio/"):
            self.send_audio(unquote(parsed.path[len("/library/audio/"):]))
            return
        if parsed.path.startswith("/library/sfx/"):
            self.send_sfx(unquote(parsed.path[len("/library/sfx/"):]))
            return
        if parsed.path.startswith("/library/jacket/"):
            self.send_jacket(unquote(parsed.path[len("/library/jacket/"):]))
            return
        if parsed.path == "/anim/index.json":
            self.send_json({"archives": self.animation_archives})
            return
        if parsed.path.startswith("/anim/"):
            target = self.animations.get(unquote(parsed.path[len("/anim/"):]))
            if target is None:
                self.send_text("unknown animation asset", HTTPStatus.NOT_FOUND)
            else:
                self.send_file(target, self.guess_type(str(target)), CACHE_ASSET)
            return
        if parsed.path.startswith("/skin/"):
            self.send_skin(unquote(parsed.path[len("/skin/"):]))
            return
        super().do_GET()

    def resolve_chart(self, relative: str) -> Path | None:
        for root in (self.fumens, self.charts):
            if root is None:
                continue
            try:
                target = (root / relative).resolve()
                target.relative_to(root)
            except (OSError, ValueError):
                continue
            if target.is_file() and target.suffix.lower() == ".json":
                return target
        return None

    def send_chart(self, relative: str):
        target = self.resolve_chart(relative)
        if target is None:
            self.send_text("chart not found\n", HTTPStatus.NOT_FOUND)
            return
        self.send_file(target, "application/json; charset=utf-8")

    def send_cover(self, folder: str):
        if (
            self.fumens is None
            or not safe_package_file(folder)
            or folder not in self.cover_names
        ):
            self.send_text("cover not found\n", HTTPStatus.NOT_FOUND)
            return
        self.send_file(self.fumens / folder / "cover.png", "image/png", CACHE_ASSET)

    def send_audio(self, filename: str):
        if not filename.endswith(".ogg"):
            self.send_text("audio not found\n", HTTPStatus.NOT_FOUND)
            return
        folder = filename[: -len(".ogg")]
        if (
            self.fumens is None
            or not safe_package_file(folder)
            or folder not in self.audio_names
        ):
            self.send_text("audio not found\n", HTTPStatus.NOT_FOUND)
            return
        self.send_file(self.fumens / folder / "audio.ogg", "audio/ogg", CACHE_ASSET)

    def send_sfx(self, filename: str):
        if (
            self.sfx_dir is None
            or not safe_package_file(filename)
            or filename not in self.sfx_files
        ):
            self.send_text("sfx not found\n", HTTPStatus.NOT_FOUND)
            return
        self.send_file(self.sfx_dir / filename, "audio/ogg", CACHE_ASSET)

    def send_jacket(self, filename: str):
        """Legacy endpoint for the old flat skin/library layout."""
        if self.library is None:
            self.send_text("no library configured\n", HTTPStatus.NOT_FOUND)
            return
        if not filename.endswith(".png"):
            self.send_text("jacket not found\n", HTTPStatus.NOT_FOUND)
            return
        name = filename[: -len(".png")]
        if name not in self.jacket_names:
            self.send_text("jacket not found\n", HTTPStatus.NOT_FOUND)
            return
        try:
            target = (self.library / "jackets" / filename).resolve()
            target.relative_to(self.library)
        except (OSError, ValueError):
            self.send_text("invalid jacket path\n", HTTPStatus.BAD_REQUEST)
            return
        self.send_file(target, "image/png", CACHE_ASSET)

    def send_skin(self, relative: str):
        """Serve only the generated atlas pair from an external skin directory."""
        if self.skin is None:
            self.send_text("no skin directory configured\n", HTTPStatus.NOT_FOUND)
            return
        if relative in ("atlas.json", "atlas.png"):
            allowed = True
            target = self.skin / relative
        elif relative == "ui/ui.json":
            allowed = True
            target = self.skin / relative
        elif relative.startswith("ui/"):
            # UI chrome images are whitelisted by the exported manifest's file names; arbitrary
            # files under ui/ stay unreachable.
            allowed = relative[len("ui/"):] in self.ui_sprites
            target = self.skin / relative
        else:
            allowed = False
            target = self.skin / relative
        if not allowed:
            self.send_text("skin file not allowed\n", HTTPStatus.NOT_FOUND)
            return
        try:
            target = target.resolve()
            target.relative_to(self.skin)
        except (OSError, ValueError):
            self.send_text("invalid skin path\n", HTTPStatus.BAD_REQUEST)
            return
        self.send_file(target, self.guess_type(str(target)), CACHE_ASSET)

    def send_file(self, target: Path, content_type: str, cache_seconds: int = 0):
        if not target.is_file():
            self.send_text("file not found\n", HTTPStatus.NOT_FOUND)
            return
        try:
            data = target.read_bytes()
        except OSError as exc:
            self.send_text(f"cannot read file: {exc}\n", HTTPStatus.INTERNAL_SERVER_ERROR)
            return

        # <audio> seeking needs byte ranges; without them Chrome falls back to 0 when the OGG is
        # longer than the buffered prefix, which would reset the authoritative audio clock.
        self._cache_seconds = cache_seconds
        range_header = self.headers.get("Range")
        start = 0
        end = len(data) - 1
        status = HTTPStatus.OK
        if range_header and range_header.startswith("bytes="):
            spec = range_header[len("bytes="):].split(",", 1)[0].strip()
            first, _, last = spec.partition("-")
            try:
                if first:
                    start = int(first)
                    end = int(last) if last else end
                else:
                    length = int(last)
                    start = max(0, len(data) - length)
                start = max(0, min(start, len(data) - 1))
                end = max(start, min(end, len(data) - 1))
                status = HTTPStatus.PARTIAL_CONTENT
            except ValueError:
                self.send_text("invalid range\n", HTTPStatus.REQUESTED_RANGE_NOT_SATISFIABLE)
                return
        payload = data[start : end + 1]
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        self.send_header("Accept-Ranges", "bytes")
        if status == HTTPStatus.PARTIAL_CONTENT:
            self.send_header("Content-Range", f"bytes {start}-{end}/{len(data)}")
        self.end_headers()
        self.wfile.write(payload)

    def send_text(self, text: str, status: HTTPStatus = HTTPStatus.OK):
        data = text.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def send_json(self, value):
        data = json.dumps(value, ensure_ascii=False).encode("utf-8")
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def scan_charts(root: Path) -> list[dict[str, object]]:
    charts: list[dict[str, object]] = []
    for path in sorted(root.rglob("*.json")):
        if not path.is_file() or path.name in ("song.json", "library.json"):
            continue
        try:
            relative = path.relative_to(root).as_posix()
            size = path.stat().st_size
        except OSError:
            continue
        charts.append({"path": relative, "size": size})
    return charts


PACKAGE_CHART_FILES = {
    "b": "notes_basic.json",
    "m": "notes_medium.json",
    "h": "notes_hard.json",
    "s": "notes_special.json",
    "w": "notes_white_hard.json",
}


def safe_package_file(value: object) -> bool:
    return (
        isinstance(value, str)
        and bool(value)
        and value not in (".", "..")
        and "/" not in value
        and "\\" not in value
        and "\x00" not in value
    )


def scan_packages(root: Path, sfx_dir: Path | None) -> dict[str, object]:
    """Build the viewer index from `fumens/*/song.json` when library.json is absent.

    This is the fallback for hand-made or copied song packages: the package tree is authoritative,
    and a generated library.json is only a fast index plus the SFX manifest.
    """
    songs: list[dict[str, object]] = []
    for folder in sorted(root.iterdir()):
        if not folder.is_dir():
            continue
        manifest_path = folder / "song.json"
        if not manifest_path.is_file():
            continue
        try:
            data = json.loads(manifest_path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            print(f"skip {manifest_path}: {exc}", file=sys.stderr)
            continue
        if not isinstance(data, dict):
            continue
        levels = data.get("levels") if isinstance(data.get("levels"), dict) else {}
        type4 = data.get("type4") if isinstance(data.get("type4"), dict) else {}
        chart_map = data.get("charts") if isinstance(data.get("charts"), dict) else {}
        charts: dict[str, object] = {}
        for diff, filename in chart_map.items():
            if diff not in PACKAGE_CHART_FILES or filename != PACKAGE_CHART_FILES[diff]:
                continue
            if (folder / filename).is_file():
                charts[diff] = {
                    "path": f"{folder.name}/{filename}",
                    "level": levels.get(diff),
                    "type4": bool(type4.get(diff)),
                }
        cover = data.get("cover")
        audio = data.get("audio")
        song_id = data.get("id") if isinstance(data.get("id"), str) else None
        title = data.get("title") if isinstance(data.get("title"), str) else None
        artist = data.get("artist") if isinstance(data.get("artist"), str) else ""
        version_name = (
            data.get("version_name") if isinstance(data.get("version_name"), str) else "unknown"
        )
        version = data.get("version") if isinstance(data.get("version"), int) else 0
        songs.append(
            {
                "id": song_id or folder.name,
                "dir": folder.name,
                "music_id": None,
                "title": title or folder.name,
                "artist": artist,
                "title_source": "music_table" if title else "chart_stem",
                "version": version,
                "version_name": version_name,
                "jacket": None,
                "cover": f"{folder.name}/{cover}"
                if safe_package_file(cover) and (folder / cover).is_file()
                else None,
                "audio": f"{folder.name}/{audio}"
                if safe_package_file(audio) and (folder / audio).is_file()
                else None,
                "charts": charts,
            }
        )

    sfx: dict[str, object] = {"sets": {}, "special": {}}
    if sfx_dir is not None:
        for set_name in (
            "clap",
            "default1",
            "electro2",
            "hockey",
            "japan",
            "jinglebell",
            "legacy1",
            "legacy2",
            "legacy3",
            "legacy4",
            "legacy5",
            "pawapuro",
            "tabletennis",
            "tennis",
        ):
            sounds: dict[str, str] = {}
            for key in ("just", "great", "good", "long_on", "long_loop", "long_end", "rival"):
                name = (
                    f"sys_shot_{set_name}just.ogg"
                    if set_name == "electro2" and key == "just"
                    else f"sys_shot_{set_name}_{key}.ogg"
                )
                if (sfx_dir / name).is_file():
                    sounds[key] = name
            if {"just", "great", "good"} <= sounds.keys():
                sfx["sets"][set_name] = sounds
        special_names = {
            "sys_shot_damage.ogg": "damage",
            "sys_shot_default1_bigbang.ogg": "default1_bigbang",
        }
        for filename, key in special_names.items():
            if (sfx_dir / filename).is_file():
                sfx["special"][key] = filename
        if sfx["sets"]:
            print(f"scanned sfx: {len(sfx['sets'])} sets under {sfx_dir}", file=sys.stderr)

    return {
        "schema": 2,
        "data_version": "scanned",
        "fumens": "fumens",
        "songs": songs,
        "sfx": sfx,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default="www", help="static site root (default: www)")
    default_charts = chart_root()
    default_skin = skin_root()
    default_library = library_root()
    default_manifest = env_path("RB_LIBRARY_MANIFEST")
    default_fumens = env_path("RB_FUMENS_DIR")
    default_sfx = env_path("RB_SFX_DIR")
    parser.add_argument("--charts", default=str(default_charts), help="flat chart corpus")
    parser.add_argument("--skin", default=str(default_skin), help="exported skin directory")
    parser.add_argument(
        "--library", default=str(default_library), help="canonical RecollectBeat data root"
    )
    parser.add_argument(
        "--manifest",
        default=str(default_manifest) if default_manifest else None,
        help="library manifest path",
    )
    parser.add_argument(
        "--fumens",
        default=str(default_fumens) if default_fumens else None,
        help="song package root",
    )
    parser.add_argument(
        "--sfx",
        default=str(default_sfx) if default_sfx else None,
        help="hit sound directory",
    )
    parser.add_argument("--port", type=int, default=8787)
    args = parser.parse_args()

    root = Path(args.root).resolve()
    if not (root / "index.html").is_file():
        print(f"no index.html under {root}", file=sys.stderr)
        return 2

    charts = Path(args.charts).resolve() if args.charts else None
    if charts is not None and not charts.is_dir():
        print(f"chart directory does not exist: {charts}", file=sys.stderr)
        return 2
    skin = Path(args.skin).resolve() if args.skin else None
    if skin is not None and not skin.is_dir():
        print(f"skin directory does not exist: {skin}", file=sys.stderr)
        return 2

    library = Path(args.library).resolve() if args.library else None
    manifest = Path(args.manifest).resolve() if args.manifest else None
    fumens = Path(args.fumens).resolve() if args.fumens else None
    if args.fumens is None and library is not None:
        candidate = fumens_root(library)
        if candidate.is_dir():
            fumens = candidate
    sfx_dir = Path(args.sfx).resolve() if args.sfx else None
    if args.sfx is None and library is not None:
        candidate = sfx_root(library)
        if candidate.is_dir():
            sfx_dir = candidate
    library_data = None
    songs: list[object] = []
    if args.manifest is None and library is not None:
        manifest = library_manifest(library)
    if manifest is not None and manifest.is_file():
        try:
            library_data = json.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            print(f"cannot read library manifest: {exc}", file=sys.stderr)
            return 2
        loaded = library_data.get("songs") if isinstance(library_data, dict) else None
        if not isinstance(loaded, list):
            print(f"invalid library manifest: {manifest}", file=sys.stderr)
            return 2
        songs = loaded
    elif manifest is not None:
        print(f"library manifest not found: {manifest}", file=sys.stderr)

    if not songs and fumens is not None and fumens.is_dir():
        library_data = scan_packages(fumens, sfx_dir)
        songs = library_data["songs"]
        print(f"scanned {len(songs)} packages from {fumens}", file=sys.stderr)

    cover_names = frozenset(
        str(song["dir"]) for song in songs if isinstance(song, dict) and song.get("cover")
    )
    audio_names = frozenset(
        str(song["dir"]) for song in songs if isinstance(song, dict) and song.get("audio")
    )
    jacket_names = frozenset(
        str(song["jacket"])
        for song in songs
        if isinstance(song, dict) and song.get("jacket")
    )
    sfx_files: frozenset[str] = frozenset()
    sfx = library_data.get("sfx") if isinstance(library_data, dict) else None
    if isinstance(sfx, dict):
        for sounds in (sfx.get("sets") or {}).values():
            if isinstance(sounds, dict):
                sfx_files = sfx_files | frozenset(str(name) for name in sounds.values())
        sfx_files = sfx_files | frozenset(
            str(name) for name in (sfx.get("special") or {}).values()
        )
    if songs:
        print(
            f"library: {len(songs)} songs, {len(cover_names)} covers, "
            f"{len(audio_names)} audio, {len(sfx_files)} sfx",
            file=sys.stderr,
        )

    ui_sprites: frozenset[str] = frozenset()
    ui_manifest = skin / "ui" / "ui.json" if skin is not None else None
    if ui_manifest is not None and ui_manifest.is_file():
        try:
            ui_data = json.loads(ui_manifest.read_text(encoding="utf-8"))
            sprites = ui_data.get("sprites") if isinstance(ui_data, dict) else None
            if isinstance(sprites, dict):
                ui_sprites = frozenset(
                    str(entry.get("file")) if isinstance(entry, dict) and entry.get("file") else f"{name}.png"
                    for name, entry in sprites.items()
                )
        except (OSError, ValueError) as exc:
            print(f"cannot read ui manifest: {exc}", file=sys.stderr)

    Handler.animation_archives, Handler.animations = animation_files(library or library_root())
    Handler.root = root
    Handler.charts = charts
    Handler.skin = skin
    Handler.library = library
    Handler.fumens = fumens
    Handler.sfx_dir = sfx_dir
    Handler.library_data = library_data
    Handler.cover_names = cover_names
    Handler.audio_names = audio_names
    Handler.jacket_names = jacket_names
    Handler.sfx_files = sfx_files
    Handler.ui_sprites = ui_sprites
    Handler.chart_files = scan_charts(fumens) if fumens else (scan_charts(charts) if charts else [])
    if charts:
        print(f"charts: {len(Handler.chart_files)} JSON files", file=sys.stderr)
    if fumens:
        print(f"fumens: {fumens}", file=sys.stderr)
    if skin:
        print(f"skin: {skin}", file=sys.stderr)

    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    host, port = server.server_address[:2]
    print(f"viewer: http://{host}:{port}/", file=sys.stderr)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
