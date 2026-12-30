//! Scene-to-instance projection for the wgpu renderer.
//!
//! The renderer owns GPU resources and frame submission. This module owns the temporary indexes
//! needed to turn one playback scene into ordered draw instances, so scene interpretation does not
//! become renderer state.

use rbviewer_core::layout::{PlayfieldPerspective, PlayfieldProjection, BORDER_X, PLAY_H, PLAY_W};
use rbviewer_core::{Scene, SceneFlashlight, SceneJudgeOutline};
use rustc_hash::FxHashMap;

use super::note_animation::NoteClips;
use super::notes::{push_chain_links, push_douji_rings, push_note};
use super::primitives::{
    encode, push_bound_sprite_rotated, push_rect, push_rotated_rect, push_rotated_rect_trig,
};
use super::skin::HotRole;
use super::{
    ColorSpace, Instance, Skin, VisualStyle, PROJ_LANE_COVER_CLIP, PROJ_NO_HORIZON_FADE,
    PROJ_PLANAR,
};

pub(super) struct SceneInstanceRanges {
    pub ready: std::ops::Range<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Quality {
    Full,
    ReducedAnim,
    MinimalFx,
    Survival,
}

impl Quality {
    pub(super) fn decor_tick(self, tick: i32) -> i32 {
        match self {
            Self::Full => tick,
            Self::ReducedAnim => tick & !1,
            Self::MinimalFx | Self::Survival => 0,
        }
    }
}

impl super::Renderer {
    /// 仅调整装饰的求值和绘制，不改变场景时间、判定区域或玩法可见性。
    pub fn set_quality_level(&mut self, level: u8) {
        self.scene_instances.quality = match level {
            0 => Quality::Full,
            1 => Quality::ReducedAnim,
            2 => Quality::MinimalFx,
            _ => Quality::Survival,
        };
    }
}

pub(super) struct SceneInstanceBuilder {
    pub(super) quality: Quality,
    visible_notes: FxHashMap<u32, usize>,
    visible_note_indices: Vec<u32>,
    beam_group_indices: FxHashMap<(u8, bool, i32), usize>,
    beam_groups: Vec<Vec<(f32, f32, f32)>>,
    collection_note_indices: Vec<usize>,
    chain_note_indices: [Vec<usize>; 2],
}

impl SceneInstanceBuilder {
    pub(super) fn new() -> Self {
        Self {
            quality: Quality::Full,
            visible_notes: FxHashMap::default(),
            visible_note_indices: Vec::new(),
            beam_group_indices: FxHashMap::default(),
            beam_groups: Vec::new(),
            collection_note_indices: Vec::new(),
            chain_note_indices: [Vec::new(), Vec::new()],
        }
    }

    fn rebuild_visible_notes(&mut self, notes: &[rbviewer_core::SceneNote]) {
        self.visible_notes.clear();
        self.visible_note_indices.clear();
        self.visible_notes.reserve(notes.len());
        self.visible_note_indices.reserve(notes.len());
        for (index, note) in notes.iter().enumerate() {
            self.visible_notes.insert(note.index, index);
            self.visible_note_indices.push(note.index);
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Scene instance building receives scene, skin, style and projection inputs explicitly."
    )]
    pub(super) fn push_scene_instances(
        &mut self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        surface_srgb: ColorSpace,
        skin: Option<&Skin>,
        clips: NoteClips,
        style: VisualStyle,
        perspective: PlayfieldPerspective,
        proj: &PlayfieldProjection,
    ) -> SceneInstanceRanges {
        let modifiers = super::style::component(skin, "note.modifiers");
        let params = &modifiers["params"];
        let multi_fx = match params["multi_fx_mode"]
            .as_str()
            .or_else(|| modifiers["style"].as_str())
        {
            Some("classic") => super::MultiFx::Classic,
            Some("standard") => super::MultiFx::Standard,
            _ => style.multi_fx,
        };
        let beam_color = if params["beam_enabled"] == false {
            None
        } else {
            super::style::rgb(&params["beam_color"]).or(style.beam_color)
        };
        let simplified = self.quality >= Quality::MinimalFx;
        let survival = self.quality == Quality::Survival;
        if !simplified {
            clips.stage_damage(out, scene.stage_damage, skin, surface_srgb);
        }
        let reflec = !simplified && !super::style::disabled(skin, "fx.reflec_flight");
        if !scene.hide_notes && reflec {
            for &flash in &scene.wall_reflections {
                clips.wall_reflection(out, flash);
            }
        }
        if style.lane_guide && !scene.hide_lane_guide {
            push_lane_guides(out, scene, surface_srgb, skin, clips);
        }
        self.collection_note_indices.clear();
        self.beam_group_indices.clear();
        self.chain_note_indices[0].clear();
        self.chain_note_indices[1].clear();
        let group_beams = beam_color.is_some() && !scene.hide_notes;
        let mut has_chain = false;
        let mut visible_stable = self.visible_note_indices.len() == scene.notes.len();
        for (index, note) in scene.notes.iter().enumerate() {
            visible_stable &= !visible_stable || self.visible_note_indices[index] == note.index;
            if scene.hide_notes {
                continue;
            }
            if note.chain_next >= 0 {
                has_chain = true;
                self.chain_note_indices[usize::from(note.red)].push(index);
            }
            if note.collection_head.is_some() || !note.collection_points.is_empty() {
                self.collection_note_indices.push(index);
            }
            let beam_alpha = note.opacity() * note.spatial_visibility_at(note.y);
            if group_beams && beam_alpha > 0.02 {
                // In dual play both halves are local. Group by screen half, TOP and
                // remaining steps; adding the common scene frame does not change equality.
                let key = (note.route_side, note.top, note.c0);
                let next = self.beam_group_indices.len();
                let group = *self.beam_group_indices.entry(key).or_insert(next);
                if group == self.beam_groups.len() {
                    self.beam_groups.push(Vec::new());
                }
                self.beam_groups[group].push((note.x, note.y, beam_alpha));
            }
        }
        if !scene.hide_notes {
            if has_chain {
                if !visible_stable {
                    self.rebuild_visible_notes(&scene.notes);
                }
                let start = out.len();
                push_chain_links(
                    out,
                    scene,
                    surface_srgb,
                    skin,
                    &self.visible_notes,
                    &self.chain_note_indices[0],
                    &self.chain_note_indices[1],
                );
                tag_lane_cover_clip(&mut out[start..]);
            }
            let start = out.len();
            if !simplified {
                clips.reflec_flights(out, scene, skin, style.half_red.0, surface_srgb);
            }
            tag_lane_cover_clip(&mut out[start..]);
            let start = out.len();
            if let Some(beam_rgb) = beam_color {
                for group in &mut self.beam_groups[..self.beam_group_indices.len()] {
                    group.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for &[(x0, y0, a0), (x1, y1, a1)] in group.array_windows() {
                        push_beam(out, x0, y0, x1, y1, a0.min(a1), beam_rgb, surface_srgb);
                    }
                    group.clear();
                }
            }
            tag_lane_cover_clip(&mut out[start..]);
        }
        if style.judge_area_overlay && !scene.hide_judge_overlays {
            for zone in &scene.judge_zones {
                push_judge_zone(out, zone.rect, surface_srgb);
            }
            for outline in &scene.judge_outlines {
                push_judge_outline(out, outline, surface_srgb);
            }
        }
        if !scene.hide_notes {
            for note in &scene.notes {
                if note.opacity() <= 0.0 && !note.waiting {
                    continue;
                }
                let start = out.len();
                push_note(
                    out,
                    note,
                    surface_srgb,
                    skin,
                    style.object_scale,
                    style.object_scale_base,
                    clips,
                );
                if note.simultaneous_ring || !note.switch_rings.is_empty() {
                    push_douji_rings(out, note, skin, surface_srgb, style.object_scale, multi_fx);
                }
                tag_lane_cover_clip(&mut out[start..]);
            }
            for &index in &self.collection_note_indices {
                let note = &scene.notes[index];
                let start = out.len();
                super::notes::push_collection_marks(
                    out,
                    note,
                    clips,
                    skin,
                    style.object_scale,
                    style.object_scale_base,
                    surface_srgb,
                );
                tag_lane_cover_clip(&mut out[start..]);
            }
            let start = out.len();
            if reflec {
                super::reflec::particles(
                    out,
                    &scene.reflec_particles,
                    scene.frame,
                    skin,
                    surface_srgb,
                );
            }
            tag_lane_cover_clip(&mut out[start..]);
        }
        // 场景按生成顺序保存击打效果。按半场取最新四个，保留原本的叠加顺序。
        let mut discard = [0usize; 2];
        if self.quality == Quality::MinimalFx {
            for impact in &scene.impacts {
                discard[usize::from(impact.upper)] += 1;
            }
            discard = discard.map(|n| n.saturating_sub(4));
        }
        for impact in scene
            .impacts
            .iter()
            .take(if survival { 0 } else { usize::MAX })
        {
            let older = &mut discard[usize::from(impact.upper)];
            if *older != 0 {
                *older -= 1;
                continue;
            }
            let start = out.len();
            clips.impact(
                out,
                impact,
                style.alternate_hits[usize::from(impact.upper)],
                skin,
                surface_srgb,
            );
            if impact.upper {
                tag_lane_cover_clip(&mut out[start..]);
            }
        }
        if let Some(cover_y) = perspective.cover_bottom_y() {
            let start = out.len();
            push_lane_cover(out, cover_y, surface_srgb);
            let guides = super::style::component(skin, "stage.guides");
            if let Some([r, g, b]) = super::style::rgb(&guides["params"]["cover_line_color"]) {
                for line in &mut out[start..] {
                    line.color = encode([r, g, b, line.color[3]], surface_srgb);
                }
            }
        }
        if let Some(fl) = scene.flashlight {
            push_flashlight(out, fl, surface_srgb);
        }
        for caption in &scene.captions {
            let start = out.len();
            clips.caption(out, scene, caption, style.caption_layout, skin);
            if caption.upper {
                tag_lane_cover_clip(&mut out[start..]);
            }
        }
        let ready = clips.stage_overlays(
            out,
            scene,
            style.frame_style,
            self.quality,
            skin,
            style.half_red,
            style.show_opponent,
            surface_srgb,
            proj.is_perspective,
        );
        SceneInstanceRanges { ready }
    }
}

fn push_flashlight(out: &mut Vec<Instance>, fl: SceneFlashlight, surface_srgb: ColorSpace) {
    // Extend half a playfield above y = 0 while anchoring the bottom edge at PLAY_H so tall
    // width-first screens stay purely black above the top border as well.
    let top_extend = PLAY_H * 0.5;
    let total_h = PLAY_H + top_extend;
    let half_h = total_h * 0.5;
    let center_y = PLAY_H - half_h;
    out.push(Instance {
        center: [PLAY_W * 0.5, center_y],
        half: [PLAY_W * 0.5, half_h],
        color: encode([0.0, 0.0, 0.0, 1.0], surface_srgb),
        radius: 0.0,
        uv_min: [
            (fl.lower_reveal_y / PLAY_H).clamp(0.0, 1.0),
            (fl.upper_reveal_y.unwrap_or(0.0) / PLAY_H).clamp(0.0, 1.0),
        ],
        uv_max: [
            ((fl.feather * 0.5) / PLAY_H).clamp(0.0, 1.0),
            if fl.upper_reveal_y.is_some() {
                1.0
            } else {
                0.0
            },
        ],
        flags: super::FLASHLIGHT_MASK,
        rotation_sin: 0.0,
        rotation_cos: 1.0,
        perspective: [0.0; 2],
        animation_id: 0,
        animation_tick: 0,
        proj_mode: PROJ_PLANAR,
    });
}

/// Line-only lane cover marker above `cover_y`.
///
/// `proj_mode` uses `PROJ_PLANAR | PROJ_NO_HORIZON_FADE` so the line hugs the tilted
/// trapezoid in 3D (and the flat board in 2D) without being eaten by the horizon fade; note
/// geometry is clipped above the same edge in the fragment shader.
fn push_lane_cover(out: &mut Vec<Instance>, cover_y: f32, surface_srgb: ColorSpace) {
    const GOLD_80: [f32; 3] = [0.910, 0.824, 0.608];
    const GOLD_98: [f32; 3] = [1.000, 0.984, 0.941];
    let mode = PROJ_PLANAR | PROJ_NO_HORIZON_FADE;
    let line_w = PLAY_W - 2.0 * BORDER_X;

    // Lower edge line: soft additive halo, GOLD_80 rail, GOLD_98 bright core.
    for (h, r, rgb, a, additive) in [
        (20.0, 10.0, GOLD_80, 0.12, true),
        (8.0, 4.0, GOLD_80, 0.28, true),
        (3.6, 1.8, GOLD_80, 0.90, false),
        (1.6, 0.8, GOLD_98, 0.96, false),
    ] {
        push_rect(
            out,
            PLAY_W * 0.5,
            cover_y,
            line_w,
            h,
            r,
            [rgb[0], rgb[1], rgb[2], a],
            surface_srgb,
        );
        if let Some(inst) = out.last_mut() {
            inst.flags = if additive { 8 } else { 0 };
            inst.proj_mode = mode;
        }
    }
}

fn tag_lane_cover_clip(instances: &mut [Instance]) {
    for instance in instances {
        instance.proj_mode |= PROJ_LANE_COVER_CLIP;
    }
}

/// Corner-bracket colour, stroke and arm length of a judgement zone box.
const ZONE_EDGE: [f32; 4] = [1.0, 0.78, 0.20, 0.5];
const ZONE_WIDTH: f32 = 2.0;
const ZONE_ARM: f32 = 20.0;

/// The four corner brackets of a rectangle (`[x0, x1, y0, y1]`): two short ticks per corner
/// marking the exact extents with a fraction of the ink of a full outline. Neighbouring lane
/// zones overlap by design; full box edges would cross the whole field in a gold grid, while
/// the corners still show every rectangle's size and position at a glance.
fn push_corners(
    out: &mut Vec<Instance>,
    rect: [f32; 4],
    color: [f32; 4],
    width: f32,
    arm: f32,
    surface_srgb: ColorSpace,
) {
    let [x0, x1, y0, y1] = rect;
    let (hw, ha) = (width * 0.5, arm * 0.5);
    for (x, y, dx, dy) in [
        (x0, y0, 1.0, 1.0),
        (x1, y0, -1.0, 1.0),
        (x0, y1, 1.0, -1.0),
        (x1, y1, -1.0, -1.0),
    ] {
        push_rect(
            out,
            x + dx * ha,
            y + dy * hw,
            arm,
            width,
            0.0,
            color,
            surface_srgb,
        );
        push_rect(
            out,
            x + dx * hw,
            y + dy * ha,
            width,
            arm,
            0.0,
            color,
            surface_srgb,
        );
    }
}

/// One fixed touch-judgement zone (`Scene::judge_zones`, inclusive pixels `[x0, x1, y0, y1]`):
/// gold corner brackets at the rectangle's corners, drawn under the notes. Product
/// extension — the arcade never draws these zones. Each rectangle is the judgement's own
/// rectangle for an ordinary tap on its arrival point (`rbsim::judge_zones`); it is not the
/// rectangle of a long note or a slide.
fn push_judge_zone(out: &mut Vec<Instance>, rect: [i32; 4], surface_srgb: ColorSpace) {
    let [x0, x1, y0, y1] = rect;
    let (x0, x1, y0, y1) = (x0 as f32, x1 as f32, y0 as f32, y1 as f32);
    let arm = ZONE_ARM.min((x1 - x0) * 0.3).min((y1 - y0) * 0.3).max(0.0);
    push_corners(
        out,
        [x0, x1, y0, y1],
        ZONE_EDGE,
        ZONE_WIDTH,
        arm,
        surface_srgb,
    );
}

/// Colour, stroke and arm length of the outline brackets: a long note's rectangle, a slide's.
const OUTLINE_LONG: [f32; 4] = [1.0, 1.0, 1.0, 0.35];
const OUTLINE_SLIDE: [f32; 4] = [0.62, 0.86, 1.0, 0.35];
const OUTLINE_WIDTH: f32 = 1.5;
const OUTLINE_ARM: f32 = 16.0;

/// One bracketed outline (`Scene::judge_outlines`): the rectangle a press is judged in for a
/// long note or a slide standing on its arrival point, marked with corner brackets in the
/// same quiet style as the tap zones. Product extension — the arcade never draws these;
/// `rbsim::judge_outlines` derives each from the judgement.
fn push_judge_outline(
    out: &mut Vec<Instance>,
    outline: &SceneJudgeOutline,
    surface_srgb: ColorSpace,
) {
    let [x0, x1, y0, y1] = outline.rect;
    let (x0, x1, y0, y1) = (x0 as f32, x1 as f32, y0 as f32, y1 as f32);
    let color = if outline.long {
        OUTLINE_LONG
    } else {
        OUTLINE_SLIDE
    };
    let arm = OUTLINE_ARM
        .min((x1 - x0) * 0.3)
        .min((y1 - y0) * 0.3)
        .max(0.0);
    push_corners(
        out,
        [x0, x1, y0, y1],
        color,
        OUTLINE_WIDTH,
        arm,
        surface_srgb,
    );
}

fn push_lane_guides(
    out: &mut Vec<Instance>,
    scene: &Scene,
    surface_srgb: ColorSpace,
    skin: Option<&Skin>,
    clips: NoteClips,
) {
    // : seeks into a 60-step cycle. Four stationary arrow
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
            let Some(bound) = skin.and_then(|sk| sk.hot_bound(role)) else {
                return false;
            };
            let [w, h] = bound.size_or(w, h);
            push_bound_sprite_rotated(
                out,
                x,
                y,
                w,
                h,
                bound,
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
        if !texture(out, HotRole::TopAssistBg, y, 74.0, 200.0, opacity) {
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
            if let Some(instance) = out.last_mut() {
                instance.flags |= 8;
            }
        }
        for index in 0..4 {
            let age = tick - index * 8;
            let Some(&level) = ARROW.get(age as usize).filter(|&&level| level != 0) else {
                continue;
            };
            let y = line + (45 + index * 56) as f32 * direction;
            let opacity = alpha * f32::from(level) / 255.0;
            if !texture(out, HotRole::TopAssistLine, y, 68.0, 62.0, opacity) {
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
#[allow(
    clippy::too_many_arguments,
    reason = "Beam endpoints, opacity, colour and surface are independent inputs."
)]
fn push_beam(
    out: &mut Vec<Instance>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    opacity: f32,
    rgb: [f32; 3],
    surface_srgb: ColorSpace,
) {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return;
    }
    let sin = dx / len;
    let cos = dy / len;
    push_rotated_rect_trig(
        out,
        cx,
        cy,
        7.0,
        len,
        3.5,
        [rgb[0], rgb[1], rgb[2], 0.35 * opacity],
        surface_srgb,
        sin,
        cos,
    );
    push_rotated_rect_trig(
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
            0.85 * opacity,
        ],
        surface_srgb,
        sin,
        cos,
    );
}

#[cfg(test)]
mod tests;
