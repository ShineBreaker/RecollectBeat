#!/usr/bin/env python3
"""Extract one version's section from CHANGELOG.md for the release body.

Usage: python3 player/scripts/extract-changelog.py v0.5 [release-body.md]
Exits nonzero when the tag has no section, so the CI fails loudly instead of
publishing an empty release.
"""

import re
import sys


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: extract-changelog.py <tag> [out.md]", file=sys.stderr)
        return 2
    tag = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else "release-body.md"
    text = open("CHANGELOG.md", encoding="utf-8").read()
    pattern = re.compile(
        r"^## \[" + re.escape(tag) + r"\][^\n]*\n(.*?)(?=^## \[|\Z)",
        re.M | re.S,
    )
    match = pattern.search(text)
    if not match:
        print(f"no CHANGELOG.md section for {tag}", file=sys.stderr)
        return 1
    body = match.group(1).strip()
    with open(out, "w", encoding="utf-8") as fh:
        fh.write(body + "\n")
    print(f"extracted {len(body)} chars for {tag} -> {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
