//! Stage alerts stay on the playfield, independent of external HUD placement.
use super::note_animation::NoteClips;
use super::primitives::{push_bound_sprite, push_rect};
use super::skin::HotRole;
use super::{Instance, Skin};
use crate::animation::Role;

impl NoteClips<'_> {
    /// Failed-play shutter (`gmparts/shutter`, 120 frames). The authored movie slides the
    /// two `failed_base_*` wooden panels over the field; a skin without it closes two plain
    /// panels over the first 60 frames.
    pub fn failed_shutter(self, out: &mut Vec<Instance>, tick: i32, srgb: super::ColorSpace) {
        // The authored 120-frame movie ends closed; its FrameTrack loops, which would
        // reopen the field. Hold the last authored pose like the arcade does.
        let tick = tick.clamp(0, 118);
        if self.sprite(
            out,
            Role::FailedShutter,
            (384.0, 680.0),
            tick,
            1.0,
            0.0,
            1.0,
        ) {
            return;
        }
        let closed = (tick as f32 / 60.0).clamp(0.0, 1.0);
        let width = 384.0 * closed;
        if width <= 0.0 {
            return;
        }
        push_rect(
            out,
            width * 0.5,
            680.0,
            width,
            1360.0,
            0.0,
            [0.16, 0.10, 0.05, 1.0],
            srgb,
        );
        push_rect(
            out,
            768.0 - width * 0.5,
            680.0,
            width,
            1360.0,
            0.0,
            [0.16, 0.10, 0.05, 1.0],
            srgb,
        );
    }

    /// Builtin `danger_eff` stand-in: a red wash and the two band highlights. Used only
    /// when the skin has no `danger_eff` movie; the authored layer provides its own pulse.
    pub fn danger_wash(self, out: &mut Vec<Instance>, alpha: f32, srgb: super::ColorSpace) {
        if alpha <= 0.0 {
            return;
        }
        push_rect(
            out,
            384.0,
            680.0,
            768.0,
            1360.0,
            0.0,
            [0.55, 0.06, 0.04, 0.05 * alpha],
            srgb,
        );
        for band in [126.0, 1176.0] {
            push_rect(
                out,
                384.0,
                band,
                768.0,
                64.0,
                0.0,
                [0.9, 0.1, 0.06, 0.18 * alpha],
                srgb,
            );
        }
    }

    /// Builtin DANGER bands, used when the skin has no `gmparts/danger` movie.
    ///
    /// The authored scene scrolls one 304x52 `danger_font` cutout from x=780 to
    /// x=471.2 over 60 frames (5.234 px per step) on the two bands at y=126/1176.
    pub fn danger_bands(
        self,
        out: &mut Vec<Instance>,
        skin: Option<&Skin>,
        tick: i32,
        alpha: f32,
        srgb: super::ColorSpace,
    ) {
        let Some(bound) = skin.and_then(|sk| sk.hot_bound(HotRole::DangerFont)) else {
            return;
        };
        let x0 = 780.0 - 5.2343 * tick.max(0) as f32;
        for band in [126.0, 1176.0] {
            let mut x = x0 - 304.0 * 3.0;
            while x < 768.0 + 152.0 {
                push_bound_sprite(
                    out,
                    x,
                    band,
                    bound.logical_w,
                    bound.logical_h,
                    bound,
                    [1.0, 1.0, 1.0, alpha],
                    srgb,
                );
                x += 304.0;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::ColorSpace;
    #[test]
    fn the_builtin_danger_effect_washes_the_field_and_both_bands() {
        let mut out = Vec::new();
        NoteClips(None).danger_wash(&mut out, 1.0, ColorSpace::Linear);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].center, [384.0, 680.0]);
        assert_eq!(out[0].half, [384.0, 680.0]);
        assert!((out[0].color[3] - 0.05).abs() < 1e-6);
        for (band, part) in [126.0, 1176.0].into_iter().zip(&out[1..]) {
            assert_eq!(part.center, [384.0, band]);
            assert_eq!(part.half, [384.0, 32.0]);
            assert!((part.color[3] - 0.18).abs() < 1e-6);
        }
        out.clear();
        NoteClips(None).danger_wash(&mut out, 0.0, ColorSpace::Linear);
        assert!(out.is_empty(), "no wash while the layer is hidden");
    }

    #[test]
    fn the_failed_shutter_holds_its_closed_pose() {
        let mut out = Vec::new();
        NoteClips(None).failed_shutter(&mut out, 200, ColorSpace::Linear);
        assert_eq!(out.len(), 2, "two builtin panels cover the field");
        assert_eq!(out[0].center, [192.0, 680.0]);
        assert_eq!(out[1].center, [576.0, 680.0]);
        for panel in &out {
            assert_eq!(panel.half, [192.0, 680.0], "each panel covers one half");
        }
    }
}
