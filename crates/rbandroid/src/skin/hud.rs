//! CPU-side HUD assets. Gauge geometry comes from the same evaluated, mask-clipped AFP
//! display list as other movies, but never needs to be uploaded to a field presenter.

use super::{AnimationClipSource, AnimationSource};
use rbrender::animation::{HudSwing, Role};
use rbviewer_core::hud::HudFrame;
use std::sync::Arc;

pub(crate) struct Motion {
    normal: HudSwing,
    hard: HudSwing,
    bar: HudSwing,
}

impl Motion {
    pub(crate) fn new(source: Option<&AnimationSource>) -> Self {
        Self {
            normal: source
                .and_then(|s| s.hud_swing.clone())
                .unwrap_or_else(HudSwing::builtin),
            hard: source
                .and_then(|s| s.hard_hud_swing.clone())
                .unwrap_or_else(HudSwing::builtin_hard),
            bar: source
                .and_then(|s| s.hard_bar_swing.clone())
                .unwrap_or_else(HudSwing::builtin_hard_bar),
        }
    }

    fn offsets(&self, hard: bool, age: i32) -> (f32, f32) {
        let body = if hard { &self.hard } else { &self.normal };
        let bar = if hard { &self.bar } else { body };
        let dx = |curve: &HudSwing| curve.at(age) - curve.at(-1);
        (dx(body), dx(bar))
    }

    pub(crate) fn apply(&self, frame: HudFrame, enabled: bool) -> HudFrame {
        let age = if enabled { frame.bigbang_hit_age() } else { -1 };
        let (hud, bar) = self.offsets(frame.is_hard(), age);
        frame.with_shake(hud, bar)
    }
}

const ROLES: [Role; 5] = [
    Role::ClearGauge,
    Role::GaugeRed,
    Role::GaugeBlue,
    Role::LifeGaugeYou,
    Role::LifeGaugeRival,
];
pub(crate) const TRIANGLE_FLOATS: usize = 22;

/// The Java side caches texture indices and a reusable output array for this generation.
#[derive(Default)]
pub(crate) struct Gauges {
    generation: i64,
    clips: [Option<Arc<Gauge>>; ROLES.len()],
}

impl Gauges {
    /// Split before sending the remaining movies to the render thread. Dropping each
    /// converted clip also releases its native copy of the PNGs and original geometry.
    pub(crate) fn take_from(source: &mut AnimationSource) -> Self {
        let mut next = Self::default();
        for archive in &mut source.archives {
            for clip in archive.clips.extract_if(.., |c| ROLES.contains(&c.role)) {
                if let Some(index) = ROLES.iter().position(|&role| role == clip.role) {
                    next.clips[index] = Gauge::compile(clip).map(Arc::new);
                }
            }
        }
        next
    }

    pub(crate) fn replace(&mut self, mut next: Self) {
        next.generation = self.generation.wrapping_add(1);
        *self = next;
    }

    pub(crate) fn get(&self, role: i32) -> Option<(i64, Arc<Gauge>)> {
        let gauge = self.clips.get(usize::try_from(role).ok()?)?.as_ref()?;
        Some((self.generation, Arc::clone(gauge)))
    }
}

pub(crate) struct Gauge {
    role: Role,
    size: [f32; 2],
    texture_dir: String,
    textures: Vec<String>,
    frames: Vec<Vec<f32>>,
    max_floats: usize,
}

impl Gauge {
    fn compile(clip: AnimationClipSource) -> Option<Self> {
        let animation = clip.animation;
        let mut frames = Vec::new();
        let mut max_floats = 0;
        for tick in 0..animation.frame_count() {
            let mut frame = Vec::new();
            animation.visit_triangles(tick as i32, |texture, blend, mult, add, vertices| {
                frame.push(texture.map_or(-1.0, |i| i as f32));
                frame.push(f32::from(blend));
                frame.extend(mult);
                frame.extend(add);
                for [x, y, u, v] in vertices {
                    frame.extend([(x + 1.0) * 0.5, (y + 1.0) * 0.5, u, v]);
                }
            });
            // Same per-frame buffer limit as the Android mesh consumer.
            if frame.len() > 1_048_576 || !frame.iter().all(|v| v.is_finite()) {
                log::warn!("invalid HUD geometry for {:?} at tick {tick}", clip.role);
                return None;
            }
            max_floats = max_floats.max(frame.len());
            frames.push(frame);
        }
        (max_floats > 0).then_some(Self {
            role: clip.role,
            size: animation.size,
            texture_dir: clip.texture_dir,
            textures: animation.textures,
            frames,
            max_floats,
        })
    }

    pub(crate) fn info(&self, generation: i64) -> serde_json::Value {
        serde_json::json!({
            "width": self.size[0], "height": self.size[1], "textures": self.textures,
            "textureDir": self.texture_dir, "maxFloats": self.max_floats, "generation": generation,
        })
    }

    pub(crate) fn sample(&self, value: i32) -> &[f32] {
        let last = self.frames.len() - 1;
        let ratio = value.clamp(0, 1000) as f32 / 1000.0;
        // Clear and each individual JR tube truncate; versus HP rounds to nearest.
        let tick = match self.role {
            Role::LifeGaugeYou | Role::LifeGaugeRival => (ratio * last as f32).round() as usize,
            _ => (f64::from(ratio) * last as f64) as usize,
        };
        &self.frames[tick.min(last)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::AnimationArchiveSource;
    use rbrender::animation::Animation;
    use serde_json::json;

    #[test]
    fn motion_is_relative_and_only_hard_uses_a_separate_bar_curve() {
        let motion = Motion::new(None);
        assert_eq!(motion.offsets(true, -1), (0.0, 0.0));
        let (body, bar) = motion.offsets(true, 1);
        assert_eq!((body * 1000.0).round(), -10350.0);
        assert_eq!(bar, -10.0);
        assert_eq!(motion.offsets(false, 1), (body, body));
        assert_eq!(motion.offsets(true, 32), (0.0, 0.0));
    }

    #[test]
    fn gauge_wire_order_sampling_and_reload_use_evaluated_triangles() {
        // Two frames: a blank tube, then a triangular pennant with an offset pivot.
        let ir = json!({
            "ir_version":1,"archive":"test","scenes":[{
                "name":"flag","exported_name":"flag","fps":60,
                "width":16,"height":8,"rect":[0,16,0,8],
                "frames":[{"start":0,"count":1},{"start":1,"count":1}],
                "tags":[
                    {"kind":"shape","index":0,"tag_id":132,"shape_id":5,"reference":"pennant"},
                    {"kind":"place_object","index":1,"tag_id":127,"object_id":4,"depth":2,
                     "source_tag_id":5,"update":false,"projection":"none","blend":8,
                     "transform":{"a":1,"b":0,"c":0,"d":1,"tx":10,"ty":4,"tz":0},
                     "has_transform":true,"has_rotation_origin":false,"has_blend":true,
                     "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
                     "has_color":false,"unhandled_flags":0}
                ],
                "shapes":{"5":{"bounds":[0,8,0,4],"vertex_points":[[0,0],[8,2],[0,4]],
                    "render_params":[{"mode":4,"flags":3,"tex_index":0,"tex2_index":0,
                        "tri_count":3,"indices":[0,1,2],"texture":"weave","rgba":"ffffffff",
                        "local_uv":[[0,0],[1,0.5],[0,1]],"blend_color":[0.5,1,1,1]}]}}
            }]
        });
        let animation = Animation::from_json(&ir.to_string(), "flag").unwrap();
        let clips = ROLES
            .into_iter()
            .chain([Role::Ready])
            .map(|role| AnimationClipSource {
                role,
                animation: animation.clone(),
                texture_dir: "anim/sky/textures/test".into(),
                images: vec![],
            })
            .collect();
        let mut source = AnimationSource {
            archives: vec![AnimationArchiveSource {
                archive: "test".into(),
                clips,
            }],
            hud_swing: None,
            hard_hud_swing: None,
            hard_bar_swing: None,
        };
        let mut bank = Gauges::default();
        bank.replace(Gauges::take_from(&mut source));
        assert_eq!(source.role_count(), 1);
        assert_eq!(source.ready_frames(), Some(2));
        assert!(bank.get(-1).is_none() && bank.get(5).is_none());
        for (index, role) in [
            Role::ClearGauge,
            Role::GaugeRed,
            Role::GaugeBlue,
            Role::LifeGaugeYou,
            Role::LifeGaugeRival,
        ]
        .into_iter()
        .enumerate()
        {
            let (generation, gauge) = bank.get(index as i32).unwrap();
            assert_eq!(gauge.role, role);
            let info = gauge.info(generation);
            assert_eq!(info["maxFloats"], 22);
            assert_eq!(info["textureDir"], "anim/sky/textures/test");
            assert_eq!(info["textures"], json!(["weave"]));
            assert!(gauge.sample(-1).is_empty());
            assert_eq!(gauge.sample(500).is_empty(), index < 3);
            assert_eq!(
                gauge.sample(1001),
                &[
                    0., 8., 0.5, 1., 1., 1., 0., 0., 0., 0., 0.375, 0.25, 0., 0., 0.875, 0.5, 1.,
                    0.5, 0.375, 0.75, 0., 1.,
                ]
            );
        }
        let old = bank.get(0).unwrap().0;
        bank.replace(Gauges::take_from(&mut source));
        assert_ne!(bank.generation, old);
        assert!(bank.get(0).is_none());
    }
}
