#!/usr/bin/env python3
"""Compatibility wrapper: the unified exporter is ``export_assets.py``.

This forwards to the curated pipeline so existing muscle memory keeps working.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from export_assets import main  # noqa: E402

if __name__ == "__main__":
    raise SystemExit(main())
