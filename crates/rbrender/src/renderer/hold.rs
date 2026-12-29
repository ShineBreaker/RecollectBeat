//! Ordinary hold body and cap (/ ) and head.

use super::note_animation::NoteClips;
use super::notes::fallback_head;
use super::primitives::{
    note_color, push_bound_sprite_rotated, push_rect, push_rotated_rect,
    push_sprite_rotated_uv_trig_atlas, rotation_sin_cos,
};
use super::skin::HotRole;
use super::{BoundSprite, Instance, Skin};
use crate::animation::Role;
use rbviewer_core::scene::{Kind, SceneNote};

type Part = HotRole;

/// A skin may replace each layer independently. Keep the four sets of names
/// static so that drawing a hold does not allocate strings per visible frame.
struct HoldParts {
    head: Part,
    head_fallback: Option<Part>,
    fill: Part,
    body: Part,
    tail: Part,
    tail_fill: Part,
}

impl HoldParts {
    fn for_note(note: &SceneNote) -> Self {
        let (head, head_fallback) = if !note.top && note.vertical {
            if note.red {
                (HotRole::LongHeadVoLocal, Some(HotRole::LongHeadLocal))
            } else {
                (HotRole::LongHeadVoOpponent, Some(HotRole::LongHeadOpponent))
            }
        } else {
            let head = match (note.top, note.red) {
                (false, true) => HotRole::LongHeadLocal,
                (false, false) => HotRole::LongHeadOpponent,
                (true, true) => HotRole::LongHeadTopLocal,
                (true, false) => HotRole::LongHeadTopOpponent,
            };
            (head, None)
        };
        let (fill, body, tail, tail_fill) = if note.top {
            (
                HotRole::LongHeadBgTop,
                HotRole::LongBodyTop,
                HotRole::LongTailTop,
                HotRole::LongTailBgTop,
            )
        } else if note.red {
            (
                HotRole::LongHeadBgLocal,
                HotRole::LongBodyLocal,
                HotRole::LongTailLocal,
                HotRole::LongTailBgLocal,
            )
        } else {
            (
                HotRole::LongHeadBgOpponent,
                HotRole::LongBodyOpponent,
                HotRole::LongTailOpponent,
                HotRole::LongTailBgOpponent,
            )
        };
        Self {
            head,
            head_fallback,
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
    srgb: super::ColorSpace,
) {
    // A missed ordinary hold does not swap to a "miss" body: the head stays pinned at the
    // judgement line, the body retracts and fades in place. The
    // bottom-edge MISS flare and caption are separate damage/judgement layers. Do not hide the
    // hold here to "fix" the overlap; the arcade keeps both visible.
    let parts = HoldParts::for_note(note);
    let alpha = note.opacity();
    let head = (note.x, note.y);
    let tail = note.tail_pos.unwrap_or(head);
    let tint = match note.tint {
        Some(t) => [t[0], t[1], t[2], alpha],
        None => [1.0, 1.0, 1.0, alpha],
    };
    let luma_tint = if note.tint.is_some() {
        super::LUMA_TINT
    } else {
        0
    };
    let color = note_color(Kind::Long, note);
    let (tail_sin, tail_cos) = rotation_sin_cos(note.tail_angle);
    let (body_sin, body_cos) = rotation_sin_cos(note.body_angle);
    let draw_sprite = |out: &mut Vec<_>,
                       role: Part,
                       pos: (f32, f32),
                       sin: f32,
                       cos: f32,
                       chord: Option<f32>,
                       additive| {
        let Some(sk) = skin else { return false };
        let Some((s, uv)) = sk
            .hot_uv(role)
            .filter(|(s, _)| s.sprite.w > 0 && s.sprite.h > 0)
        else {
            return false;
        };
        // anchors the body at its top centre (the tail).
        // scales its native height by the chord / 312.
        let ((x, y), height) = if let Some(length) = chord {
            let ratio = s.sprite.h as f32 / 312.0;
            let center = (
                tail.0 + (head.0 - tail.0) * (ratio * 0.5),
                tail.1 + (head.1 - tail.1) * (ratio * 0.5),
            );
            (center, length * ratio)
        } else {
            (pos, s.sprite.h as f32 * scale)
        };
        push_sprite_rotated_uv_trig_atlas(
            out,
            x,
            y,
            s.sprite.w as f32 * scale,
            height,
            uv,
            tint,
            srgb,
            sin,
            cos,
            additive,
            s.fallback,
        );
        if let Some(instance) = out.last_mut() {
            // All hold elements lie on the tilted track so perspective foreshortens them.
            instance.proj_mode = super::PROJ_PLANAR;
            if luma_tint != 0 {
                instance.flags |= luma_tint;
            }
        }
        true
    };
    let length = note.body_visible_px;
    if length > 0.0 {
        let center = ((head.0 + tail.0) * 0.5, (head.1 + tail.1) * 0.5);
        if !draw_sprite(
            out,
            parts.body,
            tail,
            tail_sin,
            tail_cos,
            Some(length),
            true,
        ) {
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

    // Pool 0x1e is drawn above the strip at AFP priority 39.
    if let Some(age) = note.light_age {
        if !clips.sprite(out, Role::HoldLoop, head, age, 1.0, 0.0, alpha)
            && !skin.is_some_and(|skin| contact_light(out, skin, head, age, tint, luma_tint, srgb))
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
            if let Some(inst) = out.last_mut() {
                inst.proj_mode = super::PROJ_PLANAR;
            }
        }
    }

    // enables both cap sprites at initialization. They remain at
    // the tail even when the head is still waiting or the strip is fully retracted.
    let fill = draw_sprite(out, parts.tail_fill, tail, tail_sin, tail_cos, None, true);
    // Both fills have priority 0x3d. The opaque cap rim (0x28) covers them.
    // also sets additive blending on the head background.
    if !draw_sprite(out, parts.fill, head, body_sin, body_cos, None, true) {
        let (flipped_sin, flipped_cos) = rotation_sin_cos(note.body_angle + std::f32::consts::PI);
        draw_sprite(
            out,
            parts.tail_fill,
            head,
            flipped_sin,
            flipped_cos,
            None,
            true,
        );
    }
    let rim = draw_sprite(out, parts.tail, tail, tail_sin, tail_cos, None, false);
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
        if let Some(inst) = out.last_mut() {
            inst.proj_mode = super::PROJ_PLANAR;
        }
    }
    if !draw_sprite(out, parts.head, head, body_sin, body_cos, None, false) {
        let alt_drawn = parts
            .head_fallback
            .is_some_and(|role| draw_sprite(out, role, head, body_sin, body_cos, None, false));
        if !alt_drawn {
            fallback_head(out, note, scale, srgb);
        }
    }
    // Tail particles occupy AFP priority 63, above the rim and head.
    if let Some(age) = note.light_age {
        let role = if note.red {
            Role::LongTailRed
        } else {
            Role::LongTailBlue
        };
        if !clips.sprite(out, role, tail, age, scale, note.tail_angle, alpha) && age % 4 < 2 {
            // : two visible steps, two blank, starting on contact. The
            // built-in 130-square canvas includes the offset towards the cap.
            let key = if note.red {
                HotRole::HoldTailLightRed
            } else {
                HotRole::HoldTailLightBlue
            };
            draw_sprite(out, key, tail, tail_sin, tail_cos, None, true);
        }
    }
}

/// : the head loop has three additive layers and its own 60-step clock.
pub(super) fn contact_light(
    out: &mut Vec<Instance>,
    skin: &Skin,
    (x, y): (f32, f32),
    age: i32,
    color: [f32; 4],
    luma_tint: u32,
    srgb: super::ColorSpace,
) -> bool {
    let tick = age.rem_euclid(60) as u32;
    let start = out.len();
    let mut draw = |bound: &BoundSprite, scale: f32, angle: f32| {
        push_bound_sprite_rotated(
            out,
            x,
            y,
            bound.sprite.w as f32 * scale,
            bound.sprite.h as f32 * scale,
            bound,
            color,
            srgb,
            angle,
            true,
        );
        if luma_tint != 0 {
            if let Some(instance) = out.last_mut() {
                instance.flags |= luma_tint;
            }
        }
    };
    if let Some(cell) = skin
        .hot_bound(HotRole::HoldLoopSparks)
        .and_then(|s| s.cell(tick / 2, 6, 5))
    {
        draw(&cell, 1.8, 0.0);
    }
    if let Some(ring) = skin.hot_bound(HotRole::HoldLoopRing) {
        // The last placement retains the preceding rotation terms and adjusts
        // its scale. It does not land at zero degrees until the next cycle.
        let (size, angle) = if tick == 59 {
            (0.8045, -6.067_f32.to_radians())
        } else {
            (0.8, std::f32::consts::TAU * tick as f32 / 59.0)
        };
        draw(ring, size, angle);
    }
    if let Some(glow) = skin.hot_bound(HotRole::HoldLoopGlow) {
        let size = if tick <= 30 {
            0.8 - 0.2 * tick as f32 / 30.0
        } else {
            0.6 + 0.2 * (tick - 30) as f32 / 29.0
        };
        draw(glow, size, 0.0);
    }
    for inst in &mut out[start..] {
        inst.proj_mode = super::PROJ_PLANAR;
    }
    out.len() > start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::ColorSpace;
    use crate::renderer::Sprite;
    use rbviewer_core::{time_at_frame, Mode, Options, Playback};

    #[test]
    fn hold_parts_lie_on_the_track_plane() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(chart, Options::default()).unwrap();
        play.advance_to(time_at_frame(play.runtime().note(19).arrival() - 5))
            .unwrap();
        let scene = play.scene();
        let note = scene.notes.iter().find(|n| n.index == 19).unwrap();
        assert!(note.body_visible_px > 50.0);
        let skin = Skin::builtin();
        let mut out = Vec::new();
        draw(
            &mut out,
            note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let body_uv = skin.hot_uv(HotRole::LongBodyLocal).unwrap().1;
        let is_body = |i: &Instance| (i.uv_min[0] - body_uv[0]).abs() < 1e-5;
        assert!(out.iter().any(is_body));
        assert!(out.iter().all(|i| i.proj_mode == super::super::PROJ_PLANAR));

        // Fallback heads, tail caps and contact lights also stay on the track plane.
        let mut fallback = Vec::new();
        draw(
            &mut fallback,
            note,
            None,
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        assert!(!fallback.is_empty());
        assert!(fallback
            .iter()
            .all(|i| i.proj_mode == super::super::PROJ_PLANAR));
    }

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
            fallback: None,
            hot: Default::default(),
        };
        let _ = play.advance_to(time_at_frame(arrival));
        let scene = play.scene();
        let note = scene.notes.iter().find(|n| n.index == 19).unwrap();
        let parts = HoldParts::for_note(note);
        // The skin has neither a head nor a tail rim. Its two remaining layers
        // must survive both a missing neighbour and the zero-length chord.
        for (x, key) in [(0, parts.body), (128, parts.tail_fill)] {
            skin.sprites.insert(
                key.names().1.unwrap().into(),
                Sprite {
                    x,
                    y: 0,
                    w: 72,
                    h: 72,
                },
            );
        }
        let mut out = Vec::new();
        draw(
            &mut out,
            note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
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
        skin.sprites
            .get_mut(parts.body.names().1.unwrap())
            .unwrap()
            .h = 312;
        skin.invalidate_hot();
        out.clear();
        draw(
            &mut out,
            note,
            Some(&skin),
            NoteClips(None),
            1.5,
            ColorSpace::Linear,
        );
        assert_eq!(out[0].half, [54.0, note.body_visible_px * 0.5]);
        assert_eq!(
            out[0].center,
            [(note.x + tail.0) * 0.5, (note.y + tail.1) * 0.5]
        );

        let _ = play.advance_to(time_at_frame(arrival + duration + 2));
        let scene = play.scene();
        let note = scene.notes.iter().find(|n| n.index == 19).unwrap();
        assert_eq!(note.body_visible_px, 0.0);
        out.clear();
        draw(
            &mut out,
            note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let cap = &out[0];
        assert_eq!(cap.uv_min[0], 0.5);
        assert_eq!(cap.center, [note.x, note.y]);
        assert!((note.tail_angle + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(cap.color[3], 0.550_000_1);
    }

    #[test]
    fn vertical_hold_head_uses_vo_role_with_long_head_fallback() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(
            chart,
            Options {
                mode: Mode::Preview,
                ..Options::default()
            },
        )
        .unwrap();
        play.advance_to(time_at_frame(play.runtime().note(19).arrival() - 5))
            .unwrap();
        let mut note = play
            .scene()
            .notes
            .into_iter()
            .find(|n| n.index == 19)
            .unwrap();
        note.vertical = true;
        let skin = Skin::builtin();
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let vo_uv = skin.hot_uv(HotRole::LongHeadVoLocal).unwrap().1;
        assert!(out.iter().any(|i| (i.uv_min[0] - vo_uv[0]).abs() < 1e-5));

        let mut partial = Skin {
            sprites: Default::default(),
            roles: Default::default(),
            score_panel: Default::default(),
            has_counter_row: false,
            atlas_w: 256,
            atlas_h: 256,
            fallback: None,
            hot: Default::default(),
        };
        let local_head = skin.hot_uv(HotRole::LongHeadLocal).unwrap().0.sprite;
        partial.roles.insert("long_head_local".into(), local_head);
        out.clear();
        draw(
            &mut out,
            &note,
            Some(&partial),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let local_uv = partial.hot_uv(HotRole::LongHeadLocal).unwrap().1;
        assert!(out.iter().any(|i| (i.uv_min[0] - local_uv[0]).abs() < 1e-5));
    }

    #[test]
    fn hold_head_and_tail_cap_are_non_additive_while_body_and_fill_stay_additive() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(
            chart,
            Options {
                mode: Mode::Preview,
                ..Options::default()
            },
        )
        .unwrap();
        let note_index: u32 = 19;
        let arrival = play.runtime().note(note_index as usize).arrival();
        play.advance_to(time_at_frame(arrival - 5)).unwrap();
        let mut note = play
            .scene()
            .notes
            .into_iter()
            .find(|n| n.index == note_index)
            .unwrap();
        // Keep the note vertical to cover the VO head path too.
        note.vertical = true;

        let skin = Skin::builtin();
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );

        let body_uv = skin.hot_uv(HotRole::LongBodyLocal).unwrap().1;
        let body: Vec<_> = out
            .iter()
            .filter(|i| {
                (i.uv_min[0] - body_uv[0]).abs() < 1e-5 && (i.uv_max[0] - body_uv[2]).abs() < 1e-5
            })
            .collect();
        assert!(!body.is_empty(), "body should be drawn");
        assert!(
            body.iter().all(|i| i.flags & 8 != 0),
            "long body must remain additive"
        );

        let tail_fill_uv = skin.hot_uv(HotRole::LongTailBgLocal).unwrap().1;
        let tail_fills: Vec<_> = out
            .iter()
            .filter(|i| {
                (i.uv_min[0] - tail_fill_uv[0]).abs() < 1e-5
                    && (i.uv_max[0] - tail_fill_uv[2]).abs() < 1e-5
            })
            .collect();
        assert!(!tail_fills.is_empty(), "tail fill should be drawn");
        assert!(
            tail_fills.iter().all(|i| i.flags & 8 != 0),
            "tail fill must remain additive"
        );

        let head_uv = skin.hot_uv(HotRole::LongHeadVoLocal).unwrap().1;
        let heads: Vec<_> = out
            .iter()
            .filter(|i| {
                (i.uv_min[0] - head_uv[0]).abs() < 1e-5 && (i.uv_max[0] - head_uv[2]).abs() < 1e-5
            })
            .collect();
        assert!(!heads.is_empty(), "vo head should be drawn");
        assert!(
            heads.iter().all(|i| i.flags & 8 == 0),
            "head must be non-additive"
        );

        let tail_uv = skin.hot_uv(HotRole::LongTailLocal).unwrap().1;
        let tails: Vec<_> = out
            .iter()
            .filter(|i| {
                (i.uv_min[0] - tail_uv[0]).abs() < 1e-5 && (i.uv_max[0] - tail_uv[2]).abs() < 1e-5
            })
            .collect();
        assert!(!tails.is_empty(), "tail cap should be drawn");
        assert!(
            tails.iter().all(|i| i.flags & 8 == 0),
            "tail cap must be non-additive"
        );
    }
}
