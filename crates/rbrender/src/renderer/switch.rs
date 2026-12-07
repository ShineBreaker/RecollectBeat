//! Switch body, boundary artwork and head (0x10156d40 / 0x10155a00).

use super::note_animation::{switch_body, switch_head, tag, NoteClips};
use super::primitives::{note_color, push_rotated_rect, push_sprite_rotated};
use super::{Instance, Skin};
use crate::animation::Role;
use rbviewer_core::scene::{Kind, SceneNote};

pub(super) fn draw(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    clips: NoteClips,
    scale: f32,
    srgb: bool,
) {
    let art = SwitchArt {
        skin,
        clips,
        scale,
        srgb,
        angle: note.body_angle,
    };
    let head = (note.x, note.y);
    let opacity = note.opacity();
    let fill = switch_fill(note.light_age);
    let color = note_color(Kind::SwitchLong, note.top, note.red);
    let mut previous = head;
    let (sin, cos) = art.angle.sin_cos();

    for (i, &end) in note.switch_chain.iter().enumerate() {
        let start = std::mem::replace(&mut previous, end);
        let length = (start.0 - end.0).hypot(start.1 - end.1);
        if length == 0.0 {
            continue;
        }
        // 0x101569e0 anchors at bottom centre. 0x10156f6d scales the entire
        // canvas (including transparent margins) against a 312-pixel body.
        let center = |height| (start.0 - sin * height * 0.5, start.1 - cos * height * 0.5);
        let role = switch_body(i);
        if let Some(layer) = clips.layer(role) {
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
        let (role, name) = if on {
            ("switch_body_on", "swich_long_body_on")
        } else {
            ("switch_body_off", "swich_long_body_off")
        };
        // A static skin supplies one whole segment regardless of its image resolution.
        let pos = center(length);
        let first = out.len();
        if !art.atlas(out, (role, name), pos, Some(length), opacity) {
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

    // 0x10156f03 shows the semicircle only for the final ON segment.
    let marks = note.switch_marks.as_slice();
    let marks = if marks.len() % 2 == 1 {
        let (cap, others) = marks.split_last().unwrap();
        if let Some(pos) = *cap {
            art.tail(out, note, pos, fill);
        }
        others
    } else {
        marks
    };
    // Boundary clips retain their initial label. The separate head plays its
    // light label after contact (0x10159e10).
    for (i, mark) in marks.iter().enumerate() {
        if let Some(pos) = *mark {
            art.marker(out, pos, !i.is_multiple_of(2), !note.age, opacity);
        }
    }
    // 0x10155a00 requests OFF on each unlit head draw. With no such label
    // in a custom clip the lookup is a no-op (libafp 0x100b2050).
    let head_tick =
        clips
            .layer(switch_head(note.switch_on))
            .map_or(note.light_age.unwrap_or(-1), |layer| {
                // While lit, the final unlit draw was the step before the ON command.
                layer.frames.switch_tick(
                    note.age,
                    note.switch_on_age,
                    note.light_age.map_or(0, |age| age + 1),
                )
            });
    art.marker(out, head, note.switch_on, head_tick, opacity);
}

// K144: a label change reaches every segment and the tail background together.
// The original fill has two additive copies of the same bitmap.
fn switch_fill(age: Option<i32>) -> [f32; 2] {
    let Some(age) = age else {
        return [128.0 / 255.0, 0.0];
    };
    // The exported ON label updates the highlight on the first frame after
    // the ON command: 5, 11, ..., 89 at age 15, then back down to 0 at age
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
    skin: Option<&'a Skin>,
    clips: NoteClips<'a>,
    scale: f32,
    srgb: bool,
    angle: f32,
}

impl SwitchArt<'_> {
    fn atlas(
        &self,
        out: &mut Vec<Instance>,
        (role, name): (&str, &str),
        (x, y): (f32, f32),
        height: Option<f32>,
        alpha: f32,
    ) -> bool {
        let Some(skin) = self.skin else { return false };
        let Some(sprite) = skin.role_or(role, name) else {
            return false;
        };
        push_sprite_rotated(
            out,
            x,
            y,
            sprite.w as f32 * self.scale,
            height.unwrap_or(sprite.h as f32 * self.scale),
            sprite,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, alpha],
            self.srgb,
            self.angle,
            false,
        );
        true
    }

    fn tail(&self, out: &mut Vec<Instance>, note: &SceneNote, pos: (f32, f32), fill: [f32; 2]) {
        let (bg, rim) = if note.top {
            ("switch_tail_bg_top", "switch_tail_top")
        } else if note.red {
            ("switch_tail_bg_local", "switch_tail_local")
        } else {
            ("switch_tail_bg_opponent", "switch_tail_opponent")
        };
        let tick = self.clips.layer(Role::SwitchTail).map_or(0, |layer| {
            layer
                .frames
                .switch_tick(note.age, note.switch_on_age, note.switch_off_age)
        });
        let animated = self.clips.sprite(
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
        let background =
            animated || self.atlas(out, (bg, "long_tail_bg_switch"), pos, None, opacity);
        if background && !animated {
            apply_fill(out, first, fill);
        }
        let edge = self.atlas(out, (rim, "long_tail_switch"), pos, None, opacity);
        if !background && !edge {
            let mut color = note_color(Kind::SwitchLong, note.top, note.red);
            color[3] = opacity;
            self.disc(out, pos, color);
            apply_fill(out, first, fill);
        }
    }

    fn marker(&self, out: &mut Vec<Instance>, pos: (f32, f32), on: bool, tick: i32, opacity: f32) {
        if self.clips.sprite(
            out,
            switch_head(on),
            pos,
            tick,
            self.scale,
            self.angle,
            opacity,
        ) {
            return;
        }
        let key = if on {
            ("switch_head_on", "swich_on")
        } else {
            ("switch_head_off", "swich_off_00")
        };
        if !self.atlas(out, key, pos, None, opacity) {
            let tint = if on {
                [1.0, 0.78, 0.25, opacity]
            } else {
                [0.66, 0.32, 0.82, opacity]
            };
            self.disc(out, pos, tint);
        }
        // K144: both head movies keep the base at full object opacity. The
        // ten-step pulse and forty-step rotating glint are separate children.
        if tick >= 0 {
            let (alpha, rotation) = switch_head_pulse(tick);
            let highlight = if on {
                ("switch_head_on_highlight", "swich_eff_on")
            } else {
                key
            };
            if self.atlas(out, highlight, pos, None, opacity * alpha) {
                out.last_mut().unwrap().flags |= 8;
            }
            let rotating = Self {
                angle: self.angle - rotation,
                ..*self
            };
            if rotating.atlas(out, ("switch_head_glint", "swich_eff"), pos, None, opacity) {
                out.last_mut().unwrap().flags |= 8;
            }
        }
        if !on {
            self.atlas(
                out,
                ("switch_head_off_overlay", "swich_off_01"),
                pos,
                None,
                opacity,
            );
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
    use super::{switch_fill, switch_head_pulse};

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
}
