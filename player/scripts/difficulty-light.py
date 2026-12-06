"""Draw the bundled 56-frame, 46px additive difficulty-orb light (K189)."""
from math import cos, exp, hypot, pi, sin, tau
from pathlib import Path
from random import Random

from PIL import Image


def draw():
    rng = Random(189)
    sparks = [(rng.random(), rng.uniform(-17, 17), rng.uniform(0, tau),
               rng.uniform(0.55, 1.15)) for _ in range(75)]
    sheet = Image.new("RGB", (46 * 8, 46 * 7))
    for frame in range(56):
        t = frame / 56
        points = []
        for phase, spread, wave, strength in sparks:
            travel = (phase + t) % 1
            x = spread * (0.25 + 0.75 * travel) + 3 * sin(travel * tau + wave)
            y = 18 - travel * 39
            points.append((x, y, strength * sin(pi * travel) ** 0.75))
        pixels = []
        for py in range(46):
            for px in range(46):
                x, y = px - 22.5, py - 22.5
                rim = min(1., max(0., 22.5 - hypot(x, y)))
                cloud = exp(-((x - 3 * sin(tau * t)) / 9) ** 2 - ((y - 10) / 11) ** 2)
                arc = exp(-((hypot(x - 9 * cos(tau * t), y - 2) - 15) / 1.1) ** 2)
                light = sum(s * exp(-((x - a)**2 + (y - b)**2) / 1.6)
                            for a, b, s in points if abs(x - a) < 4 and abs(y - b) < 4)
                cool = 0.5 + 0.5 * cos(tau * 2 * t)
                channels = (cloud * 26 + light * 83 + arc * 9,
                            cloud * (44 + cool * 14) + light * 103 + arc * 17,
                            cloud * 74 + light * 132 + arc * 38)
                pixels.append(tuple(min(255, round(v * rim)) for v in channels))
        tile = Image.new("RGB", (46, 46))
        tile.putdata(pixels)
        sheet.paste(tile, (frame % 8 * 46, frame // 8 * 46))
    target = Path(__file__).resolve().parents[1] / "app/src/main/assets/ui/difficulty_light.png"
    sheet.save(target, optimize=True)


if __name__ == "__main__":
    draw()
