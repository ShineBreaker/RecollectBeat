//! Type-2 slider polyline body, end cap, contact light and direction arrows.

use std::f32::consts::PI;

use rbviewer_core::scene::{SceneNote, SliderDir};

use super::note_animation::NoteClips;
use super::primitives::{
    push_rect, push_rotated_rect_trig, push_sprite_rotated_uv_trig_atlas, rotation_sin_cos,
};
use super::skin::HotRole;
use super::{ColorSpace, Instance, Skin};
use crate::animation::Role;

const BODY_WIDTH_PX: f32 = 92.0;
const NODE_SIZE_PX: f32 = 72.0;
/// Logical length per Hidden slice along a slider body segment.
const HIDDEN_SLICE_PX: f32 = 16.0;
const HIDDEN_MIN_SLICES: usize = 2;
const HIDDEN_MAX_SLICES: usize = 32;
/// Finer slicing density inside the entry fade band so its alpha ramp stays smooth.
const ENTRY_SLICE_PX: f32 = 8.0;
const ENTRY_MAX_SLICES: usize = 128;

pub(super) fn draw(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    clips: NoteClips,
    scale: f32,
    srgb: ColorSpace,
) {
    let opacity = note.opacity();
    if opacity <= 0.0 || note.slider_chain.is_empty() {
        return;
    }
    let body_tint = note
        .tint
        .map_or([1.0, 1.0, 1.0, opacity], |t| [t[0], t[1], t[2], opacity]);
    let fallback_gold = note.tint.map_or([1.0, 0.8, 0.28], |t| [t[0], t[1], t[2]]);
    // Waiting heads already fade over the entry beat via `opacity`; trailing track slices,
    // arrows and caps use the spatial entry fade only once the slider starts flying.
    let entry_fade = note.slider_entry_y.is_some() && !note.waiting;

    // 1. Bottom layer: gold track segments between consecutive polyline points, ending at the
    // invisible entry-line clip point when one is present.
    for pair in note.slider_chain.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let ax = b.x - a.x;
        let ay = b.y - a.y;
        let length = ax.hypot(ay);
        if length < 0.5 {
            continue;
        }
        let angle = ax.atan2(ay);
        let (sin, cos) = rotation_sin_cos(angle);
        let mid = (0.5 * (a.x + b.x), 0.5 * (a.y + b.y));
        let entry_a = if entry_fade {
            note.slider_entry_alpha(a.y)
        } else {
            1.0
        };
        let entry_b = if entry_fade {
            note.slider_entry_alpha(b.y)
        } else {
            1.0
        };
        let hidden = note.hidden_target_y.is_some();
        let entry_gradient = entry_fade && (entry_a - entry_b).abs() > 1e-4;
        let within_entry_band = entry_fade && (entry_a < 1.0 || entry_b < 1.0);
        if hidden || entry_gradient {
            let slice_px = if within_entry_band {
                ENTRY_SLICE_PX
            } else {
                HIDDEN_SLICE_PX
            };
            let max_slices = if within_entry_band {
                ENTRY_MAX_SLICES
            } else {
                HIDDEN_MAX_SLICES
            };
            let slices = ((length / slice_px).ceil() as usize).clamp(HIDDEN_MIN_SLICES, max_slices);
            for slice in 0..slices {
                let t0 = slice as f32 / slices as f32;
                let t1 = (slice + 1) as f32 / slices as f32;
                let t_mid = 0.5 * (t0 + t1);
                let pos = (a.x + ax * t_mid, a.y + ay * t_mid);
                let entry_vis = if entry_fade {
                    note.slider_entry_alpha(pos.1)
                } else {
                    1.0
                };
                let vis = note.spatial_visibility_at(pos.1) * entry_vis;
                if vis <= 0.0 {
                    continue;
                }
                push_body_piece(
                    out,
                    skin,
                    (pos.0, pos.1),
                    length / slices as f32,
                    (t0, t1),
                    (sin, cos),
                    (body_tint, fallback_gold, vis, scale, note.tint.is_some()),
                    srgb,
                );
            }
        } else {
            let entry_vis = if entry_fade {
                note.slider_entry_alpha(mid.1)
            } else {
                1.0
            };
            let vis = note.spatial_visibility_at(mid.1) * entry_vis;
            if vis <= 0.0 {
                continue;
            }
            push_body_piece(
                out,
                skin,
                mid,
                length,
                (0.0, 1.0),
                (sin, cos),
                (body_tint, fallback_gold, vis, scale, note.tint.is_some()),
                srgb,
            );
        }
    }

    // 2. Semicircle end cap at visible terminal nodes (`dir == None`).
    for (index, v) in note.slider_chain.iter().enumerate() {
        if !v.visible || v.dir.is_some() {
            continue;
        }
        let entry_alpha = if index == 0 {
            1.0
        } else {
            note.slider_entry_alpha(v.y)
        };
        let cap_alpha = opacity * note.spatial_visibility_at(v.y) * entry_alpha;
        if cap_alpha <= 0.0 {
            continue;
        }
        let start = out.len();
        let prev = note.slider_chain[..index]
            .iter()
            .rev()
            .find(|p| p.visible && (p.x != v.x || p.y != v.y));
        let (dx, dy) = match prev {
            Some(p) => (v.x - p.x, v.y - p.y),
            None => (0.0, if note.route_side == 1 { -1.0 } else { 1.0 }),
        };
        // The cap sprite bulges toward local -y; map (-sin, -cos) onto (dx, dy).
        let end_angle = (-dx).atan2(-dy);
        let (sin, cos) = rotation_sin_cos(end_angle);
        let role = if note.red {
            HotRole::SliderEndLocal
        } else {
            HotRole::SliderEndOpponent
        };
        if let Some((bound, uv)) = skin.and_then(|sk| sk.hot_uv(role)) {
            // Only the top half of the 72x72 cap sprite contains the semicircle (`y <= 36`);
            // cropping UV to that half lets `CLAMP_SPRITE_EDGES` stop bilinear filtering at
            // `y = 35.5` so transparent-black pixels below `y = 36` never bleed a dark hairline
            // across the body-to-cap join. A 0.25 px sub-pixel overlap seals diagonal rasterizer
            // pinholes between the 92 px body and 72 px cap without creating a bright seam band.
            let [width, height] = bound.size_or(NODE_SIZE_PX, NODE_SIZE_PX);
            let cap_h = 0.5 * height * scale;
            let shift = (0.5 * cap_h - 0.25 * scale).max(0.0);
            let cap_uv = [uv[0], uv[1], uv[2], 0.5 * (uv[1] + uv[3])];
            push_sprite_rotated_uv_trig_atlas(
                out,
                v.x - sin * shift,
                v.y - cos * shift,
                width * scale,
                cap_h,
                cap_uv,
                note.tint.map_or([1.0, 1.0, 1.0, cap_alpha], |t| {
                    [t[0], t[1], t[2], cap_alpha]
                }),
                srgb,
                sin,
                cos,
                false,
                Some(bound),
            );
            if let Some(inst) = out.last_mut() {
                inst.flags |= super::CLAMP_SPRITE_EDGES;
                if note.tint.is_some() {
                    inst.flags |= super::LUMA_TINT;
                }
            }
        } else {
            push_rect(
                out,
                v.x,
                v.y,
                36.0 * scale,
                36.0 * scale,
                18.0 * scale,
                [
                    fallback_gold[0],
                    fallback_gold[1],
                    fallback_gold[2],
                    0.8 * cap_alpha,
                ],
                srgb,
            );
        }
        for inst in &mut out[start..] {
            inst.proj_mode = super::PROJ_PLANAR;
        }
    }

    // 3. Contact light on the current head position while the hold contact clock is active.
    if let Some(age) = note
        .light_age
        .filter(|_| !super::style::disabled(skin, "fx.keep"))
    {
        let head = (note.x, note.y);
        let alpha = opacity * note.spatial_visibility_at(head.1);
        if alpha > 0.0 {
            let start = out.len();
            let tint = note
                .tint
                .map_or([1.0, 1.0, 1.0, alpha], |t| [t[0], t[1], t[2], alpha]);
            let luma_tint = if note.tint.is_some() {
                super::LUMA_TINT
            } else {
                0
            };
            if !clips.sprite(out, Role::HoldLoop, head, age, 1.0, 0.0, alpha)
                && !skin.is_some_and(|sk| {
                    super::hold::contact_light(out, sk, head, age, tint, luma_tint, srgb)
                })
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
            for inst in &mut out[start..] {
                if inst.animation_id == 0 {
                    inst.proj_mode = super::PROJ_PLANAR;
                }
            }
        }
    }

    // 4. Direction arrows from tail to head so head-side arrows sit on top.
    for (index, v) in note.slider_chain.iter().enumerate().rev() {
        if !v.visible {
            continue;
        }
        let Some(dir) = v.dir else {
            continue;
        };
        let entry_alpha = if index == 0 {
            1.0
        } else {
            note.slider_entry_alpha(v.y)
        };
        let alpha = opacity * note.spatial_visibility_at(v.y) * entry_alpha;
        if alpha <= 0.0 {
            continue;
        }
        let start = out.len();
        let role = match (dir, note.red) {
            (SliderDir::Left, true) => HotRole::SliderLeftLocal,
            (SliderDir::Left, false) => HotRole::SliderLeftOpponent,
            (SliderDir::Right, true) => HotRole::SliderRightLocal,
            (SliderDir::Right, false) => HotRole::SliderRightOpponent,
            (SliderDir::Up, true) => HotRole::SliderUpLocal,
            (SliderDir::Up, false) => HotRole::SliderUpOpponent,
        };
        let rotation = match dir {
            SliderDir::Left | SliderDir::Right => 0.0,
            SliderDir::Up => {
                if note.route_side == 1 {
                    0.0
                } else {
                    PI
                }
            }
        };
        let (sin, cos) = rotation_sin_cos(rotation);
        if let Some((bound, uv)) = skin.and_then(|sk| sk.hot_uv(role)) {
            let color = note
                .tint
                .map_or([1.0, 1.0, 1.0, alpha], |t| [t[0], t[1], t[2], alpha]);
            push_sprite_rotated_uv_trig_atlas(
                out,
                v.x,
                v.y,
                bound.size_or(NODE_SIZE_PX, NODE_SIZE_PX)[0] * scale,
                bound.size_or(NODE_SIZE_PX, NODE_SIZE_PX)[1] * scale,
                uv,
                color,
                srgb,
                sin,
                cos,
                false,
                Some(bound),
            );
            if let Some(inst) = out.last_mut() {
                if note.tint.is_some() {
                    inst.flags |= super::LUMA_TINT;
                }
            }
        } else {
            let disc = if note.red {
                [0.85, 0.2, 0.45, 0.85 * alpha]
            } else {
                [0.2, 0.65, 0.9, 0.85 * alpha]
            };
            push_rect(
                out,
                v.x,
                v.y,
                40.0 * scale,
                40.0 * scale,
                20.0 * scale,
                disc,
                srgb,
            );
        }
        for inst in &mut out[start..] {
            inst.proj_mode = super::PROJ_PLANAR;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_body_piece(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    (x, y): (f32, f32),
    height: f32,
    (t0, t1): (f32, f32),
    (sin, cos): (f32, f32),
    (tint, fallback_gold, vis_alpha, scale, tinted): ([f32; 4], [f32; 3], f32, f32, bool),
    srgb: ColorSpace,
) {
    if let Some((bound, uv)) = skin.and_then(|sk| sk.hot_uv(HotRole::SliderBody)) {
        let v0 = uv[1] + (uv[3] - uv[1]) * t0;
        let v1 = uv[1] + (uv[3] - uv[1]) * t1;
        push_sprite_rotated_uv_trig_atlas(
            out,
            x,
            y,
            bound.logical_w * scale,
            height,
            [uv[0], v0, uv[2], v1],
            [tint[0], tint[1], tint[2], tint[3] * vis_alpha],
            srgb,
            sin,
            cos,
            false,
            Some(bound),
        );
        if let Some(inst) = out.last_mut() {
            inst.flags |= super::CLAMP_SPRITE_EDGES;
            if tinted {
                inst.flags |= super::LUMA_TINT;
            }
        }
    } else {
        push_rotated_rect_trig(
            out,
            x,
            y,
            BODY_WIDTH_PX * scale,
            height,
            8.0 * scale,
            [
                fallback_gold[0],
                fallback_gold[1],
                fallback_gold[2],
                0.68 * tint[3] * vis_alpha,
            ],
            srgb,
            sin,
            cos,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::skin::Skin;
    use rbviewer_core::scene::Kind;
    use rbviewer_core::scene::SliderVertex;
    use rbviewer_core::{time_at_frame, Mode, Options, Playback};

    fn base_note(chain: Vec<SliderVertex>) -> SceneNote {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(
            chart,
            Options {
                mode: Mode::Preview,
                ..Options::default()
            },
        )
        .unwrap();
        play.advance_to(time_at_frame(100)).unwrap();
        let mut note = play.scene().notes.remove(0);
        note.kind = Kind::Slider.code();
        note.head_kind = Kind::Slider;
        note.top = false;
        note.gold = false;
        note.vertical = false;
        note.waiting = false;
        note.display_alpha = 1.0;
        note.visibility_alpha = 1.0;
        note.route_side = 1;
        note.red = true;
        note.x = 300.0;
        note.y = 900.0;
        note.light_age = None;
        note.hidden_target_y = None;
        note.tint = None;
        note.slider_entry_y = None;
        note.slider_chain = chain;
        note
    }

    fn sample_chain() -> Vec<SliderVertex> {
        vec![
            SliderVertex {
                x: 300.0,
                y: 900.0,
                dir: Some(SliderDir::Up),
                visible: true,
            },
            SliderVertex {
                x: 200.0,
                y: 700.0,
                dir: Some(SliderDir::Left),
                visible: true,
            },
            SliderVertex {
                x: 450.0,
                y: 500.0,
                dir: None,
                visible: true,
            },
        ]
    }

    fn uv_close(actual: [f32; 4], expected: [f32; 4]) -> bool {
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn slider_body_caps_and_arrows_stay_planar() {
        let mut note = base_note(sample_chain());
        note.light_age = Some(3);
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            None,
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let bodies: Vec<_> = out
            .iter()
            .filter(|i| (i.half[0] - 46.0).abs() < 1e-4)
            .collect();
        assert_eq!(bodies.len(), 2);
        assert!(bodies
            .iter()
            .all(|i| i.proj_mode == super::super::PROJ_PLANAR));
        let discs: Vec<_> = out
            .iter()
            .filter(|i| (i.half[0] - 46.0).abs() >= 1e-4)
            .collect();
        assert!(!discs.is_empty());
        assert!(discs
            .iter()
            .all(|i| i.proj_mode == super::super::PROJ_PLANAR));
    }

    #[test]
    fn body_cap_contact_and_reverse_arrows_draw_in_layer_order() {
        let skin = Skin::builtin();
        let mut note = base_note(sample_chain());
        note.light_age = Some(4);
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );

        // Two body segments first, each anchored at its midpoint with local +y along a->b.
        assert_eq!(out[0].half[0], 46.0);
        let len0 = 100.0_f32.hypot(200.0);
        assert!((out[0].half[1] - len0 * 0.5).abs() < 0.01);
        assert_eq!(out[0].center, [250.0, 800.0]);
        assert!((out[0].rotation_sin - (-100.0 / len0)).abs() < 1e-4);
        assert!((out[0].rotation_cos - (-200.0 / len0)).abs() < 1e-4);
        assert!((out[1].center[0] - 325.0).abs() < 0.01);
        assert_eq!(out[0].flags & 8, 0, "slider body must not be additive");
        assert_ne!(
            out[0].flags & crate::renderer::CLAMP_SPRITE_EDGES,
            0,
            "slider body keeps edge clamping"
        );

        // Cap comes right after the two segments (cropped to its populated top half).
        let cap = &out[2];
        let dlen = 250.0_f32.hypot(-200.0);
        assert!((-cap.rotation_sin - 250.0 / dlen).abs() < 1e-4);
        assert!((-cap.rotation_cos - (-200.0 / dlen)).abs() < 1e-4);
        assert_eq!(cap.half, [36.0, 18.0]);
        assert!((cap.center[0] - (450.0 - cap.rotation_sin * 17.75)).abs() < 0.01);
        assert!((cap.center[1] - (500.0 - cap.rotation_cos * 17.75)).abs() < 0.01);

        // Arrows draw last in reverse node order: Left then Up.
        let arrow_count = 2;
        let left = &out[out.len() - arrow_count];
        let up = &out[out.len() - 1];
        let expected_left = skin.hot_uv(HotRole::SliderLeftLocal).unwrap().1;
        assert!(uv_close(
            [
                left.uv_min[0],
                left.uv_min[1],
                left.uv_max[0],
                left.uv_max[1]
            ],
            expected_left
        ));
        assert_eq!(left.center, [200.0, 700.0]);
        assert_eq!(left.rotation_sin, 0.0);
        assert_eq!(left.rotation_cos, 1.0);
        assert_eq!(up.center, [300.0, 900.0]);
        assert_eq!(up.rotation_sin, 0.0);
        assert_eq!(up.rotation_cos, 1.0);

        // Contact light instances sit between cap and arrows at the note head.
        assert!(out[3..out.len() - 2]
            .iter()
            .all(|i| i.center == [300.0, 900.0]));
        assert!(out.len() > 6, "builtin contact light adds glow/ring layers");

        // Opponent side flips Up arrow to PI while Left stays at 0.
        note.route_side = 0;
        note.red = false;
        let mut upper_out = Vec::new();
        draw(
            &mut upper_out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let up_opp = upper_out.last().unwrap();
        assert!(up_opp.rotation_sin.abs() < 1e-6);
        assert_eq!(up_opp.rotation_cos, -1.0);
        let expected_up_opp = skin.hot_uv(HotRole::SliderUpOpponent).unwrap().1;
        assert!(uv_close(
            [
                up_opp.uv_min[0],
                up_opp.uv_min[1],
                up_opp.uv_max[0],
                up_opp.uv_max[1]
            ],
            expected_up_opp
        ));
        assert_eq!(upper_out[upper_out.len() - 2].rotation_cos, 1.0);
        assert!(
            upper_out[..2].iter().all(|i| i.flags & 8 == 0),
            "opponent slider body stays non-additive"
        );
    }

    #[test]
    fn invisible_clip_tail_extends_body_without_node_or_cap() {
        let skin = Skin::builtin();
        let mut chain = sample_chain();
        // Turn the first two into arrows toward the tail and append an invisible entry clip.
        chain[2].dir = Some(SliderDir::Right);
        chain.push(SliderVertex {
            x: 500.0,
            y: 400.0,
            dir: None,
            visible: false,
        });
        let note = base_note(chain);
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        // No cap and only 3 visible arrows: 3 body segments + 3 arrows (light_age None).
        assert_eq!(out.len(), 3 + 3);
        assert!(out[2].center[0] > 450.0 && out[2].center[1] < 500.0);
        assert!(out[3..].iter().all(|i| (i.center[0] - 500.0).abs() > 0.01));
    }

    #[test]
    fn hidden_slices_body_uv_and_scales_arrow_alpha() {
        let skin = Skin::builtin();
        let mut note = base_note(sample_chain());
        note.hidden_target_y = Some(900.0);
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );

        let body_uv = skin.hot_uv(HotRole::SliderBody).unwrap().1;
        let body_instances: Vec<_> = out
            .iter()
            .filter(|i| {
                i.flags & 1 != 0
                    && (i.uv_min[0] - body_uv[0]).abs() < 1e-5
                    && (i.uv_max[0] - body_uv[2]).abs() < 1e-5
            })
            .collect();
        assert!(
            body_instances.len() > 4,
            "Hidden body splits into multiple slices"
        );
        assert!(body_instances.iter().any(|i| i.color[3] < 0.99));
        assert!(body_instances
            .iter()
            .all(|i| { i.uv_min[1] >= body_uv[1] - 1e-5 && i.uv_max[1] <= body_uv[3] + 1e-5 }));

        // Opponent slider with Left/Right directions keeps arrow alpha at spatial visibility.
        note.route_side = 1;
        let mut arrows_alpha_varies = false;
        for i in &out {
            if i.flags & 1 != 0 && i.half == [36.0, 36.0] && i.color[3] < 0.999 {
                arrows_alpha_varies = true;
            }
        }
        assert!(arrows_alpha_varies);
    }

    #[test]
    fn no_skin_fallbacks_and_synesthesia_luma_tint() {
        let mut note = base_note(sample_chain());
        let mut fallback_out = Vec::new();
        draw(
            &mut fallback_out,
            &note,
            None,
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        assert!(fallback_out.iter().all(|i| i.flags & 1 == 0));
        assert!(fallback_out.iter().any(|i| (i.half[0] - 46.0).abs() < 0.01));

        note.tint = Some([1.0, 0.5, 0.8, 1.0]);
        let skin = Skin::builtin();
        let mut tinted_out = Vec::new();
        draw(
            &mut tinted_out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let body_uv = skin.hot_uv(HotRole::SliderBody).unwrap().1;
        let body: Vec<_> = tinted_out
            .iter()
            .filter(|i| i.flags & 1 != 0 && (i.uv_min[0] - body_uv[0]).abs() < 1e-5)
            .collect();
        assert!(!body.is_empty());
        assert!(body
            .iter()
            .all(|i| { i.flags & crate::renderer::LUMA_TINT != 0 && i.flags & 8 == 0 }));
    }

    #[test]
    fn cap_synesthesia_uses_tint_rgb_and_isolated_cap_respects_route_side() {
        let skin = Skin::builtin();
        let mut note = base_note(sample_chain());
        note.tint = Some([1.0, 0.5, 0.8, 1.0]);
        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let cap_uv = skin.hot_uv(HotRole::SliderEndLocal).unwrap().1;
        let cap_mid_v = 0.5 * (cap_uv[1] + cap_uv[3]);
        let caps: Vec<_> = out
            .iter()
            .filter(|i| {
                i.flags & 1 != 0
                    && (i.uv_min[0] - cap_uv[0]).abs() < 1e-5
                    && (i.uv_max[0] - cap_uv[2]).abs() < 1e-5
                    && (i.uv_max[1] - cap_mid_v).abs() < 1e-5
            })
            .collect();
        assert_eq!(caps.len(), 1);
        assert_ne!(caps[0].flags & crate::renderer::LUMA_TINT, 0);
        assert_eq!(&caps[0].color[..3], &[1.0, 0.5, 0.8]);
        assert!((caps[0].color[3] - 1.0).abs() < 1e-5);

        // Isolated single-node cap: default bulge direction depends on route_side.
        let chain = vec![SliderVertex {
            x: 300.0,
            y: 900.0,
            dir: None,
            visible: true,
        }];
        let mut single = base_note(chain);
        let mut lower_out = Vec::new();
        draw(
            &mut lower_out,
            &single,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let lower_cap = lower_out
            .iter()
            .find(|i| (i.uv_min[0] - cap_uv[0]).abs() < 1e-5 && i.flags & 1 != 0)
            .expect("lower cap instance");
        assert!(lower_cap.rotation_sin.abs() < 1e-5);
        assert!((lower_cap.rotation_cos - 1.0).abs() < 1e-5);

        single.route_side = 0;
        let mut upper_out = Vec::new();
        draw(
            &mut upper_out,
            &single,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let upper_cap = upper_out
            .iter()
            .find(|i| (i.uv_min[0] - cap_uv[0]).abs() < 1e-5 && i.flags & 1 != 0)
            .expect("upper cap instance");
        assert!(upper_cap.rotation_sin.abs() < 1e-5);
        assert!((upper_cap.rotation_cos + 1.0).abs() < 1e-5);
    }

    #[test]
    fn entry_fade_slices_body_and_arrows_without_fading_head() {
        let skin = Skin::builtin();
        let chain = vec![
            SliderVertex {
                x: 300.0,
                y: 900.0,
                dir: Some(SliderDir::Up),
                visible: true,
            },
            SliderVertex {
                x: 400.0,
                y: 960.0,
                dir: Some(SliderDir::Left),
                visible: true,
            },
            SliderVertex {
                x: 500.0,
                y: 980.0,
                dir: None,
                visible: true,
            },
        ];
        let mut note = base_note(chain);
        note.route_side = 0;
        note.red = false;
        note.slider_entry_y = Some(1026.0);
        let head_entry = note.slider_entry_alpha(900.0);
        let mid_entry = note.slider_entry_alpha(960.0);
        let tail_entry = note.slider_entry_alpha(980.0);
        assert!(tail_entry < mid_entry && mid_entry < head_entry);
        assert!(head_entry < 0.95);
        assert!(tail_entry > 0.0);

        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );

        let body_uv = skin.hot_uv(HotRole::SliderBody).unwrap().1;
        let body: Vec<_> = out
            .iter()
            .filter(|i| {
                i.flags & 1 != 0
                    && (i.uv_min[0] - body_uv[0]).abs() < 1e-5
                    && (i.uv_max[0] - body_uv[2]).abs() < 1e-5
            })
            .collect();
        assert!(
            body.len() >= 10,
            "entry-faded body segments split into fine slices, got {}",
            body.len()
        );
        assert!(body.iter().all(|i| i.color[3] <= head_entry + 1e-4));
        let max_alpha = body.iter().map(|i| i.color[3]).fold(0.0f32, f32::max);
        let min_alpha = body.iter().map(|i| i.color[3]).fold(1.0f32, f32::min);
        assert!(
            max_alpha > 0.5 && min_alpha < 0.2,
            "body slice alpha range {min_alpha}..{max_alpha}"
        );

        let cap_uv = skin.hot_uv(HotRole::SliderEndOpponent).unwrap().1;
        let cap_mid_v = 0.5 * (cap_uv[1] + cap_uv[3]);
        let cap = out
            .iter()
            .find(|i| {
                i.flags & 1 != 0
                    && (i.uv_min[0] - cap_uv[0]).abs() < 1e-5
                    && (i.uv_max[0] - cap_uv[2]).abs() < 1e-5
                    && (i.uv_max[1] - cap_mid_v).abs() < 1e-5
            })
            .expect("terminal cap instance");
        assert!((cap.color[3] - tail_entry).abs() < 1e-4);

        let left_uv = skin.hot_uv(HotRole::SliderLeftOpponent).unwrap().1;
        let mid_arrow = out
            .iter()
            .find(|i| {
                i.flags & 1 != 0
                    && i.center == [400.0, 960.0]
                    && (i.uv_min[0] - left_uv[0]).abs() < 1e-5
            })
            .expect("inflection arrow instance");
        assert!((mid_arrow.color[3] - mid_entry).abs() < 1e-4);

        let head_arrow = out.last().expect("head arrow instance");
        let up_uv = skin.hot_uv(HotRole::SliderUpOpponent).unwrap().1;
        assert!(uv_close(
            [
                head_arrow.uv_min[0],
                head_arrow.uv_min[1],
                head_arrow.uv_max[0],
                head_arrow.uv_max[1]
            ],
            up_uv
        ));
        assert_eq!(
            head_arrow.color[3], 1.0,
            "head arrow stays opaque even inside the entry fade band"
        );
    }

    #[test]
    fn entry_fade_keeps_uniform_segments_unsliced_once_inside() {
        let skin = Skin::builtin();
        let mut note = base_note(sample_chain());
        note.route_side = 1;
        note.slider_entry_y = Some(276.0);
        assert_eq!(note.slider_entry_alpha(900.0), 1.0);
        assert_eq!(note.slider_entry_alpha(500.0), 1.0);

        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let body_uv = skin.hot_uv(HotRole::SliderBody).unwrap().1;
        let body: Vec<_> = out
            .iter()
            .filter(|i| {
                i.flags & 1 != 0
                    && (i.uv_min[0] - body_uv[0]).abs() < 1e-5
                    && (i.uv_max[0] - body_uv[2]).abs() < 1e-5
            })
            .collect();
        assert_eq!(
            body.len(),
            2,
            "fully-entered track keeps single-piece bodies"
        );
        assert!(body.iter().all(|i| (i.color[3] - 1.0).abs() < 1e-5));
    }

    #[test]
    fn entry_fade_combines_with_spatial_hidden_through_the_middle() {
        let skin = Skin::builtin();
        let chain = vec![
            SliderVertex {
                x: 300.0,
                y: 276.0,
                dir: Some(SliderDir::Up),
                visible: true,
            },
            SliderVertex {
                x: 300.0,
                y: 1098.0,
                dir: None,
                visible: true,
            },
        ];
        let mut note = base_note(chain);
        note.route_side = 1;
        note.slider_entry_y = Some(276.0);
        note.hidden_target_y = Some(1098.0);

        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let body_uv = skin.hot_uv(HotRole::SliderBody).unwrap().1;
        let body: Vec<_> = out
            .iter()
            .filter(|i| {
                i.flags & 1 != 0
                    && (i.uv_min[0] - body_uv[0]).abs() < 1e-5
                    && (i.uv_max[0] - body_uv[2]).abs() < 1e-5
            })
            .collect();
        assert!(body.len() > 10);
        assert!(
            body.iter().any(|i| i.color[3] > 0.05 && i.color[3] < 0.9),
            "middle of the entry-to-line span stays partially visible"
        );
    }

    #[test]
    fn waiting_slider_keeps_spatial_entry_fade_inactive() {
        let skin = Skin::builtin();
        let chain = vec![SliderVertex {
            x: 300.0,
            y: 1026.0,
            dir: Some(SliderDir::Up),
            visible: true,
        }];
        let mut note = base_note(chain);
        note.route_side = 0;
        note.red = false;
        note.waiting = true;
        note.age = 10;
        note.hold_beat_steps = 20.0;
        note.slider_entry_y = Some(1026.0);

        let mut out = Vec::new();
        draw(
            &mut out,
            &note,
            Some(&skin),
            NoteClips(None),
            1.0,
            ColorSpace::Linear,
        );
        let arrow = out.last().expect("waiting head arrow");
        assert!(
            (arrow.color[3] - 0.5).abs() < 1e-5,
            "waiting head fades via entry_alpha instead of zero spatial fade"
        );
    }
}
