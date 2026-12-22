use super::*;
use crate::renderer::ColorSpace;
use crate::HitStyle;
use crate::MultiFx;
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
            caption_layout: None,
            multi_fx: MultiFx::Standard,
            alternate_hits: [HitStyle::Standard; 2],
            lane_guide: false,
            judge_area_overlay: false,
            beam_color: None,
            half_red: (false, true),
            show_opponent: crate::OpponentVisibility::Hidden,
        },
    );
    assert_eq!(builder.chain_note_indices[0], [0, 2]);
    assert_eq!(builder.chain_note_indices[1], [1, 3]);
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
                caption_layout: None,
                multi_fx: MultiFx::Standard,
                alternate_hits: [HitStyle::Standard; 2],
                lane_guide: false,
                judge_area_overlay: overlay,
                beam_color: None,
                half_red: (false, true),
                show_opponent: crate::OpponentVisibility::Hidden,
            },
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
