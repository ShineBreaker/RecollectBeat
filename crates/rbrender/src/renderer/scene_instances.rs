//! Scene-to-instance projection for the wgpu renderer.
//!
//! The renderer owns GPU resources and frame submission. This module owns the temporary indexes
//! needed to turn one playback scene into ordered draw instances, so scene interpretation does not
//! become renderer state.

use std::collections::HashMap;

use rbviewer_core::{Scene, SceneJudgeOutline};

use super::note_animation::NoteClips;
use super::notes::{note_position, push_chain_links, push_douji_rings, push_note};
use super::primitives::{push_rect, push_rotated_rect, push_sprite_rotated};
use super::{Instance, Skin, VisualStyle};

pub(super) struct SceneInstanceBuilder {
    visible_notes: HashMap<u32, usize>,
    beam_group_indices: HashMap<(u8, bool, i32), usize>,
    beam_groups: Vec<Vec<(f32, f32)>>,
}

impl SceneInstanceBuilder {
    pub(super) fn new() -> Self {
        Self {
            visible_notes: HashMap::new(),
            beam_group_indices: HashMap::new(),
            beam_groups: Vec::new(),
        }
    }

    pub(super) fn push_scene_instances(
        &mut self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        surface_srgb: bool,
        skin: Option<&Skin>,
        clips: NoteClips,
        style: VisualStyle,
    ) -> std::ops::Range<u32> {
        clips.stage_damage(out, scene.stage_damage, skin, surface_srgb);
        for &flash in &scene.wall_reflections {
            clips.wall_reflection(out, flash);
        }
        self.visible_notes.clear();
        self.visible_notes.extend(
            scene
                .notes
                .iter()
                .enumerate()
                .map(|(index, note)| (note.index, index)),
        );
        if style.lane_guide {
            push_lane_guides(out, scene, surface_srgb, skin, clips);
        }
        push_chain_links(out, scene, surface_srgb, skin, &self.visible_notes);
        clips.reflec_flights(out, scene, skin, surface_srgb);

        if let Some(beam_rgb) = style.beam_color {
            self.beam_group_indices.clear();
            for note in &scene.notes {
                // In dual play both halves are local. Group by screen half, TOP and
                // remaining steps; adding the common scene frame does not change equality.
                let key = (note.route_side, note.top, note.c0);
                let next = self.beam_group_indices.len();
                let index = *self.beam_group_indices.entry(key).or_insert(next);
                if index == self.beam_groups.len() {
                    self.beam_groups.push(Vec::new());
                }
                self.beam_groups[index].push(note_position(note));
            }
            for group in &mut self.beam_groups[..self.beam_group_indices.len()] {
                group.sort_by(|a, b| a.0.total_cmp(&b.0));
                for &[(x0, y0), (x1, y1)] in group.array_windows() {
                    push_beam(out, x0, y0, x1, y1, beam_rgb, surface_srgb);
                }
                group.clear();
            }
        }
        if style.judge_area_overlay {
            for zone in &scene.judge_zones {
                push_judge_zone(out, zone.rect, surface_srgb);
            }
            for outline in &scene.judge_outlines {
                push_judge_outline(out, outline, surface_srgb);
            }
        }
        for note in &scene.notes {
            push_note(out, note, surface_srgb, skin, style.object_scale, clips);
            push_douji_rings(
                out,
                note,
                skin,
                surface_srgb,
                style.object_scale,
                style.multi_fx,
            );
        }
        for note in &scene.notes {
            super::notes::push_collection_marks(
                out,
                note,
                clips,
                skin,
                style.object_scale,
                surface_srgb,
            );
        }
        super::reflec::particles(
            out,
            &scene.reflec_particles,
            scene.frame,
            skin,
            surface_srgb,
        );
        for impact in &scene.impacts {
            clips.impact(
                out,
                impact,
                style.alternate_hits[usize::from(impact.upper)],
                skin,
                surface_srgb,
            );
        }
        for caption in &scene.captions {
            clips.caption(out, scene, caption, style.caption_layout, skin);
        }
        clips.stage_overlays(out, scene, style.frame_style, skin, surface_srgb)
    }
}

/// Fill and edge colour of a judgement zone box.
const ZONE_FILL: [f32; 4] = [1.0, 0.78, 0.20, 0.05];
const ZONE_EDGE: [f32; 4] = [1.0, 0.78, 0.20, 0.85];

/// One fixed touch-judgement zone (`Scene::judge_zones`, inclusive pixels `[x0, x1, y0, y1]`):
/// a faint fill with a gold edge, drawn under the notes. Neighbouring lane zones overlap by
/// design, so their edges cross and up to five fills stack at 150 %; the fill stays faint so the
/// HUD underneath (CLEAR GAUGE, captions) stays readable. Product extension — the arcade never
/// draws these zones. Each box is the judgement's own rectangle for an ordinary tap on its
/// arrival point (`rbsim::judge_zones`); it is not the rectangle of a long note or a slide.
fn push_judge_zone(out: &mut Vec<Instance>, rect: [i32; 4], surface_srgb: bool) {
    let [x0, x1, y0, y1] = rect;
    let (x0, x1, y0, y1) = (x0 as f32, x1 as f32, y0 as f32, y1 as f32);
    let (cx, cy, w, h) = (
        (x0 + x1) * 0.5,
        (y0 + y1) * 0.5,
        x1 - x0 + 1.0,
        y1 - y0 + 1.0,
    );
    push_rect(out, cx, cy, w, h, 0.0, ZONE_FILL, surface_srgb);
    let edge = 3.0;
    push_rect(
        out,
        cx,
        y0 + edge * 0.5,
        w,
        edge,
        0.0,
        ZONE_EDGE,
        surface_srgb,
    );
    push_rect(
        out,
        cx,
        y1 - edge * 0.5,
        w,
        edge,
        0.0,
        ZONE_EDGE,
        surface_srgb,
    );
    push_rect(
        out,
        x0 + edge * 0.5,
        cy,
        edge,
        h,
        0.0,
        ZONE_EDGE,
        surface_srgb,
    );
    push_rect(
        out,
        x1 - edge * 0.5,
        cy,
        edge,
        h,
        0.0,
        ZONE_EDGE,
        surface_srgb,
    );
}

/// Colour and stroke of the dashed outlines: a long note's rectangle, a slide's.
const OUTLINE_LONG: [f32; 4] = [1.0, 1.0, 1.0, 0.6];
const OUTLINE_SLIDE: [f32; 4] = [0.62, 0.86, 1.0, 0.6];
const OUTLINE_WIDTH: f32 = 2.0;
const OUTLINE_DASH: f32 = 12.0;
const OUTLINE_GAP: f32 = 9.0;

/// A thin dashed line along an axis-aligned edge from `from` to `to`: whole dashes with equal
/// gaps, the first and the last flush with the ends of the edge.
fn push_dashes(
    out: &mut Vec<Instance>,
    from: [f32; 2],
    to: [f32; 2],
    color: [f32; 4],
    surface_srgb: bool,
) {
    let [dx, dy] = [to[0] - from[0], to[1] - from[1]];
    let length = dx.hypot(dy);
    if length <= 0.0 {
        return;
    }
    let [ux, uy] = [dx / length, dy / length];
    let count = ((length + OUTLINE_GAP) / (OUTLINE_DASH + OUTLINE_GAP))
        .floor()
        .max(1.0) as usize;
    let pitch = if count > 1 {
        (length - OUTLINE_DASH) / (count - 1) as f32
    } else {
        0.0
    };
    for index in 0..count {
        let middle = index as f32 * pitch + OUTLINE_DASH * 0.5;
        push_rect(
            out,
            from[0] + ux * middle,
            from[1] + uy * middle,
            (ux * OUTLINE_DASH).abs().max(OUTLINE_WIDTH),
            (uy * OUTLINE_DASH).abs().max(OUTLINE_WIDTH),
            0.0,
            color,
            surface_srgb,
        );
    }
}

/// One dashed outline (`Scene::judge_outlines`): the rectangle a press is judged in for a long
/// note or a slide standing on its arrival point. A long note's box is drawn whole. A slide is
/// as tall as an ordinary tap, so its top and bottom edges lie under the solid zone edges and
/// only its two side edges are drawn. Product extension — the arcade never draws these;
/// `rbsim::judge_outlines` derives each from the judgement.
fn push_judge_outline(out: &mut Vec<Instance>, outline: &SceneJudgeOutline, surface_srgb: bool) {
    let [x0, x1, y0, y1] = outline.rect;
    let (x0, x1, y0, y1) = (x0 as f32, x1 as f32, y0 as f32, y1 as f32);
    let color = if outline.long {
        OUTLINE_LONG
    } else {
        OUTLINE_SLIDE
    };
    if outline.long {
        push_dashes(out, [x0, y0], [x1, y0], color, surface_srgb);
        push_dashes(out, [x0, y1], [x1, y1], color, surface_srgb);
    }
    push_dashes(out, [x0, y0], [x0, y1], color, surface_srgb);
    push_dashes(out, [x1, y0], [x1, y1], color, surface_srgb);
}

fn push_lane_guides(
    out: &mut Vec<Instance>,
    scene: &Scene,
    surface_srgb: bool,
    skin: Option<&Skin>,
    clips: NoteClips,
) {
    // K164: 0x1014fc10 seeks into a 60-step cycle. Four stationary arrow
    // positions light successively; each has the same 36-step opacity envelope.
    const ARROW: [u8; 36] = [
        0, 29, 58, 87, 117, 145, 174, 203, 196, 189, 182, 175, 168, 161, 154, 147, 140, 133, 127,
        120, 112, 105, 98, 91, 84, 77, 70, 63, 56, 49, 42, 35, 28, 21, 14, 7,
    ];
    const COLUMN: [u8; 31] = [
        152, 154, 156, 157, 159, 161, 162, 164, 166, 167, 169, 171, 173, 174, 176, 178, 179, 181,
        183, 185, 186, 188, 190, 191, 193, 195, 196, 198, 200, 202, 203,
    ];
    for guide in &scene.top_assists {
        if guide.alpha_percent <= 0 {
            continue;
        }
        let alpha = guide.alpha_percent as f32 / 100.0;
        let x = guide.x as f32;
        let (line, direction, angle) = if guide.upper {
            (scene.geo.line_opponent as f32, 1.0, std::f32::consts::PI)
        } else {
            (scene.geo.line_local as f32, -1.0, 0.0)
        };
        if clips.sprite(
            out,
            crate::animation::Role::TopAssistBeam,
            (x, line),
            guide.tick,
            1.0,
            angle,
            alpha,
        ) {
            continue;
        }
        let texture = |out: &mut Vec<Instance>, role, y, w, h, opacity| {
            let Some((sk, sprite)) = skin.and_then(|sk| Some((sk, sk.role_or(role, role)?))) else {
                return false;
            };
            push_sprite_rotated(
                out,
                x,
                y,
                w,
                h,
                sprite,
                sk.atlas_w,
                sk.atlas_h,
                [1.0, 1.0, 1.0, opacity],
                surface_srgb,
                angle,
                true,
            );
            true
        };
        let tick = guide.tick.rem_euclid(60);
        let y = line + 148.0 * direction;
        let opacity = alpha * f32::from(COLUMN[tick.min(60 - tick) as usize]) / 255.0;
        if !texture(out, "top_assist_bg", y, 74.0, 200.0, opacity) {
            push_rect(
                out,
                x,
                y,
                74.0,
                200.0,
                0.0,
                [0.0, 0.65, 0.04, opacity * 0.6],
                surface_srgb,
            );
            out.last_mut().unwrap().flags |= 8;
        }
        for index in 0..4 {
            let age = tick - index * 8;
            let Some(&level) = ARROW.get(age as usize).filter(|&&level| level != 0) else {
                continue;
            };
            let y = line + (45 + index * 56) as f32 * direction;
            let opacity = alpha * f32::from(level) / 255.0;
            if !texture(out, "top_assist_line", y, 68.0, 62.0, opacity) {
                let color = [0.16, 0.67, 0.16, opacity];
                let start = out.len();
                push_rect(
                    out,
                    x,
                    y - direction * 5.0,
                    7.0,
                    40.0,
                    2.0,
                    color,
                    surface_srgb,
                );
                for side in [-1.0, 1.0] {
                    push_rotated_rect(
                        out,
                        x + side * 14.0,
                        y + direction * 13.0,
                        7.0,
                        39.0,
                        1.0,
                        color,
                        surface_srgb,
                        -direction * side * std::f32::consts::FRAC_PI_4,
                    );
                }
                for part in &mut out[start..] {
                    part.flags |= 8;
                }
            }
        }
    }
}

/// One segment of the simultaneous-press connecting beam: a hot pink core over a wider soft
/// glow, both rotated rects between the two object centres. Colours are a self-drawn
/// approximation of the arcade's pink beam (the exact glow curve is not sampled).
fn push_beam(
    out: &mut Vec<Instance>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rgb: [f32; 3],
    surface_srgb: bool,
) {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
    if len < 1.0 {
        return;
    }
    let rot = (x1 - x0).atan2(y1 - y0);
    push_rotated_rect(
        out,
        cx,
        cy,
        7.0,
        len,
        3.5,
        [rgb[0], rgb[1], rgb[2], 0.35],
        surface_srgb,
        rot,
    );
    push_rotated_rect(
        out,
        cx,
        cy,
        2.6,
        len,
        1.3,
        [
            (rgb[0] + 0.35).min(1.0),
            (rgb[1] + 0.30).min(1.0),
            (rgb[2] + 0.30).min(1.0),
            0.85,
        ],
        surface_srgb,
        rot,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MultiFx;
    use rbviewer_core::scene::TopAssist;
    use rbviewer_core::scene::{Scene, SceneGeo};
    use rbviewer_core::SceneJudgeZone;

    fn scene_with(top_assists: Vec<TopAssist>) -> Scene {
        Scene {
            difficulty: rbviewer_core::Difficulty::Basic,
            frame: 0,
            time_s: 0.0,
            bpm: 120.0,
            beat_pulse: 1.0,
            judge_line_glow_percent: 100,
            judge_line_center_percent: 100,
            speed: 1.0,
            geo: SceneGeo::default(),
            opponent_gauge: 0,
            display_gauges: None,
            gauge_mode: rbviewer_core::scene::GaugeMode::Standard,
            life: [rbviewer_core::scene::Life::default(); 2],
            failed_age: None,
            bigbang_hit_age: None,
            score_readouts: [None; 2],
            clear_display: 0,
            judge_counts: [0; 5],
            achievement_tenths: 0,
            opponent_reflect_active: false,
            notes: Vec::new(),
            impacts: Vec::new(),
            stage_damage: [None; 2],
            reflec_flights: Vec::new(),
            reflec_particles: Vec::new(),
            ready_tick: None,
            stage_tick: 0,
            background_change_tick: None,
            background_alpha_percent: 100,
            no_miss: [None; 2],
            wall_reflections: Vec::new(),
            top_assists,
            captions: Vec::new(),
            judge_zones: Vec::new(),
            judge_outlines: Vec::new(),
        }
    }

    #[test]
    fn assist_arrows_light_in_place_across_both_halves() {
        let skin = Skin::builtin();
        for upper in [true, false] {
            let guide = TopAssist::from_countdown(58, 1, upper).unwrap();
            let scene = scene_with(vec![guide]);
            let (line, direction) = if upper {
                (scene.geo.line_opponent, 1.)
            } else {
                (scene.geo.line_local, -1.)
            };
            let mut out = vec![];
            push_lane_guides(&mut out, &scene, false, Some(&skin), NoteClips(None));
            assert_eq!(out.len(), 5);
            for (i, (arrow, level)) in out[1..].iter().zip([28, 84, 140, 196]).enumerate() {
                assert_eq!(
                    arrow.center,
                    [384., line as f32 + direction * (45. + 56. * i as f32)]
                );
                assert_eq!(arrow.color[3], level as f32 / 255.);
                assert_eq!(arrow.flags, 9);
            }
        }
    }

    #[test]
    fn judge_zone_outline_covers_the_reported_pixels() {
        let mut out = Vec::new();
        push_judge_zone(&mut out, [100, 360, 900, 1100], false);
        // One fill plus four edges.
        assert_eq!(out.len(), 5);
        assert_eq!(out[0].center, [230.0, 1000.0]);
        assert_eq!(out[0].half, [130.5, 100.5]);
        // Edge centres sit on the rectangle's boundary rows and columns.
        assert_eq!(out[1].center, [230.0, 901.5]);
        assert_eq!(out[2].center, [230.0, 1098.5]);
        assert_eq!(out[3].center, [101.5, 1000.0]);
        assert_eq!(out[4].center, [358.5, 1000.0]);
        assert_eq!(out[1].half, [130.5, 1.5]);
    }

    #[test]
    fn judge_zones_are_one_box_each_centred_where_the_player_aims() {
        // Product extension: at the arcade area scale the centre lane zone is centred on the
        // judgement line and the centre ring zone on the judgement ring.
        let mut out = Vec::new();
        for rect in [[254, 514, 893, 1303], [254, 514, 774, 968]] {
            push_judge_zone(&mut out, rect, false);
        }
        assert_eq!(out.len(), 10, "a fill and four edges per zone");
        assert_eq!(out[0].center, [384.0, 1098.0]);
        assert_eq!(out[0].half, [130.5, 205.5]);
        assert_eq!(out[5].center, [384.0, 871.0]);
        assert_eq!(out[5].half, [130.5, 97.5]);
    }

    #[test]
    fn judge_zones_are_drawn_only_while_the_overlay_is_on() {
        // Product extension: the overlay switch gates every zone and outline of the scene, lane
        // and TOP alike.
        let mut scene = scene_with(Vec::new());
        scene.judge_zones = [
            SceneJudgeZone {
                upper: false,
                top: false,
                rect: [254, 514, 893, 1303],
            },
            SceneJudgeZone {
                upper: false,
                top: true,
                rect: [254, 514, 774, 968],
            },
        ]
        .to_vec();
        scene.judge_outlines = [
            SceneJudgeOutline {
                long: true,
                rect: [240, 528, 882, 1314],
            },
            SceneJudgeOutline {
                long: false,
                rect: [520, 760, 893, 1303],
            },
        ]
        .to_vec();
        let build = |overlay: bool| {
            let mut out = Vec::new();
            let _ = SceneInstanceBuilder::new().push_scene_instances(
                &mut out,
                &scene,
                false,
                None,
                NoteClips(None),
                VisualStyle {
                    frame_style: 0,
                    object_scale: 1.0,
                    caption_layout: None,
                    multi_fx: MultiFx::Standard,
                    alternate_hits: [false; 2],
                    lane_guide: false,
                    judge_area_overlay: overlay,
                    beam_color: None,
                },
            );
            out
        };
        let on = build(true);
        assert_eq!(
            on.iter()
                .filter(|instance| instance.color == ZONE_FILL)
                .count(),
            2,
            "one fill per zone"
        );
        assert_eq!(
            on.iter()
                .filter(|instance| instance.color == ZONE_EDGE)
                .count(),
            8,
            "four edges per zone"
        );
        assert_eq!(
            on.iter()
                .filter(|instance| instance.color == OUTLINE_LONG)
                .count(),
            2 * 14 + 2 * 21,
            "the long outline follows the switch"
        );
        assert_eq!(
            on.iter()
                .filter(|instance| instance.color == OUTLINE_SLIDE)
                .count(),
            2 * 19,
            "the slide outline follows the switch"
        );
        let off = build(false);
        assert!(
            off.iter().all(|instance| {
                instance.color != ZONE_FILL
                    && instance.color != ZONE_EDGE
                    && instance.color != OUTLINE_LONG
                    && instance.color != OUTLINE_SLIDE
            }),
            "switched off draws neither zone nor outline"
        );
    }

    #[test]
    fn judge_outlines_are_thin_dashed_boxes() {
        // Product extension: a long note's outline, 288 x 432 px at the arcade scale. Each
        // edge carries whole 12 px dashes with equal gaps, the first and the last flush with
        // the ends of the edge: 14 along 288 px, 21 along 432 px.
        let mut out = Vec::new();
        push_judge_outline(
            &mut out,
            &SceneJudgeOutline {
                long: true,
                rect: [240, 528, 882, 1314],
            },
            false,
        );
        assert_eq!(out.len(), 2 * 14 + 2 * 21);
        assert_eq!(out[0].center, [246.0, 882.0]);
        assert_eq!(out[0].half, [6.0, 1.0]);
        assert_eq!(out[13].center, [522.0, 882.0]);
        assert_eq!(out[28].center, [240.0, 888.0]);
        assert_eq!(out[28].half, [1.0, 6.0]);
        assert_eq!(out[48].center, [240.0, 1308.0]);
        assert!(out.iter().all(|instance| instance.color == OUTLINE_LONG));

        // A slide is as tall as a tap: only its two side edges are drawn, 19 dashes each.
        let mut out = Vec::new();
        push_judge_outline(
            &mut out,
            &SceneJudgeOutline {
                long: false,
                rect: [520, 760, 893, 1303],
            },
            false,
        );
        assert_eq!(out.len(), 2 * 19);
        assert!(out
            .iter()
            .all(|instance| instance.color == OUTLINE_SLIDE && instance.half[0] == 1.0));
        assert_eq!(out[0].center, [520.0, 899.0]);
        assert_eq!(out[18].center, [520.0, 1297.0]);
        assert_eq!(out[19].center, [760.0, 899.0]);
    }

    #[test]
    fn assist_fallback_draws_each_active_ring_and_skips_zero_opacity() {
        let scene = scene_with(vec![
            TopAssist::from_countdown(90, 0, false).unwrap(),
            TopAssist::from_countdown(75, 1, false).unwrap(),
            TopAssist::from_countdown(1, 1, true).unwrap(),
        ]);
        let mut out = Vec::new();
        push_lane_guides(&mut out, &scene, false, None, NoteClips(None));
        assert_eq!(
            out.len(),
            20,
            "two columns and six active arrows, each with a stem and two arms"
        );
    }
}
