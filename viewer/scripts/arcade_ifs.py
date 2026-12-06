#!/usr/bin/env python3
"""Read-only helpers for the arcade IFS texture archives.

The game data lives outside this repository. This module only decodes textures in memory; the
callers (``export_skin.py`` / ``export_library.py``) decide where the generated PNGs go and refuse
to write inside the repository.
"""

from __future__ import annotations

import importlib.util
import struct
from pathlib import Path

from PIL import Image


def load_decoder(path: Path):
    """Load the local RecollectBeat workfile IFS decoder."""
    sys_path = str(path)
    import sys

    if sys_path not in sys.path:
        sys.path.insert(0, sys_path)
    spec = importlib.util.spec_from_file_location("rb_ifs_decode", path / "ifs_decode.py")
    if spec is None or spec.loader is None:
        raise SystemExit(f"cannot load IFS decoder from {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def decode_ifs(path: Path, wanted: list[str], decoder) -> dict[str, Image.Image]:
    """Decode the named ``argb8888rev`` textures from one IFS archive.

    Returns a mapping of texture name to an RGBA image cropped to the texture's ``uvrect``. Names
    that are missing or use an unsupported format are omitted, matching the original extraction
    tool's behavior.
    """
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
            print(f"skip {name}: unsupported format {fmt}")
            continue
        width = (imgrect[1] - imgrect[0]) // 2
        height = (imgrect[3] - imgrect[2]) // 2
        payload = ifs.read_file("tex/" + name)
        if len(payload) < width * height * 4:
            print(f"skip {name}: short payload {len(payload)} < {width * height * 4}")
            continue
        images[name] = crop_bgra(payload, imgrect, uvrect)
    return images


def crop_bgra(payload, imgrect, uvrect):
    width = (imgrect[1] - imgrect[0]) // 2
    height = (imgrect[3] - imgrect[2]) // 2
    x0 = (uvrect[0] - imgrect[0]) // 2
    y0 = (uvrect[2] - imgrect[2]) // 2
    x1 = (uvrect[1] - imgrect[0]) // 2
    y1 = (uvrect[3] - imgrect[2]) // 2
    if not (0 <= x0 < x1 <= width and 0 <= y0 < y1 <= height):
        raise ValueError(f"uv rectangle {uvrect} outside image {imgrect}")
    image = Image.frombytes("RGBA", (width, height), payload, "raw", "BGRA")
    return image.crop((x0, y0, x1, y1))
