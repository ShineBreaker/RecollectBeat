//! Logical playfield size and the letterbox transform.
//!
//! The rule geometry is fixed at 768x1360 (the same rectangle the arcade game uses). Only the
//! presentation scales it; the game's own layout rule is "fit by width, leave the rest to the
//! skin", but the viewer letterboxes the whole rectangle so the judged y coordinates stay
//! comparable with the captured data on any window shape.

/// Logical playfield width, sourced from the simulation geometry.
pub const PLAY_W: f32 = rbsim::SCREEN_W as f32;
/// Logical playfield height, sourced from the simulation geometry.
pub const PLAY_H: f32 = rbsim::SCREEN_H as f32;
/// Top border line shared by the simulation and the renderer.
pub const BORDER_TOP: f32 = rbsim::geometry::BORDER_TOP as f32;
/// Bottom border line shared by the simulation and the renderer.
pub const BORDER_BOTTOM: f32 = rbsim::geometry::BORDER_BOTTOM as f32;
/// Horizontal border inset shared by the simulation and the renderer.
pub const BORDER_X: f32 = rbsim::geometry::BORDER_INSET as f32;
/// Top edge of the local hit tint, derived from the simulation's measured hit threshold.
pub const HIT_ZONE_INSET: f32 = (rbsim::geometry::LINE_1P - rbsim::judge::MIN_BOTTOM_HIT_Y) as f32;

/// How the logical field maps onto a surface whose aspect differs from 768x1360.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Fit {
    /// Uniform scale, centred, bars on the unused axis. The whole judgement geometry stays
    /// visible; used by the web viewer, where embedding inside a page makes arbitrary canvas
    /// shapes normal.
    #[default]
    Letterbox,
    /// Width fills the surface exactly. Vertically the field centres when it fits — the slack
    /// splits evenly above and below — and aligns to the bottom when it overflows, so the dead
    /// top margin crops first and both judgement lines plus the lower entry edge — everything
    /// touchable — always stays visible. This matches the phone use case: the original cabinet
    /// fits by width too. Portrait phones are usually taller than the 768x1360 aspect and get
    /// the centred presentation; wider screens (tablets, unfolded foldables) keep the
    /// bottom-aligned crop. Touch input uses the same inverse mapping, so cropped rows are
    /// unreachable — correct, since they carry no judgable geometry.
    WidthFirst,
}

fn fit_scale_offsets(width: u32, height: u32, fit: Fit) -> (f32, f32, f32) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let scale = match fit {
        Fit::Letterbox => (w / PLAY_W).min(h / PLAY_H),
        // Width is the sizing dimension on a phone regardless of height: wider screens crop
        // margin vertically, narrower (taller) ones gain margin. Exactly the cabinet rule.
        Fit::WidthFirst => w / PLAY_W,
    };
    let panel_w = PLAY_W * scale;
    let panel_h = PLAY_H * scale;
    let oy = match fit {
        Fit::Letterbox => (h - panel_h) * 0.5,
        // Centre the slack on tall screens (positive); keep the bottom flush when the field
        // overflows (negative) so the lower judgement line never leaves the surface.
        Fit::WidthFirst => {
            if panel_h <= h {
                (h - panel_h) * 0.5
            } else {
                h - panel_h
            }
        }
    };
    (scale, (w - panel_w) * 0.5, oy)
}

/// The playfield rectangle in physical pixels, clipped to the canvas: `(x, y, width, height)`.
///
/// The renderer uses this as a scissor rectangle so objects on exit routes cannot draw over the
/// margins outside the field.
pub fn playfield_rect_fit(width: u32, height: u32, fit: Fit) -> (u32, u32, u32, u32) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    let panel_w = PLAY_W * scale;
    let panel_h = PLAY_H * scale;
    let x0 = ox.floor().clamp(0.0, w) as u32;
    let y0 = oy.floor().clamp(0.0, h) as u32;
    let x1 = (ox + panel_w).ceil().clamp(0.0, w) as u32;
    let y1 = (oy + panel_h).ceil().clamp(0.0, h) as u32;
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Visible rows between the cabinet borders, excluding the HUD above and below.
pub fn field_effect_rect_fit(width: u32, height: u32, fit: Fit) -> (u32, u32, u32, u32) {
    field_effect_rect_between_fit(width, height, fit, BORDER_TOP, BORDER_BOTTOM)
}

/// [`field_effect_rect_fit`] with caller-supplied border rows. HI-SPEED moves the semantic
/// borders used by local MISS sparks and wall hits, while the full-screen stage frame and the
/// independent stage-damage movie remain fixed.
pub fn field_effect_rect_between_fit(
    width: u32,
    height: u32,
    fit: Fit,
    top: f32,
    bottom: f32,
) -> (u32, u32, u32, u32) {
    let (x, _, w, _) = playfield_rect_fit(width, height, fit);
    let (scale, _, oy) = fit_scale_offsets(width, height, fit);
    let row = |y: f32| (oy + y * scale).round().clamp(0.0, height as f32) as u32;
    let top = row(top);
    (x, top, w, row(bottom).saturating_sub(top))
}

/// [`playfield_rect_fit`] with the default letterbox fit.
pub fn playfield_rect(width: u32, height: u32) -> (u32, u32, u32, u32) {
    playfield_rect_fit(width, height, Fit::Letterbox)
}

/// Playfield -> NDC transform for a canvas of `width` x `height` physical pixels.
///
/// Returns `(scale, offset)` such that `ndc = logical * scale + offset`. The playfield is scaled
/// uniformly and centred, producing bars on the unused axis under the letterbox fit.
pub fn view_transform_fit(width: u32, height: u32, fit: Fit) -> ([f32; 2], [f32; 2]) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    (
        [2.0 * scale / w, -2.0 * scale / h],
        [2.0 * ox / w - 1.0, 1.0 - 2.0 * oy / h],
    )
}

/// [`view_transform_fit`] with the default letterbox fit.
pub fn view_transform(width: u32, height: u32) -> ([f32; 2], [f32; 2]) {
    view_transform_fit(width, height, Fit::Letterbox)
}

/// Inverse of the view transform: a surface pixel to logical playfield pixels, or `None` when
/// the pixel lies outside the 768x1360 field (a letterbox bar, or a row cropped away under the
/// width-first fit). Touch coordinates are converted with this before they reach the simulation.
pub fn playfield_to_logical_fit(
    px: f32,
    py: f32,
    width: u32,
    height: u32,
    fit: Fit,
) -> Option<(i32, i32)> {
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    let lx = (px - ox) / scale;
    let ly = (py - oy) / scale;
    if (0.0..PLAY_W).contains(&lx) && (0.0..PLAY_H).contains(&ly) {
        Some((lx.round() as i32, ly.round() as i32))
    } else {
        None
    }
}

/// [`playfield_to_logical_fit`] but clamps to the logical playfield edge instead of returning
/// `None` for out-of-bounds pixels. Used for active touches (`Move`/`Up`) so a finger that drifts
/// slightly outside the field during a drag keeps its last in-field position instead of freezing.
pub fn playfield_to_logical_clamped_fit(
    px: f32,
    py: f32,
    width: u32,
    height: u32,
    fit: Fit,
) -> (i32, i32) {
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    let lx = ((px - ox) / scale).clamp(0.0, PLAY_W - 1.0);
    let ly = ((py - oy) / scale).clamp(0.0, PLAY_H - 1.0);
    (lx.round() as i32, ly.round() as i32)
}

/// [`playfield_to_logical_fit`] with the default letterbox fit.
pub fn playfield_to_logical(px: f32, py: f32, width: u32, height: u32) -> Option<(i32, i32)> {
    playfield_to_logical_fit(px, py, width, height, Fit::Letterbox)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_to_logical_inverts_the_letterbox() {
        assert_eq!(
            playfield_to_logical(384.0, 680.0, 768, 1360),
            Some((384, 680))
        );
        // Side bars on a wide canvas.
        assert_eq!(playfield_to_logical(416.0, 0.0, 1600, 1360), Some((0, 0)));
        assert_eq!(playfield_to_logical(415.0, 10.0, 1600, 1360), None);
        assert_eq!(playfield_to_logical(1200.0, 10.0, 1600, 1360), None);
        // Scaled down: a 384x680 surface is half size.
        assert_eq!(
            playfield_to_logical(192.0, 340.0, 384, 680),
            Some((384, 680))
        );
        assert_eq!(
            playfield_to_logical(10.0, 679.0, 384, 680),
            Some((20, 1358))
        );
    }

    #[test]
    fn corners_map_to_ndc_corners() {
        let (scale, offset) = view_transform(768, 1360);
        let map = |x: f32, y: f32| [x * scale[0] + offset[0], y * scale[1] + offset[1]];
        let top_left = map(0.0, 0.0);
        let bottom_right = map(PLAY_W, PLAY_H);
        assert!((top_left[0] + 1.0).abs() < 1e-6);
        assert!((top_left[1] - 1.0).abs() < 1e-6);
        assert!((bottom_right[0] - 1.0).abs() < 1e-6);
        assert!((bottom_right[1] + 1.0).abs() < 1e-6);
    }

    #[test]
    fn scissor_rect_matches_the_letterbox() {
        assert_eq!(playfield_rect(768, 1360), (0, 0, 768, 1360));
        assert_eq!(playfield_rect(1600, 1360), (416, 0, 768, 1360));
        let (x, y, w, h) = playfield_rect(1400, 1000);
        assert!(x > 0 && x + w <= 1400);
        assert_eq!((y, h), (0, 1000));
    }

    #[test]
    fn hi_speed_effect_rect_follows_the_semantic_borders() {
        assert_eq!(
            field_effect_rect_between_fit(768, 1360, Fit::Letterbox, 80.0, 1222.0),
            field_effect_rect_fit(768, 1360, Fit::Letterbox)
        );
        assert_eq!(
            field_effect_rect_between_fit(768, 1360, Fit::Letterbox, -814.0, 1346.0),
            (0, 0, 768, 1346)
        );
    }

    #[test]
    fn width_first_centres_the_vertical_slack_on_tall_surfaces() {
        // A 1080x2340 phone: the width-first field is 1315.2 tall, so 1024.8 of slack centres
        // as 512.4 above and below instead of opening a dead band at the top.
        let (scale, ox, oy) = fit_scale_offsets(1080, 2340, Fit::WidthFirst);
        assert_eq!(ox, 0.0);
        let slack = 2340.0 - scale * PLAY_H;
        assert!((oy - slack * 0.5).abs() < 0.001);
        // Both judgement lines land inside the surface.
        // Both arcade judgement lines (LINE_2P 204, LINE_1P 1098) land inside the surface.
        for line in [204.0, 1098.0] {
            let surface_y = line * scale + oy;
            assert!((0.0..=2340.0).contains(&surface_y));
        }
        // Round trip (exact, scale 45/32): the logical bottom edge is back where it started.
        let logical =
            playfield_to_logical_fit(540.0, 1359.0 * scale + oy, 1080, 2340, Fit::WidthFirst);
        assert_eq!(logical, Some((384, 1359)));
    }

    #[test]
    fn width_first_keeps_the_bottom_flush_when_the_field_overflows() {
        // A 1024x600 tablet in landscape: the field overflows upwards, the bottom row stays
        // flush at the surface bottom and logical rows above the crop line have no matching
        // surface pixel, so no touch can ever reach them.
        let (scale, _ox, oy) = fit_scale_offsets(1024, 600, Fit::WidthFirst);
        assert_eq!(oy, 600.0 - scale * PLAY_H);
        assert!(oy < 0.0);
        // Exact: scale 4/3, so the bottom surface row maps back onto logical row 1359.
        assert_eq!(
            playfield_to_logical_fit(512.0, 599.0, 1024, 600, Fit::WidthFirst),
            Some((384, 1359))
        );
        // The surface top edge already sits deep inside the field: every logical row above
        // it is cropped away from both sight and touch.
        let (_, top_row) =
            playfield_to_logical_fit(512.0, 0.0, 1024, 600, Fit::WidthFirst).unwrap();
        assert!(top_row > 0);
        // The invariant the crop protects: the local judgement line (LINE_1P 1098) and
        // everything below it stays visible and touchable. The opposing line sits inside the
        // dead top margin on a surface this wide, which is the accepted trade of the fit.
        let line_surface = 1098.0 * scale + oy;
        assert!((0.0..=600.0).contains(&line_surface));
    }

    #[test]
    fn wide_canvas_adds_side_bars() {
        let (scale, offset) = view_transform(1600, 1360);
        assert!((scale[0] - 2.0 / 1600.0).abs() < 1e-6);
        assert!(offset[0] > -1.0 && offset[0] < 0.0);
        assert!((offset[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn display_geometry_uses_simulation_constants() {
        assert_eq!(PLAY_W, rbsim::SCREEN_W as f32);
        assert_eq!(PLAY_H, rbsim::SCREEN_H as f32);
        assert_eq!(BORDER_TOP, rbsim::geometry::BORDER_TOP as f32);
        assert_eq!(BORDER_BOTTOM, rbsim::geometry::BORDER_BOTTOM as f32);
        assert_eq!(BORDER_X, rbsim::geometry::BORDER_INSET as f32);
        assert_eq!(HIT_ZONE_INSET, 122.0);
    }

    #[test]
    fn clamped_fit_maps_out_of_bounds_to_playfield_edges() {
        // Tall phone (1080x2340, WidthFirst): playfield is centred vertically with side slack 0.
        let (scale, ox, oy) = fit_scale_offsets(1080, 2340, Fit::WidthFirst);
        assert_eq!(ox, 0.0);
        let panel_h = PLAY_H * scale;
        let slack = 2340.0 - panel_h;
        assert!((oy - slack * 0.5).abs() < 0.001);

        // Far left / right clamp X to logical edges.
        assert_eq!(
            playfield_to_logical_clamped_fit(-100.0, 1200.0, 1080, 2340, Fit::WidthFirst),
            (
                0,
                playfield_to_logical_clamped_fit(0.0, 1200.0, 1080, 2340, Fit::WidthFirst).1
            )
        );
        assert_eq!(
            playfield_to_logical_clamped_fit(2000.0, 1200.0, 1080, 2340, Fit::WidthFirst),
            (
                767,
                playfield_to_logical_clamped_fit(1079.0, 1200.0, 1080, 2340, Fit::WidthFirst).1
            )
        );

        // Above the top bar clamps to y=0.
        assert_eq!(
            playfield_to_logical_clamped_fit(540.0, -50.0, 1080, 2340, Fit::WidthFirst),
            (384, 0)
        );
        // Below the bottom bar clamps to the last logical row (1359).
        assert_eq!(
            playfield_to_logical_clamped_fit(540.0, 5000.0, 1080, 2340, Fit::WidthFirst),
            (384, 1359)
        );

        // A point 30px below the visible playfield bottom clamps to the bottom edge.
        let bottom_surface_y = (PLAY_H - 1.0) * scale + oy;
        let clamped = playfield_to_logical_clamped_fit(
            540.0,
            bottom_surface_y + 30.0,
            1080,
            2340,
            Fit::WidthFirst,
        );
        assert_eq!(clamped.0, 384);
        assert_eq!(clamped.1, 1359);

        // Wide tablet (1024x600, WidthFirst): bottom flush, top crops.
        let (scale2, _ox2, oy2) = fit_scale_offsets(1024, 600, Fit::WidthFirst);
        assert!(oy2 < 0.0);
        // Above the surface top (py negative) moves toward logical 0; far above clamps to 0.
        let top_visible =
            playfield_to_logical_clamped_fit(512.0, 0.0, 1024, 600, Fit::WidthFirst).1;
        let above = playfield_to_logical_clamped_fit(512.0, -10.0, 1024, 600, Fit::WidthFirst).1;
        assert!(above < top_visible);
        assert_eq!(
            playfield_to_logical_clamped_fit(512.0, -100000.0, 1024, 600, Fit::WidthFirst).1,
            0
        );
        // Below bottom clamps to last row.
        assert_eq!(
            playfield_to_logical_clamped_fit(512.0, 700.0, 1024, 600, Fit::WidthFirst),
            (384, 1359)
        );
        // Left/right off-screen clamp X.
        assert_eq!(
            playfield_to_logical_clamped_fit(-1.0, 300.0, 1024, 600, Fit::WidthFirst).0,
            0
        );
        assert_eq!(
            playfield_to_logical_clamped_fit(2000.0, 300.0, 1024, 600, Fit::WidthFirst).0,
            767
        );
        // A point inside remains identical to the unclamped mapping.
        let inside = playfield_to_logical_fit(512.0, 300.0, 1024, 600, Fit::Letterbox).unwrap();
        let inside_clamped =
            playfield_to_logical_clamped_fit(512.0, 300.0, 1024, 600, Fit::Letterbox);
        assert_eq!(inside, inside_clamped);
        let _ = scale2;
    }
}
