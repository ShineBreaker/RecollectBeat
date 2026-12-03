# Regenerate the bundled UI serif subsets (run with: guix shell python python-fonttools --
# python3 player/scripts/subset-font.py). Source: system Sarasa Fixed Slab SC nerd-font ttf.
# Exact JIS X 0208 glyph extraction via Python's cp932 codec: decode every valid two-byte
# sequence in the JIS X 0208 plane (rows 1-94). cp932 maps them to the exact unicode points
# used in Japanese text — no block-range waste.
import sys
from fontTools.subset import Subsetter, Options, load_font, save_font

def jis_x0208_unicodes():
    chars = set()
    for hi in range(0x81, 0xA0):      # cp932 lead bytes covering JIS X 0208 rows
        for lo in list(range(0x40, 0x7F)) + list(range(0x80, 0xFD)):
            try:
                chars.update(ord(c) for c in bytes([hi, lo]).decode('cp932'))
            except (UnicodeDecodeError, ValueError):
                continue
    return chars

BASE = set()
for a, b in [(0x0020, 0x007E), (0x00A0, 0x00FF), (0x2010, 0x203B), (0xFF00, 0xFFEF),
             (0x2160, 0x217F), (0x2605, 0x266F)]:
    BASE.update(range(a, b + 1))

UNICODES = sorted(BASE | jis_x0208_unicodes())
print('codepoints:', len(UNICODES))

def subset(src, dst):
    opts = Options()
    opts.name_IDs = ['*']
    opts.glyph_names = False
    opts.notdef_outline = True
    opts.drop_tables += ['GSUB']
    font = load_font(src, opts)
    ss = Subsetter(opts)
    ss.populate(unicodes=UNICODES)
    ss.subset(font)
    save_font(font, dst, opts)
    print('subset ->', dst)

subset('/run/current-system/profile/share/fonts/truetype/sarasa-fixed-slab-sc-regular-nerd-font.ttf',
       '/home/brokenshine/Projects/games/RecollectBeat/player/app/src/main/res/font/game_serif.ttf')
subset('/run/current-system/profile/share/fonts/truetype/sarasa-fixed-slab-sc-bold-nerd-font.ttf',
       '/home/brokenshine/Projects/games/RecollectBeat/player/app/src/main/res/font/game_serif_bold.ttf')
