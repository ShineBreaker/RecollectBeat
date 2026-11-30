"""Shared paths for external RecollectBeat data."""

from __future__ import annotations

import os
from pathlib import Path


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
