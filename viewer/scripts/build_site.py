#!/usr/bin/env python3
"""Assemble a Cloudflare Pages site from the viewer assets and the external library.

The repository never contains charts, audio or art. This script hard-links them from the
canonical data root into a directory that ``wrangler pages deploy`` can upload:

    site/index.html, main.js, style.css, pkg/   static viewer
    site/api/library.json                       sanitized library index
    site/api/charts.json                        empty community corpus
    site/fumens/<song>/...                      chart packages (hard links)
    site/sfx/*.ogg                              hit sounds
    site/skin/*                                 exported atlas and UI chrome
    site/_headers, site/_worker.js              Pages cache policy and URL mapping

Ordering mirrors ``serve.py``: the Worker maps the dev-server API onto these files, so the
frontend does not need to know whether it runs locally or on Pages.

Hard links are used when source and output share a filesystem, otherwise files are copied.
The output directory is not deleted, so songs removed from the library keep their previously
published files (matching the dev server's stable-URL behaviour).
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DEPLOY = REPO / "viewer" / "deploy"


def env_path(name: str, default: Path | None = None) -> Path | None:
    value = os.environ.get(name)
    if value:
        return Path(value).expanduser()
    return default


def data_root() -> Path:
    base = env_path("XDG_DATA_HOME", Path.home() / ".local" / "share")
    assert base is not None
    return env_path("RB_DATA_DIR", base / "recollectbeat")  # type: ignore[return-value]


def default_out() -> Path:
    """Keep the output next to the data root so the hard links stay on one filesystem."""
    return data_root() / ".pages" / "site"


class Linker:
    def __init__(self) -> None:
        self.linked = 0
        self.copied = 0
        self.skipped = 0
        self.bytes = 0

    def file(self, src: Path, dst: Path) -> None:
        dst.parent.mkdir(parents=True, exist_ok=True)
        try:
            if dst.exists() and os.path.samefile(src, dst):
                self.skipped += 1
                self.bytes += src.stat().st_size
                return
        except OSError:
            pass
        if dst.exists() or dst.is_symlink():
            dst.unlink()
        try:
            os.link(src, dst)
            self.linked += 1
        except OSError:
            shutil.copy2(src, dst)
            self.copied += 1
        self.bytes += src.stat().st_size

    def tree(self, src: Path, dst: Path, *, skip: tuple[str, ...] = ()) -> None:
        if not src.is_dir():
            return
        for path in sorted(src.rglob("*")):
            if path.is_dir():
                continue
            rel = path.relative_to(src)
            if any(part in skip for part in rel.parts):
                continue
            self.file(path, dst / rel)


def write_json(path: Path, payload: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(payload, ensure_ascii=False, separators=(",", ":"))
    path.write_text(text + "\n", encoding="utf-8")


def sanitize_library(raw: dict) -> dict:
    """Drop absolute local paths before the index is published."""
    clean = dict(raw)
    clean.pop("source", None)
    return clean


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", default=None)
    parser.add_argument("--www", default=str(REPO / "viewer" / "www"))
    parser.add_argument("--library", default=None, help="library root (default RB_LIBRARY_DIR)")
    parser.add_argument("--fumens", default=None)
    parser.add_argument("--sfx", default=None)
    parser.add_argument("--skin", default=None)
    parser.add_argument("--jackets", default=None)
    parser.add_argument("--charts", default=None, help="optional community corpus root")
    parser.add_argument(
        "--skeleton",
        action="store_true",
        help="publish the viewer only; does not read the external library (for deploy checks)",
    )
    args = parser.parse_args()

    if args.out:
        out = Path(args.out).resolve()
    elif args.skeleton:
        out = REPO / "viewer" / "dist" / "site"
    else:
        out = default_out()
    www = Path(args.www).resolve()
    library = Path(args.library).expanduser().resolve() if args.library else env_path(
        "RB_LIBRARY_DIR", data_root()
    )
    assert library is not None
    fumens = Path(args.fumens).expanduser().resolve() if args.fumens else env_path(
        "RB_FUMENS_DIR", library / "fumens"
    )
    sfx = Path(args.sfx).expanduser().resolve() if args.sfx else env_path(
        "RB_SFX_DIR", library / "sfx"
    )
    skin = Path(args.skin).expanduser().resolve() if args.skin else env_path(
        "RB_SKIN_DIR", data_root() / "skin"
    )
    jackets = Path(args.jackets).expanduser().resolve() if args.jackets else library / "jackets"
    charts = Path(args.charts).expanduser().resolve() if args.charts else None

    missing = [p for p in (www / "index.html", www / "main.js", www / "style.css") if not p.is_file()]
    if missing:
        print(f"viewer assets missing: {', '.join(str(p) for p in missing)}", file=sys.stderr)
        return 1
    wasm = www / "pkg" / "rbviewer_bg.wasm"
    if not wasm.is_file():
        print("viewer/www/pkg/rbviewer_bg.wasm missing; run viewer/scripts/build.sh first", file=sys.stderr)
        return 1
    linker = Linker()
    out.mkdir(parents=True, exist_ok=True)
    linker.tree(www, out)
    for name in ("_headers", "_worker.js"):
        source = DEPLOY / name
        if not source.is_file():
            print(f"deploy template missing: {source}", file=sys.stderr)
            return 1
        linker.file(source, out / name)

    if args.skeleton:
        if (out / "fumens").is_dir():
            print(
                "refusing to write a skeleton over an existing full site; pass a fresh --out",
                file=sys.stderr,
            )
            return 1
        write_json(
            out / "api" / "library.json",
            {"songs": [], "sfx": {"sets": {}, "special": {}}},
        )
        write_json(out / "api" / "charts.json", {"charts": [], "root": None})
        print(f"skeleton site: {out} files={linker.linked + linker.copied}")
        return 0

    index_path = library / "library.json"
    if not index_path.is_file():
        print(f"library index missing: {index_path}", file=sys.stderr)
        return 1
    if not fumens.is_dir():
        print(f"fumens directory missing: {fumens}", file=sys.stderr)
        return 1

    library_raw = json.loads(index_path.read_text(encoding="utf-8"))
    write_json(out / "api" / "library.json", sanitize_library(library_raw))
    chart_list: list[dict] = []
    if charts and charts.is_dir():
        for path in sorted(charts.rglob("*.json")):
            chart_list.append({"path": str(path.relative_to(charts))})
    write_json(out / "api" / "charts.json", {"charts": chart_list, "root": None})

    linker.tree(fumens, out / "fumens")
    linker.tree(sfx, out / "sfx")
    if skin is not None and skin.is_dir():
        linker.tree(skin, out / "skin")
    else:
        print(f"warning: skin directory not found at {skin}, publishing without atlas", file=sys.stderr)
    if jackets.is_dir():
        linker.tree(jackets, out / "jackets")
    if charts and charts.is_dir():
        linker.tree(charts, out / "charts")

    songs = library_raw.get("songs") or []
    print(
        f"site: {out}\n"
        f"  songs={len(songs)} charts={len(chart_list)} "
        f"files={linker.linked + linker.copied + linker.skipped} "
        f"(hard-linked={linker.linked} copied={linker.copied} skipped={linker.skipped})\n"
        f"  size={linker.bytes / (1 << 30):.2f} GiB"
    )
    if linker.copied:
        print(
            "  note: copied files are duplicated, not shared; keep the data root on the same "
            "filesystem as the output directory to avoid this.",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
