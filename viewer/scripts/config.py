"""Shared paths for external RecollectBeat data."""

from __future__ import annotations

import os
from pathlib import Path

DEFAULT_CHART_VERSION = "MBR-J-A-A-2019121100"


def env_path(name: str, default: Path | None = None) -> Path | None:
    value = os.environ.get(name)
    if value:
        return Path(value).expanduser()
    return default


def env_value(name: str, default: str | None = None) -> str | None:
    return os.environ.get(name, default)


def data_root() -> Path:
    base = env_path("XDG_DATA_HOME", Path.home() / ".local" / "share")
    assert base is not None
    root = env_path("RB_DATA_DIR", base / "recollectbeat")
    assert root is not None
    return root


def chart_root() -> Path:
    version = env_value("RB_CHART_VERSION", DEFAULT_CHART_VERSION)
    default = data_root() / "charts" / version.replace(":", "-") / "community"
    return env_path("RB_CHART_DIR", default) or default


def skin_root() -> Path:
    default = data_root() / "skin"
    return env_path("RB_SKIN_DIR", default) or default


def library_root() -> Path:
    default = data_root()
    return env_path("RB_LIBRARY_DIR", default) or default


def fumens_root(library: Path | None = None) -> Path:
    default = (library or library_root()) / "fumens"
    return env_path("RB_FUMENS_DIR", default) or default


def sfx_root(library: Path | None = None) -> Path:
    default = (library or library_root()) / "sfx"
    return env_path("RB_SFX_DIR", default) or default


def library_manifest(library: Path | None = None) -> Path:
    default = (library or library_root()) / "library.json"
    return env_path("RB_LIBRARY_MANIFEST", default) or default


def animation_files(library: Path) -> tuple[list[str], dict[str, Path]]:
    """External files bound by the gameplay and song selection renderers."""
    root = (env_path("RB_ANIM_DIR") or library / "anim").resolve()
    archives = []
    files = {}
    for archive in ("gmbg_00", "gmbg_01", "gmbg_02", "gmobject", "gmexp_00", "gmexp_01",
                    "gmexp_effect", "gmparts", "music", *(f"gmframe_{i:02}" for i in range(6))):
        scene = root / f"{archive}.anim.json"
        if not scene.is_file() or not scene.resolve().is_relative_to(root):
            continue
        archives.append(archive)
        files[scene.name] = scene
        for image in (root / "textures" / archive).glob("*.png"):
            if image.is_file() and image.resolve().is_relative_to(root):
                files[image.relative_to(root).as_posix()] = image
    return archives, files
