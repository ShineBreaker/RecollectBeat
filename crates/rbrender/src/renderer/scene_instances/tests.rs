use super::*;
use crate::renderer::ColorSpace;
use crate::HitStyle;
use crate::MultiFx;
use rbviewer_core::layout::{PlayfieldPerspective, PlayfieldProjection, PlayfieldView};
use rbviewer_core::scene::PlayfieldHalf;
use rbviewer_core::scene::TopAssist;
use rbviewer_core::scene::{Scene, SceneGeo};
use rbviewer_core::{Mode, Options, Playback, SceneJudgeZone};
use std::time::Instant;

#[test]
fn visible_note_lookup_refreshes_after_reordering() {
    let mut playback = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    let _ = playback.advance_to(1.0);
    let mut scene = playback.scene();
    assert!(scene.notes.len() > 1);
    scene.notes[0].chain_next = scene.notes[1].index as i32;

    let mut builder = SceneInstanceBuilder::new();
    builder.rebuild_visible_notes(&scene.notes);
    for (index, note) in scene.notes.iter().enumerate() {
        assert_eq!(builder.visible_notes.get(&note.index), Some(&index));
    }

    let mut reordered = scene.notes.clone();
    reordered.reverse();
    builder.rebuild_visible_notes(&reordered);
    for (index, note) in reordered.iter().enumerate() {
        assert_eq!(builder.visible_notes.get(&note.index), Some(&index));
    }
}

#[test]
fn chain_indices_preserve_scene_order_per_colour() {
    let mut playback = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    let _ = playback.advance_to(1.0);
    let mut scene = playback.scene();
    let source = scene.notes[0].clone();
    scene.notes = (0..6)
        .map(|index| {
            let mut note = source.clone();
            note.index = index;
            note.red = index % 2 == 1;
            note.chain_next = -1;
            note.x = 100.0 + index as f32 * 80.0;
            note.y = 500.0;
            note
        })
        .collect();
    scene.notes[0].chain_next = 4;
    scene.notes[1].chain_next = 5;
    scene.notes[2].chain_next = 4;
    scene.notes[3].chain_next = 5;

    let mut builder = SceneInstanceBuilder::new();
    let mut out = Vec::new();
    builder.push_scene_instances(
        &mut out,
        &scene,
        ColorSpace::Linear,
        Some(&Skin::builtin()),
        NoteClips(None),
        VisualStyle {
            frame_style: 0,
            object_scale: 1.0,
            object_scale_base: 1.0,
            caption_layout: None,
            multi_fx: MultiFx::Standard,
            alternate_hits: [HitStyle::Standard; 2],
            lane_guide: false,
            judge_area_overlay: false,
            beam_color: None,
            half_red: (false, true),
            show_opponent: crate::OpponentVisibility::Hidden,
        },
        PlayfieldPerspective::default(),
        &flat_projection(),
    );
    assert_eq!(builder.chain_note_indices[0], [0, 2]);
    assert_eq!(builder.chain_note_indices[1], [1, 3]);
}

#[test]
fn lane_cover_draws_only_the_four_line_strokes_at_the_cover_edge() {
    use crate::renderer::{PROJ_NO_HORIZON_FADE, PROJ_PLANAR};
    use rbviewer_core::scene::{ImpactKind, SceneImpact};

    let mut play = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options::default(),
    )
    .unwrap();
    play.advance_to(1.0).unwrap();
    let mut scene = play.scene().clone();
    scene.impacts.push(SceneImpact {
        kind: ImpactKind::Hit,
        age: 5,
        upper: false,
        x: 384,
        y: 1098,
    });
    scene.flashlight = Some(SceneFlashlight {
        lower_reveal_y: 1000.0,
        upper_reveal_y: None,
        feather: 40.0,
    });
    scene.hide_notes = true;
    scene.hide_lane_guide = true;
    scene.hide_judge_overlays = true;

    let line_w = PLAY_W - 2.0 * BORDER_X;
    let mode = PROJ_PLANAR | PROJ_NO_HORIZON_FADE;
    let build = |perspective: PlayfieldPerspective, size: (u32, u32)| {
        let view = PlayfieldView {
            width: size.0,
            height: size.1,
            fit: rbviewer_core::layout::Fit::Letterbox,
            perspective,
        };
        let proj = view.projection();
        let eff = view.perspective;
        let mut out = Vec::new();
        SceneInstanceBuilder::new().push_scene_instances(
            &mut out,
            &scene,
            ColorSpace::Linear,
            None,
            NoteClips(None),
            visual_style(false, false, None),
            eff,
            &proj,
        );
        (out, proj, eff)
    };

    // Closed cover emits nothing; landscape 2D still honours a positive ratio.
    let (closed_2d, _, _) = build(PlayfieldPerspective::default(), (1920, 1080));
    let ratio_2d = PlayfieldPerspective {
        enabled: false,
        lane_cover: 0.25,
        ..PlayfieldPerspective::default()
    };
    let (with_2d, proj_2d, eff_2d) = build(ratio_2d, (1920, 1080));
    assert!(!proj_2d.is_perspective);
    let (without_2d, _, _) = build(
        PlayfieldPerspective {
            lane_cover: 0.0,
            ..ratio_2d
        },
        (1920, 1080),
    );
    assert_eq!(closed_2d, without_2d);
    assert_eq!(with_2d.len(), without_2d.len() + 4);

    let cover_y = eff_2d.cover_bottom_y().unwrap();
    let pos = with_2d
        .iter()
        .position(|i| i.center == [PLAY_W * 0.5, cover_y] && i.half[0] == line_w * 0.5)
        .expect("2D cover line");
    assert_eq!(with_2d[..pos], without_2d[..pos]);
    assert_eq!(with_2d[pos + 4..], without_2d[pos..]);
    assert!(with_2d[pos + 4..]
        .iter()
        .any(|i| i.flags & crate::renderer::FLASHLIGHT_MASK != 0));
    assert!(!without_2d[..pos]
        .iter()
        .any(|i| i.flags & crate::renderer::FLASHLIGHT_MASK != 0));
    assert!(pos > 0);

    let expected = [
        (10.0, 10.0, [0.910, 0.824, 0.608, 0.12], 8),
        (4.0, 4.0, [0.910, 0.824, 0.608, 0.28], 8),
        (1.8, 1.8, [0.910, 0.824, 0.608, 0.90], 0),
        (0.8, 0.8, [1.000, 0.984, 0.941, 0.96], 0),
    ];
    for (line, (half_y, radius, color, flags)) in with_2d[pos..pos + 4].iter().zip(expected) {
        assert_eq!(line.center, [PLAY_W * 0.5, cover_y]);
        assert_eq!(line.half, [line_w * 0.5, half_y]);
        assert_eq!(line.radius, radius);
        assert_eq!(line.color, color);
        assert_eq!(line.flags, flags);
        assert_eq!(line.proj_mode, mode);
    }
    // No opaque curtain, mask slab or 24 px gradient survives the line-only cover.
    assert!(!with_2d.iter().any(|i| {
        i.color == [0.043, 0.059, 0.118, 0.94]
            || i.color == [0.910, 0.824, 0.608, 0.14]
            || i.half[0] == 402.0
    }));

    // 3D perspective draws the same four line strokes at the cover edge.
    let ratio_3d = PlayfieldPerspective {
        enabled: true,
        tilt_deg: 45.0,
        lane_cover: 0.25,
        ..PlayfieldPerspective::default()
    };
    let (with_3d, proj_3d, eff_3d) = build(ratio_3d, (1920, 1080));
    assert!(proj_3d.is_perspective);
    let (without_3d, _, _) = build(
        PlayfieldPerspective {
            lane_cover: 0.0,
            ..ratio_3d
        },
        (1920, 1080),
    );
    assert_eq!(with_3d.len(), without_3d.len() + 4);
    let cover_y3 = eff_3d.cover_bottom_y().unwrap();
    let pos3 = with_3d
        .iter()
        .position(|i| i.center == [PLAY_W * 0.5, cover_y3] && i.half[0] == line_w * 0.5)
        .expect("3D cover line");
    assert_eq!(with_3d[..pos3], without_3d[..pos3]);
    assert_eq!(with_3d[pos3 + 4..], without_3d[pos3..]);
    assert!(pos3 > 0);
    for line in &with_3d[pos3..pos3 + 4] {
        assert_eq!(line.center, [PLAY_W * 0.5, cover_y3]);
        assert_eq!(line.half[0], line_w * 0.5);
        assert_eq!(line.proj_mode, mode);
    }
    assert!(!with_3d.iter().any(|i| {
        i.color == [0.043, 0.059, 0.118, 0.94]
            || i.color == [0.910, 0.824, 0.608, 0.14]
            || i.half[0] == 402.0
    }));
}

#[test]
fn lane_cover_clip_tags_note_gameplay_only() {
    use crate::renderer::PROJ_LANE_COVER_CLIP;
    use rbviewer_core::scene::{
        Grade, ImpactKind, Kind, ReflecFlight, ReflecParticle, SceneCaption, SceneImpact,
        StageDamage, WallReflection,
    };

    let mut play = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    play.advance_to(1.0).unwrap();
    let source = play.scene();
    let base = source.notes.first().cloned().expect("visible notes");
    let mut notes = Vec::new();
    for (index, kind, x, y) in [
        (900_u32, Kind::Tap, 260.0, 600.0),
        (901, Kind::Long, 340.0, 620.0),
        (902, Kind::Slider, 420.0, 640.0),
        (903, Kind::SwitchLong, 500.0, 660.0),
        (904, Kind::Slide, 580.0, 680.0),
    ] {
        let mut note = base.clone();
        note.index = index;
        note.kind = kind.code();
        note.head_kind = kind;
        note.local = true;
        note.red = true;
        note.top = false;
        note.route_side = 1;
        note.waiting = false;
        note.age = 20;
        note.c0 = 30;
        note.gold = false;
        note.display_alpha = 1.0;
        note.visibility_alpha = 1.0;
        note.hidden_target_y = None;
        note.tint = None;
        note.x = x;
        note.y = y;
        note.target_x = 384;
        note.chain_next = -1;
        note.simultaneous_ring = false;
        note.switch_rings.clear();
        note.switch_chain.clear();
        note.switch_marks.clear();
        note.slider_chain.clear();
        note.slider_entry_y = None;
        note.collection_head = None;
        note.collection_points.clear();
        note.body_steps = 0;
        note.body_px = 0.0;
        note.body_visible_px = 0.0;
        note.tail_pos = None;
        note.tail_angle = 0.0;
        note.switch_points.clear();
        note.switch_point_kept.clear();
        note.head_kept = None;
        note.hold_beat_steps = 0.0;
        note.body_failed = false;
        note.body_angle = 0.0;
        note.light_age = None;
        note.switch_on_age = None;
        note.switch_off_age = 0;
        note.switch_on = false;
        match kind {
            Kind::Long => {
                note.body_steps = 30;
                note.body_px = 180.0;
                note.body_visible_px = 180.0;
                note.tail_pos = Some((x, y - 100.0));
                note.body_window_steps = 30.0;
            }
            Kind::SwitchLong => {
                note.body_steps = 20;
                note.switch_chain = vec![(x, y), (x, y - 90.0), (x, y - 180.0)];
                note.switch_marks = vec![Some((x, y - 90.0)), Some((x, y - 180.0))];
                note.switch_points = vec![10, 20];
                note.switch_point_kept = vec![None; 2];
                note.light_age = Some(10);
            }
            Kind::Slider => {
                note.slider_chain = vec![
                    rbviewer_core::scene::SliderVertex {
                        x,
                        y,
                        dir: Some(rbviewer_core::scene::SliderDir::Up),
                        visible: true,
                    },
                    rbviewer_core::scene::SliderVertex {
                        x,
                        y: y - 160.0,
                        dir: None,
                        visible: true,
                    },
                ];
            }
            Kind::Slide => note.slide_variant = 2,
            Kind::Tap => {}
        }
        notes.push(note);
    }
    notes[0].chain_next = 901;
    notes[0].simultaneous_ring = true;
    notes[1].collection_head = Some(0);

    let mut full = source;
    full.notes = notes;
    full.hide_notes = false;
    full.hide_lane_guide = false;
    full.hide_judge_overlays = false;
    full.top_assists = vec![TopAssist::from_countdown(58, 1, PlayfieldHalf::Lower).unwrap()];
    full.judge_zones = vec![SceneJudgeZone {
        upper: false,
        top: false,
        rect: [254, 514, 893, 1303],
    }];
    full.judge_outlines = vec![SceneJudgeOutline {
        long: true,
        rect: [240, 528, 882, 1314],
    }];
    full.wall_reflections = vec![WallReflection {
        x: 100,
        y: 1098,
        red: true,
        age: 5,
    }];
    full.reflec_flights = vec![ReflecFlight {
        x: 200,
        y: 500,
        angle: 0.0,
        age: 5,
        red: true,
        top: false,
    }];
    full.reflec_particles = vec![ReflecParticle {
        x: 210,
        y: 510,
        start: 0,
        variant: 0,
        red: true,
    }];
    full.impacts = vec![SceneImpact {
        kind: ImpactKind::Hit,
        age: 5,
        upper: false,
        x: 384,
        y: 1098,
    }];
    full.stage_damage = [Some(StageDamage { age: 5, red: true }), None];
    full.flashlight = Some(SceneFlashlight {
        lower_reveal_y: 1000.0,
        upper_reveal_y: None,
        feather: 40.0,
    });
    full.captions = vec![SceneCaption {
        grade: Grade::Just,
        note: 900,
        frame: full.frame - 1,
        column: 0,
        upper: false,
        top: false,
    }];

    let perspective = PlayfieldPerspective {
        enabled: false,
        lane_cover: 0.25,
        ..PlayfieldPerspective::default()
    };
    let view = PlayfieldView {
        width: 1080,
        height: 2340,
        fit: rbviewer_core::layout::Fit::Letterbox,
        perspective,
    };
    let proj = view.projection();
    let style = visual_style(true, true, Some([1.0, 0.2, 0.6]));
    let build = |scene: &Scene| {
        let mut out = Vec::new();
        SceneInstanceBuilder::new().push_scene_instances(
            &mut out,
            scene,
            ColorSpace::Linear,
            None,
            NoteClips(None),
            style,
            view.perspective,
            &proj,
        );
        out
    };
    let full_out = build(&full);
    let mut hidden = full.clone();
    hidden.hide_notes = true;
    let hidden_out = build(&hidden);
    let tagged = full_out
        .iter()
        .filter(|i| i.proj_mode & PROJ_LANE_COVER_CLIP != 0)
        .count();
    assert!(tagged > 0, "note gameplay instances carry the clip flag");
    let untagged: Vec<Instance> = full_out
        .iter()
        .filter(|i| i.proj_mode & PROJ_LANE_COVER_CLIP == 0)
        .copied()
        .collect();
    assert_eq!(
        untagged, hidden_out,
        "only note gameplay and opponent overlays are tagged; local impacts, captions, cover line and background stay untagged"
    );
    assert!(hidden_out
        .iter()
        .all(|i| i.proj_mode & PROJ_LANE_COVER_CLIP == 0));
    assert!(full_out.len() > hidden_out.len());
}

#[test]
fn lane_cover_clip_tags_only_opponent_impacts_and_captions() {
    use crate::renderer::PROJ_LANE_COVER_CLIP;
    use rbviewer_core::scene::{Grade, ImpactKind, SceneCaption, SceneImpact};

    let mut scene = scene_with(Vec::new());
    scene.frame = 60;
    let impact = |upper| SceneImpact {
        kind: ImpactKind::Hit,
        age: 5,
        upper,
        x: 384,
        y: if upper { 204 } else { 1098 },
    };
    let caption = |upper| SceneCaption {
        grade: Grade::Just,
        note: 0,
        frame: 59,
        column: 0,
        upper,
        top: false,
    };
    let build = |impacts: Vec<SceneImpact>, captions: Vec<SceneCaption>| {
        let mut scoped = scene.clone();
        scoped.impacts = impacts;
        scoped.captions = captions;
        build_instances(&scoped, None, visual_style(false, false, None))
    };
    let bare = build(Vec::new(), Vec::new());
    let local = build(vec![impact(false)], vec![caption(false)]);
    let upper = build(vec![impact(true)], vec![caption(true)]);
    assert!(local.len() > bare.len());
    assert!(upper.len() > bare.len());
    let local_extra = &local[..local.len() - bare.len()];
    let upper_extra = &upper[..upper.len() - bare.len()];
    assert_eq!(&local[local.len() - bare.len()..], bare.as_slice());
    assert_eq!(&upper[upper.len() - bare.len()..], bare.as_slice());
    assert!(local_extra
        .iter()
        .all(|i| i.proj_mode & PROJ_LANE_COVER_CLIP == 0));
    assert!(upper_extra
        .iter()
        .all(|i| i.proj_mode & PROJ_LANE_COVER_CLIP != 0));

    let both = build(
        vec![impact(false), impact(true)],
        vec![caption(false), caption(true)],
    );
    let untagged: Vec<Instance> = both
        .iter()
        .filter(|i| i.proj_mode & PROJ_LANE_COVER_CLIP == 0)
        .copied()
        .collect();
    let tagged: Vec<Instance> = both
        .iter()
        .filter(|i| i.proj_mode & PROJ_LANE_COVER_CLIP != 0)
        .copied()
        .collect();
    assert_eq!(untagged, local);
    assert_eq!(tagged, upper_extra);
}

#[test]
#[ignore = "release-mode renderer cache microbenchmark"]
fn visible_note_lookup_cache_microbenchmark() {
    let mut playback = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    let _ = playback.advance_to(1.0);
    let base = playback.scene().notes;
    assert!(!base.is_empty());
    let copies = 200_usize.div_ceil(base.len());
    let mut notes = Vec::with_capacity(copies * base.len());
    for copy in 0..copies {
        for (index, source) in base.iter().enumerate() {
            let mut note = source.clone();
            note.index = (copy * base.len() + index) as u32;
            note.chain_next = -1;
            notes.push(note);
        }
    }
    notes[0].chain_next = notes[1].index as i32;
    let iterations = 20_000;
    let mut baseline = FxHashMap::with_capacity_and_hasher(notes.len(), Default::default());
    let start = Instant::now();
    for _ in 0..iterations {
        baseline.clear();
        baseline.extend(
            notes
                .iter()
                .enumerate()
                .map(|(index, note)| (note.index, index)),
        );
        std::hint::black_box(&baseline);
    }
    let baseline_ns = start.elapsed().as_nanos() / iterations;

    let mut builder = SceneInstanceBuilder::new();
    builder.rebuild_visible_notes(&notes);
    let start = Instant::now();
    for _ in 0..iterations {
        let stable = builder.visible_note_indices.len() == notes.len()
            && builder
                .visible_note_indices
                .iter()
                .zip(&notes)
                .all(|(index, note)| *index == note.index);
        std::hint::black_box((stable, &builder.visible_notes));
    }
    let cached_ns = start.elapsed().as_nanos() / iterations;
    println!("map_rebuild={baseline_ns} ns/frame cached_indices={cached_ns} ns/frame");
}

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
        hide_lane_guide: false,
        hide_judge_overlays: false,
        hide_notes: false,
        flashlight: None,
    }
}

#[test]
fn assist_arrows_light_in_place_across_both_halves() {
    let skin = Skin::builtin();
    for upper in [true, false] {
        let guide = TopAssist::from_countdown(
            58,
            1,
            if upper {
                PlayfieldHalf::Upper
            } else {
                PlayfieldHalf::Lower
            },
        )
        .unwrap();
        let scene = scene_with(vec![guide]);
        let (line, direction) = if upper {
            (scene.geo.line_opponent, 1.)
        } else {
            (scene.geo.line_local, -1.)
        };
        let mut out = vec![];
        push_lane_guides(
            &mut out,
            &scene,
            ColorSpace::Linear,
            Some(&skin),
            NoteClips(None),
        );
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
    push_judge_zone(&mut out, [100, 360, 900, 1100], ColorSpace::Linear);
    // Two ticks per corner, and the ticks' extents are the reported rectangle.
    assert_eq!(out.len(), 8);
    assert!(out.iter().all(|instance| instance.color == ZONE_EDGE));
    let bounds = out
        .iter()
        .map(|i| {
            let [cx, cy] = i.center;
            let [hx, hy] = i.half;
            [cx - hx, cx + hx, cy - hy, cy + hy]
        })
        .fold(
            [
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ],
            |acc, r| {
                [
                    acc[0].min(r[0]),
                    acc[1].max(r[1]),
                    acc[2].min(r[2]),
                    acc[3].max(r[3]),
                ]
            },
        );
    assert_eq!(bounds, [100.0, 360.0, 900.0, 1100.0]);
    // The first tick is the top-left corner's horizontal arm.
    assert_eq!(out[0].center, [110.0, 901.0]);
    assert_eq!(out[0].half, [10.0, 1.0]);
}

#[test]
fn judge_zones_are_corner_brackets_at_the_aim_points() {
    // Product extension: at the arcade area scale the centre lane zone is centred on the
    // judgement line and the centre ring zone on the judgement ring.
    let mut out = Vec::new();
    for rect in [[254, 514, 893, 1303], [254, 514, 774, 968]] {
        push_judge_zone(&mut out, rect, ColorSpace::Linear);
    }
    assert_eq!(out.len(), 16, "eight ticks per zone");
    assert_eq!(out[0].center, [264.0, 894.0]);
    assert_eq!(out[0].half, [10.0, 1.0]);
    assert_eq!(out[8].center, [264.0, 775.0]);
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
            ColorSpace::Linear,
            None,
            NoteClips(None),
            VisualStyle {
                frame_style: 0,
                object_scale: 1.0,
                object_scale_base: 1.0,
                caption_layout: None,
                multi_fx: MultiFx::Standard,
                alternate_hits: [HitStyle::Standard; 2],
                lane_guide: false,
                judge_area_overlay: overlay,
                beam_color: None,
                half_red: (false, true),
                show_opponent: crate::OpponentVisibility::Hidden,
            },
            PlayfieldPerspective::default(),
            &flat_projection(),
        );
        out
    };
    let on = build(true);
    assert_eq!(
        on.iter()
            .filter(|instance| instance.color == ZONE_EDGE)
            .count(),
        16,
        "eight ticks per zone"
    );
    assert_eq!(
        on.iter()
            .filter(|instance| instance.color == OUTLINE_LONG)
            .count(),
        8,
        "the long outline follows the switch"
    );
    assert_eq!(
        on.iter()
            .filter(|instance| instance.color == OUTLINE_SLIDE)
            .count(),
        8,
        "the slide outline follows the switch"
    );
    let off = build(false);
    assert!(
        off.iter().all(|instance| {
            instance.color != ZONE_EDGE
                && instance.color != OUTLINE_LONG
                && instance.color != OUTLINE_SLIDE
        }),
        "switched off draws neither zone nor outline"
    );
}

#[test]
fn judge_area_geometry_is_independent_of_object_scale() {
    let build = |object_scale: f32| {
        let mut scene = scene_with(Vec::new());
        scene.judge_zones = vec![SceneJudgeZone {
            upper: false,
            top: false,
            rect: [254, 514, 893, 1303],
        }];
        scene.judge_outlines = vec![SceneJudgeOutline {
            long: false,
            rect: [520, 760, 893, 1303],
        }];
        let mut style = visual_style(false, true, None);
        style.object_scale = object_scale;
        build_instances(&scene, None, style)
            .into_iter()
            .filter(|instance| instance.color == ZONE_EDGE || instance.color == OUTLINE_SLIDE)
            .map(|instance| {
                (
                    instance.center,
                    instance.half,
                    instance.color,
                    instance.flags,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(build(1.0), build(4.0 / 3.0));
}

#[test]
fn judge_outlines_are_corner_brackets() {
    // Product extension: a long note's rectangle, 288 x 432 px at the arcade scale,
    // marked by eight corner ticks (16 px arms, 1.5 px stroke).
    let mut out = Vec::new();
    push_judge_outline(
        &mut out,
        &SceneJudgeOutline {
            long: true,
            rect: [240, 528, 882, 1314],
        },
        ColorSpace::Linear,
    );
    assert_eq!(out.len(), 8);
    assert_eq!(out[0].center, [248.0, 882.75]);
    assert_eq!(out[0].half, [8.0, 0.75]);
    assert!(out.iter().all(|instance| instance.color == OUTLINE_LONG));

    let mut out = Vec::new();
    push_judge_outline(
        &mut out,
        &SceneJudgeOutline {
            long: false,
            rect: [520, 760, 893, 1303],
        },
        ColorSpace::Linear,
    );
    assert_eq!(out.len(), 8);
    assert!(out.iter().all(|instance| instance.color == OUTLINE_SLIDE));
    assert_eq!(out[0].center, [528.0, 893.75]);
}

#[test]
fn assist_fallback_draws_each_active_ring_and_skips_zero_opacity() {
    let scene = scene_with(vec![
        TopAssist::from_countdown(90, 0, PlayfieldHalf::Lower).unwrap(),
        TopAssist::from_countdown(75, 1, PlayfieldHalf::Lower).unwrap(),
        TopAssist::from_countdown(1, 1, PlayfieldHalf::Upper).unwrap(),
    ]);
    let mut out = Vec::new();
    push_lane_guides(&mut out, &scene, ColorSpace::Linear, None, NoteClips(None));
    assert_eq!(
        out.len(),
        20,
        "two columns and six active arrows, each with a stem and two arms"
    );
}

fn visual_style(
    lane_guide: bool,
    judge_area_overlay: bool,
    beam_color: Option<[f32; 3]>,
) -> VisualStyle {
    VisualStyle {
        frame_style: 0,
        object_scale: 1.0,
        object_scale_base: 1.0,
        caption_layout: None,
        multi_fx: MultiFx::Standard,
        alternate_hits: [HitStyle::Standard; 2],
        lane_guide,
        judge_area_overlay,
        beam_color,
        half_red: (false, true),
        show_opponent: crate::OpponentVisibility::Hidden,
    }
}

fn flat_projection() -> PlayfieldProjection {
    PlayfieldView {
        width: 1080,
        height: 2340,
        fit: rbviewer_core::layout::Fit::Letterbox,
        perspective: PlayfieldPerspective::default(),
    }
    .projection()
}

fn build_instances(scene: &Scene, skin: Option<&Skin>, style: VisualStyle) -> Vec<Instance> {
    let mut out = Vec::new();
    let _ = SceneInstanceBuilder::new().push_scene_instances(
        &mut out,
        scene,
        ColorSpace::Linear,
        skin,
        NoteClips(None),
        style,
        PlayfieldPerspective::default(),
        &flat_projection(),
    );
    out
}

#[test]
fn survival_keeps_note_geometry_and_drops_impact_work() {
    use rbviewer_core::scene::{ImpactKind, SceneImpact};
    let mut play = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    play.advance_to(1.0).unwrap();
    let mut scene = play.scene();
    assert!(!scene.notes.is_empty());
    scene.impacts.clear();
    let skin = Skin::builtin();
    let draw = |scene: &Scene, quality| {
        let mut builder = SceneInstanceBuilder::new();
        builder.quality = quality;
        let mut out = Vec::new();
        builder.push_scene_instances(
            &mut out,
            scene,
            ColorSpace::Linear,
            Some(&skin),
            NoteClips(None),
            visual_style(false, false, None),
            PlayfieldPerspective::default(),
            &flat_projection(),
        );
        out.into_iter()
            .map(|i| (i.center, i.half, i.uv_min, i.uv_max))
            .collect::<Vec<_>>()
    };
    let clean = draw(&scene, Quality::Survival);
    assert!(!clean.is_empty());
    let impact = SceneImpact {
        kind: ImpactKind::Hit,
        age: 5,
        upper: false,
        x: 384,
        y: 1098,
    };
    scene.impacts = vec![impact; 4];
    let capped = draw(&scene, Quality::MinimalFx);
    scene.impacts.resize(64, impact);
    let full = draw(&scene, Quality::Full);
    assert!(full.len() > capped.len());
    assert_eq!(draw(&scene, Quality::MinimalFx), capped);
    assert_eq!(draw(&scene, Quality::Survival), clean);
    assert!(full.starts_with(&clean));
    assert_eq!(Quality::ReducedAnim.decor_tick(17), 16);
    assert_eq!(Quality::MinimalFx.decor_tick(17), 0);
}

#[test]
fn invisible_scene_emits_only_captions_and_stage_overlays() {
    let mut play = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    play.advance_to(1.0).unwrap();
    let source = play.scene();
    let mut first = source
        .notes
        .first()
        .cloned()
        .expect("the preview has visible notes");
    first.index = 900;
    first.kind = rbviewer_core::scene::Kind::Tap.code();
    first.head_kind = rbviewer_core::scene::Kind::Tap;
    first.local = true;
    first.red = true;
    first.top = false;
    first.waiting = false;
    first.age = 20;
    first.gold = false;
    first.body_steps = 0;
    first.display_alpha = 1.0;
    first.visibility_alpha = 1.0;
    first.x = 300.0;
    first.y = 600.0;
    first.chain_next = 901;
    first.simultaneous_ring = true;
    first.switch_rings.clear();
    let mut second = first.clone();
    second.index = 901;
    second.chain_next = -1;
    second.x = 420.0;
    assert!(first.opacity() > 0.0);

    let mut hidden = source.clone();
    hidden.notes = vec![first, second];
    hidden.hide_notes = true;
    hidden.hide_lane_guide = true;
    hidden.hide_judge_overlays = true;
    hidden.top_assists = vec![TopAssist::from_countdown(58, 1, PlayfieldHalf::Lower).unwrap()];
    hidden.judge_zones = vec![SceneJudgeZone {
        upper: false,
        top: false,
        rect: [254, 514, 893, 1303],
    }];
    hidden.judge_outlines = vec![SceneJudgeOutline {
        long: true,
        rect: [240, 528, 882, 1314],
    }];
    hidden.wall_reflections = vec![rbviewer_core::scene::WallReflection {
        x: 100,
        y: 1098,
        red: true,
        age: 5,
    }];
    hidden.reflec_flights = vec![rbviewer_core::scene::ReflecFlight {
        x: 200,
        y: 500,
        angle: 0.0,
        age: 5,
        red: true,
        top: false,
    }];
    hidden.reflec_particles = vec![rbviewer_core::scene::ReflecParticle {
        x: 210,
        y: 510,
        start: 0,
        variant: 0,
        red: true,
    }];
    hidden.captions.clear();
    hidden.impacts.clear();
    hidden.stage_damage = [None; 2];
    hidden.no_miss = [None; 2];
    hidden.flashlight = None;

    let mut bare = hidden.clone();
    bare.notes.clear();
    bare.top_assists.clear();
    bare.judge_zones.clear();
    bare.judge_outlines.clear();
    bare.wall_reflections.clear();
    bare.reflec_flights.clear();
    bare.reflec_particles.clear();

    let style = visual_style(true, true, Some([1.0, 0.2, 0.6]));
    let hidden_out = build_instances(&hidden, None, style);
    let bare_out = build_instances(&bare, None, style);
    assert_eq!(
        hidden_out, bare_out,
        "all note, guide, overlay, chain, ring, beam and reflec layers are hidden"
    );

    let mut captioned = hidden.clone();
    captioned.captions.push(rbviewer_core::scene::SceneCaption {
        grade: rbviewer_core::scene::Grade::Just,
        note: 0,
        frame: hidden.frame - 1,
        column: 0,
        upper: false,
        top: false,
    });
    let captioned_out = build_instances(&captioned, None, style);
    assert!(
        captioned_out.len() > hidden_out.len(),
        "captions stay visible under Invisible"
    );
}

#[test]
fn flashlight_overlay_is_emitted_before_captions() {
    let mut scene = scene_with(Vec::new());
    scene.frame = 60;
    scene.flashlight = Some(rbviewer_core::SceneFlashlight {
        lower_reveal_y: 680.0,
        upper_reveal_y: None,
        feather: 80.0,
    });
    let style = visual_style(false, false, None);
    let without_caption = build_instances(&scene, None, style);
    let mut captioned = scene.clone();
    captioned.captions.push(rbviewer_core::scene::SceneCaption {
        grade: rbviewer_core::scene::Grade::Just,
        note: 0,
        frame: 59,
        column: 0,
        upper: false,
        top: false,
    });
    let full = build_instances(&captioned, None, style);
    assert!(full.len() > without_caption.len());
    let extra = full.len() - without_caption.len();
    let flash_indices: Vec<usize> = full
        .iter()
        .enumerate()
        .filter(|(_, instance)| instance.flags & super::super::FLASHLIGHT_MASK != 0)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(flash_indices.len(), 1);
    let flash_index = flash_indices[0];
    let flashlight = &full[flash_index];
    assert_eq!(flashlight.center, [384.0, 340.0]);
    assert_eq!(flashlight.half, [384.0, 1020.0]);
    assert_eq!(flashlight.radius, 0.0);
    assert_eq!(flashlight.uv_min, [680.0 / 1360.0, 0.0]);
    assert_eq!(flashlight.uv_max, [40.0 / 1360.0, 0.0]);
    assert_eq!(flashlight.color, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(full[..=flash_index], without_caption[..=flash_index]);
    assert_eq!(
        full[flash_index + 1 + extra..],
        without_caption[flash_index + 1..],
        "caption instances follow the flashlight quad"
    );
}

#[test]
fn synesthesia_sets_luma_tint_and_fallback_colors() {
    let mut play = Playback::from_json(
        include_str!("../../../../../viewer/tests/fixtures/synthetic.json"),
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    play.advance_to(1.0).unwrap();
    let mut note = play.scene().notes.into_iter().next().unwrap();
    let kind = rbviewer_core::scene::Kind::Tap;
    note.kind = kind.code();
    note.head_kind = kind;
    note.local = true;
    note.top = false;
    note.red = true;
    note.waiting = false;
    note.age = 20;
    note.gold = false;
    note.slide_variant = -1;
    note.body_steps = 0;
    note.display_alpha = 1.0;
    note.visibility_alpha = 1.0;
    note.switch_rings.clear();
    let tint = [0.98, 0.28, 0.56, 1.0];
    note.tint = Some(tint);

    let skin = Skin::builtin();
    let mut textured = Vec::new();
    crate::renderer::notes::push_note(
        &mut textured,
        &note,
        ColorSpace::Linear,
        Some(&skin),
        1.0,
        1.0,
        NoteClips(None),
    );
    assert_eq!(textured.len(), 1);
    assert_ne!(textured[0].flags & crate::renderer::LUMA_TINT, 0);
    assert_eq!(textured[0].color, tint);

    let mut fallback = Vec::new();
    crate::renderer::notes::push_note(
        &mut fallback,
        &note,
        ColorSpace::Linear,
        None,
        1.0,
        1.0,
        NoteClips(None),
    );
    assert_eq!(fallback.len(), 2);
    assert_eq!(fallback[0].color, tint);
    assert_eq!(fallback[0].flags & crate::renderer::LUMA_TINT, 0);
}

#[test]
fn hud_under_quads_emit_screen_ortho_instances() {
    use crate::renderer::hud_under::{push_hud_under, HudUnderQuad};
    let quads = [HudUnderQuad {
        id: 42,
        x: 0.1,
        y: 0.2,
        w: 0.3,
        h: 0.1,
        angle: 0.0,
        alpha: 1.0,
    }];
    let mut out = Vec::new();
    push_hud_under(&mut out, &quads);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].proj_mode, crate::renderer::PROJ_SCREEN_ORTHO);
    assert_eq!(out[0].center, [0.25, 0.25]);
    assert_eq!(out[0].half, [0.15, 0.05]);
    assert_eq!(out[0].flags, 1);
    assert_eq!(out[0].animation_tick, 42);
}
