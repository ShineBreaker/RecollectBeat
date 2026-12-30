//! Gameplay placements on the fixed-step AFP timelines (,,
//! ). Instances stay interleaved with their ordinary skin counterparts.
use super::animation::AnimationLayer;
use super::primitives::push_rotated_rect;
use super::{spritesheet_fx, style, Instance, Skin};
use crate::animation::Role;
use rbviewer_core::layout::{PLAY_H, PLAY_W};
use rbviewer_core::scene::{
    ImpactKind, Scene, SceneCaption, SceneImpact, StageDamage, WallReflection,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(super) struct NoteClips<'a>(
    pub Option<(&'a BTreeMap<u32, AnimationLayer>, Option<&'a style::Studio>)>,
);

impl<'a> NoteClips<'a> {
    /// Two independently skinnable timelines follow each flight.
    pub fn reflec_flights(
        self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        skin: Option<&Skin>,
        upper_red: bool,
        srgb: super::ColorSpace,
    ) {
        if style::disabled(skin, "fx.reflec_flight") {
            return;
        }
        for flight in &scene.reflec_flights {
            if spritesheet_fx::draw(
                out,
                skin,
                "fx.reflec_flight",
                flight.red == upper_red,
                (flight.x as f32, flight.y as f32),
                flight.age,
                super::PROJ_PLANAR,
            ) {
                continue;
            }
            let role = match flight.top {
                true => Role::ReflecTop,
                false => Role::ReflecFlight,
            };
            let imported = self.sprite(
                out,
                role,
                (flight.x as f32, flight.y as f32),
                flight.age,
                1.0,
                flight.angle,
                1.0,
            );
            if !imported {
                super::reflec::flight(out, flight, skin, srgb);
            }
        }
    }

    pub(super) fn layer(self, role: Role) -> Option<&'a AnimationLayer> {
        let (layers, studio) = self.0?;
        if let Some(style) = studio {
            style.movie(role)?;
        }
        layers.get(&(role as u32))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Note animation placement consumes independent scene and rendering inputs."
    )]
    pub fn sprite(
        self,
        out: &mut Vec<Instance>,
        role: Role,
        pos: (f32, f32),
        tick: i32,
        scale: f32,
        angle: f32,
        alpha: f32,
    ) -> bool {
        let Some(layer) = self.layer(role) else {
            return false;
        };
        let [w, h] = layer.size;
        let index = out.len();
        push_rotated_rect(
            out,
            pos.0,
            pos.1,
            w * scale,
            h * scale,
            0.0,
            [1.0, 1.0, 1.0, alpha],
            super::ColorSpace::Linear,
            angle,
        );
        self.tag(out, index, role, tick);
        true
    }

    /// /: the cabinet frame (78) separates backdrop/bursts (74/75)
    /// and READY (76) from the finish captions and beams (81).
    #[allow(
        clippy::too_many_arguments,
        reason = "Stage overlays carry frame style, fallback skin, side colors, opponent visibility, and color space explicitly."
    )]
    pub fn stage_overlays(
        self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        frame_style: u32,
        quality: super::scene_instances::Quality,
        skin: Option<&Skin>,
        half_red: (bool, bool),
        show_opponent: crate::OpponentVisibility,
        srgb: super::ColorSpace,
        is_perspective: bool,
    ) -> std::ops::Range<u32> {
        let center = (PLAY_W / 2.0, PLAY_H / 2.0);
        let once = |out: &mut Vec<_>, role, pos, age, angle| {
            if self
                .layer(role)
                .is_some_and(|layer| age >= 0 && (age as usize) < layer.duration())
            {
                self.sprite(out, role, pos, age, 1.0, angle, 1.0);
            }
        };
        let milestone = !style::disabled(skin, "fx.milestone");
        let mut builtin_ready = 0..0;
        if milestone {
            let black = self.layer(Role::FinishBlack);
            let duration = black.map_or(180, AnimationLayer::duration);
            let ages = scene.no_miss.map(|effect| effect.map(|finish| finish.age));
            if let Some(age) = super::finish::backdrop_age(ages, duration) {
                if black.is_some() {
                    once(out, Role::FinishBlack, center, age, 0.0);
                } else {
                    super::finish::backdrop(out, age);
                }
            }
            for (index, effect) in scene.no_miss.iter().enumerate() {
                if let Some(effect) = effect {
                    let burst = match (index, effect.excellent) {
                        (0, false) => Role::FullComboBurstYou,
                        (0, true) => Role::ExcellentBurstYou,
                        (_, false) => Role::FullComboBurstRival,
                        (_, true) => Role::ExcellentBurstRival,
                    };
                    if self.layer(burst).is_some() {
                        once(out, burst, center, effect.age, 0.0);
                    } else {
                        super::finish_burst::draw(
                            out,
                            effect.age,
                            if effect.excellent {
                                crate::FinishGrade::Excellent
                            } else {
                                crate::FinishGrade::FullCombo
                            },
                            if index == 0 {
                                crate::PlayerSlot::Local
                            } else {
                                crate::PlayerSlot::Rival
                            },
                            skin,
                            srgb,
                        );
                    }
                }
            }
            let start = out.len() as u32;
            builtin_ready = start..start;
            if let Some(tick) = scene
                .ready_tick
                .filter(|_| style::component(skin, "fx.milestone")["params"]["skip_ready"] != true)
            {
                if !spritesheet_fx::draw(
                    out,
                    skin,
                    "fx.milestone",
                    false,
                    center,
                    tick,
                    super::PROJ_UPRIGHT_TEXT,
                ) && !self.sprite(out, Role::Ready, center, tick, 1.0, 0.0, 1.0)
                {
                    builtin_ready = super::ready::draw(out, tick, skin, is_perspective);
                }
            }
        }
        // `u32::MAX` is the picker's default built-in frame; numbered styles draw the
        // imported `gmframe` animation when present and otherwise yield to the built-in frame.
        if quality == super::scene_instances::Quality::Survival {
            return builtin_ready;
        }
        let mut drew_imported_frame = false;
        if frame_style != u32::MAX {
            let role = Role::STAGE_FRAMES
                .get(frame_style as usize)
                .copied()
                .unwrap_or(Role::Frame1);
            if let Some(layer) = self.layer(Role::FrameDown) {
                let [w, h] = layer.size;
                self.sprite(
                    out,
                    Role::FrameDown,
                    (layer.origin[0] - 15. + w * 0.5, layer.origin[1] + h * 0.5),
                    quality.decor_tick(scene.stage_tick),
                    1.,
                    0.,
                    1.,
                );
                drew_imported_frame = true;
            }
            if let Some((role, layer)) = [role, Role::Frame1]
                .into_iter()
                .find_map(|r| Some((r, self.layer(r)?)))
            {
                let [w, h] = layer.size;
                let [x, y] = layer.origin;
                self.sprite(
                    out,
                    role,
                    (x - 15.0 + w * 0.5, y + h * 0.5),
                    quality.decor_tick(scene.stage_tick),
                    1.0,
                    0.0,
                    1.0,
                );
                drew_imported_frame = true;
            }
        }
        if !drew_imported_frame && !is_perspective {
            super::stage_frame::push_default_stage_frame(
                out,
                half_red,
                show_opponent,
                scene.beat_pulse,
                srgb,
            );
        }
        if !milestone {
            return builtin_ready;
        }
        for (index, effect) in scene.no_miss.iter().enumerate() {
            let Some(effect) = effect else { continue };
            let text = match (index, effect.excellent) {
                (0, false) => Role::FullComboYou,
                (0, true) => Role::ExcellentYou,
                (_, false) => Role::FullComboRival,
                (_, true) => Role::ExcellentRival,
            };
            if self.layer(text).is_some() {
                once(out, text, center, effect.age, 0.0);
            } else {
                super::finish_text::draw(
                    out,
                    effect.age,
                    if effect.excellent {
                        crate::FinishGrade::Excellent
                    } else {
                        crate::FinishGrade::FullCombo
                    },
                    if index == 0 {
                        crate::PlayerSlot::Local
                    } else {
                        crate::PlayerSlot::Rival
                    },
                    skin,
                );
            }
        }
        for (index, effect) in scene.no_miss.iter().enumerate() {
            let Some(effect) = effect else { continue };
            let upper = index != 0;
            for (beam, (x, y)) in super::finish::BEAMS.iter().zip(effect.beams) {
                if let Some(layer) = self.layer(beam.role) {
                    // SetOrigin(3,2) anchors the bottom centre, then the rival rotates by pi.
                    let half = 0.5 * layer.size[1];
                    let center_y = y as f32 + if upper { half } else { -half };
                    let angle = if upper { std::f32::consts::PI } else { 0.0 };
                    once(out, beam.role, (x as f32, center_y), effect.age, angle);
                } else {
                    beam.draw(
                        out,
                        (x, y),
                        effect.age,
                        if upper {
                            super::Half::Upper
                        } else {
                            super::Half::Lower
                        },
                        skin,
                        srgb,
                    );
                }
            }
        }
        builtin_ready
    }

    pub fn stage_damage(
        self,
        out: &mut Vec<Instance>,
        damage: [Option<StageDamage>; 2],
        skin: Option<&Skin>,
        srgb: super::ColorSpace,
    ) {
        if style::disabled(skin, "fx.miss_damage")
            || style::component(skin, "fx.miss_damage")["params"]["reduce_flash"] == true
        {
            return;
        }
        for (half, flash) in damage.into_iter().enumerate() {
            let Some(StageDamage { age, red }) = flash else {
                continue;
            };
            let upper = half == 0;
            let role = match (upper, red) {
                (true, true) => Role::DamageUpperRed,
                (true, false) => Role::DamageUpperBlue,
                (false, true) => Role::DamageLowerRed,
                (false, false) => Role::DamageLowerBlue,
            };
            let stage = if red {
                Role::StageDamageRed
            } else {
                Role::StageDamageBlue
            };
            let role = if self.layer(stage).is_some() {
                stage
            } else {
                role
            };
            if let Some(layer) = self.layer(role) {
                if (0..layer.duration() as i32).contains(&age) {
                    self.sprite(out, role, (PLAY_W / 2.0, PLAY_H / 2.0), age, 1.0, 0.0, 1.0);
                }
                continue;
            }
            super::damage::stage_band(
                out,
                if upper {
                    super::Half::Upper
                } else {
                    super::Half::Lower
                },
                if red {
                    crate::Palette::Red
                } else {
                    crate::Palette::Blue
                },
                age,
                skin,
                srgb,
            );
        }
    }

    pub fn caption(
        self,
        out: &mut Vec<Instance>,
        scene: &Scene,
        caption: &SceneCaption,
        layout: Option<(f32, f32)>,
        skin: Option<&Skin>,
    ) {
        let slot = "fx.judgement_caption";
        if style::disabled(skin, slot) {
            return;
        }
        let params = &style::component(skin, slot)["params"];
        let layout = layout
            .or_else(|| style::number(&params["pos_fraction"]).map(|f| (1., f.clamp(0., 1.))));
        let (position, scale) = match layout {
            None => (caption.arcade_position(scene.geo), 1.0),
            Some((scale, fraction)) => {
                let (line, ring) = if caption.upper {
                    (scene.geo.line_opponent, scene.geo.aux_opponent)
                } else {
                    (scene.geo.line_local, scene.geo.aux_local)
                };
                let x = caption.ring_x() as f32;
                ((x, line as f32 + (ring - line) as f32 * fraction), scale)
            }
        };
        let age = scene.frame - caption.frame;
        let start = out.len();
        let exclusive = spritesheet_fx::draw(
            out,
            skin,
            slot,
            caption.upper,
            position,
            age,
            super::PROJ_UPRIGHT_TEXT,
        );
        for quad in &mut out[start..] {
            quad.half = quad.half.map(|n| n * scale);
        }
        if exclusive {
            return;
        }
        let scale = scale
            * style::number(&params["scale"])
                .unwrap_or(1.)
                .clamp(0.01, 20.);
        if !self.sprite(
            out,
            Role::caption(caption.grade),
            position,
            age,
            scale,
            0.0,
            1.0,
        ) {
            super::judgement::draw(out, skin, caption.grade, position, age, scale);
        }
    }

    pub fn wall_reflection(self, out: &mut Vec<Instance>, flash: WallReflection) {
        let role = if flash.red {
            Role::WallRed
        } else {
            Role::WallBlue
        };
        if self
            .layer(role)
            .is_some_and(|clip| (0..clip.duration() as i32).contains(&flash.age))
        {
            self.sprite(
                out,
                role,
                (flash.x as f32, flash.y as f32),
                flash.age,
                1.0,
                0.0,
                1.0,
            );
        }
    }

    pub fn impact(
        self,
        out: &mut Vec<Instance>,
        e: &SceneImpact,
        style: crate::HitStyle,
        skin: Option<&Skin>,
        srgb: super::ColorSpace,
    ) {
        let pool = match e.kind {
            ImpactKind::Hit => (Role::Hit, 40, [1.0, 0.86, 0.42]),
            ImpactKind::Slide => (Role::SlideHit, 60, [0.55, 0.91, 1.0]),
            ImpactKind::Keep => (Role::Keep, 40, [0.54, 1.0, 0.77]),
            ImpactKind::Damage => (Role::Damage, 30, [1.0, 0.78, 0.25]),
        };
        let slot = pool.0.slot();
        if style::disabled(skin, slot)
            || spritesheet_fx::draw(
                out,
                skin,
                slot,
                e.upper,
                (e.x as f32, e.y as f32),
                e.age,
                super::PROJ_UPRIGHT,
            )
        {
            return;
        }
        let first = out.len();
        self.impact_art(out, e, style, skin, srgb, pool);
        let params = &style::component(skin, slot)["params"];
        let scale = style::number(&params["scale"]).unwrap_or(1.).clamp(0., 20.);
        let alpha = style::number(&params["alpha"]).unwrap_or(1.).clamp(0., 1.);
        let mode = style::projection(&params["proj_mode"]);
        if scale != 1. || alpha != 1. || mode.is_some() {
            for quad in &mut out[first..] {
                for (i, pivot) in [e.x as f32, e.y as f32].into_iter().enumerate() {
                    quad.center[i] = pivot + (quad.center[i] - pivot) * scale;
                    quad.half[i] *= scale;
                }
                quad.color[3] *= alpha;
                if let Some(mode) = mode {
                    quad.proj_mode = mode;
                    if mode == super::PROJ_SCREEN_ORTHO && quad.animation_id == 0 {
                        quad.center[0] /= PLAY_W;
                        quad.half[0] /= PLAY_W;
                        quad.center[1] /= PLAY_H;
                        quad.half[1] /= PLAY_H;
                    }
                }
            }
        }
    }

    fn impact_art(
        self,
        out: &mut Vec<Instance>,
        e: &SceneImpact,
        style: crate::HitStyle,
        skin: Option<&Skin>,
        srgb: super::ColorSpace,
        (role, default_frames, color): (Role, usize, [f32; 3]),
    ) {
        // selects gmexp_00/01 independently for each half's hit and
        // bigbang pools. KEEP and MISS always use their gmexp_effect scenes.
        let role = match (style, role) {
            (crate::HitStyle::Alternate, Role::Hit) if self.layer(Role::HitAlternate).is_some() => {
                Role::HitAlternate
            }
            (crate::HitStyle::Alternate, Role::SlideHit)
                if self.layer(Role::SlideHitAlternate).is_some() =>
            {
                Role::SlideHitAlternate
            }
            _ => role,
        };
        // A requested second style that is absent falls back to the first
        // style's clip, including its static/builtin artwork. Do not pass the
        // request flag to the fallback draw or it would select the second
        // style's reduced particle set without its clip.
        let alternate_art = if matches!(role, Role::HitAlternate | Role::SlideHitAlternate) {
            crate::HitStyle::Alternate
        } else {
            crate::HitStyle::Standard
        };
        let duration = self
            .layer(role)
            .map_or(default_frames, AnimationLayer::duration);
        if !(0..duration as i32).contains(&e.age) {
            return;
        }
        let pos = (e.x as f32, e.y as f32);
        // : the upper and lower pool layers only translate to their anchors.
        if self.sprite(out, role, pos, e.age, 1.0, 0.0, 1.0) {
            return;
        }
        if e.kind == ImpactKind::Slide
            && skin.is_some_and(|sk| super::slide_hit::draw(out, e, sk, alternate_art, srgb))
        {
            return;
        }
        if e.kind == ImpactKind::Damage {
            super::damage::draw(out, e, skin, srgb);
            return;
        }
        if matches!(e.kind, ImpactKind::Hit | ImpactKind::Keep) {
            // : both pools share 30 one-step spark poses, then ten blank steps.
            if e.age >= 30 {
                return;
            }
            if let Some(skin) = skin {
                if super::hit::draw(out, e, skin, alternate_art, srgb) {
                    return;
                }
            }
        }
        let phase = (e.age + 1) as f32 / duration as f32;
        let radius = 20.0 + 51.0 * phase.sqrt();
        let opacity = (1.0 - phase).powi(2);
        let stretch = if e.kind == ImpactKind::Slide {
            2.4
        } else {
            1.0
        };
        for ray in 0..8 {
            let angle = ray as f32 * std::f32::consts::TAU / 8.0;
            push_rotated_rect(
                out,
                pos.0 + angle.sin() * radius * stretch,
                pos.1 + angle.cos() * radius,
                3.0,
                (1.0 - phase) * 16.0 + 2.0,
                1.5,
                [color[0], color[1], color[2], opacity],
                srgb,
                angle,
            );
            if let Some(instance) = out.last_mut() {
                instance.flags |= 8;
            }
        }
    }
}

impl NoteClips<'_> {
    pub(super) fn tag(self, out: &mut [Instance], index: usize, role: Role, tick: i32) {
        if let Some(instance) = out.get_mut(index) {
            instance.animation_id = role as u32;
            instance.animation_tick = tick;
            instance.proj_mode = self
                .0
                .and_then(|(_, studio)| studio?.movie(role))
                .unwrap_or_else(|| style::default_projection(role));
        }
    }
}

pub(super) fn switch_head(state: crate::SwitchState) -> Role {
    if state.is_on() {
        Role::SwitchHeadOn
    } else {
        Role::SwitchHeadOff
    }
}
pub(super) fn switch_body(index: usize) -> Role {
    if index.is_multiple_of(2) {
        Role::SwitchBodyOn
    } else {
        Role::SwitchBodyOff
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::ColorSpace;
    use crate::renderer::Skin;
    use crate::HitStyle;
    use rbviewer_core::layout::{BORDER_BOTTOM, BORDER_TOP};

    #[test]
    fn missing_alternate_hit_falls_back_to_the_first_style() {
        let skin = Skin::builtin();
        for (kind, age) in [(ImpactKind::Hit, 2), (ImpactKind::Slide, 8)] {
            let impact = SceneImpact {
                kind,
                age,
                x: 384,
                y: 650,
                upper: false,
            };
            let mut first = Vec::new();
            NoteClips(None).impact(
                &mut first,
                &impact,
                HitStyle::Standard,
                Some(&skin),
                ColorSpace::Linear,
            );
            let mut fallback = Vec::new();
            NoteClips(None).impact(
                &mut fallback,
                &impact,
                HitStyle::Alternate,
                Some(&skin),
                ColorSpace::Linear,
            );
            assert_eq!(fallback.len(), first.len(), "{kind:?}");
            for (first, fallback) in first.iter().zip(&fallback) {
                assert_eq!(fallback.uv_min, first.uv_min);
                assert_eq!(fallback.uv_max, first.uv_max);
                assert_eq!(fallback.flags, first.flags);
            }
        }
    }

    #[test]
    fn builtin_impact_pools_keep_the_arcade_visible_window() {
        let draw = |kind, age| {
            let impact = SceneImpact {
                kind,
                age,
                x: 384,
                y: if matches!(kind, ImpactKind::Damage) {
                    BORDER_BOTTOM as i32
                } else {
                    650
                },
                upper: false,
            };
            let mut out = Vec::new();
            NoteClips(None).impact(
                &mut out,
                &impact,
                HitStyle::Standard,
                None,
                ColorSpace::Linear,
            );
            out
        };
        for kind in [ImpactKind::Hit, ImpactKind::Keep] {
            assert_eq!(draw(kind, -1).len(), 0);
            assert_eq!(draw(kind, 0).len(), 8);
            assert_eq!(draw(kind, 29).len(), 8);
            assert_eq!(draw(kind, 30).len(), 0);
            assert_eq!(draw(kind, 39).len(), 0);
        }
        assert_eq!(draw(ImpactKind::Slide, -1).len(), 0);
        assert_eq!(draw(ImpactKind::Slide, 0).len(), 8);
        assert_eq!(draw(ImpactKind::Slide, 59).len(), 8);
        assert_eq!(draw(ImpactKind::Slide, 60).len(), 0);
        assert_eq!(draw(ImpactKind::Damage, -1).len(), 0);
        assert_eq!(draw(ImpactKind::Damage, 0).len(), 1);
        assert_eq!(draw(ImpactKind::Damage, 19).len(), 1);
        assert_eq!(draw(ImpactKind::Damage, 20).len(), 0);
    }

    #[test]
    fn border_miss_has_twenty_visible_steps_on_either_edge() {
        for upper in [false, true] {
            for age in 0..30 {
                let miss = SceneImpact {
                    kind: ImpactKind::Damage,
                    age,
                    x: 320,
                    y: if upper { BORDER_TOP } else { BORDER_BOTTOM } as i32,
                    upper,
                };
                let mut out = Vec::new();
                NoteClips(None).impact(
                    &mut out,
                    &miss,
                    HitStyle::Standard,
                    None,
                    ColorSpace::Linear,
                );
                assert_eq!(!out.is_empty(), age < 20, "upper={upper} age={age}");
            }
        }
    }
}
