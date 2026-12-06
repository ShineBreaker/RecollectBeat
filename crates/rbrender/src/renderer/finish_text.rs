//! K173. The cabinet starts these four 180-step movies in 0x1014ea80.
//! The initials, word, and additive copies each have their own transforms.
use super::lettering::{glyph, Glyph};
use super::{Instance, Skin};

const FULL: [Glyph; 7] = [
    glyph("fullcombo_text_00", 1, 1, 284, 190),
    glyph("fullcombo_text_01", 132, 198, 58, 54),
    glyph("fullcombo_text_02", 193, 198, 44, 54),
    glyph("fullcombo_text_03", 1, 198, 128, 100),
    glyph("fullcombo_text_04", 241, 198, 56, 54),
    glyph("fullcombo_text_05", 301, 198, 70, 54),
    glyph("fullcombo_text_06", 375, 198, 40, 52),
];
const EXCELLENT: [Glyph; 4] = [
    glyph("exc_text_00", 288, 1, 216, 142),
    glyph("exc_text_01", 508, 1, 268, 142),
    glyph("exc_text_02", 780, 1, 182, 144),
    glyph("exc_text_03", 1, 310, 522, 70),
];

struct Caption<'a> {
    out: &'a mut Vec<Instance>,
    skin: Option<&'a Skin>,
    frame: i32,
    rival: bool,
}

impl Caption<'_> {
    fn letter(&mut self, glyph: &Glyph, center: [f32; 2], scale: f32, alpha: u8, add: bool) {
        glyph.draw(self.out, self.skin, center, [scale; 2], alpha, add, false);
    }

    fn full_combo(&mut self, shine: bool) {
        // Letter index, entry step, resting centre, horizontal entry and exit offsets.
        const LETTERS: [(usize, i32, [f32; 2], f32, f32); 9] = [
            (0, 0, [298., 762.], -110., -60.),
            (1, 3, [389., 787.], -50., -50.),
            (2, 6, [439., 787.], -50., -40.),
            (2, 9, [481., 787.], -50., -30.),
            (3, 6, [328., 863.], 50., 20.),
            (4, 9, [423., 840.], 50., 30.),
            (5, 12, [479., 841.], 50., 40.),
            (6, 15, [536., 840.], 50., 50.),
            (4, 18, [584., 840.], 50., 60.),
        ];
        let exit = (self.frame - 120).max(0);
        let fade_end = if !shine {
            59
        } else if self.rival {
            52
        } else {
            60
        };
        for (index, start, [x, y], entry_dx, exit_dx) in LETTERS {
            let age = self.frame - start;
            if age < 0 {
                continue;
            }
            let enter = age.min(10);
            let scale = if shine {
                1.0
            } else {
                (2048 - (enter.min(9) * 1024 + 9) / 10) as f32 / 1024.0
            };
            let x = x + entry_dx * (10 - enter) as f32 / 10.0 + twips(exit_dx * exit as f32 / 59.0);
            let y = if self.rival { y - 320.0 } else { y };
            let alpha = if exit == 0 {
                ENTER[enter as usize]
            } else {
                fade(255, exit, fade_end)
            };
            self.letter(&FULL[index], [x, y], scale, alpha, shine);
        }
    }

    fn excellent(&mut self) {
        let start = [0, 8, 16, 31];
        let origins = [181.0, 372.0, 550.0, 414.0];
        let y = if self.rival { 480.0 } else { 740.0 };
        let exit = (self.frame - 120).max(0);
        for (i, glyph) in EXCELLENT.iter().enumerate() {
            let age = self.frame - start[i];
            if age < 0 {
                continue;
            }
            let word = i == 3;
            let drift = if word { -0.2 } else { 60.0 / 198.0 };
            let x = origins[i] + twips(age as f32 * drift);
            let center = [x, y];
            let scale = 2.0 - age.min(7) as f32 / 8.0;
            let alpha = if word || age < 18 {
                ENTER[age.min(10) as usize]
            } else {
                DIM[(age - 17).min(22) as usize]
            };
            self.letter(glyph, center, scale, fade(alpha, exit, 59), false);
            if word && age % 4 < 2 && age < 120 {
                self.letter(
                    glyph,
                    center,
                    scale,
                    fade(alpha, (age - 60).max(0), 60),
                    true,
                );
            }
        }
    }
}

// The keyframe converter truncates intermediate colours and coordinates separately.
const ENTER: [u8; 11] = [0, 25, 51, 76, 102, 128, 152, 178, 203, 229, 255];
const DIM: [u8; 23] = [
    255, 246, 238, 230, 222, 214, 206, 197, 189, 181, 173, 165, 157, 149, 140, 132, 125, 117, 109,
    101, 93, 84, 76,
];

fn fade(peak: u8, elapsed: i32, length: i32) -> u8 {
    (i32::from(peak) * (length - elapsed).max(0) / length) as u8
}
fn twips(value: f32) -> f32 {
    (value * 20.0).floor() / 20.0
}

pub(super) fn draw(
    out: &mut Vec<Instance>,
    age: i32,
    excellent: bool,
    rival: bool,
    skin: Option<&Skin>,
) {
    if !(0..180).contains(&age) {
        return;
    }
    let mut caption = Caption {
        out,
        skin,
        frame: age,
        rival,
    };
    if excellent {
        caption.excellent();
    } else {
        caption.full_combo(false);
        if age >= 120 {
            caption.full_combo(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finish_captions_use_both_field_anchors_and_stop_at_the_last_step() {
        for rival in [false, true] {
            let mut out = vec![];
            draw(&mut out, 48, false, rival, None);
            assert_eq!(out.len(), 9);
            assert_eq!(out[0].center, [298.0, if rival { 442.0 } else { 762.0 }]);
            out.clear();
            draw(&mut out, 48, true, rival, None);
            assert_eq!(out.len(), 5);
            assert!((out[3].center[0] - 410.6).abs() < 0.051);
            assert_eq!(out[3].center[1], if rival { 480.0 } else { 740.0 });
            assert_eq!(out[4].flags, 512 | 8 | 1);
            out.clear();
            draw(&mut out, 180, false, rival, None);
            assert!(out.is_empty());
        }
    }
}
