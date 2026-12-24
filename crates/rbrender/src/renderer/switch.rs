//! Switch body, boundary artwork and head (/ ).

use super::note_animation::{switch_body, switch_head, tag, NoteClips};
use super::primitives::{
    note_color, push_rotated_rect, push_sprite_rotated_uv_trig_atlas, rotation_sin_cos,
};
use super::skin::HotRole;
use super::{Instance, Skin};
use crate::animation::Role;
use rbviewer_core::scene::{Kind, SceneNote};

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
        // anchors at bottom centre. scales the entire
        // canvas (including transparent margins) against a 312-pixel body.
        let center = |height| (start.0 - sin * height * 0.5, start.1 - cos * height * 0.5);
        let role = switch_body(i);
        let clip = clips.layer(role).filter(|_| !tinted);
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
                [1.0, 1.0, 1.0, opacity],
                srgb,
                art.angle,
            );
            tag(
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
        // A static skin supplies one whole segment regardless of its image resolution.
        let pos = center(length);
        let first = out.len();
        if !art.atlas(out, role, pos, Some(length), opacity) {
            let shade = if on { 0.62 } else { 0.62 * 0.58 };
            push_rotated_rect(
                out,
                pos.0,
                pos.1,
                92.0 * scale,
                length,
                10.0,
                [
                    color[0] * shade,
                    color[1] * shade,
                    color[2] * shade,
                    opacity,
                ],
                srgb,
                art.angle,
            );
        }
        apply_fill(out, first, fill);
    }

    // shows the semicircle only for the final ON segment.
    let marks = note.switch_marks.as_slice();
    let marks = if marks.len() % 2 == 1 {
        let Some((cap, others)) = marks.split_last() else {
            return;
        };
        if let Some(pos) = *cap {
            art.tail(out, note, pos, fill);
        }
        others
    } else {
        marks
    };
    // Boundary clips retain their initial label. The separate head plays its
    // light label after contact.
    for (i, mark) in marks.iter().enumerate() {
        if let Some(pos) = *mark {
            art.marker(
                out,
                pos,
                if i.is_multiple_of(2) {
                    crate::SwitchState::Off
                } else {
                    crate::SwitchState::On
                },
                !note.age,
                opacity,
            );
        }
    }
    // requests OFF on each unlit head draw. With no such label
    // in a custom clip the lookup is a no-op (libafp ).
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
    art.marker(out, head, state, head_tick, opacity);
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
    instance.flags |= 8;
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
            bound.sprite.w as f32 * self.scale,
            height.unwrap_or(bound.sprite.h as f32 * self.scale),
            uv,
            [self.tint[0], self.tint[1], self.tint[2], alpha],
            self.srgb,
            self.sin,
            self.cos,
            false,
            bound.fallback,
        );
        if self.tinted {
            if let Some(instance) = out.last_mut() {
                instance.flags |= super::LUMA_TINT;
            }
        }
        true
    }

    fn tail(&self, out: &mut Vec<Instance>, note: &SceneNote, pos: (f32, f32), fill: [f32; 2]) {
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
                note.opacity(),
            );
        let opacity = note.opacity();
        let first = out.len();
        let background = animated || self.atlas(out, bg, pos, None, opacity);
        if background && !animated {
            apply_fill(out, first, fill);
        }
        let edge = self.atlas(out, rim, pos, None, opacity);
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
        if !self.atlas(out, key, pos, None, opacity) {
            let tint = if self.tinted {
                [self.tint[0], self.tint[1], self.tint[2], opacity]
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
            if self.atlas(out, highlight, pos, None, opacity * alpha) {
                if let Some(instance) = out.last_mut() {
                    instance.flags |= 8;
                }
            }
            let angle = self.angle - rotation;
            let (sin, cos) = rotation_sin_cos(angle);
            let rotating = Self {
                angle,
                sin,
                cos,
                ..*self
            };
            if rotating.atlas(out, HotRole::SwitchHeadGlint, pos, None, opacity) {
                if let Some(instance) = out.last_mut() {
                    instance.flags |= 8;
                }
            }
        }
        if !on {
            self.atlas(out, HotRole::SwitchHeadOffOverlay, pos, None, opacity);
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
            has_counter_row: false,
            score_panel: Default::default(),
            fallback: None,
            hot: Default::default(),
        }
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
}
