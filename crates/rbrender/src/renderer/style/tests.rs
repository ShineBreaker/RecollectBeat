use super::*;
use crate::renderer::{
    backdrop, judgement,
    note_animation::NoteClips,
    notes,
    skin::{parse_and_validate_manifest, HotRole},
    ColorSpace, Instance, CLAMP_SPRITE_EDGES,
};
use rbviewer_core::scene::{Grade, ImpactKind, Kind, SceneImpact};
use serde_json::json;

fn fixture(sprites: Value, metrics: Value, components: Value) -> Skin {
    let roles: serde_json::Map<_, _> = sprites
        .as_object()
        .unwrap()
        .keys()
        .map(|name| (name.clone(), json!(name)))
        .collect();
    let manifest = json!({"atlas":{"width":2048,"height":1024},"sprites":sprites,"roles":roles,"metrics":metrics,"components":components});
    Skin::from_manifest(parse_and_validate_manifest(&manifest.to_string(), 2048, 1024).unwrap())
}

fn impact(skin: &Skin, upper: bool, age: i32) -> Vec<Instance> {
    let mut out = vec![];
    NoteClips(None).impact(
        &mut out,
        &SceneImpact {
            kind: ImpactKind::Hit,
            upper,
            age,
            x: 73,
            y: 441,
        },
        crate::HitStyle::Standard,
        Some(skin),
        ColorSpace::Linear,
    );
    out
}

#[test]
fn full_screen_cover_preserves_explicit_studio_backdrops_only() {
    assert!(backdrop::field_visible(false, &Value::Null));
    assert!(!backdrop::field_visible(true, &Value::Null));
    assert!(!backdrop::field_visible(true, &json!({"pack":"builtin"})));
    assert!(backdrop::field_visible(
        true,
        &json!({"pack":"mint","backdrop":{"engine":"layered_image"}})
    ));
}

#[test]
fn side_specific_fractional_grid_samples_subranges_and_owns_expired_frames() {
    let skin = fixture(
        json!({"fx_hit_local":{"x":0,"y":0,"w":1024,"h":512},"fx_hit_opponent":{"x":1024,"y":0,"w":1024,"h":512}}),
        json!({}),
        json!({
            "fx.hit":{"effect":{"engine":"spritesheet","exclusive":true,"fps":30,"blend":"add","logical_size":[85,90],"offset":[1,-2],"per_side":{
                "local":{"grid":[12,6],"frames":[24,48]},"opponent":{"grid":[12,6],"frames":[48,72],"fps":60,"proj_mode":"planar","filter":"nearest"}}}}
        }),
    );
    let first = impact(&skin, false, 0);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].center, [74., 439.]);
    assert_eq!(first[0].half, [42.5, 45.]);
    assert_eq!(first[0].uv_min, [0., 1. / 6.]);
    assert_eq!(first[0].proj_mode, PROJ_UPRIGHT);
    assert_eq!(
        first[0].flags & (CLAMP_SPRITE_EDGES | 8),
        CLAMP_SPRITE_EDGES | 8
    );
    assert_eq!(impact(&skin, false, 1)[0].uv_min, first[0].uv_min);
    assert_eq!(impact(&skin, false, 2)[0].uv_min[0], 1. / 24.);
    assert_eq!(impact(&skin, false, 47).len(), 1);
    assert!(impact(&skin, false, 48).is_empty());
    let rival = impact(&skin, true, 0);
    assert_eq!(rival[0].uv_min, [0.5, 1. / 3.]);
    assert_eq!(rival[0].proj_mode, PROJ_PLANAR);
    assert_ne!(rival[0].flags & 32, 0);
    assert!((impact(&skin, true, 23)[0].uv_max[0] - 1.).abs() < 1e-6);
    // The builtin sparks would still draw at this age.
    assert!(impact(&skin, true, 24).is_empty());
}

#[test]
fn looping_sheet_curves_and_missing_sides_fall_back_independently() {
    let skin = fixture(
        json!({"fx_hit_local":{"x":0,"y":0,"w":90,"h":30}}),
        json!({}),
        json!({"fx.hit":{"effect":{"engine":"spritesheet","per_side":{"local":{"grid":[3,1],"frames":[0,3]}},"loop":true,"keyframes":[{"frame":0,"alpha":0.0,"scale":1.0},{"frame":2,"alpha":1.0,"scale":2.0}]}}}),
    );
    assert!(impact(&skin, false, 0).is_empty());
    let middle = impact(&skin, false, 4);
    assert_eq!(middle[0].half, [22.5; 2]);
    assert_eq!(middle[0].color[3], 0.5);
    assert_eq!(impact(&skin, true, 4).len(), 8);
    let none = fixture(
        json!({}),
        json!({}),
        json!({"fx.hit":{"effect":{"engine":"none"}}}),
    );
    assert!(impact(&none, false, 4).is_empty());
    let builtin = fixture(
        json!({}),
        json!({}),
        json!({"fx.hit":{"effect":{"engine":"builtin"}}}),
    );
    assert_eq!(impact(&builtin, false, 4).len(), 8);
}

#[test]
fn caption_uses_logical_ring_and_filter_instead_of_builtin_word_dimensions() {
    let skin = fixture(
        json!({"judge_just_00":{"x":10,"y":15,"w":294,"h":321}}),
        json!({"judge_just_00":{"dpi_scale":2,"logical_size":[147,160],"anchor":[0,1],"filter":"linear","blend":"add"}}),
        json!({"fx.judgement_caption":{"params":{"anim_style":"none"}}}),
    );
    let mut out = vec![];
    judgement::draw(&mut out, Some(&skin), Grade::Just, (384., 680.), 0, 1.);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].center, [457.5, 600.]);
    assert_eq!(out[0].half, [73.5, 80.]);
    assert_eq!(out[0].flags & (32 | 8), 8);
    assert_eq!(out[0].proj_mode, PROJ_UPRIGHT_TEXT);
    judgement::draw(&mut out, Some(&skin), Grade::Just, (384., 680.), 6, 1.);
    assert_eq!(
        out[0], out[1],
        "missing poses must not flash the built-in word"
    );
}

#[test]
fn tap_dpi_and_rotated_anchor_do_not_change_uv_or_fallback_metrics() {
    let mut skin = fixture(
        json!({"tap_local":{"x":0,"y":0,"w":192,"h":192}}),
        json!({"tap_local":{"dpi_scale":2,"anchor":[0,0.5],"filter":"nearest"},"tap_opponent":{"dpi_scale":4}}),
        json!({"note.tap":{"sprites":{"tap_local":{}},"params":{"scale":1.5}}}),
    );
    let builtin = std::sync::Arc::new(Skin::builtin());
    skin.fallback = Some(builtin.clone());
    let fb = skin.hot_bound(HotRole::TapOpponent).unwrap();
    assert!(fb.fallback);
    assert_eq!(
        fb.logical_w,
        builtin.hot_bound(HotRole::TapOpponent).unwrap().logical_w
    );
    let mut play = rbviewer_core::Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Default::default(),
    )
    .unwrap();
    let _ = play.advance_to(rbviewer_core::time_at_frame(
        play.runtime().note(0).arrival() - 3,
    ));
    let mut note = play.scene().notes.remove(0);
    note.kind = Kind::Tap.code();
    note.head_kind = Kind::Tap;
    note.gold = false;
    note.top = false;
    note.vertical = false;
    note.red = true;
    note.waiting = false;
    note.body_angle = std::f32::consts::FRAC_PI_2;
    let (x, y) = notes::note_position(&note);
    let mut out = vec![];
    notes::push_note(
        &mut out,
        &note,
        ColorSpace::Linear,
        Some(&skin),
        1.,
        1.,
        NoteClips(None),
    );
    assert_eq!(out[0].half, [72.; 2]);
    assert!((out[0].center[0] - x).abs() < 0.001);
    assert!((out[0].center[1] - y + 72.).abs() < 0.001);
    assert_eq!(out[0].uv_max, [192. / 2048., 192. / 1024.]);
    assert_ne!(out[0].flags & 32, 0);
}

#[test]
fn clear_age_crossfades_then_replaces_normal_and_hides_cached_lanes() {
    let skin = fixture(
        json!({"bg_playfield":{"x":0,"y":0,"w":400,"h":500},"bg_playfield_clear":{"x":400,"y":0,"w":400,"h":500},"bg_clear_eff":{"x":800,"y":0,"w":400,"h":500}}),
        json!({}),
        json!({"stage.backdrop":{"backdrop":{"engine":"layered_image","transition_frames":10,"hide_procedural_decor":true,"clear_overlay":{"alpha":0.8,"blend":"add"}}}}),
    );
    let sample = |tick| {
        let mut out = vec![];
        let mut cached = vec![];
        for _ in 0..3 {
            super::super::primitives::push_rect(
                &mut cached,
                0.,
                0.,
                1.,
                1.,
                0.,
                [1.; 4],
                ColorSpace::Linear,
            );
        }
        assert!(backdrop::draw(
            &mut out,
            &skin,
            tick,
            0.75,
            0.5,
            &cached,
            ColorSpace::Linear
        ));
        out
    };
    assert_eq!(sample(None).len(), 1);
    assert_eq!(sample(Some(0)).len(), 1);
    let mid = sample(Some(5));
    assert_eq!(mid.len(), 3);
    let composed = mid[0].color[3] * (1. - mid[1].color[3]) + mid[1].color[3];
    assert!((composed - 0.5).abs() < 1e-6);
    assert_eq!(mid[1].color, [0.75, 0.75, 0.75, 0.25]);
    assert_eq!(mid[2].color[3], 0.2);
    assert_ne!(mid[2].flags & 8, 0);
    let end = sample(Some(10));
    assert_eq!(end.len(), 2);
    assert_eq!(end[0].uv_min[0], 400. / 2048.);
}

#[test]
fn sheet_duration_and_nonexclusive_overlay_do_not_restart_the_pool() {
    for (exclusive, visible, expired) in [(true, 1, 0), (false, 9, 8)] {
        let skin = fixture(
            json!({"fx_hit":{"x":1,"y":1,"w":64,"h":32}}),
            json!({}),
            json!({"fx.hit":{"effect":{"engine":"spritesheet","exclusive":exclusive,"duration_frames":2,"loop":true,"grid":[2,1],"frames":[1,2],"proj_mode":"screen"}}}),
        );
        let before = impact(&skin, false, 1);
        assert_eq!(before.len(), visible);
        assert_eq!(before[0].proj_mode, PROJ_SCREEN_ORTHO);
        assert_eq!(before[0].center, [73. / 768., 441. / 1360.]);
        assert_eq!(impact(&skin, false, 2).len(), expired);
    }
}

#[test]
fn studio_movie_selection_is_per_slot_not_per_archive() {
    let skin = fixture(
        json!({}),
        json!({}),
        json!({"fx.hit":{"effect":{"engine":"afp","proj_mode":"screen"}},"stage.frame":{"legacy_archive":"gmframe_71"},"fx.keep":{"effect":{"engine":"builtin"},"animations":{"Keep":{}}},"fx.judgement_caption":{"animations":{"JudgeGreat":{}}}}),
    );
    let s = &skin.style;
    assert_eq!(s.movie(Role::Hit), Some(PROJ_SCREEN_ORTHO));
    assert_eq!(s.movie(Role::Keep), None);
    assert_eq!(s.movie(Role::JudgeGreat), Some(PROJ_UPRIGHT_TEXT));
    assert_eq!(s.movie(Role::JudgeMiss), None);
    assert_eq!(s.movie(Role::FrameDown), Some(PROJ_PLANAR));
    assert_eq!(s.selected_style(Role::Frame1, u32::MAX), 0);
    assert_eq!(s.selected_style(Role::Background, 2), u32::MAX);
    assert_eq!(Studio::default().movie(Role::SlideHit), Some(PROJ_UPRIGHT));
}

#[test]
fn bundled_bar_notes_render_at_bar_logical_dimensions_and_keep_horizontal_orientation() {
    let manifest: Value = serde_json::from_str(include_str!(
        "../../../../../assets/skin/packs/builtin-bar/skin.json"
    ))
    .unwrap();
    let mut sprites = serde_json::Map::new();
    let mut metrics = serde_json::Map::new();
    let mut components = serde_json::Map::new();
    for component in manifest["components"].as_array().unwrap() {
        let slot = component["slot"].as_str().unwrap().to_owned();
        for (role, spec) in component["sprites"].as_object().unwrap() {
            let rect = spec["rect"].as_array().unwrap();
            sprites.insert(
                role.clone(),
                json!({
                    "x": rect[0],
                    "y": rect[1],
                    "w": rect[2],
                    "h": rect[3],
                }),
            );
            let mut m = serde_json::Map::new();
            for key in ["dpi_scale", "blend", "filter", "logical_size", "anchor"] {
                if let Some(v) = spec.get(key) {
                    m.insert(key.into(), v.clone());
                }
            }
            if !m.is_empty() {
                metrics.insert(role.clone(), Value::Object(m));
            }
        }
        components.insert(slot, component.clone());
    }
    let roles: serde_json::Map<_, _> = sprites
        .keys()
        .map(|name| (name.clone(), json!(name)))
        .collect();
    let bar_manifest = json!({
        "atlas": {"width": 1024, "height": 1032},
        "sprites": Value::Object(sprites),
        "roles": Value::Object(roles),
        "metrics": Value::Object(metrics),
        "components": Value::Object(components),
    });
    let mut skin = Skin::from_manifest(
        parse_and_validate_manifest(&bar_manifest.to_string(), 1024, 1032).unwrap(),
    );
    skin.fallback = Some(std::sync::Arc::new(Skin::builtin()));

    let mut play = rbviewer_core::Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Default::default(),
    )
    .unwrap();
    let _ = play.advance_to(rbviewer_core::time_at_frame(
        play.runtime().note(0).arrival() - 3,
    ));
    let mut note = play.scene().notes.remove(0);
    note.kind = Kind::Tap.code();
    note.head_kind = Kind::Tap;
    note.gold = false;
    note.top = false;
    note.vertical = false;
    note.waiting = false;
    note.local = true;
    note.red = true;
    note.body_angle = std::f32::consts::FRAC_PI_4;

    // Ordinary tap bar stays horizontal at 72x28 logical px.
    let mut out = vec![];
    notes::push_note(
        &mut out,
        &note,
        ColorSpace::Linear,
        Some(&skin),
        1.,
        1.,
        NoteClips(None),
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].half, [36., 14.]);
    assert_eq!((out[0].rotation_sin, out[0].rotation_cos), (0., 1.));

    // TOP bar also stays horizontal at 72x28 despite diagonal velocity angle.
    note.top = true;
    out.clear();
    notes::push_note(
        &mut out,
        &note,
        ColorSpace::Linear,
        Some(&skin),
        1.,
        1.,
        NoteClips(None),
    );
    assert_eq!(out[0].half, [36., 14.]);
    assert_eq!((out[0].rotation_sin, out[0].rotation_cos), (0., 1.));

    // Opponent VO keeps 180deg flip so the V-chevron points upward toward the opponent line.
    note.top = false;
    note.vertical = true;
    note.local = false;
    note.red = false;
    note.body_angle = std::f32::consts::PI;
    out.clear();
    notes::push_note(
        &mut out,
        &note,
        ColorSpace::Linear,
        Some(&skin),
        1.,
        1.,
        NoteClips(None),
    );
    assert_eq!(out[0].half, [36., 14.]);
    assert!((out[0].rotation_cos + 1.).abs() < 1e-5);

    // Rectangular douji halo fits bar dimensions (98x48 logical) and non-note roles fall back.
    let douji = skin.hot_bound(HotRole::DoujiRing).unwrap();
    assert!(!douji.fallback);
    assert_eq!((douji.logical_w, douji.logical_h), (98., 48.));
    assert_eq!(
        skin.hot_bound(HotRole::DoujiRingClassic).unwrap().additive,
        Some(true)
    );
    assert!(skin.hot_bound(HotRole::JudgeLineLocal).unwrap().fallback);
    assert!(skin.hot_bound(HotRole::CollectionRing).unwrap().fallback);
}
