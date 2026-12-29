//! Switch body, boundary artwork and head (/ ).

use super::note_animation::{switch_body, switch_head, NoteClips};
use super::primitives::{
    note_color, push_rotated_rect, push_sprite_rotated_uv_trig_atlas, rotation_sin_cos,
};
use super::skin::HotRole;
use super::{Instance, Skin};
use crate::animation::Role;
use rbviewer_core::scene::{Kind, SceneNote};

/// Under Synesthesia, darken OFF switch segments and OFF heads/markers so ON and OFF remain
/// unmistakably distinguishable even though both share the note's beat-snapped hue.
const SYNESTHESIA_OFF_BODY_SHADE: f32 = 0.30;
const SYNESTHESIA_OFF_BODY_ALPHA: f32 = 0.65;
const SYNESTHESIA_OFF_HEAD_SHADE: f32 = 0.34;
/// Target logical pixel height per sub-segment when a SwitchLong body straddles the Hidden
/// fade band, giving a smooth gradient without visible stepping while upper segments stay crisp.
const HIDDEN_SWITCH_SLICE_PX: f32 = 16.0;
const HIDDEN_SWITCH_MIN_SLICES: usize = 8;
const HIDDEN_SWITCH_MAX_SLICES: usize = 48;

pub(super) fn draw(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    clips: NoteClips,
    scale: f32,
    srgb: super::ColorSpace,
) {
    let (art_sin, art_cos) = rotation_sin_cos(note.body_angle);
    let tinted = note.tint.is_some();
    let tint = note.tint.map_or([1.0, 1.0, 1.0], |t| [t[0], t[1], t[2]]);
    let art = SwitchArt {
        tint,
        tinted,
        skin,
        clips,
        scale,
        srgb,
        angle: note.body_angle,
        sin: art_sin,
        cos: art_cos,
    };
    let head = (note.x, note.y);
    let opacity = note.opacity();
    let fill = switch_fill(note.light_age);
    let color = note_color(Kind::SwitchLong, note);
    let mut previous = head;
    let (sin, cos) = art.angle.sin_cos();

    for (i, &end) in note.switch_chain.iter().enumerate() {
        let start = std::mem::replace(&mut previous, end);
        let length = (start.0 - end.0).hypot(start.1 - end.1);
        if length == 0.0 {
            continue;
        }
        let a_start = note.spatial_visibility_at(start.1);
        let a_end = note.spatial_visibility_at(end.1);
        if a_start <= 0.0 && a_end <= 0.0 {
            continue;
        }
        let uniform_vis = (a_start - a_end).abs() < 1e-4;
        // anchors at bottom centre. scales the entire
        // canvas (including transparent margins) against a 312-pixel body.
        let center = |height| (start.0 - sin * height * 0.5, start.1 - cos * height * 0.5);
        let role = switch_body(i);
        let clip = clips.layer(role).filter(|_| !tinted && uniform_vis);
        if let Some(layer) = clip {
            let height = layer.size[1] * (length / 312.0);
            let (x, y) = center(height);
            let index = out.len();
            push_rotated_rect(
                out,
                x,
                y,
                layer.size[0] * scale,
                height,
                0.0,
                [1.0, 1.0, 1.0, opacity * a_start],
                srgb,
                art.angle,
            );
            clips.tag(
                out,
                index,
                role,
                layer
                    .frames
                    .switch_tick(note.age, note.switch_on_age, note.switch_off_age),
            );
            continue;
        }
        let on = i.is_multiple_of(2);
        let role = if on {
            HotRole::SwitchBodyOn
        } else {
            HotRole::SwitchBodyOff
        };
        let seg_art = if !on && tinted {
            art.with_tint_scale(SYNESTHESIA_OFF_BODY_SHADE)
        } else {
            art
        };
        let seg_alpha_scale = if !on && tinted {
            SYNESTHESIA_OFF_BODY_ALPHA
        } else {
            1.0
        };
        let fallback_shade = if on {
            0.62
        } else if tinted {
            0.20
        } else {
            0.62 * 0.58
        };
        if uniform_vis {
            // A static skin supplies one whole segment regardless of its image resolution.
            let pos = center(length);
            let seg_opacity = opacity * a_start * seg_alpha_scale;
            let first = out.len();
            if !seg_art.atlas(out, role, pos, Some(length), seg_opacity) {
                push_rotated_rect(
                    out,
                    pos.0,
                    pos.1,
                    92.0 * scale,
                    length,
                    10.0,
                    [
                        color[0] * fallback_shade,
                        color[1] * fallback_shade,
                        color[2] * fallback_shade,
                        seg_opacity,
                    ],
                    srgb,
                    art.angle,
                );
            }
            apply_fill(out, first, fill);
        } else {
            let slices = ((length / HIDDEN_SWITCH_SLICE_PX).ceil() as usize)
                .clamp(HIDDEN_SWITCH_MIN_SLICES, HIDDEN_SWITCH_MAX_SLICES);
            let slice_len = length / slices as f32;
            for slice in 0..slices {
                let t0 = slice as f32 / slices as f32;
                let t1 = (slice + 1) as f32 / slices as f32;
                let t_mid = 0.5 * (t0 + t1);
                let pos = (
                    end.0 + (start.0 - end.0) * t_mid,
                    end.1 + (start.1 - end.1) * t_mid,
                );
                let slice_vis = note.spatial_visibility_at(pos.1);
                if slice_vis <= 0.0 {
                    continue;
                }
                let slice_opacity = opacity * slice_vis * seg_alpha_scale;
                let first = out.len();
                if !seg_art.atlas_subslice(out, role, pos, slice_len, t0, t1, slice_opacity) {
                    push_rotated_rect(
                        out,
                        pos.0,
                        pos.1,
                        92.0 * scale,
                        slice_len,
                        0.0,
                        [
                            color[0] * fallback_shade,
                            color[1] * fallback_shade,
                            color[2] * fallback_shade,
                            slice_opacity,
                        ],
                        srgb,
                        art.angle,
                    );
                }
                apply_fill(out, first, fill);
            }
        }
    }

    // shows the semicircle only for the final ON segment.
    let marks = note.switch_marks.as_slice();
    let marks = if marks.len() % 2 == 1 {
        let Some((cap, others)) = marks.split_last() else {
            return;
        };
        if let Some(pos) = *cap {
            let tail_opacity = opacity * note.spatial_visibility_at(pos.1);
            if tail_opacity > 0.0 {
                art.tail(out, note, pos, fill, tail_opacity);
            }
        }
        others
    } else {
        marks
    };
    // Boundary clips retain their initial label. The separate head plays its
    // light label after contact.
    for (i, mark) in marks.iter().enumerate() {
        if let Some(pos) = *mark {
            let mark_opacity = opacity * note.spatial_visibility_at(pos.1);
            if mark_opacity <= 0.0 {
                continue;
            }
            art.marker(
                out,
                pos,
                if i.is_multiple_of(2) {
                    crate::SwitchState::Off
                } else {
                    crate::SwitchState::On
                },
                !note.age,
                mark_opacity,
            );
        }
    }
    // requests OFF on each unlit head draw. With no such label
    // in a custom clip the lookup is a no-op (libafp ).
    let head_opacity = opacity * note.spatial_visibility_at(head.1);
    if head_opacity <= 0.0 {
        return;
    }
    let state = if note.switch_on {
        crate::SwitchState::On
    } else {
        crate::SwitchState::Off
    };
    let head_tick = clips
        .layer(switch_head(state))
        .map_or(note.light_age.unwrap_or(-1), |layer| {
            // While lit, the final unlit draw was the step before the ON command.
            layer.frames.switch_tick(
                note.age,
                note.switch_on_age,
                note.light_age.map_or(0, |age| age + 1),
            )
        });
    art.marker(out, head, state, head_tick, head_opacity);
}

// : a label change reaches every segment and the tail background together.
// The original fill has two additive copies of the same bitmap.
fn switch_fill(age: Option<i32>) -> [f32; 2] {
    let Some(age) = age else {
        return [128.0 / 255.0, 0.0];
    };
    // The exported ON label updates the highlight on the first frame after
    // the ON command: 5, 11,..., 89 at age 15, then back down to 0 at age
    // 32. Starting at age - 1 would put the whole envelope one step late.
    let phase = age.max(0) % 32;
    let envelope = if phase <= 15 {
        phase as f32 / 15.0
    } else {
        (32 - phase) as f32 / 17.0
    };
    [1.0, (envelope * (256.0 * 0.35)).trunc() / 255.0]
}

fn apply_fill(out: &mut Vec<Instance>, first: usize, [base, pulse]: [f32; 2]) {
    let Some(instance) = out.get_mut(first) else {
        return;
    };
    // Textured fills already selected their per-sprite blend.
    if instance.flags & 1 == 0 {
        instance.flags |= 8;
    }
    let opacity = instance.color[3];
    instance.color[3] = opacity * base;
    if pulse > 0.0 {
        let mut highlight = *instance;
        highlight.color[3] = opacity * pulse;
        out.push(highlight);
    }
}

#[derive(Clone, Copy)]
struct SwitchArt<'a> {
    tint: [f32; 3],
    tinted: bool,
    skin: Option<&'a Skin>,
    clips: NoteClips<'a>,
    scale: f32,
    srgb: super::ColorSpace,
    angle: f32,
    sin: f32,
    cos: f32,
}

impl SwitchArt<'_> {
    fn with_tint_scale(&self, factor: f32) -> Self {
        if !self.tinted {
            return *self;
        }
        Self {
            tint: [
                self.tint[0] * factor,
                self.tint[1] * factor,
                self.tint[2] * factor,
            ],
            ..*self
        }
    }

    fn atlas(
        &self,
        out: &mut Vec<Instance>,
        role: HotRole,
        (x, y): (f32, f32),
        height: Option<f32>,
        alpha: f32,
    ) -> bool {
        let Some(skin) = self.skin else { return false };
        let Some((bound, uv)) = skin.hot_uv(role) else {
            return false;
        };
        push_sprite_rotated_uv_trig_atlas(
            out,
            x,
            y,
            bound.logical_w * self.scale,
            height.unwrap_or(bound.logical_h * self.scale),
            uv,
            [self.tint[0], self.tint[1], self.tint[2], alpha],
            self.srgb,
            self.sin,
            self.cos,
            height.is_some()
                || matches!(
                    role,
                    HotRole::SwitchTailBgTop
                        | HotRole::SwitchTailBgLocal
                        | HotRole::SwitchTailBgOpponent
                ),
            Some(bound),
        );
        if self.tinted {
            if let Some(instance) = out.last_mut() {
                instance.flags |= super::LUMA_TINT;
            }
        }
        true
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Sub-sliced switch body takes explicit role, position, span, UV range, and alpha."
    )]
    fn atlas_subslice(
        &self,
        out: &mut Vec<Instance>,
        role: HotRole,
        (x, y): (f32, f32),
        height: f32,
        t0: f32,
        t1: f32,
        alpha: f32,
    ) -> bool {
        let Some(skin) = self.skin else { return false };
        let Some((bound, uv)) = skin.hot_uv(role) else {
            return false;
        };
        let v0 = uv[1] + (uv[3] - uv[1]) * t0;
        let v1 = uv[1] + (uv[3] - uv[1]) * t1;
        push_sprite_rotated_uv_trig_atlas(
            out,
            x,
            y,
            bound.logical_w * self.scale,
            height,
            [uv[0], v0, uv[2], v1],
            [self.tint[0], self.tint[1], self.tint[2], alpha],
            self.srgb,
            self.sin,
            self.cos,
            true,
            Some(bound),
        );
        if self.tinted {
            if let Some(instance) = out.last_mut() {
                instance.flags |= super::LUMA_TINT;
            }
        }
        true
    }

    fn atlas_untinted(
        &self,
        out: &mut Vec<Instance>,
        role: HotRole,
        (x, y): (f32, f32),
        height: Option<f32>,
        alpha: f32,
    ) -> bool {
        let Some(skin) = self.skin else { return false };
        let Some((bound, uv)) = skin.hot_uv(role) else {
            return false;
        };
        push_sprite_rotated_uv_trig_atlas(
            out,
            x,
            y,
            bound.logical_w * self.scale,
            height.unwrap_or(bound.logical_h * self.scale),
            uv,
            [1.0, 1.0, 1.0, alpha],
            self.srgb,
            self.sin,
            self.cos,
            false,
            Some(bound),
        );
        true
    }

    fn tail(
        &self,
        out: &mut Vec<Instance>,
        note: &SceneNote,
        pos: (f32, f32),
        fill: [f32; 2],
        opacity: f32,
    ) {
        let (bg, rim) = if note.top {
            (HotRole::SwitchTailBgTop, HotRole::SwitchTailTop)
        } else if note.red {
            (HotRole::SwitchTailBgLocal, HotRole::SwitchTailLocal)
        } else {
            (HotRole::SwitchTailBgOpponent, HotRole::SwitchTailOpponent)
        };
        let tick = self.clips.layer(Role::SwitchTail).map_or(0, |layer| {
            layer
                .frames
                .switch_tick(note.age, note.switch_on_age, note.switch_off_age)
        });
        let animated = !self.tinted
            && self.clips.sprite(
                out,
                Role::SwitchTail,
                pos,
                tick,
                self.scale,
                self.angle,
                opacity,
            );
        let first = out.len();
        let background = animated || self.atlas(out, bg, pos, None, opacity);
        if background && !animated {
            apply_fill(out, first, fill);
        }
        let edge = self.atlas(out, rim, pos, None, opacity);
        if let Some(age) = note.light_age {
            self.clips.sprite(
                out,
                Role::SwitchLongTail,
                pos,
                age,
                self.scale,
                self.angle,
                opacity,
            );
        }
        if !background && !edge {
            let mut color = note_color(Kind::SwitchLong, note);
            color[3] = opacity;
            self.disc(out, pos, color);
            apply_fill(out, first, fill);
        }
    }

    fn marker(
        &self,
        out: &mut Vec<Instance>,
        pos: (f32, f32),
        state: crate::SwitchState,
        tick: i32,
        opacity: f32,
    ) {
        if !self.tinted
            && self.clips.sprite(
                out,
                switch_head(state),
                pos,
                tick,
                self.scale,
                self.angle,
                opacity,
            )
        {
            return;
        }
        let on = state.is_on();
        let key = if on {
            HotRole::SwitchHeadOn
        } else {
            HotRole::SwitchHeadOff
        };
        let disc_art = if !on && self.tinted {
            self.with_tint_scale(SYNESTHESIA_OFF_HEAD_SHADE)
        } else {
            *self
        };
        if !disc_art.atlas(out, key, pos, None, opacity) {
            let tint = if self.tinted {
                [
                    disc_art.tint[0],
                    disc_art.tint[1],
                    disc_art.tint[2],
                    opacity,
                ]
            } else if on {
                [1.0, 0.78, 0.25, opacity]
            } else {
                [0.66, 0.32, 0.82, opacity]
            };
            self.disc(out, pos, tint);
        }
        // : both head movies keep the base at full object opacity. The
        // ten-step pulse and forty-step rotating glint are separate children.
        if tick >= 0 {
            let (alpha, rotation) = switch_head_pulse(tick);
            let highlight = if on {
                HotRole::SwitchHeadOnHighlight
            } else {
                key
            };
            let pulse_scale = if !on && self.tinted { 0.5 } else { 1.0 };
            if disc_art.atlas(out, highlight, pos, None, opacity * alpha * pulse_scale)
                && self
                    .skin
                    .and_then(|s| s.hot_bound(highlight))
                    .is_none_or(|b| b.additive.is_none())
            {
                if let Some(instance) = out.last_mut() {
                    instance.flags |= 8;
                }
            }
            let angle = self.angle - rotation;
            let (sin, cos) = rotation_sin_cos(angle);
            let glint_art = if !on && self.tinted {
                self.with_tint_scale(0.45)
            } else {
                *self
            };
            let rotating = Self {
                angle,
                sin,
                cos,
                ..glint_art
            };
            if rotating.atlas(out, HotRole::SwitchHeadGlint, pos, None, opacity)
                && self
                    .skin
                    .and_then(|s| s.hot_bound(HotRole::SwitchHeadGlint))
                    .is_none_or(|b| b.additive.is_none())
            {
                if let Some(instance) = out.last_mut() {
                    instance.flags |= 8;
                }
            }
        }
        if !on {
            self.atlas_untinted(out, HotRole::SwitchHeadOffOverlay, pos, None, opacity);
        }
    }

    fn disc(&self, out: &mut Vec<Instance>, (x, y): (f32, f32), tint: [f32; 4]) {
        let size = 72.0 * self.scale;
        push_rotated_rect(
            out,
            x,
            y,
            size,
            size,
            size * 0.5,
            tint,
            self.srgb,
            self.angle,
        );
    }
}

// The exported head movie places its 0.4 highlight and identity rotation at
// the ON label's first frame, then updates both on each following step.
fn switch_head_pulse(tick: i32) -> (f32, f32) {
    let phase = tick.max(0);
    let distance = (phase % 10 - 5).unsigned_abs() as f32;
    let alpha = (256.0 * (0.1 + 0.06 * distance)).trunc() / 255.0;
    let rotation = (phase % 40) as f32 * std::f32::consts::PI / 40.0;
    (alpha, rotation)
}

#[cfg(test)]
mod tests {
    use super::{draw, switch_fill, switch_head_pulse};
    use crate::renderer::note_animation::NoteClips;
    use crate::renderer::{ColorSpace, Skin, Sprite};
    use rbviewer_core::scene::Kind;
    use rbviewer_core::{time_at_frame, Options, Playback, SceneNote};

    fn switch_note() -> SceneNote {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(chart, Options::default()).unwrap();
        let _ = play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
        let mut note = play.scene().notes.remove(0);
        note.kind = Kind::SwitchLong.code();
        note.head_kind = Kind::SwitchLong;
        note.local = true;
        note.top = false;
        note.red = true;
        note.x = 384.0;
        note.y = 650.0;
        note.waiting = false;
        note.age = 20;
        note.light_age = None;
        note.switch_on_age = None;
        note.switch_off_age = 20;
        note.switch_on = false;
        note.body_angle = 0.0;
        note.switch_chain = vec![(384.0, 500.0), (384.0, 350.0), (384.0, 200.0)];
        note.switch_marks = vec![
            Some((384.0, 500.0)),
            Some((384.0, 350.0)),
            Some((384.0, 200.0)),
        ];
        note
    }

    fn switch_skin(body_height: u32) -> Skin {
        let sprite = |x, w, h| Sprite { x, y: 0, w, h };
        Skin {
            sprites: [
                ("swich_long_body_on".into(), sprite(0, 92, body_height)),
                ("swich_long_body_off".into(), sprite(100, 92, body_height)),
                ("swich_on".into(), sprite(200, 72, 72)),
                ("swich_off_00".into(), sprite(300, 72, 72)),
                ("long_tail_bg_switch".into(), sprite(400, 72, 72)),
                ("long_tail_switch".into(), sprite(500, 72, 72)),
            ]
            .into_iter()
            .collect(),
            roles: Default::default(),
            atlas_w: 1024,
            atlas_h: 1024,
            style: Default::default(),
            fallback: None,
            hot: Default::default(),
        }
    }

    #[test]
    fn switch_alpha_override_survives_the_fill_pulse() {
        let mut note = switch_note();
        note.light_age = Some(12);
        let mut skin = switch_skin(312);
        let metadata = serde_json::json!({"switch_body_on":{"logical_size":[48,312],"filter":"nearest","blend":"alpha"}});
        skin.style = std::sync::Arc::new(crate::renderer::style::Studio::new(
            serde_json::from_value(metadata).unwrap(),
            None,
        ));
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.,
            ColorSpace::Linear,
        );
        for part in &out[..2] {
            assert_eq!(part.half, [24., 75.]);
            assert_eq!(part.flags & (8 | 32), 32);
        }
        assert_ne!(out[2].flags & 8, 0);
    }

    #[test]
    fn static_fill_matches_the_exported_switch_highlight_cycle() {
        let expected = [
            0, 5, 11, 17, 23, 29, 35, 41, 47, 53, 59, 65, 71, 77, 83, 89, 84, 79, 73, 68, 63, 57,
            52, 47, 42, 36, 31, 26, 21, 15, 10, 5, 0,
        ];
        for (age, &alpha) in expected.iter().enumerate() {
            let [base, pulse] = switch_fill(Some(age as i32));
            assert_eq!(base, 1.0);
            assert_eq!((pulse * 255.0) as u8, alpha, "age {age}");
        }
        assert_eq!(switch_fill(None), [128.0 / 255.0, 0.0]);
    }

    #[test]
    fn static_head_pulse_matches_the_exported_ten_step_cycle() {
        let expected = [102, 87, 71, 56, 40, 25, 40, 56, 71, 87];
        for (tick, &alpha) in expected.iter().enumerate() {
            let (pulse, rotation) = switch_head_pulse(tick as i32);
            assert_eq!((pulse * 255.0) as u8, alpha, "tick {tick}");
            assert!(
                (rotation - tick as f32 * std::f32::consts::PI / 40.0).abs() < 1e-6,
                "tick {tick}"
            );
        }
        let (_, rotation) = switch_head_pulse(40);
        assert_eq!(rotation, 0.0);
    }

    #[test]
    fn static_switch_bodies_anchor_at_the_head_and_alternate_on_off() {
        let skin = switch_skin(312);
        let mut note = switch_note();
        note.light_age = Some(15);
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let bodies: Vec<_> = out.iter().filter(|i| i.half == [46.0, 75.0]).collect();
        assert_eq!(bodies.len(), 6);
        for (center_y, uv_x) in [(575.0, 0.0), (425.0, 100.0 / 1024.0), (275.0, 0.0)] {
            let pair: Vec<_> = bodies
                .iter()
                .filter(|i| i.center == [384.0, center_y])
                .collect();
            assert_eq!(pair.len(), 2, "y={center_y}");
            assert!(pair.iter().all(|i| i.uv_min[0] == uv_x));
            let mut alphas: Vec<_> = pair.iter().map(|i| i.color[3]).collect();
            alphas.sort_by(f32::total_cmp);
            assert_eq!(alphas, [89.0 / 255.0, 1.0]);
        }

        note.light_age = None;
        out.clear();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let bodies: Vec<_> = out.iter().filter(|i| i.half == [46.0, 75.0]).collect();
        assert_eq!(bodies.len(), 3);
        assert!(bodies.iter().all(|i| i.color[3] == 128.0 / 255.0));
    }

    #[test]
    fn static_switch_body_fills_the_segment_regardless_of_sprite_height() {
        let skin = switch_skin(156);
        let note = switch_note();
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let bodies: Vec<_> = out.iter().filter(|i| i.half == [46.0, 75.0]).collect();
        assert_eq!(bodies.len(), 3);
        for (center_y, uv_x) in [(575.0, 0.0), (425.0, 100.0 / 1024.0), (275.0, 0.0)] {
            let body = bodies
                .iter()
                .find(|i| i.center == [384.0, center_y])
                .unwrap();
            assert_eq!(body.uv_min[0], uv_x);
            assert_eq!(body.uv_max[1], 156.0 / 1024.0);
        }
    }

    #[test]
    fn static_switch_tail_cap_and_head_follow_their_labels() {
        let skin = switch_skin(312);
        let mut note = switch_note();
        note.switch_marks.truncate(2);
        note.switch_on = true;
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let head = out.iter().find(|i| i.center == [384.0, 650.0]).unwrap();
        assert_eq!(head.uv_min[0], 200.0 / 1024.0);
        assert_eq!(
            out.iter().filter(|i| i.uv_min[0] == 200.0 / 1024.0).count(),
            2
        );
        assert_eq!(
            out.iter().filter(|i| i.uv_min[0] == 300.0 / 1024.0).count(),
            1
        );
        assert_eq!(
            out.iter().filter(|i| i.uv_min[0] == 400.0 / 1024.0).count(),
            0
        );

        note.switch_on = false;
        note.switch_marks.push(Some((384.0, 200.0)));
        out.clear();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let head = out.iter().find(|i| i.center == [384.0, 650.0]).unwrap();
        assert_eq!(head.uv_min[0], 300.0 / 1024.0);
        assert_eq!(
            out.iter().filter(|i| i.uv_min[0] == 200.0 / 1024.0).count(),
            1
        );
        assert_eq!(
            out.iter().filter(|i| i.uv_min[0] == 300.0 / 1024.0).count(),
            2
        );
        assert_eq!(
            out.iter().filter(|i| i.uv_min[0] == 400.0 / 1024.0).count(),
            1
        );
        assert_eq!(
            out.iter().filter(|i| i.uv_min[0] == 500.0 / 1024.0).count(),
            1
        );
    }

    #[test]
    fn synesthesia_darkens_off_segments_and_off_markers_relative_to_on() {
        let mut skin = switch_skin(312);
        skin.sprites.insert(
            "swich_off_01".into(),
            Sprite {
                x: 600,
                y: 0,
                w: 72,
                h: 72,
            },
        );
        let mut note = switch_note();
        note.tint = Some([1.0, 0.82, 0.24, 1.0]);
        note.switch_on = false;

        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let on_body = out
            .iter()
            .find(|i| i.half == [46.0, 75.0] && i.uv_min[0] == 0.0)
            .expect("ON body present");
        let off_body = out
            .iter()
            .find(|i| i.half == [46.0, 75.0] && i.uv_min[0] == 100.0 / 1024.0)
            .expect("OFF body present");
        assert!(
            off_body.color[0] < on_body.color[0] * 0.4,
            "OFF segment RGB must be visibly darker than ON under Synesthesia: off={:?} on={:?}",
            off_body.color,
            on_body.color
        );
        assert!(
            off_body.color[3] < on_body.color[3] * 0.8,
            "OFF segment alpha dimmed under Synesthesia: off={} on={}",
            off_body.color[3],
            on_body.color[3]
        );

        let on_head = out
            .iter()
            .find(|i| i.uv_min[0] == 200.0 / 1024.0)
            .expect("ON marker present");
        let off_head = out
            .iter()
            .find(|i| i.uv_min[0] == 300.0 / 1024.0)
            .expect("OFF marker present");
        assert!(
            off_head.color[0] < on_head.color[0] * 0.45,
            "OFF marker base must be darker than ON under Synesthesia: off={:?} on={:?}",
            off_head.color,
            on_head.color
        );
        let off_overlay = out
            .iter()
            .find(|i| i.uv_min[0] == 600.0 / 1024.0)
            .expect("OFF X overlay present");
        assert_eq!(off_overlay.color, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(off_overlay.flags & crate::renderer::LUMA_TINT, 0);

        // Fallback geometry (no skin) also darkens OFF markers and segments.
        let mut fallback = Vec::new();
        draw(
            &mut fallback,
            &note,
            None,
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let fb_on_body = fallback
            .iter()
            .find(|i| i.center == [384.0, 575.0])
            .unwrap();
        let fb_off_body = fallback
            .iter()
            .find(|i| i.center == [384.0, 425.0])
            .unwrap();
        assert!(fb_off_body.color[0] < fb_on_body.color[0] * 0.45);
        let fb_on_mark = fallback
            .iter()
            .find(|i| i.center == [384.0, 350.0])
            .unwrap();
        let fb_off_mark = fallback
            .iter()
            .find(|i| i.center == [384.0, 500.0])
            .unwrap();
        assert!(fb_off_mark.color[0] < fb_on_mark.color[0] * 0.45);
    }

    #[test]
    fn partial_hidden_switch_keeps_upper_segments_and_markers_visible() {
        let skin = switch_skin(312);
        let mut note = switch_note();
        // Pinned at lower judgement line (1098): head & bottom of segment 0 are inside the
        // Hidden fade zone, while upper segments & markers remain fully visible.
        note.y = 1098.0;
        note.route_side = 1;
        note.hidden_target_y = Some(1098.0);
        note.switch_chain = vec![(384.0, 600.0), (384.0, 420.0), (384.0, 260.0)];
        note.switch_marks = vec![
            Some((384.0, 600.0)),
            Some((384.0, 420.0)),
            Some((384.0, 260.0)),
        ];

        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        // Pinned head at y = 1098 is hidden.
        assert!(
            out.iter().all(|i| (i.center[1] - 1098.0).abs() > 1.0),
            "pinned head at judgement line should be hidden"
        );
        // Upper markers at y = 600 (OFF), y = 420 (ON), and tail at y = 260 remain visible.
        assert!(out
            .iter()
            .any(|i| (i.center[1] - 600.0).abs() < 1.0 && i.color[3] == 1.0));
        assert!(out
            .iter()
            .any(|i| (i.center[1] - 420.0).abs() < 1.0 && i.color[3] == 1.0));
        assert!(out.iter().any(|i| (i.center[1] - 260.0).abs() < 1.0));
        // Segment 0 (1098 -> 600) straddles the Hidden zone and is sliced with upper slices
        // brighter than lower slices.
        let mut seg0_slices: Vec<(f32, f32)> = out
            .iter()
            .filter(|i| i.uv_min[0] == 0.0 && i.center[1] > 600.0 && i.center[1] < 1098.0)
            .map(|i| (i.center[1], i.color[3]))
            .collect();
        seg0_slices.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(
            seg0_slices.len() >= 2,
            "straddling segment is sliced across the fade zone: {seg0_slices:?}"
        );
        assert!(
            seg0_slices.first().unwrap().1 > seg0_slices.last().unwrap().1,
            "upper slices are brighter than lower slices: {seg0_slices:?}"
        );
    }

    #[test]
    fn switch_bodies_heads_markers_and_tail_stay_planar() {
        use crate::renderer::PROJ_PLANAR;
        let skin = switch_skin(312);
        let mut note = switch_note();
        note.switch_on = true;
        for light_age in [None, Some(15)] {
            note.light_age = light_age;
            for skin_opt in [Some(&skin), None] {
                let mut out = Vec::new();
                draw(
                    &mut out,
                    &note,
                    skin_opt,
                    NoteClips(None),
                    1.0,
                    ColorSpace::Linear,
                );
                let bodies: Vec<_> = out
                    .iter()
                    .filter(|i| [575.0, 425.0, 275.0].contains(&i.center[1]))
                    .collect();
                assert!(!bodies.is_empty());
                assert!(bodies.iter().all(|i| i.proj_mode == PROJ_PLANAR));
                let caps: Vec<_> = out
                    .iter()
                    .filter(|i| [650.0, 500.0, 350.0, 200.0].contains(&i.center[1]))
                    .collect();
                assert!(!caps.is_empty());
                assert!(caps.iter().all(|i| i.proj_mode == PROJ_PLANAR));
                assert_eq!(bodies.len() + caps.len(), out.len());
                assert!(out.iter().all(|i| i.proj_mode == PROJ_PLANAR));
            }
        }
    }
}
