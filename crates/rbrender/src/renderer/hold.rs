//! Ordinary hold body and cap (0x1015c1a0 / 0x1015bf90) and head (0x10155a00).

use super::note_animation::NoteClips;
use super::notes::fallback_head;
use super::primitives::{note_color, push_rect, push_rotated_rect, push_sprite_rotated};
use super::{Instance, Skin, Sprite};
use crate::animation::Role;
use rbviewer_core::scene::{Kind, SceneNote};

type Part = (&'static str, &'static str);

/// A skin may replace each layer independently. Keep the four sets of names
/// static so that drawing a hold does not allocate strings per visible frame.
struct HoldParts {
    head: Part,
    fill: Part,
    body: Part,
    tail: Part,
    tail_fill: Part,
}

impl HoldParts {
    fn for_note(note: &SceneNote) -> Self {
        let head = match (note.top, note.red) {
            (false, true) => ("long_head_local", "long_head_red"),
            (false, false) => ("long_head_opponent", "long_head_blue"),
            (true, true) => ("long_head_top_local", "long_head_top_red"),
            (true, false) => ("long_head_top_opponent", "long_head_top_blue"),
        };
        let (fill, body, tail, tail_fill) = if note.top {
            (
                ("long_head_bg_top", "long_head_bg_top"),
                ("long_body_top", "long_body_top"),
                ("long_tail_top", "long_tail_top"),
                ("long_tail_bg_top", "long_tail_bg_top"),
            )
        } else if note.red {
            (
                ("long_head_bg_local", "long_head_bg_red"),
                ("long_body_local", "long_body_red"),
                ("long_tail_local", "long_tail_red"),
                ("long_tail_bg_local", "long_tail_bg_red"),
            )
        } else {
            (
                ("long_head_bg_opponent", "long_head_bg_blue"),
                ("long_body_opponent", "long_body_blue"),
                ("long_tail_opponent", "long_tail_blue"),
                ("long_tail_bg_opponent", "long_tail_bg_blue"),
            )
        };
        Self {
            head,
            fill,
            body,
            tail,
            tail_fill,
        }
    }
}

pub(super) fn draw(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    clips: NoteClips,
    scale: f32,
    srgb: bool,
) {
    // A missed ordinary hold does not swap to a "miss" body: the head stays pinned at the
    // judgement line, the body retracts (0x10159b30) and fades in place (0x10159af0). The
    // bottom-edge MISS flare and caption are separate damage/judgement layers. Do not hide the
    // hold here to "fix" the overlap; the arcade keeps both visible.
    let parts = HoldParts::for_note(note);
    let alpha = note.opacity();
    let head = (note.x, note.y);
    let tail = note.tail_pos.unwrap_or(head);
    let tint = [1.0, 1.0, 1.0, alpha];
    let color = note_color(Kind::Long, note.top, note.red);
    let draw_sprite = |out: &mut Vec<_>,
                       (role, name): Part,
                       pos: (f32, f32),
                       angle,
                       chord: Option<f32>,
                       additive| {
        let Some(sk) = skin else { return false };
        let Some(s) = sk.role_or(role, name).filter(|s| s.w > 0 && s.h > 0) else {
            return false;
        };
        // 0x1015c540 anchors the body at its top centre (the tail).
        // 0x1015c2d0 scales its native height by the chord / 312.
        let ((x, y), height) = if let Some(length) = chord {
            let ratio = s.h as f32 / 312.0;
            let center = (
                tail.0 + (head.0 - tail.0) * (ratio * 0.5),
                tail.1 + (head.1 - tail.1) * (ratio * 0.5),
            );
            (center, length * ratio)
        } else {
            (pos, s.h as f32 * scale)
        };
        push_sprite_rotated(
            out,
            x,
            y,
            s.w as f32 * scale,
            height,
            s,
            sk.atlas_w,
            sk.atlas_h,
            tint,
            srgb,
            angle,
            additive,
        );
        true
    };
    let length = note.body_visible_px;
    if length > 0.0 {
        let center = ((head.0 + tail.0) * 0.5, (head.1 + tail.1) * 0.5);
        if !draw_sprite(out, parts.body, tail, note.tail_angle, Some(length), true) {
            push_rotated_rect(
                out,
                center.0,
                center.1,
                92.0 * scale,
                length,
                10.0,
                [
                    color[0] * 0.62,
                    color[1] * 0.62,
                    color[2] * 0.62,
                    color[3] * alpha * 0.42,
                ],
                srgb,
                note.tail_angle,
            );
        }
    }

    // Pool 0x1e is drawn above the strip at AFP priority 39 (0x10164a10).
    if let Some(age) = note.light_age {
        if !clips.sprite(out, Role::HoldLoop, head, age, 1.0, 0.0, alpha)
            && !skin.is_some_and(|skin| contact_light(out, skin, head, age, alpha, srgb))
        {
            let intensity = 0.16 + 0.08 * (age as f32 * std::f32::consts::TAU / 60.0).cos();
            push_rect(
                out,
                head.0,
                head.1,
                100.0 * scale,
                100.0 * scale,
                50.0 * scale,
                [1.0, 0.86, 0.42, intensity * alpha],
                srgb,
            );
        }
    }

    // 0x1015c24e enables both cap sprites at initialization. They remain at
    // the tail even when the head is still waiting or the strip is fully retracted.
    let fill = draw_sprite(out, parts.tail_fill, tail, note.tail_angle, None, true);
    // Both fills have priority 0x3d. The opaque cap rim (0x28) covers them.
    // 0x10155c94 also sets additive blending on the head background.
    if !draw_sprite(out, parts.fill, head, note.body_angle, None, true) {
        draw_sprite(
            out,
            parts.tail_fill,
            head,
            note.body_angle + std::f32::consts::PI,
            None,
            true,
        );
    }
    let rim = draw_sprite(out, parts.tail, tail, note.tail_angle, None, false);
    if !fill && !rim {
        push_rotated_rect(
            out,
            tail.0,
            tail.1,
            64.0 * scale,
            32.0 * scale,
            14.0 * scale,
            [color[0] * 0.53, color[1] * 0.53, color[2] * 0.53, alpha],
            srgb,
            note.tail_angle,
        );
    }
    if !draw_sprite(out, parts.head, head, note.body_angle, None, false) {
        fallback_head(out, note, scale, srgb);
    }
    // Tail particles occupy AFP priority 63, above the rim and head.
    if let Some(age) = note.light_age {
        let role = if note.red {
            Role::LongTailRed
        } else {
            Role::LongTailBlue
        };
        if !clips.sprite(out, role, tail, age, scale, note.tail_angle, alpha) && age % 4 < 2 {
            // K157: two visible steps, two blank, starting on contact. The
            // built-in 130-square canvas includes the offset towards the cap.
            let key = if note.red {
                "hold_tail_light_red"
            } else {
                "hold_tail_light_blue"
            };
            draw_sprite(out, (key, key), tail, note.tail_angle, None, true);
        }
    }
}

/// K157: the head loop has three additive layers and its own 60-step clock.
fn contact_light(
    out: &mut Vec<Instance>,
    skin: &Skin,
    (x, y): (f32, f32),
    age: i32,
    alpha: f32,
    srgb: bool,
) -> bool {
    let tick = age.rem_euclid(60) as u32;
    let start = out.len();
    let mut draw = |sprite: &Sprite, scale: f32, angle: f32| {
        push_sprite_rotated(
            out,
            x,
            y,
            sprite.w as f32 * scale,
            sprite.h as f32 * scale,
            sprite,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, alpha],
            srgb,
            angle,
            true,
        );
    };
    if let Some(cell) = skin
        .role("hold_loop_sparks")
        .and_then(|s| s.cell(tick / 2, 6, 5))
    {
        draw(&cell, 1.8, 0.0);
    }
    if let Some(ring) = skin.role("hold_loop_ring") {
        // The last placement retains the preceding rotation terms and adjusts
        // its scale. It does not land at zero degrees until the next cycle.
        let (size, angle) = if tick == 59 {
            (0.8045, -6.067_f32.to_radians())
        } else {
            (0.8, std::f32::consts::TAU * tick as f32 / 59.0)
        };
        draw(ring, size, angle);
    }
    if let Some(glow) = skin.role("hold_loop_glow") {
        let size = if tick <= 30 {
            0.8 - 0.2 * tick as f32 / 30.0
        } else {
            0.6 + 0.2 * (tick - 30) as f32 / 29.0
        };
        draw(glow, size, 0.0);
    }
    out.len() > start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Sprite;
    use rbviewer_core::{time_at_frame, Mode, Options, Playback};

    #[test]
    fn partial_atlas_preserves_hold_fill_through_retraction() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(
            chart,
            Options {
                mode: Mode::Preview,
                ..Options::default()
            },
        )
        .unwrap();
        let note = play.runtime().note(19);
        let arrival = note.arrival();
        let duration = note.body_frames();
        let mut skin = Skin {
            sprites: Default::default(),
            roles: Default::default(),
            score_panel: Default::default(),
            has_counter_row: false,
            atlas_w: 256,
            atlas_h: 512,
        };
        play.advance_to(time_at_frame(arrival));
        let scene = play.scene();
        let note = scene.notes.iter().find(|n| n.index == 19).unwrap();
        let parts = HoldParts::for_note(note);
        // The skin has neither a head nor a tail rim. Its two remaining layers
        // must survive both a missing neighbour and the zero-length chord.
        for (x, key) in [(0, parts.body), (128, parts.tail_fill)] {
            skin.sprites.insert(
                key.1.into(),
                Sprite {
                    x,
                    y: 0,
                    w: 72,
                    h: 72,
                },
            );
        }
        let mut out = Vec::new();
        draw(&mut out, note, Some(&skin), NoteClips(None), 1.0, false);
        let body = &out[0];
        let tail = note.tail_pos.unwrap();
        let half_ratio = 0.5 * 72.0 / 312.0;
        assert_eq!(body.half[1], note.body_visible_px * half_ratio);
        assert_eq!(
            body.center,
            [
                tail.0 + (note.x - tail.0) * half_ratio,
                tail.1 + (note.y - tail.1) * half_ratio,
            ]
        );
        assert_eq!(body.flags, 9);
        let cap = out
            .iter()
            .find(|i| i.flags & 1 != 0 && i.uv_min[0] == 0.5)
            .unwrap();
        assert_eq!(cap.center, [tail.0, tail.1]);
        assert_eq!(cap.flags, 9);
        skin.sprites.get_mut(parts.body.1).unwrap().h = 312;
        out.clear();
        draw(&mut out, note, Some(&skin), NoteClips(None), 1.5, false);
        assert_eq!(out[0].half, [54.0, note.body_visible_px * 0.5]);
        assert_eq!(
            out[0].center,
            [(note.x + tail.0) * 0.5, (note.y + tail.1) * 0.5]
        );

        play.advance_to(time_at_frame(arrival + duration + 2));
        let scene = play.scene();
        let note = scene.notes.iter().find(|n| n.index == 19).unwrap();
        assert_eq!(note.body_visible_px, 0.0);
        out.clear();
        draw(&mut out, note, Some(&skin), NoteClips(None), 1.0, false);
        let cap = &out[0];
        assert_eq!(cap.uv_min[0], 0.5);
        assert_eq!(cap.center, [note.x, note.y]);
        assert!((note.tail_angle + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(cap.color[3], 0.550_000_1);
    }
}
