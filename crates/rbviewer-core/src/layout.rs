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

/// The playfield rectangle in physical pixels, clipped to the canvas: `(x, y, width, height)`.
///
/// The renderer uses this as a scissor rectangle so objects on exit routes cannot draw over the
/// letterbox bars outside the field.
pub fn playfield_rect(width: u32, height: u32) -> (u32, u32, u32, u32) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let scale = (w / PLAY_W).min(h / PLAY_H);
    let panel_w = PLAY_W * scale;
    let panel_h = PLAY_H * scale;
    let ox = (w - panel_w) * 0.5;
    let oy = (h - panel_h) * 0.5;
    let x0 = ox.floor().clamp(0.0, w) as u32;
    let y0 = oy.floor().clamp(0.0, h) as u32;
    let x1 = (ox + panel_w).ceil().clamp(0.0, w) as u32;
    let y1 = (oy + panel_h).ceil().clamp(0.0, h) as u32;
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Playfield -> NDC transform for a canvas of `width` x `height` physical pixels.
///
/// Returns `(scale, offset)` such that `ndc = logical * scale + offset`. The playfield is scaled
/// uniformly and centred, producing bars on the unused axis.
pub fn view_transform(width: u32, height: u32) -> ([f32; 2], [f32; 2]) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let scale = (w / PLAY_W).min(h / PLAY_H);
    let panel_w = PLAY_W * scale;
    let panel_h = PLAY_H * scale;
    let ox = (w - panel_w) * 0.5;
    let oy = (h - panel_h) * 0.5;
    (
        [2.0 * scale / w, -2.0 * scale / h],
        [2.0 * ox / w - 1.0, 1.0 - 2.0 * oy / h],
    )
}

/// Inverse of [`view_transform`]: a surface pixel to logical playfield pixels, or `None` when the
/// pixel lies on a letterbox bar (outside the 768x1360 field). Touch coordinates are converted
/// with this before they reach the simulation.
pub fn playfield_to_logical(px: f32, py: f32, width: u32, height: u32) -> Option<(i32, i32)> {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let scale = (w / PLAY_W).min(h / PLAY_H);
    let ox = (w - PLAY_W * scale) * 0.5;
    let oy = (h - PLAY_H * scale) * 0.5;
    let lx = (px - ox) / scale;
    let ly = (py - oy) / scale;
    if (0.0..PLAY_W).contains(&lx) && (0.0..PLAY_H).contains(&ly) {
        Some((lx.round() as i32, ly.round() as i32))
    } else {
        None
    }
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
}
