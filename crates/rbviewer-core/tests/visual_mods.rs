//! Visual play mods (Hidden / Invisible / Flashlight / Synesthesia) on the playback scene.

use rbchart::{Chart, Note};
use rbsim::Mods;
use rbviewer_core::{
    time_at_frame, Mode, Options, Playback, PointerAction, PointerEvent, PointerTracker, SceneNote,
};

const SYNTHETIC: &str = include_str!("../../../viewer/tests/fixtures/synthetic.json");

fn tap_note(id: u16, starttime: i32, flytime: i32) -> Note {
    Note {
        starttime,
        flytime,
        id,
        source: -1,
        numreflectnotes: 0,
        reflectnotes: Vec::new(),
        numalsoreflectednotes: 0,
        side: 0,
        istop: 0,
        kind: 0,
        lolength: 0,
        position: 3,
        isset: 0,
        magicnumber: 0,
        param36: 0,
        chainlastid: -1,
        chainnextid: -1,
        chainid: 0,
        chaindeltatime: 0,
    }
}

fn chart_with(notes: Vec<Note>, startbpm: f64, length: u32) -> Chart {
    Chart {
        header: 1179009618,
        format_type: 20,
        startbpm,
        length,
        numnotes: notes.len() as u32,
        numbpmchanges: 0,
        numgeneratednotes: notes.iter().filter(|note| note.is_source()).count() as u32,
        numsopoints: 0,
        notes,
        bpmchanges: Vec::new(),
        sopoints: Vec::new(),
    }
}

fn frame_for_time(ms: i32) -> i32 {
    (ms as f64 * 60.0 / 1000.0) as i32
}

fn find_note(scene: &rbviewer_core::Scene, index: u32) -> Option<&SceneNote> {
    scene.notes.iter().find(|note| note.index == index)
}

#[test]
fn hidden_fades_per_half_from_one_third_screen_above_each_judgement_line() {
    let lower_note = tap_note(0, 1000, 1000);
    let mut upper_note = tap_note(1, 1000, 1000);
    upper_note.side = 1;
    let chart = chart_with(vec![lower_note, upper_note], 120.0, 3000);
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Preview,
            player_side: 0,
            show_opponent: true,
            mods: Mods {
                hidden: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    let initial = playback.scene();
    assert!(initial.hide_lane_guide);
    assert!(initial.hide_judge_overlays);
    assert!(!initial.hide_notes);
    assert!(initial.flashlight.is_none());

    let lower_target_y = initial.geo.line_local as f32;
    let upper_target_y = initial.geo.line_opponent as f32;
    let one_third = rbviewer_core::layout::PLAY_H / 3.0;
    let start_frame = playback.runtime().note(0).start_frames;
    let arrival = playback.runtime().note(0).arrival();

    let mut lower_samples = Vec::new();
    let mut upper_samples = Vec::new();
    for frame in start_frame..=arrival {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let scene = playback.scene();
        if let Some(note) = find_note(&scene, 0) {
            if !note.waiting {
                let dist = lower_target_y - note.y;
                if dist >= one_third + 1.0 {
                    assert_eq!(
                        note.visibility_alpha, 1.0,
                        "lower note stays fully visible until 1/3 screen above the line (y={}, dist={})",
                        note.y, dist
                    );
                }
                lower_samples.push((frame, dist, note.visibility_alpha));
            }
        }
        if let Some(note) = find_note(&scene, 1) {
            if !note.waiting {
                let dist = note.y - upper_target_y;
                if dist >= one_third + 1.0 {
                    assert_eq!(
                        note.visibility_alpha, 1.0,
                        "upper note stays fully visible until 1/3 screen below the upper line (y={}, dist={})",
                        note.y, dist
                    );
                }
                upper_samples.push((frame, dist, note.visibility_alpha));
            }
        }
    }

    for (label, samples) in [("lower", &lower_samples), ("upper", &upper_samples)] {
        assert!(
            samples.iter().any(|&(_, _, alpha)| alpha == 1.0),
            "{label} note starts fully visible"
        );
        assert!(
            samples
                .iter()
                .any(|&(_, dist, alpha)| dist < one_third && alpha > 0.0 && alpha < 1.0),
            "{label} note fades gradually inside the final 1/3 screen: {samples:?}"
        );
        assert_eq!(
            samples.last().map(|&(_, _, alpha)| alpha),
            Some(0.0),
            "{label} note reaches zero alpha before hitting the judgement line"
        );
        for window in samples.windows(2) {
            assert!(
                window[1].2 <= window[0].2 + 1e-6,
                "{label} note alpha must be non-increasing toward the line: {samples:?}"
            );
        }
    }

    // High HI-SPEED pushes the entry line above y = 0; Hidden must still stay opaque until 1/3
    // screen above the judgement line rather than fading out near the top of the screen.
    let fast_chart = chart_with(vec![tap_note(0, 1000, 1000)], 120.0, 3000);
    let mut fast = Playback::new(
        fast_chart,
        Options {
            mode: Mode::Preview,
            hi_speed: 2.5,
            mods: Mods {
                hidden: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    let fast_target = fast.scene().geo.line_local as f32;
    let fast_start = fast.runtime().note(0).start_frames;
    let fast_arrival = fast.runtime().note(0).arrival();
    let mut saw_onscreen_opaque = false;
    let mut saw_partial_fade = false;
    for frame in fast_start..=fast_arrival {
        fast.advance_to(time_at_frame(frame)).unwrap();
        let scene = fast.scene();
        if let Some(note) = find_note(&scene, 0) {
            if !note.waiting {
                let dist = fast_target - note.y;
                if note.y >= 100.0 && dist >= one_third + 1.0 {
                    assert_eq!(note.visibility_alpha, 1.0);
                    saw_onscreen_opaque = true;
                }
                if dist < one_third && note.visibility_alpha > 0.0 && note.visibility_alpha < 1.0 {
                    saw_partial_fade = true;
                }
            }
        }
    }
    assert!(
        saw_onscreen_opaque,
        "high HI-SPEED note stays opaque onscreen until 1/3 screen above the line"
    );
    assert!(
        saw_partial_fade,
        "high HI-SPEED note still fades smoothly inside the final 1/3 screen"
    );
}

#[test]
fn invisible_hides_notes_guides_and_overlays_with_zero_opacity() {
    let chart = Chart::from_json(SYNTHETIC).unwrap();
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Preview,
            mods: Mods {
                invisible: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    playback.advance_to(1.0).unwrap();
    let scene = playback.scene();
    assert!(scene.hide_notes);
    assert!(scene.hide_lane_guide);
    assert!(scene.hide_judge_overlays);
    assert!(!scene.notes.is_empty());
    assert!(scene.notes.iter().all(|note| note.opacity() == 0.0));
}

#[test]
fn hidden_long_fades_gradually_during_hold_and_switch_only_hides_partial() {
    let mut long_note = tap_note(0, 1000, 1000);
    long_note.kind = 1;
    long_note.lolength = 1000;
    let mut switch_note = tap_note(1, 1000, 1000);
    switch_note.kind = 4;
    switch_note.position = 5;
    let mut chart = chart_with(vec![long_note, switch_note], 120.0, 5000);
    chart.numsopoints = 3;
    chart.sopoints = vec![
        rbchart::SoPoint {
            noteid: 1,
            id: 0,
            flags: 0,
            starttime: 1400,
            flytime: 1000,
        },
        rbchart::SoPoint {
            noteid: 1,
            id: 1,
            flags: 0,
            starttime: 1800,
            flytime: 1000,
        },
        rbchart::SoPoint {
            noteid: 1,
            id: 2,
            flags: 0,
            starttime: 2200,
            flytime: 1000,
        },
    ];
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Preview,
            mods: Mods {
                hidden: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    let arrival = playback.runtime().note(0).arrival();
    let body_steps = playback.runtime().note(0).body_frames();
    assert!(body_steps >= 40);

    // Ordinary Long: still clearly visible at head arrival, then gradually fades during the hold.
    playback.advance_to(time_at_frame(arrival)).unwrap();
    let at_arrival = find_note(&playback.scene(), 0).unwrap().visibility_alpha;
    assert!(
        at_arrival > 0.65 && at_arrival < 0.85,
        "long note stays readable at arrival before slowly fading during hold: {at_arrival}"
    );
    playback
        .advance_to(time_at_frame(arrival + body_steps / 3))
        .unwrap();
    let early_hold = find_note(&playback.scene(), 0).unwrap().visibility_alpha;
    playback
        .advance_to(time_at_frame(arrival + (body_steps * 2) / 3))
        .unwrap();
    let late_hold = find_note(&playback.scene(), 0).unwrap().visibility_alpha;
    playback
        .advance_to(time_at_frame(arrival + body_steps - 2))
        .unwrap();
    let near_end = find_note(&playback.scene(), 0).unwrap().visibility_alpha;
    assert!(
        at_arrival > early_hold && early_hold > late_hold && late_hold > 0.0,
        "long note fades smoothly during hold: arrival={at_arrival} early={early_hold} late={late_hold}"
    );
    assert_eq!(
        near_end, 0.0,
        "long note finishes fading out before release"
    );

    // SwitchLong: never hidden as a whole; keeps visibility_alpha == 1.0 and fades only parts
    // entering the 1/3 Hidden zone via hidden_target_y.
    playback.advance_to(time_at_frame(arrival + 10)).unwrap();
    let scene = playback.scene();
    let switch = find_note(&scene, 1).expect("pinned switch-long stays present under Hidden");
    assert_eq!(switch.visibility_alpha, 1.0);
    let target_y = scene.geo.line_local as f32;
    assert_eq!(switch.hidden_target_y, Some(target_y));
    assert_eq!(switch.spatial_visibility_at(switch.y), 0.0);
    assert_eq!(switch.spatial_visibility_at(target_y - 500.0), 1.0);
    let mid_vis = switch.spatial_visibility_at(target_y - 250.0);
    assert!(mid_vis > 0.0 && mid_vis < 1.0);
}

#[test]
fn flashlight_masks_upper_half_in_single_play_and_middle_band_in_dual_play() {
    let chart = Chart::from_json(SYNTHETIC).unwrap();
    let single = Playback::new(
        chart.clone(),
        Options {
            mode: Mode::Preview,
            player_side: 0,
            mods: Mods {
                flashlight: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    let fl = single
        .scene()
        .flashlight
        .expect("single-play flashlight active");
    assert_eq!(fl.lower_reveal_y, 440.0);
    assert_eq!(fl.upper_reveal_y, None);
    assert_eq!(fl.feather, 80.0);

    let dual = Playback::new(
        chart.clone(),
        Options {
            mode: Mode::Preview,
            player_side: 2,
            mods: Mods {
                flashlight: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    let dual_fl = dual
        .scene()
        .flashlight
        .expect("dual-play flashlight active");
    assert_eq!(dual_fl.upper_reveal_y, Some(580.0));
    assert_eq!(dual_fl.lower_reveal_y, 780.0);
    assert_eq!(dual_fl.feather, 80.0);

    // With READY presentation active, the curtain sweeps smoothly in from the top over stage entry.
    let mut staged = Playback::new(
        chart,
        Options {
            mode: Mode::Game,
            player_side: 0,
            mods: Mods {
                flashlight: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    staged.set_ready_frames(131).unwrap();
    assert!(staged.scene().flashlight.is_none());
    staged
        .advance_to(staged.first_time() + 25.0 / 60.0)
        .unwrap();
    let mid_entry = staged.scene().flashlight.unwrap();
    assert!(
        mid_entry.lower_reveal_y > 0.0 && mid_entry.lower_reveal_y < 440.0,
        "stage-entry curtain sweeps smoothly in: {mid_entry:?}"
    );
    staged
        .advance_to(staged.first_time() + 55.0 / 60.0)
        .unwrap();
    let settled = staged.scene().flashlight.unwrap();
    assert_eq!(settled.lower_reveal_y, 440.0);
    assert_eq!(settled.feather, 80.0);
}

#[test]
fn flashlight_curtain_lowers_with_combo_and_restores_on_miss() {
    const COUNT: usize = 202;
    const HITS: usize = 200;
    let notes = (0..COUNT)
        .map(|index| tap_note(index as u16, 1000 + index as i32 * 120, 1000))
        .collect();
    let chart = chart_with(notes, 120.0, 1000 + COUNT as u32 * 120 + 2000);
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Game,
            mods: Mods {
                flashlight: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    let arrivals: Vec<(i32, (i32, i32))> = playback
        .runtime()
        .notes()
        .iter()
        .map(|note| (note.arrival(), note.target_point().unwrap()))
        .collect();
    assert_eq!(arrivals[0].0, frame_for_time(1000) + frame_for_time(1000));
    let mut tracker = PointerTracker::new();
    for (index, &(arrival, (x, y))) in arrivals.iter().take(HITS).enumerate() {
        let time_s = time_at_frame(arrival);
        tracker.push(PointerEvent {
            pointer: index as u32,
            action: PointerAction::Down,
            x,
            y,
            time_s,
        });
        tracker.push(PointerEvent {
            pointer: index as u32,
            action: PointerAction::Up,
            x,
            y,
            time_s,
        });
    }
    playback
        .advance_to_with_input(time_at_frame(arrivals[0].0 - 1), Some(&mut tracker))
        .unwrap();
    let flashlight = playback.scene().flashlight.unwrap();
    assert_eq!(flashlight.lower_reveal_y, 440.0);
    assert_eq!(playback.scene().score_readouts[0].unwrap().combo, 0);

    // Crossing 100 combo starts a smooth glide from 440 toward 560 instead of jumping in 1 frame.
    playback
        .advance_to_with_input(time_at_frame(arrivals[99].0 + 1), Some(&mut tracker))
        .unwrap();
    let mid_100 = playback.scene();
    assert_eq!(mid_100.score_readouts[0].unwrap().combo, 100);
    let y_100_mid = mid_100.flashlight.unwrap().lower_reveal_y;
    assert!(
        y_100_mid > 440.0 && y_100_mid < 560.0,
        "combo 100 curtain eases smoothly instead of snapping: {y_100_mid}"
    );
    playback
        .advance_to_with_input(time_at_frame(arrivals[99].0 + 35), Some(&mut tracker))
        .unwrap();
    assert_eq!(playback.scene().flashlight.unwrap().lower_reveal_y, 560.0);

    // Crossing 200 combo glides smoothly from 560 to the final half-screen position (680).
    playback
        .advance_to_with_input(time_at_frame(arrivals[199].0 + 1), Some(&mut tracker))
        .unwrap();
    let mid_200 = playback.scene();
    assert_eq!(mid_200.score_readouts[0].unwrap().combo, 200);
    let y_200_mid = mid_200.flashlight.unwrap().lower_reveal_y;
    assert!(
        y_200_mid > 560.0 && y_200_mid < 680.0,
        "combo 200 curtain eases smoothly toward half-screen final state: {y_200_mid}"
    );

    // Let combo 200 settle to 680 before the missed note breaks combo (note 200 is only 7 frames
    // later; verify miss starts smoothly lifting back toward 440 and settles at 440).
    let missed_arrival = arrivals[200].0;
    let mut frame = missed_arrival;
    while frame < missed_arrival + 90 {
        playback
            .advance_to_with_input(time_at_frame(frame), Some(&mut tracker))
            .unwrap();
        let scene = playback.scene();
        if scene.score_readouts[0].unwrap().combo == 0 {
            break;
        }
        frame += 1;
    }
    let broken = playback.scene();
    assert_eq!(
        broken.score_readouts[0].unwrap().combo,
        0,
        "the unhit note breaks the combo"
    );
    let y_break_mid = broken.flashlight.unwrap().lower_reveal_y;
    assert!(
        y_break_mid > 440.0 && y_break_mid < 680.0,
        "combo break curtain glides back upward smoothly: {y_break_mid}"
    );
    playback
        .advance_to_with_input(time_at_frame(frame + 35), Some(&mut tracker))
        .unwrap();
    assert_eq!(playback.scene().flashlight.unwrap().lower_reveal_y, 440.0);
}

#[test]
fn synesthesia_tints_notes_by_their_arrival_beat_fraction() {
    let targets = [
        (90, [1.00, 0.82, 0.24, 1.0]),
        (75, [0.98, 0.28, 0.56, 1.0]),
        (70, [0.24, 0.78, 1.00, 1.0]),
        (67, [0.26, 0.90, 0.54, 1.0]),
        (65, [0.72, 0.44, 1.00, 1.0]),
        (64, [0.96, 0.97, 1.00, 1.0]),
        (63, [0.78, 0.80, 0.88, 1.0]),
    ];
    let notes = targets
        .iter()
        .enumerate()
        .map(|(id, &(arrival_frame, _))| {
            // flytime 0 makes arrival == start_frames; choose the integer millisecond that
            // truncates to exactly the requested frame.
            let starttime = (arrival_frame * 1000 + 59) / 60;
            tap_note(id as u16, starttime, 0)
        })
        .collect();
    let chart = chart_with(notes, 120.0, 2000);
    let mut playback = Playback::new(
        chart.clone(),
        Options {
            mode: Mode::Preview,
            mods: Mods {
                synesthesia: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    for (index, &(arrival_frame, _)) in targets.iter().enumerate() {
        assert_eq!(playback.runtime().note(index).arrival(), arrival_frame);
    }
    let mut ordered: Vec<(i32, usize, [f32; 4])> = targets
        .iter()
        .enumerate()
        .map(|(index, &(arrival, tint))| (arrival, index, tint))
        .collect();
    ordered.sort_by_key(|&(arrival, _, _)| arrival);
    for &(arrival_frame, index, expected) in &ordered {
        playback.advance_to(time_at_frame(arrival_frame)).unwrap();
        let scene = playback.scene();
        let note = find_note(&scene, index as u32).expect("spawned note is visible");
        assert_eq!(
            note.tint,
            Some(expected),
            "note {index} at arrival frame {arrival_frame}"
        );
    }

    let mut plain = Playback::new(
        chart,
        Options {
            mode: Mode::Preview,
            ..Options::default()
        },
    )
    .unwrap();
    plain.advance_to(time_at_frame(90)).unwrap();
    assert!(plain.scene().notes.iter().all(|note| note.tint.is_none()));
}

#[test]
fn default_mods_scene_json_omits_visual_mod_fields() {
    let chart = Chart::from_json(SYNTHETIC).unwrap();
    let mut playback = Playback::new(chart, Options::default()).unwrap();
    playback.advance_to(1.0).unwrap();
    let scene = playback.scene();
    let value = serde_json::to_value(&scene).unwrap();
    let object = value.as_object().unwrap();
    for key in [
        "hide_lane_guide",
        "hide_judge_overlays",
        "hide_notes",
        "flashlight",
    ] {
        assert!(!object.contains_key(key), "unexpected Scene field {key}");
    }
    let notes = value["notes"].as_array().unwrap();
    assert!(!notes.is_empty());
    for note in notes {
        let note = note.as_object().unwrap();
        assert!(!note.contains_key("visibility_alpha"));
        assert!(!note.contains_key("tint"));
    }
}
