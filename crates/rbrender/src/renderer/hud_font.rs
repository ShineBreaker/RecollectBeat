//! Built-in HUD glyph atlas and shape atlas shared by the native behind-notes widgets.
//!
//! Every glyph is rasterised from the bundled serif face (`player/app/src/main/res/font/
//! game_serif.ttf`, the same face the Compose HUD asks for) at one of seven tiers keyed by the
//! rendered cap height, and carries that face's real advance and bearings instead of a centred
//! bitmap cell. `crates/rbrender/assets/gen_hud_font.py` produces both the PNG and the metric
//! table; the renderer embeds them, so no font parsing, disk access or allocation happens at play
//! time. The same atlas also carries the analytic disc used for rounded bar ends and circular
//! markers, so rounded gauges need no second system and no extra texture binding. Everything lives
//! in the reserved HUD texture slot [`TEXTURE_ID`]; nothing else in the renderer may use that id.

use super::hud_font_atlas as data;

/// Reserved behind-notes texture id that binds the built-in glyph atlas.
pub(super) const TEXTURE_ID: u32 = u32::MAX;

/// Atlas size in pixels. The width keeps `width * 4` a multiple of wgpu's 256-byte row pitch.
pub(super) const ATLAS_SIZE: [u32; 2] = [data::ATLAS_WIDTH, data::ATLAS_HEIGHT];

/// Embedded atlas PNG: white ink with straight alpha coverage.
const ATLAS_PNG: &[u8] = include_bytes!("../../assets/hud_font.png");

/// Disc used for rounded corners and circular markers.
const DISC_SIZE: u32 = 32;

/// One character cell: texture coordinates plus metrics relative to the requested ink (cap)
/// height, so callers never need to know which tier the cell came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Glyph {
    pub uv: [f32; 4],
    /// Pen advance per unit of requested ink height.
    pub advance: f32,
    /// Cell left bearing from the pen position per unit of requested ink height.
    pub left: f32,
    /// Cell top extent above the baseline per unit of requested ink height.
    pub top: f32,
    /// Cell width per unit of requested ink height.
    pub width: f32,
    /// Cell height per unit of requested ink height.
    pub height: f32,
    /// True for space and out-of-table characters: the pen advances, nothing is drawn.
    pub blank: bool,
}

/// ASCII byte to atlas slot; `u8::MAX` marks a byte the HUD never draws. The table is built at
/// compile time from [`data::CHARS`], whose ASCII entries sit in front of the multi-byte ones, so
/// the lookup costs one array read instead of scanning the table once per character per frame.
const ASCII_SLOTS: [u8; 128] = build_ascii_slots();

const fn build_ascii_slots() -> [u8; 128] {
    let mut slots = [u8::MAX; 128];
    let bytes = data::CHARS.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte < 128 {
            slots[byte as usize] = index as u8;
        }
        index += 1;
    }
    slots
}

/// Atlas index of a character, or `None` when the HUD never draws it (the pen still advances).
fn char_index(ch: char) -> Option<usize> {
    let upper = ch.to_ascii_uppercase();
    if upper.is_ascii() {
        let slot = ASCII_SLOTS[upper as usize];
        return (slot != u8::MAX).then_some(slot as usize);
    }
    data::CHARS.chars().position(|candidate| candidate == upper)
}

/// Picks the atlas tier for a character: the smallest tier that still covers the requested ink
/// height, so text is shrunk from a finer copy instead of upscaled from a coarse one. Glyphs that
/// stop at a smaller tier (large CJK entries) fall back to their own largest copy.
fn tier_for(slot: usize, ink: f32) -> usize {
    let mut tier = data::TIERS.len() - 1;
    for (index, cap) in data::TIERS.iter().enumerate() {
        if f32::from(*cap) >= ink {
            tier = index;
            break;
        }
    }
    while tier > 0 && data::CELL[tier][slot][2] <= 0 {
        tier -= 1;
    }
    tier
}

/// Maps one character to its atlas cell at the tier that matches `ink` (requested cap height in
/// pixels). Unknown characters and space map to a blank glyph so callers can still advance the
/// pen without allocating a fallback string.
pub(super) fn glyph(ch: char, ink: f32) -> Glyph {
    let ink = if ink.is_finite() { ink.max(0.0) } else { 0.0 };
    if let Some(slot) = char_index(ch) {
        let tier = tier_for(slot, ink);
        let [x, y, width, height, left, up] = data::CELL[tier][slot];
        if width > 0 {
            let cap = f32::from(data::TIERS[tier]);
            let [atlas_w, atlas_h] = ATLAS_SIZE;
            return Glyph {
                uv: [
                    x as f32 / atlas_w as f32,
                    y as f32 / atlas_h as f32,
                    (x + width) as f32 / atlas_w as f32,
                    (y + height) as f32 / atlas_h as f32,
                ],
                advance: data::ADVANCE[slot],
                left: left as f32 / cap,
                top: up as f32 / cap,
                width: width as f32 / cap,
                height: height as f32 / cap,
                blank: false,
            };
        }
    }
    Glyph {
        uv: [0.0; 4],
        advance: data::SPACE_ADVANCE,
        left: 0.0,
        top: 0.0,
        width: 0.0,
        height: 0.0,
        blank: true,
    }
}

/// Texture coordinates of the whole disc. Callers crop a quadrant or half for each rounded end.
pub(super) fn disc_uv() -> [f32; 4] {
    let [w, h] = ATLAS_SIZE;
    [
        0.0,
        data::DISC_TOP as f32 / h as f32,
        DISC_SIZE as f32 / w as f32,
        (data::DISC_TOP + DISC_SIZE) as f32 / h as f32,
    ]
}

/// Decodes the embedded atlas PNG into RGBA8 pixels (`width * 4` bytes per row). The device
/// uploads the result once when it creates the HUD font texture; tests read the same data.
pub(super) fn decode_atlas() -> Result<(Vec<u8>, [u32; 2]), String> {
    let [width, height] = ATLAS_SIZE;
    let mut reader = png::Decoder::new(std::io::Cursor::new(ATLAS_PNG))
        .read_info()
        .map_err(|error| format!("hud font atlas header: {error}"))?;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| format!("hud font atlas size {width}x{height} overflows"))?;
    let mut pixels = vec![0u8; expected];
    let info = reader
        .next_frame(&mut pixels)
        .map_err(|error| format!("hud font atlas pixels: {error}"))?;
    if (info.width, info.height, info.buffer_size()) != (width, height, pixels.len()) {
        return Err(format!(
            "hud font atlas must be {width}x{height} RGBA, got {}x{} with {} bytes",
            info.width,
            info.height,
            info.buffer_size()
        ));
    }
    Ok((pixels, ATLAS_SIZE))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drawable Latin characters in table order; the CJK entries follow in the same atlas.
    const LATIN_ORDER: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ.:-+%/=·";
    const CJK_ORDER: &str = "早晚对手偏差平均遅相ずれ";

    fn atlas() -> (Vec<u8>, [u32; 2]) {
        decode_atlas().expect("内置字形图集必须可解码")
    }

    /// Alpha statistics of one character cell at the tier chosen for `ink`: fully opaque texels
    /// (the stroke body) and partially covered ones (the anti-aliased edge).
    fn cell_alpha_stats(ch: char, ink: f32) -> (u32, u32) {
        let (pixels, [w, h]) = atlas();
        let glyph = glyph(ch, ink);
        let x0 = (glyph.uv[0] * w as f32).round() as u32;
        let y0 = (glyph.uv[1] * h as f32).round() as u32;
        let x1 = (glyph.uv[2] * w as f32).round() as u32;
        let y1 = (glyph.uv[3] * h as f32).round() as u32;
        let mut solid = 0;
        let mut edge = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let alpha = pixels[((y * w + x) * 4 + 3) as usize];
                if alpha >= 250 {
                    solid += 1;
                } else if alpha > 0 {
                    edge += 1;
                }
            }
        }
        (solid, edge)
    }

    fn cell_covered(glyph: &Glyph) -> bool {
        let (pixels, [w, h]) = atlas();
        let x0 = (glyph.uv[0] * w as f32).round() as u32;
        let y0 = (glyph.uv[1] * h as f32).round() as u32;
        let x1 = (glyph.uv[2] * w as f32).round() as u32;
        let y1 = (glyph.uv[3] * h as f32).round() as u32;
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .any(|(x, y)| pixels[((y * w + x) * 4 + 3) as usize] > 0)
    }

    #[test]
    fn character_tables_match_the_generated_atlas() {
        let joined = format!("{LATIN_ORDER}{CJK_ORDER}");
        assert_eq!(joined, data::CHARS, "字符表与生成的图集度量必须一致");
        assert_eq!(data::ADVANCE.len(), data::CHARS.chars().count());
        assert_eq!(data::CELL[0].len(), data::CHARS.chars().count());
    }

    #[test]
    fn atlas_has_a_256_byte_aligned_row_pitch() {
        assert_eq!((ATLAS_SIZE[0] * 4) % 256, 0);
        let (pixels, [w, h]) = atlas();
        assert_eq!(pixels.len(), (w * h * 4) as usize);
        assert!(data::DISC_TOP + DISC_SIZE <= ATLAS_SIZE[1]);
    }

    #[test]
    fn latin_and_cjk_cells_contain_their_ink_and_unknown_chars_stay_blank() {
        assert!(cell_covered(&glyph('0', 56.0)));
        assert!(cell_covered(&glyph('a', 56.0)));
        // Lowercase resolves to the uppercase cell.
        assert_eq!(glyph('a', 56.0), glyph('A', 56.0));
        assert!(glyph(' ', 56.0).blank, "空格只前进不出图");
        assert!(glyph('?', 56.0).blank, "表格外字符只前进不出图");
        assert!(glyph('?', 56.0).advance > 0.0, "空白字符仍要推进笔位");
        for ch in CJK_ORDER.chars() {
            let glyph = glyph(ch, 56.0);
            assert!(!glyph.blank, "{ch} 必须有字形");
            assert!(cell_covered(&glyph), "{ch} 的图集格子不得为空");
        }
        // 中日文与拉丁字符的格子互不重叠。
        assert_ne!(glyph('早', 56.0).uv, glyph('A', 56.0).uv);
    }

    #[test]
    fn bold_strokes_stay_filled_without_closing_counters() {
        let (pixels, [width, _]) = atlas();
        // 横穿 C 的左竖笔应只有一段墨迹；0 的两侧应各一段，中间留白。
        for (ch, expected) in [('C', 1), ('0', 2)] {
            let slot = char_index(ch).unwrap();
            for (tier, ink) in data::TIERS.iter().enumerate() {
                let [x, y, w, h, ..] = data::CELL[tier][slot];
                if w == 0 {
                    continue;
                }
                let row = (y + h / 2) as usize * width as usize;
                let mut runs = 0;
                let mut previous = false;
                for col in x..x + w {
                    let covered = pixels[(row + col as usize) * 4 + 3] >= 128;
                    if covered && !previous {
                        runs += 1;
                    }
                    previous = covered;
                }
                assert_eq!(runs, expected, "{ch} {ink}px 笔画中线的连续墨迹段数不符");
            }
        }
    }

    #[test]
    fn glyph_cells_stay_solid_with_a_thin_antialiased_edge() {
        // 旧实现把点阵 2x 放大后再做 3x3 盒式模糊，格子里没有不透明像素：亮色文字因此发灰
        // （用户报告的"暗淡"），边缘也拖成一片（"糊边"）。
        for ink in [20.0, 56.0, 112.0] {
            let (solid, edge) = cell_alpha_stats('L', ink);
            assert!(
                solid > 0,
                "ink={ink}: 字形必须有不透明像素，否则亮色会被冲淡"
            );
            assert!(
                edge <= solid,
                "ink={ink}: 半透明像素不得多于实心像素（edge={edge} / solid={solid}）"
            );
        }
    }

    #[test]
    fn latin_advances_follow_the_face_instead_of_one_fixed_cell() {
        // 旧实现把所有拉丁字符塞进同一个 12px 单元格，`I` 与 `M` 一样宽、字距看不出字形差别。
        let narrow = glyph('I', 56.0).advance;
        let wide = glyph('M', 56.0).advance;
        assert!(
            wide > narrow * 1.8,
            "真实字体的 M 应远宽于 I：{wide} vs {narrow}"
        );
        assert!(
            (glyph('0', 56.0).advance - glyph('1', 56.0).advance).abs() < 0.02,
            "数字必须保持等宽（Compose 侧 tnum）"
        );
    }

    #[test]
    fn glyph_cells_share_a_baseline_and_keep_their_bearings() {
        // 基线约定：`top` 是格子顶相对基线的上抬量，`top - height` 是格子底相对基线的下探量。
        // cap 字形站基线，点号落在基线附近，汉字略低于基线，任何字形都不会把下探拉得离谱。
        for ch in ['C', 'L', '0', '1'] {
            let glyph = glyph(ch, 56.0);
            let bottom = glyph.top - glyph.height;
            assert!(
                (-0.14..0.06).contains(&bottom),
                "{ch} 的底边应贴在基线上：{bottom}"
            );
            assert!(
                (0.85..1.3).contains(&glyph.top),
                "{ch} 的顶高 {0} 应落在帽高附近",
                glyph.top
            );
        }
        let dot = glyph('.', 56.0);
        assert!(
            dot.top < 0.5,
            "句点必须落在基线附近而不是顶到帽高：{}",
            dot.top
        );
        assert!(dot.height < 0.4, "句点不该占满帽高");
        // 左侧字距来自字体（bearing 可正可负），汉字比拉丁宽。
        assert!(glyph('早', 56.0).width > glyph('C', 56.0).width);
    }

    #[test]
    fn glyph_tiers_never_upscale_a_coarse_cell() {
        // 目标尺寸落在档位区间内时只能从更细的档位缩小，不得把低分辨率字形放大。
        for (ch, ink) in [
            ('0', 10.0f32),
            ('0', 28.8),
            ('0', 66.0),
            ('0', 120.0),
            ('C', 43.2),
            ('C', 96.0),
            ('I', 21.6),
            ('.', 14.4),
            ('早', 16.0),
            ('早', 34.0),
        ] {
            let glyph = glyph(ch, ink);
            let cell_px = (glyph.uv[3] - glyph.uv[1]) * ATLAS_SIZE[1] as f32;
            let drawn_px = glyph.height * ink;
            assert!(
                drawn_px <= cell_px * 1.3,
                "{ch} ink={ink}: 画到屏幕的 {drawn_px:.1}px 不得把 {cell_px:.1}px 的格子放大过 1.3 倍"
            );
        }
        // 明确的缩小：43.2 < 56 档位上限。
        let glyph = glyph('C', 43.2);
        let cell_px = (glyph.uv[3] - glyph.uv[1]) * ATLAS_SIZE[1] as f32;
        assert!(glyph.height * 43.2 <= cell_px);
    }

    #[test]
    fn disc_region_is_round_and_transparent_at_its_corners() {
        let (pixels, [w, _]) = atlas();
        let alpha = |x: u32, y: u32| pixels[(((data::DISC_TOP + y) * w + x) * 4 + 3) as usize];
        let center = DISC_SIZE / 2;
        assert!(alpha(center, center) > 250, "圆盘中心不透明");
        assert_eq!(alpha(0, 0), 0, "圆盘角上必须透明");
        assert_eq!(alpha(DISC_SIZE - 1, DISC_SIZE - 1), 0);
        assert!(alpha(center, 2) > 200, "靠近顶部中点仍在圆内");
        let uv = disc_uv();
        assert!(uv[0] == 0.0 && uv[1] > 0.0 && uv[2] > 0.0 && uv[3] > uv[1]);
    }
}
