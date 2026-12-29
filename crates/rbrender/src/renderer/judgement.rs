//!. The six-slot caption actor plays for thirty steps (,
//! ). Each grade has its own entrance and then holds the last pose.
use super::lettering::{glyph, Glyph};
use super::skin::HotRole;
use super::{Instance, Skin};
use rbviewer_core::scene::Grade;

const JUST: [Glyph; 4] = [
    glyph(HotRole::GlyphJudgeJust0, 531, 166, 92, 40),
    glyph(HotRole::GlyphJudgeJust1, 626, 166, 92, 40),
    glyph(HotRole::GlyphJudgeJust2, 721, 166, 92, 40),
    glyph(HotRole::GlyphJudgeJust3, 816, 166, 92, 40),
];
const GREAT: Glyph = glyph(HotRole::GlyphJudgeGreat, 531, 213, 124, 32);
const GOOD: Glyph = glyph(HotRole::GlyphJudgeGood, 658, 213, 116, 32);
const KEEP: Glyph = glyph(HotRole::GlyphJudgeKeep, 777, 213, 96, 32);
const MISS: Glyph = glyph(HotRole::GlyphJudgeMiss, 876, 213, 92, 32);

pub(super) fn draw(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    grade: Grade,
    (x, y): (f32, f32),
    age: i32,
    scale: f32,
) {
    if !(0..30).contains(&age) {
        return;
    }
    let t = age as usize;
    let start = out.len();
    let component = super::style::component(skin, "fx.judgement_caption");
    let style = component["params"]["anim_style"]
        .as_str()
        .or_else(|| component["style"].as_str());
    if matches!(
        style,
        Some("ring_pop" | "scale_bounce" | "bounce" | "fade" | "none")
    ) {
        let glyph = match grade {
            Grade::Just => &JUST[(t / 2) % 4],
            Grade::Great => &GREAT,
            Grade::Good => &GOOD,
            Grade::Keep => &KEEP,
            Grade::Miss => &MISS,
        };
        let fade = ((30. - t as f32) / 8.).min(1.);
        let (size, alpha) = match style {
            Some("ring_pop") => (0.65 + 0.35 * (t as f32 / 5.).min(1.), fade),
            Some("scale_bounce" | "bounce") => (
                1. + 0.2 * (t as f32 * 0.5).sin() * (-0.15 * t as f32).exp(),
                fade,
            ),
            Some("fade") => (1., fade * ((t + 1) as f32 / 5.).min(1.)),
            _ => (1., 1.),
        };
        glyph.draw(
            out,
            skin,
            [x, y],
            [scale * size; 2],
            (alpha * 255.) as u8,
            false,
            true,
        );
        for inst in &mut out[start..] {
            inst.proj_mode = super::PROJ_UPRIGHT_TEXT;
        }
        return;
    }
    let mut word = |glyph: &Glyph, dx, dy, sx, sy, alpha, add| {
        glyph.draw(
            out,
            skin,
            [x + dx * scale, y + dy * scale],
            [sx * scale, sy * scale],
            alpha,
            add,
            true,
        );
    };
    match grade {
        Grade::Just => {
            // The additive copy expands past the resting word as its opacity drops.
            const BASE: [f32; 15] = [
                0.6,
                0.725,
                0.85,
                0.975,
                1126. / 1024.,
                1100. / 1024.,
                1075. / 1024.,
                1049. / 1024.,
                1049. / 1024.,
                0.975,
                0.95,
                0.96,
                0.97,
                0.98,
                0.99,
            ];
            const SHINE: [f32; 15] = [
                0.6,
                0.725,
                0.85,
                0.975,
                1126. / 1024.,
                1194. / 1024.,
                1262. / 1024.,
                1331. / 1024.,
                1344. / 1024.,
                1356. / 1024.,
                1369. / 1024.,
                1382. / 1024.,
                1395. / 1024.,
                1408. / 1024.,
                1420. / 1024.,
            ];
            const ALPHA: [u8; 15] = [
                203, 190, 176, 162, 149, 135, 122, 109, 95, 81, 68, 54, 40, 27, 13,
            ];
            let g = &JUST[(t / 2) % 4];
            let base = BASE[t.min(14)];
            word(g, 0., 5., base, base, 255, false);
            if t < 15 {
                word(g, 0., 5., SHINE[t], SHINE[t], ALPHA[t], true);
            }
        }
        Grade::Miss => {
            let enter = t.min(4);
            word(
                &MISS,
                1.,
                -10. + 2.5 * enter as f32,
                1.,
                1.,
                [25, 83, 139, 197, 255][enter],
                false,
            );
        }
        Grade::Great => {
            let sy = [0, 245, 491, 737, 983, 1228, 1126][t.min(6)] as f32 / 1024.;
            word(&GREAT, 0., 0., 1., sy, 255, false);
        }
        Grade::Good | Grade::Keep => {
            let sy = [0, 204, 409, 614, 819][t.min(4)] as f32 / 1024.;
            let g = if grade == Grade::Keep { &KEEP } else { &GOOD };
            word(g, 0., 0., 1., sy, 255, false);
        }
    }
    for inst in &mut out[start..] {
        inst.proj_mode = super::PROJ_UPRIGHT_TEXT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn miss_enters_from_above_and_expires_on_the_chart_clock() {
        let mut out = vec![];
        for age in 0..30 {
            draw(&mut out, None, Grade::Miss, (144.0, 332.0), age, 1.5);
            let quad = out.pop().unwrap();
            let step = age.min(4) as usize;
            assert_eq!(quad.center, [145.5, 317.0 + 3.75 * step as f32]);
            assert_eq!(
                quad.color[3],
                f32::from([25u8, 83, 139, 197, 255][step]) / 255.0
            );
        }
        for age in [-1, 30, 31] {
            draw(&mut out, None, Grade::Miss, (0.0, 0.0), age, 1.0);
            assert!(out.is_empty());
        }
    }
}
