#!/usr/bin/env python3
"""Generate the committed synthetic chart fixture.

This is our own test data, not a chart from the game. It exercises every object kind, both
chart halves, top objects, a reflected object, random lanes and a negative pre-roll start.
Run from the repository root:

    python3 -I tests/make_synthetic_chart.py > tests/fixtures/synthetic.json
"""

import json
import sys

HEADER = 0x46464252  # the community/arcade chart magic
FIELD_WIDTH = 6


def note(
    index: int,
    start: int,
    fly: int,
    side: int,
    kind: int,
    position: int,
    *,
    lolength: int = 0,
    top: int = 0,
    magic: int = 0x10,
    source: int = -1,
    reflect: list[int] | None = None,
) -> dict:
    reflect = reflect or []
    return {
        "starttime": start,
        "flytime": fly,
        "id": index,
        "source": source,
        "numreflectnotes": len(reflect),
        "reflectnotes": reflect,
        "numalsoreflectednotes": 0,
        "side": side,
        "istop": top,
        "type": kind,
        "lolength": lolength,
        "position": position,
        "isset": 0,
        "magicnumber": magic,
        "chainlastid": -1,
        "chainnextid": -1,
        "chainid": 0,
        "chaindeltatime": 0,
    }


notes = [
    note(0, 0, 600, 0, 0, 3, reflect=[1]),
    note(1, 600, 600, 1, 0, 4, magic=0, source=0),
    note(2, 500, 600, 0, 1, 1, lolength=600),
    note(3, 1000, 600, 0, 3, 6),
    note(4, 1500, 600, 0, 4, 2),
    note(5, 800, 600, 0, 0, 0, top=1),
    note(6, 1200, 600, 1, 1, 1, top=1, lolength=300),
    note(7, 2000, 600, 0, 0, -1),
    note(8, 2400, 600, 1, 3, -1),
    note(9, 2800, 600, 1, 0, 5),
    note(10, 3200, 600, 1, 1, 0, lolength=400),
    note(11, -100, 500, 0, 0, 6),
    note(12, 3600, 600, 1, 0, 2),
    note(13, 4000, 600, 0, 3, 0),
    note(14, 4200, 600, 1, 4, 3),
    note(15, 4400, 600, 0, 0, 4),
    note(16, 4500, 600, 1, 0, 2, top=1),
    note(17, 4600, 600, 0, 0, 1),
    note(18, 4800, 600, 1, 0, 6),
    note(19, 4900, 600, 0, 1, 5, lolength=300),
]

sopoints = [
    # Note 4: two switch points, 600 ms and 1200 ms after its head arrival (2100 ms).
    {"noteid": 4, "id": 0, "starttime": 2100, "flytime": 600, "position": 1},
    {"noteid": 4, "id": 1, "starttime": 2700, "flytime": 600, "position": 3},
    # Note 14: head arrival 4800 ms.
    {"noteid": 14, "id": 0, "starttime": 4800, "flytime": 600, "position": 1},
    {"noteid": 14, "id": 1, "starttime": 5400, "flytime": 600, "position": 3},
]

bpmchanges = [
    {"type": 3, "id": 0, "time": 2000, "event": 150.0},
    {"type": 4, "id": 1, "time": 1000, "event": 0.0},
]

chart = {
    "header": HEADER,
    "type": 20,
    "startbpm": 120.0,
    "length": 6000,
    "numnotes": len(notes),
    "numbpmchanges": len(bpmchanges),
    "numgeneratednotes": sum(1 for n in notes if n["magicnumber"] & 0x10),
    "numsopoints": len(sopoints),
    "notes": notes,
    "bpmchanges": bpmchanges,
    "sopoints": sopoints,
}

json.dump(chart, sys.stdout, indent=2, ensure_ascii=False)
sys.stdout.write("\n")
