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
fn hidden_keeps_the_first_local_note_and_fades_later_ones_monotonically() {
    let chart = Chart::from_json(SYNTHETIC).unwrap();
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
    let scene = playback.scene();
    assert!(scene.hide_lane_guide);
    assert!(scene.hide_judge_overlays);
    assert!(!scene.hide_notes);
    assert!(scene.flashlight.is_none());

    let first_local = playback
        .runtime()
        .notes()
        .iter()
        .filter(|note| note.is_local())
        .min_by_key(|note| (note.arrival(), note.index))
        .map(|note| (note.index, note.arrival()))
        .expect("chart has a local note");
    let later_local = playback
        .runtime()
        .notes()
        .iter()
        .filter(|note| note.is_local() && !note.kind.is_long() && note.index != first_local.0)
        .min_by_key(|note| (note.arrival(), note.index))
        .map(|note| (note.index, note.start_frames, note.arrival()))
        .expect("chart has a later local note");

    playback.advance_to(time_at_frame(first_local.1)).unwrap();
    let scene = playback.scene();
    let note =
        find_note(&scene, first_local.0 as u32).expect("first local note is visible near arrival");
    assert_eq!(
        note.opacity(),
        1.0,
        "first local note is exempt from Hidden"
    );

    let arrival = later_local.2;
    let mut samples = Vec::new();
    for frame in later_local.1 + 1..=arrival {
        playback.advance_to(time_at_frame(frame)).unwrap();
        let scene = playback.scene();
        if let Some(note) = find_note(&scene, later_local.0 as u32) {
            assert_eq!(note.visibility_alpha, note.visibility_alpha.clamp(0.0, 1.0));
            if !note.waiting {
                samples.push((frame, note.opacity()));
            }
        }
    }
    assert!(
        samples.iter().any(|(_, opacity)| *opacity == 1.0),
        "later local note starts fully visible"
    );
    assert!(
        samples
            .iter()
            .any(|(frame, opacity)| *frame < arrival && *opacity > 0.0 && *opacity < 1.0),
        "later local note passes through a partial fade before arrival: {samples:?}"
    );
    assert_eq!(
        samples.last().map(|(_, opacity)| *opacity),
        Some(0.0),
        "later local note vanishes before reaching the line"
    );
    for window in samples.windows(2) {
        assert!(
            window[1].1 <= window[0].1 + 1e-6,
            "opacity must not rise during flight: {samples:?}"
        );
    }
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
fn flashlight_defaults_to_the_local_line_and_tracks_pointer_updates() {
    let chart = Chart::from_json(SYNTHETIC).unwrap();
    let mut playback = Playback::new(
        chart,
        Options {
            mode: Mode::Preview,
            mods: Mods {
                flashlight: true,
                ..Mods::default()
            },
            ..Options::default()
        },
    )
    .unwrap();
    let scene = playback.scene();
    let flashlight = scene.flashlight.expect("flashlight active");
    assert_eq!(flashlight.center_x, 384.0);
    assert_eq!(flashlight.center_y, scene.geo.line_local as f32);
    assert_eq!(flashlight.radius, 195.0);

    let mut tracker = PointerTracker::new();
    tracker.push(PointerEvent {
        pointer: 1,
        action: PointerAction::Down,
        x: 120,
        y: 240,
        time_s: 0.5,
    });
    assert_eq!(tracker.latest_position(), Some((120, 240)));
    playback
        .advance_to_with_input(0.5, Some(&mut tracker))
        .unwrap();
    let flashlight = playback.scene().flashlight.unwrap();
    assert_eq!((flashlight.center_x, flashlight.center_y), (120.0, 240.0));

    tracker.push(PointerEvent {
        pointer: 1,
        action: PointerAction::Move,
        x: 200,
        y: 400,
        time_s: 0.6,
    });
    playback
        .advance_to_with_input(0.6, Some(&mut tracker))
        .unwrap();
    let flashlight = playback.scene().flashlight.unwrap();
    assert_eq!((flashlight.center_x, flashlight.center_y), (200.0, 400.0));

    tracker.push(PointerEvent {
        pointer: 1,
        action: PointerAction::Up,
        x: 999,
        y: 999,
        time_s: 0.7,
    });
    assert_eq!(
        tracker.latest_position(),
        Some((200, 400)),
        "release does not move the pointer"
    );
    tracker.reset();
    assert_eq!(tracker.latest_position(), None);

    playback.set_pointer_hint(Some((310.0, 520.0)));
    let flashlight = playback.scene().flashlight.unwrap();
    assert_eq!((flashlight.center_x, flashlight.center_y), (310.0, 520.0));
    playback.set_pointer_hint(None);
    let flashlight = playback.scene().flashlight.unwrap();
    assert_eq!(
        (flashlight.center_x, flashlight.center_y),
        (384.0, playback.scene().geo.line_local as f32)
    );

    playback.set_pointer_hint(Some((10.0, 20.0)));
    playback.restart().unwrap();
    let flashlight = playback.scene().flashlight.unwrap();
    assert_eq!(
        (flashlight.center_x, flashlight.center_y),
        (384.0, playback.scene().geo.line_local as f32),
        "reset clears the pointer hint"
    );
}

#[test]
fn flashlight_radius_shrinks_with_combo_and_restores_on_miss() {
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
    assert_eq!(flashlight.radius, 195.0);
    assert_eq!(playback.scene().score_readouts[0].unwrap().combo, 0);

    playback
        .advance_to_with_input(time_at_frame(arrivals[99].0 + 1), Some(&mut tracker))
        .unwrap();
    let scene = playback.scene();
    assert_eq!(scene.score_readouts[0].unwrap().combo, 100);
    assert!((scene.flashlight.unwrap().radius - 195.0 * 0.75).abs() < 1e-4);

    playback
        .advance_to_with_input(time_at_frame(arrivals[199].0 + 1), Some(&mut tracker))
        .unwrap();
    let scene = playback.scene();
    assert_eq!(scene.score_readouts[0].unwrap().combo, 200);
    assert!((scene.flashlight.unwrap().radius - 195.0 * 0.58).abs() < 1e-4);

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
    let scene = playback.scene();
    assert_eq!(
        scene.score_readouts[0].unwrap().combo,
        0,
        "the unhit note breaks the combo"
    );
    assert_eq!(scene.flashlight.unwrap().radius, 195.0);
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
