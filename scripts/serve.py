#!/usr/bin/env python3
"""Static file server plus a read-only chart directory API for local development.

The repository never contains charts. `--charts` points at a converted corpus outside the repo
(for example the XDG corpus produced by RecollectBeat's `rbtools batch`) and the viewer lists it.
No writes, no directory traversal, loopback only.
"""

from __future__ import annotations

import argparse
import json
import mimetypes
import os
import sys
from http import HTTPStatus
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlparse

MIME = {
    ".wasm": "application/wasm",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".html": "text/html; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".ico": "image/x-icon",
}


class Handler(SimpleHTTPRequestHandler):
    root: Path
    charts: Path | None
    skin: Path | None
    chart_files: list[dict[str, object]]

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(self.root), **kwargs)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def guess_type(self, path):
        suffix = Path(path).suffix.lower()
        if suffix in MIME:
            return MIME[suffix]
        return mimetypes.guess_type(path)[0] or "application/octet-stream"

    def do_GET(self):  # noqa: N802 (http.server API)
        parsed = urlparse(self.path)
        if parsed.path == "/healthz":
            self.send_text("ok\n")
            return
        if parsed.path == "/api/charts":
            self.send_json({"charts": self.chart_files, "root": str(self.charts) if self.charts else None})
            return
        if parsed.path == "/api/chart":
            self.send_chart(parse_qs(parsed.query).get("path", [""])[0])
            return
        if parsed.path.startswith("/skin/"):
            self.send_skin(unquote(parsed.path[len("/skin/"):]))
            return
        super().do_GET()

    def send_chart(self, relative: str):
        if self.charts is None:
            self.send_text("no chart directory configured\n", HTTPStatus.NOT_FOUND)
            return
        try:
            target = (self.charts / relative).resolve()
            target.relative_to(self.charts)
        except (OSError, ValueError):
            self.send_text("invalid chart path\n", HTTPStatus.BAD_REQUEST)
            return
        if not target.is_file() or target.suffix.lower() != ".json":
            self.send_text("chart not found\n", HTTPStatus.NOT_FOUND)
            return
        try:
            data = target.read_bytes()
        except OSError as exc:
            self.send_text(f"cannot read chart: {exc}\n", HTTPStatus.INTERNAL_SERVER_ERROR)
            return
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def send_skin(self, relative: str):
        """Serve only the generated atlas pair from an external skin directory."""
        if self.skin is None:
            self.send_text("no skin directory configured\n", HTTPStatus.NOT_FOUND)
            return
        if relative not in ("atlas.json", "atlas.png"):
            self.send_text("skin file not allowed\n", HTTPStatus.NOT_FOUND)
            return
        try:
            target = (self.skin / relative).resolve()
            target.relative_to(self.skin)
        except (OSError, ValueError):
            self.send_text("invalid skin path\n", HTTPStatus.BAD_REQUEST)
            return
        if not target.is_file():
            self.send_text("skin file not found\n", HTTPStatus.NOT_FOUND)
            return
        try:
            data = target.read_bytes()
        except OSError as exc:
            self.send_text(f"cannot read skin: {exc}\n", HTTPStatus.INTERNAL_SERVER_ERROR)
            return
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", self.guess_type(str(target)))
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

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
        if not path.is_file():
            continue
        try:
            relative = path.relative_to(root).as_posix()
            size = path.stat().st_size
        except OSError:
            continue
        charts.append({"path": relative, "size": size})
    return charts


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default="www", help="static site root (default: www)")
    parser.add_argument("--charts", default=os.environ.get("RB_CHART_DIR"), help="read-only chart directory")
    parser.add_argument("--skin", default=os.environ.get("RB_SKIN_DIR"), help="read-only exported skin directory")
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

    Handler.root = root
    Handler.charts = charts
    Handler.skin = skin
    Handler.chart_files = scan_charts(charts) if charts else []
    if charts:
        print(f"charts: {len(Handler.chart_files)} JSON files under {charts}", file=sys.stderr)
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
