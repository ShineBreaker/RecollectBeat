//! Built-in HUD bitmap font and shape atlas shared by the native behind-notes widgets.
//!
//! The glyphs are authored as pixel bitmaps, upsampled 2x and softened with one box blur so a
//! linear-filtered sample stays readable at phone sizes. The same atlas also carries a small
//! disc used for rounded bar ends and circular markers, so rounded gauges need no second system
//! and no extra texture binding. Everything lives in the reserved HUD texture slot
//! [`TEXTURE_ID`]; nothing else in the renderer may use that id.

/// Reserved behind-notes texture id that binds the built-in font atlas.
pub(super) const TEXTURE_ID: u32 = u32::MAX;

/// Atlas width. `device.rs` uploads `width * 4` bytes per row, so the width must keep that a
/// multiple of wgpu's 256-byte row alignment.
const WIDTH: u32 = 256;

/// Latin cell geometry in atlas pixels: a 5x7 glyph upsampled 2x (10x14) plus one pixel of padding.
const ASCII_CELL: [u32; 2] = [12, 16];
const ASCII_INK: [u32; 2] = [10, 14];
const ASCII_PAD: [u32; 2] = [1, 1];
const ASCII_COLS: u32 = 16;
const ASCII_ROWS: u32 = 3;
const ASCII_TOP: u32 = 0;

/// CJK cell geometry: a 12x12 glyph upsampled 2x (24x24) plus one pixel of padding.
const CJK_CELL: [u32; 2] = [26, 26];
const CJK_INK: [u32; 2] = [24, 24];
const CJK_PAD: [u32; 2] = [1, 1];
const CJK_COLS: u32 = 8;
const CJK_ROWS: u32 = 2;
const CJK_TOP: u32 = ASCII_CELL[1] * ASCII_ROWS;

/// CJK glyphs read visually larger than a Latin cap height at the same nominal size, so they are
/// drawn a little taller than the surrounding uppercase run.
const CJK_SCALE: f32 = 1.3;

/// Disc used for rounded corners and circular markers.
const DISC_SIZE: u32 = 32;
const DISC_TOP: u32 = CJK_TOP + CJK_CELL[1] * CJK_ROWS;

pub(super) const ATLAS_SIZE: [u32; 2] = [WIDTH, DISC_TOP + DISC_SIZE];

/// Drawable Latin characters in atlas order. Space stays in the table so advances stay uniform.
const ORDER: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ.:-+%/=·";

const GLYPHS: [&str; 44] = [
    // 0-9
    "01110|10001|10011|10101|11001|10001|01110",
    "00100|01100|00100|00100|00100|00100|01110",
    "01110|10001|00001|00010|00100|01000|11111",
    "11110|00001|00001|01110|00001|00001|11110",
    "00010|00110|01010|10010|11111|00010|00010",
    "11111|10000|11110|00001|00001|10001|01110",
    "00110|01000|10000|11110|10001|10001|01110",
    "11111|00001|00010|00100|01000|01000|01000",
    "01110|10001|10001|01110|10001|10001|01110",
    "01110|10001|10001|01111|00001|00010|01100",
    // A-Z
    "01110|10001|10001|11111|10001|10001|10001",
    "11110|10001|10001|11110|10001|10001|11110",
    "01110|10001|10000|10000|10000|10001|01110",
    "11110|10001|10001|10001|10001|10001|11110",
    "11111|10000|10000|11110|10000|10000|11111",
    "11111|10000|10000|11110|10000|10000|10000",
    "01110|10001|10000|10111|10001|10001|01111",
    "10001|10001|10001|11111|10001|10001|10001",
    "01110|00100|00100|00100|00100|00100|01110",
    "00111|00010|00010|00010|00010|10010|01100",
    "10001|10010|10100|11000|10100|10010|10001",
    "10000|10000|10000|10000|10000|10000|11111",
    "10001|11011|10101|10101|10001|10001|10001",
    "10001|11001|10101|10011|10001|10001|10001",
    "01110|10001|10001|10001|10001|10001|01110",
    "11110|10001|10001|11110|10000|10000|10000",
    "01110|10001|10001|10001|10101|10010|01101",
    "11110|10001|10001|11110|10100|10010|10001",
    "01111|10000|10000|01110|00001|00001|11110",
    "11111|00100|00100|00100|00100|00100|00100",
    "10001|10001|10001|10001|10001|10001|01110",
    "10001|10001|10001|10001|10001|01010|00100",
    "10001|10001|10001|10101|10101|11011|10001",
    "10001|10001|01010|00100|01010|10001|10001",
    "10001|10001|01010|00100|00100|00100|00100",
    "11111|00001|00010|00100|01000|10000|11111",
    // . : - + % / = ·
    "00000|00000|00000|00000|00000|01100|01100",
    "00000|01100|01100|00000|01100|01100|00000",
    "00000|00000|00000|11111|00000|00000|00000",
    "00000|00100|00100|11111|00100|00100|00000",
    "11001|11010|00010|00100|01000|01011|10011",
    "00001|00010|00010|00100|01000|01000|10000",
    "00000|00000|11111|00000|11111|00000|00000",
    "00000|00000|00000|01100|00000|00000|00000",
];

/// 中日文标签用到的汉字与假名，顺序与 `CJK_ORDER` 一一对应。
const CJK_ORDER: &str = "早晚对手偏差平均遅相ずれ";

const CJK_GLYPHS: [&str; 12] = [
    // 早
    "001111111100|001000000100|001111111100|001000000100|001111111100|000001100000|\
     000001100000|011111111110|000001100000|000001100000|000001100000|000001100000",
    // 晚
    "000001100000|111101111100|100101000100|111101000100|100101111100|111100000000|\
     000001001000|000001001000|000010001000|000010001000|000100001000|000100001100",
    // 对
    "000000000100|011100000100|000100000100|001000111110|001000000100|001000000100|\
     010100011100|010100000100|100010000100|100010000100|000000000100|000000011100",
    // 手
    "000111111000|000000001000|001111111100|000000001000|011111111110|000001100000|\
     000001100000|000001100000|000001100000|000001100000|000001100000|000011000000",
    // 偏
    "001000000000|001000111110|111110000100|001000011110|001000000000|001001111110|\
     001001010010|001001111110|001001010010|001001111110|001001010010|001001010110",
    // 差
    "000100001000|000010010000|001111111100|000001100000|000111111000|000001100000|\
     011111111110|000010000000|000011111000|000101101000|001001111000|010001001000",
    // 平
    "001111111100|000100001000|000010010000|000000000000|011111111110|000001100000|\
     000001100000|000001100000|000001100000|000001100000|000001100000|000001100000",
    // 均
    "001000000000|001000111110|111110000010|001000000010|001000000010|001000110010|\
     111110010010|001000010010|001000010010|001000010010|001000110010|001000000110",
    // 遅
    "000100111110|000100000100|010100011110|010100000000|010100111110|010100101010|\
     010100111110|010100101010|010100111110|010100101010|011000100110|000111111111",
    // 相
    "000100000000|000100111110|111110100010|000100100010|001110111110|010110100010|\
     010110100010|100110111110|000100100010|000100100010|000100111110|000100100010",
    // ず
    "000000000000|000000011000|000000100100|001111111111|000010000000|000111110000|\
     001100000000|000100000000|000100000000|000010001000|000011110000|000000000000",
    // れ
    "000000000000|000100001000|000100010100|000100101000|000111001100|001100010100|\
     000100010100|000100010100|000100010100|000100010000|000100010000|000000000000",
];

/// One character cell: atlas texture coordinates plus metrics relative to the requested ink
/// height, so callers never need to know which grid the glyph came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Glyph {
    pub uv: [f32; 4],
    /// Quad width per unit of requested ink height.
    pub width: f32,
    /// Quad height per unit of requested ink height.
    pub height: f32,
    /// Pen advance per unit of requested ink height.
    pub advance: f32,
    /// True for space and out-of-table characters: the pen advances, nothing is drawn.
    pub blank: bool,
}

fn cell_uv(column: u32, row: u32, cell: [u32; 2], top: u32) -> [f32; 4] {
    let [w, h] = ATLAS_SIZE;
    let x0 = column * cell[0];
    let y0 = top + row * cell[1];
    [
        x0 as f32 / w as f32,
        y0 as f32 / h as f32,
        (x0 + cell[0]) as f32 / w as f32,
        (y0 + cell[1]) as f32 / h as f32,
    ]
}

fn latin_glyph(slot: u32) -> Glyph {
    let quad = ASCII_CELL[0] as f32 / ASCII_INK[1] as f32;
    let tall = ASCII_CELL[1] as f32 / ASCII_INK[1] as f32;
    Glyph {
        uv: cell_uv(slot % ASCII_COLS, slot / ASCII_COLS, ASCII_CELL, ASCII_TOP),
        width: quad,
        height: tall,
        advance: quad,
        blank: false,
    }
}

fn cjk_glyph(slot: u32) -> Glyph {
    let quad = CJK_SCALE * CJK_CELL[0] as f32 / CJK_INK[1] as f32;
    Glyph {
        uv: cell_uv(slot % CJK_COLS, slot / CJK_COLS, CJK_CELL, CJK_TOP),
        width: quad,
        height: quad,
        advance: quad,
        blank: false,
    }
}

/// Maps one character to its atlas cell. Unknown characters map to a blank glyph so callers can
/// still advance the pen without allocating a fallback string.
pub(super) fn glyph(ch: char) -> Glyph {
    // 注意：`str::find` 返回字节偏移，汉字是 3 字节，必须按字符下标取格子。
    if let Some(index) = CJK_ORDER.chars().position(|slot| slot == ch) {
        return cjk_glyph(index as u32);
    }
    let upper = ch.to_ascii_uppercase();
    if let Some(index) = ORDER.find(upper) {
        return latin_glyph(index as u32);
    }
    // 空白：均匀前进但不出图，与旧实现保持一致的字宽。
    let mut blank = latin_glyph(0);
    blank.blank = true;
    blank
}

/// Texture coordinates of the whole disc. Callers crop a quadrant for each rounded corner.
pub(super) fn disc_uv() -> [f32; 4] {
    let [w, h] = ATLAS_SIZE;
    [
        0.0,
        DISC_TOP as f32 / h as f32,
        DISC_SIZE as f32 / w as f32,
        (DISC_TOP + DISC_SIZE) as f32 / h as f32,
    ]
}

/// Rasterizes the whole atlas as RGBA8 (white ink, alpha coverage).
pub(super) fn build_atlas() -> Vec<u8> {
    let [w, h] = ATLAS_SIZE;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for (slot, source) in GLYPHS.iter().enumerate() {
        let col = slot as u32 % ASCII_COLS;
        let row = slot as u32 / ASCII_COLS;
        stamp(
            &mut pixels,
            w,
            source,
            5,
            [
                col * ASCII_CELL[0] + ASCII_PAD[0],
                ASCII_TOP + row * ASCII_CELL[1] + ASCII_PAD[1],
            ],
        );
    }
    for (slot, source) in CJK_GLYPHS.iter().enumerate() {
        let col = slot as u32 % CJK_COLS;
        let row = slot as u32 / CJK_COLS;
        stamp(
            &mut pixels,
            w,
            source,
            12,
            [
                col * CJK_CELL[0] + CJK_PAD[0],
                CJK_TOP + row * CJK_CELL[1] + CJK_PAD[1],
            ],
        );
    }
    stamp_disc(&mut pixels, w);
    soften(
        &mut pixels,
        w,
        ASCII_COLS,
        ASCII_ROWS,
        ASCII_CELL,
        ASCII_TOP,
    );
    soften(&mut pixels, w, CJK_COLS, CJK_ROWS, CJK_CELL, CJK_TOP);
    pixels
}

/// Blits one `|`-separated bitmap into the atlas at 2x, one source pixel per 2x2 atlas block.
fn stamp(pixels: &mut [u8], w: u32, source: &str, row_width: usize, origin: [u32; 2]) {
    for (gy, line) in source.split('|').enumerate() {
        for (gx, value) in line.bytes().enumerate() {
            if value != b'1' || gx >= row_width {
                continue;
            }
            for sy in 0..2u32 {
                for sx in 0..2u32 {
                    let x = origin[0] + gx as u32 * 2 + sx;
                    let y = origin[1] + gy as u32 * 2 + sy;
                    let offset = ((y * w + x) * 4) as usize;
                    if offset + 4 <= pixels.len() {
                        pixels[offset..offset + 4].copy_from_slice(&[255, 255, 255, 255]);
                    }
                }
            }
        }
    }
}

/// Analytic anti-aliased disc: one pixel of coverage ramp keeps rounded bar ends smooth at any
/// drawn size.
fn stamp_disc(pixels: &mut [u8], w: u32) {
    let radius = DISC_SIZE as f32 * 0.5 - 0.5;
    let center = DISC_SIZE as f32 * 0.5;
    for y in 0..DISC_SIZE {
        for x in 0..DISC_SIZE {
            let distance =
                ((x as f32 + 0.5 - center).powi(2) + (y as f32 + 0.5 - center).powi(2)).sqrt();
            let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let offset = (((DISC_TOP + y) * w + x) * 4) as usize;
            let alpha = (coverage * 255.0).round() as u8;
            pixels[offset..offset + 4].copy_from_slice(&[255, 255, 255, alpha]);
        }
    }
}

/// One alpha-only 3x3 box blur inside each cell: keeps glyph edges from aliasing when the quad is
/// sampled larger than the atlas while leaving neighbouring glyphs untouched.
fn soften(pixels: &mut [u8], w: u32, cols: u32, rows: u32, cell: [u32; 2], top: u32) {
    let source: Vec<u8> = pixels.iter().skip(3).step_by(4).copied().collect();
    for col in 0..cols {
        for row in 0..rows {
            let x0 = col * cell[0];
            let y0 = top + row * cell[1];
            for y in y0..y0 + cell[1] {
                for x in x0..x0 + cell[0] {
                    let mut sum = 0u32;
                    let mut count = 0u32;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let sx = x as i32 + dx;
                            let sy = y as i32 + dy;
                            if sx < x0 as i32 || sy < y0 as i32 {
                                continue;
                            }
                            if sx >= (x0 + cell[0]) as i32 || sy >= (y0 + cell[1]) as i32 {
                                continue;
                            }
                            sum += u32::from(source[(sy as u32 * w + sx as u32) as usize]);
                            count += 1;
                        }
                    }
                    let alpha = (sum / count.max(1)) as u8;
                    let offset = ((y * w + x) * 4) as usize;
                    pixels[offset..offset + 4].copy_from_slice(&[255, 255, 255, alpha]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(source: &str) -> Vec<&str> {
        source.split('|').collect()
    }

    #[test]
    fn every_table_glyph_matches_its_authored_grid() {
        assert_eq!(GLYPHS.len(), ORDER.chars().count());
        for (index, source) in GLYPHS.iter().enumerate() {
            let lines = rows(source);
            assert_eq!(lines.len(), 7, "glyph {index} row count");
            for row in lines {
                assert_eq!(row.len(), 5, "glyph {index} row width");
                assert!(row.bytes().all(|b| b == b'0' || b == b'1'));
            }
        }
        assert_eq!(CJK_GLYPHS.len(), CJK_ORDER.chars().count());
        assert!(CJK_GLYPHS.len() <= (CJK_COLS * CJK_ROWS) as usize);
        for (index, source) in CJK_GLYPHS.iter().enumerate() {
            let lines = rows(source);
            assert_eq!(lines.len(), 12, "cjk glyph {index} row count");
            for row in lines {
                assert_eq!(row.len(), 12, "cjk glyph {index} row width");
                assert!(row.bytes().all(|b| b == b'0' || b == b'1'));
            }
        }
    }

    #[test]
    fn atlas_has_a_256_byte_aligned_row_pitch() {
        assert_eq!((ATLAS_SIZE[0] * 4) % 256, 0);
        let pixels = build_atlas();
        assert_eq!(pixels.len(), (ATLAS_SIZE[0] * ATLAS_SIZE[1] * 4) as usize);
        assert!(DISC_TOP + DISC_SIZE <= ATLAS_SIZE[1]);
    }

    fn cell_covered(glyph: &Glyph) -> bool {
        let pixels = build_atlas();
        let [w, h] = ATLAS_SIZE;
        let x0 = (glyph.uv[0] * w as f32).round() as u32;
        let y0 = (glyph.uv[1] * h as f32).round() as u32;
        let x1 = (glyph.uv[2] * w as f32).round() as u32;
        let y1 = (glyph.uv[3] * h as f32).round() as u32;
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .any(|(x, y)| pixels[((y * w + x) * 4 + 3) as usize] > 0)
    }

    #[test]
    fn latin_and_cjk_cells_contain_their_ink_and_unknown_chars_stay_blank() {
        assert!(cell_covered(&glyph('0')));
        assert!(cell_covered(&glyph('a')));
        // Lowercase resolves to the uppercase cell.
        assert_eq!(glyph('a'), glyph('A'));
        assert!(glyph(' ').blank, "空格只前进不出图");
        assert!(glyph('?').blank, "表格外字符只前进不出图");
        for ch in CJK_ORDER.chars() {
            let glyph = glyph(ch);
            assert!(!glyph.blank, "{ch} 必须有点阵字形");
            assert!(cell_covered(&glyph), "{ch} 的图集格子不得为空");
        }
        // 中日文与拉丁字符的格子互不重叠。
        assert_ne!(glyph('早').uv, glyph('A').uv);
    }

    #[test]
    fn glyph_metrics_stay_proportional_to_the_requested_ink_height() {
        let latin = glyph('A');
        assert!(
            (latin.advance * 14.0 - 12.0).abs() < 1e-4,
            "墨高 14 时前进 12 像素"
        );
        assert!((latin.height * 14.0 - 16.0).abs() < 1e-4);
        let cjk = glyph('早');
        assert!(cjk.height > latin.height, "汉字视觉上比拉丁帽高更大");
        assert!((cjk.width - cjk.advance).abs() < 1e-6, "方块字等宽");
    }

    #[test]
    fn disc_region_is_round_and_transparent_at_its_corners() {
        let pixels = build_atlas();
        let [w, _] = ATLAS_SIZE;
        let alpha = |x: u32, y: u32| pixels[(((DISC_TOP + y) * w + x) * 4 + 3) as usize];
        let center = DISC_SIZE / 2;
        assert!(alpha(center, center) > 250, "圆盘中心不透明");
        assert_eq!(alpha(0, 0), 0, "圆盘角上必须透明");
        assert_eq!(alpha(DISC_SIZE - 1, DISC_SIZE - 1), 0);
        assert!(alpha(center, 2) > 200, "靠近顶部中点仍在圆内");
        let uv = disc_uv();
        assert!(uv[0] == 0.0 && uv[1] > 0.0 && uv[2] > 0.0 && uv[3] > uv[1]);
    }
}
