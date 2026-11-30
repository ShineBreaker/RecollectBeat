//! Internal scene projection helpers for playback.
//!
//! This module keeps renderer-facing calculations beside the trail history they consume while
//! leaving the public playback cursor and scene API in `playback.rs`.

use std::collections::HashMap;

use rbchart::Kind;
use rbsim::Actor;

use crate::layout::{PLAY_H, PLAY_W};
use crate::scene::SceneNote;

/// Per-note values the renderer needs but the runtime record does not carry directly.
#[derive(Debug, Clone)]
pub(super) struct NoteVisual {
    pub(super) kind: u8,
    pub(super) top: bool,
    pub(super) local: bool,
    pub(super) body_steps: i32,
    pub(super) body_px: f32,
    pub(super) body_window_steps: f32,
    pub(super) body_angle: f32,
    pub(super) route_speed: f32,
    /// One-beat length in logic steps at the head arrival.
    pub(super) beat_steps: f32,
    /// Route step at which the head first reaches a side wall before the target, or -1 when the
    /// entry-to-target path never touches one. The arcade does not grow a hold body behind a
    /// note that is still travelling towards a wall: the body appears only once the head has
    /// turned the wall corner.
    pub(super) wall_step: i32,
}

impl NoteVisual {
    pub(super) fn new(note: &rbsim::RuntimeNote, bpm: f64) -> NoteVisual {
        let body_steps = match note.kind {
            Kind::Long => note.lol_frames,
            Kind::SwitchLong => note.switch_points.last().copied().unwrap_or(0).max(0),
            _ => 0,
        };
        let body_angle = route_body_angle(note);
        let speed = route_target_speed(note);
        let beat_steps = if bpm.is_finite() && bpm > 0.0 {
            3600.0 / bpm
        } else {
            0.0
        };
        // Type 1 holds show at most one beat of body: longer holds express their length by
        // slowing the tail down (see `scene_note`), so the visual width stays one beat.
        // Type 4 switch longs render at their full original length with no cap.
        let window_steps = match note.kind {
            Kind::Long => f64::from(body_steps).min(beat_steps.max(0.0)),
            Kind::SwitchLong => f64::from(body_steps),
            _ => 0.0,
        };
        NoteVisual {
            kind: note.kind.code(),
            top: note.top,
            local: note.is_local(),
            body_steps,
            body_px: (window_steps * speed).max(0.0) as f32,
            body_window_steps: window_steps as f32,
            body_angle,
            route_speed: speed as f32,
            beat_steps: beat_steps as f32,
            wall_step: wall_contact_step(note),
        }
    }
}

/// Route step at which the head first reaches a side wall before the target point, or -1 when
/// the pre-target path never touches one. Detection is structural, not positional: sway slots
/// (1..=3) are generated on the wall lines themselves, so a template whose pre-target chain
/// passes a point sitting on a side wall is a wall-corner route. The head reaches that point on
/// the step whose counter crosses the segment's end time — `ceil(t1)` in the velocity table —
/// because the boundary blend step is the first one past the corner. Scanning the integrated
/// trajectory instead would miss the contact: the blend rounds the corner by up to a pixel or
/// two, so the head's x never quite reaches the wall line.
fn wall_contact_step(note: &rbsim::RuntimeNote) -> i32 {
    let on_side_wall = |x: i32| {
        (x - rbsim::geometry::X_LEFT).abs() <= 2 || (x - rbsim::geometry::X_RIGHT).abs() <= 2
    };
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let segments = rbsim::route::segments(&points, &cmds, note.fly_frames);
    for (index, &command) in cmds.iter().enumerate().skip(1) {
        if !(1..=4).contains(&command) {
            break;
        }
        let end = index.saturating_sub(1);
        if let (Some(point), Some(segment)) = (points[command as usize], segments.get(end)) {
            if on_side_wall(point.0) {
                return f64::from(segment.t1).ceil() as i32;
            }
        }
    }
    -1
}

/// Return the orientation of the final route segment before the target. Long-note sprites have
/// their long axis on local +Y, therefore `atan2(dx, dy)` rotates that axis onto the route's
/// direction. The body is placed behind the head by the renderer using the opposite direction.
pub(super) fn route_body_angle(note: &rbsim::RuntimeNote) -> f32 {
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let mut previous = note.entry;
    for &command in &cmds {
        if command == 4 {
            let target = points[4].unwrap_or(previous);
            let dx = (target.0 - previous.0) as f32;
            let dy = (target.1 - previous.1) as f32;
            if dx != 0.0 || dy != 0.0 {
                return dx.atan2(dy);
            }
            break;
        }
        if command != 0 {
            if let Some(point) = points[command as usize] {
                previous = point;
            }
        }
    }
    0.0
}

/// Return the route's average speed up to point 4, the target point. The arcade builds the
/// velocity table from the complete polyline, including sway points, before it draws a long-note
/// body. Using the straight-line entry-to-target distance underestimates bodies on those routes.
pub(super) fn route_target_speed(note: &rbsim::RuntimeNote) -> f64 {
    if note.fly_frames <= 0 {
        return 0.0;
    }
    let (points, cmds) = rbsim::actor::note_route_points(note);
    let segments = rbsim::route::segments(&points, &cmds, note.fly_frames);
    let target_time = f64::from(rbsim::route::target_time(&segments, &cmds));
    if target_time <= 0.0 {
        return 0.0;
    }
    let path_length = segments.iter().fold(0.0, |length, segment| {
        let duration = (f64::from(segment.t1).min(target_time) - f64::from(segment.t0)).max(0.0);
        let speed = f64::from(segment.vx).hypot(f64::from(segment.vy));
        length + speed * duration
    });
    path_length / f64::from(note.fly_frames)
}

/// Position history of the visible objects, one rounded pixel entry per logic step.
///
/// The long-note tail lags the head by a fixed number of steps along the head's *own* path
/// (the reference implementation holds the body back in time the same way), so the renderer
/// needs the exact positions the head already visited — including the ones before a route
/// rebuild, which cannot be recomputed from the current segment table.
#[derive(Default)]
pub(super) struct TrailStore {
    /// note index -> per-step entries, ordered by frame.
    pub(super) trails: HashMap<usize, Trail>,
}

#[derive(Default)]
pub(super) struct Trail {
    pub(super) entries: Vec<(i32, i32, i32)>,
    start: usize,
}

impl TrailStore {
    /// Capacity reserved per note: the longest possible lag plus a small margin.
    pub(super) const MAX_ENTRIES: usize = 720;

    pub(super) fn record(&mut self, frame: i32, actors: &[Actor]) {
        for actor in actors {
            if !actor.alive {
                // Drop the dead object's trail: it is never rendered again.
                self.trails.remove(&actor.note_index);
                continue;
            }
            let trail = self.trails.entry(actor.note_index).or_default();
            trail.entries.push((frame, actor.x, actor.y));
            if trail.entries.len() - trail.start > Self::MAX_ENTRIES {
                trail.start += 1;
            }
            // Keep the retained window contiguous often enough to bound storage, but avoid
            // moving the retained entries on every frame once the window is full.
            if trail.start >= Self::MAX_ENTRIES {
                trail.entries.drain(..trail.start);
                trail.start = 0;
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.trails.clear();
    }

    /// The recorded position at the latest entry on or before `frame`. Before the first entry
    /// the head had not spawned, so the tail waits at the head's first recorded position —
    /// which is how the body grows out of the entry point.
    pub(super) fn at(&self, note_index: usize, frame: i32) -> Option<(i32, i32)> {
        let trail = self.trails.get(&note_index)?;
        let entries = &trail.entries[trail.start..];
        if entries.is_empty() {
            return None;
        }
        match entries.binary_search_by_key(&frame, |e| e.0) {
            Ok(i) => Some((entries[i].1, entries[i].2)),
            Err(0) => Some((entries[0].1, entries[0].2)),
            Err(i) => Some((entries[i - 1].1, entries[i - 1].2)),
        }
    }
}

pub(super) fn scene_note(
    actor: &Actor,
    visual: &NoteVisual,
    note: &rbsim::RuntimeNote,
    gold: bool,
    trails: &TrailStore,
    frame: i32,
    point_events: Option<&[bool]>,
) -> SceneNote {
    // The tail rides the head's own pixel trail, delayed in time:
    //
    // * Type 4 switch longs render at their full original length: the delay is constant,
    //   the whole note length in steps, during flight and hold alike.
    // * Type 1 holds cap the body window at one beat. While the head flies the tail lags by
    //   `min(lol, beat)` steps; once the head pins at the line, a hold longer than one beat
    //   slows the tail down by `beat / lol`, so the visual width stays one beat while the
    //   retraction stretches over the hold's full length (the tail arrives exactly when the
    //   hold ends). This is the arcade's "one-beat body" rule.
    //
    // Before the head's trail starts the tail waits at its first recorded position, so a
    // reflected body grows out of the entry point. A note whose route passes a side wall shows
    // no body until the head has turned the wall corner (`wall_step`); while pinned to the wall
    // the trail lookup is clamped to the corner frame, so the tail sits exactly at the wall
    // point — the body materialises as a zero-width capsule at the wall the moment the head
    // turns and grows out of the wall afterwards, instead of stretching back along the
    // pre-corner flight path. The corner frame is the head's spawn frame plus the wall step:
    // because the route counter advances once per frame, `frame - counter` is that spawn frame,
    // which keeps the pin deterministic even when the rounded corner stays a pixel inside the
    // wall line and a pixel scan of the trail would never fire.
    let mut tail_pos = None;
    let mut body_visible_px = 0.0;
    if visual.body_px > 0.0 && (visual.wall_step < 0 || actor.route_counter() >= visual.wall_step) {
        let window = visual.body_window_steps.max(1.0);
        let lag = if visual.kind == Kind::SwitchLong.code() {
            window as i32
        } else {
            let lol = f64::from(visual.body_steps).max(1.0);
            let beat = f64::from(visual.beat_steps);
            let elapsed = f64::from(-actor.c0).max(0.0);
            let slow = (beat / lol).min(1.0);
            (f64::from(window) + elapsed * (1.0 - slow)) as i32
        };
        let mut tail_frame = frame - lag;
        if visual.wall_step >= 0 {
            let wall_frame = frame - actor.route_counter() + visual.wall_step;
            tail_frame = tail_frame.max(wall_frame);
        }
        if let Some(tail) = trails.at(actor.note_index, tail_frame) {
            let dx = actor.x - tail.0;
            let dy = actor.y - tail.1;
            let width = ((dx * dx + dy * dy) as f32).sqrt().min(visual.body_px);
            if width > 0.5 {
                tail_pos = Some((tail.0 as f32, tail.1 as f32));
                body_visible_px = width;
            }
        }
    }
    // Switch boundary circles ride the same trail delayed by their own offset. The milestone
    // chain always carries every point's trail position (the pre-spawn lookup pins it at the
    // entry, where the body grows from); the circle sprite itself only appears at the point's
    // own spawn time and disappears when its arrival passes the judgement line by the
    // late-miss window.
    let mut switch_chain = Vec::new();
    let mut switch_marks = Vec::new();
    let mut switch_point_kept = Vec::new();
    if visual.kind == Kind::SwitchLong.code() {
        const CONSUME_LAG: i32 = 8;
        for (index, point) in note.switch_points.iter().enumerate() {
            let lag = (*point).max(0);
            // Wall-corner switch longs pin the pre-corner milestone trail to the wall the same
            // way the body tail is pinned, so no striped segment stretches across the
            // pre-corner flight path.
            let mut point_frame = frame - lag;
            if visual.wall_step >= 0 {
                let wall_frame = frame - actor.route_counter() + visual.wall_step;
                point_frame = point_frame.max(wall_frame);
            }
            if let Some((x, y)) = trails.at(actor.note_index, point_frame) {
                switch_chain.push((x as f32, y as f32));
                let spawned = frame - lag >= note.start_frames;
                let consumed = frame >= note.arrival() + lag + CONSUME_LAG;
                switch_marks.push((spawned && !consumed).then_some((x as f32, y as f32)));
            } else {
                switch_marks.push(None);
            }
            // Game mode knows the real outcomes from the judgement log; without a log
            // (preview) the schedule is perfect, so a point counts as kept the moment its
            // crossing time has passed.
            let kept = match point_events {
                Some(events) => events.get(index).copied(),
                None if frame >= note.arrival() + lag => Some(true),
                None => None,
            };
            switch_point_kept.push(kept);
        }
    }
    // The head tri-state: game mode reads the actor's real judgement, preview falls back to
    // the same perfect-schedule approximation as the points.
    let head_kept = if visual.kind != Kind::SwitchLong.code() {
        None
    } else if actor.long.head.is_some() {
        Some(true)
    } else if actor.long.head_missed {
        Some(false)
    } else if point_events.is_none() && frame >= note.arrival() {
        Some(true)
    } else {
        None
    };
    SceneNote {
        index: actor.note_index as u32,
        kind: visual.kind,
        isset: note.isset,
        top: visual.top,
        local: visual.local,
        x: actor.x as f32,
        y: actor.y as f32,
        c0: actor.c0,
        counter: actor.route_counter(),
        waiting: actor.waiting,
        head_done: actor.head_done,
        source: note.source,
        chain_next: note.chain_next,
        gold,
        accelerated: gold && !actor.waiting,
        route_speed: visual.route_speed,
        switch_on: switch_body_on(actor, note),
        body_steps: visual.body_steps,
        body_px: visual.body_px,
        body_visible_px,
        tail_pos,
        body_window_steps: visual.body_window_steps,
        switch_points: note.switch_points.clone(),
        switch_chain,
        switch_marks,
        switch_point_kept,
        head_kept,
        hold_beat_steps: visual.beat_steps,
        body_failed: actor.long.head_missed || actor.long.body_missed,
        body_angle: visual.body_angle,
    }
}

pub(super) fn switch_body_on(actor: &Actor, note: &rbsim::RuntimeNote) -> bool {
    if actor.long.head_missed {
        return false;
    }
    let elapsed = (-actor.c0).max(0);
    let switches = note
        .switch_points
        .iter()
        .filter(|point| **point <= elapsed)
        .count();
    switches % 2 == 0
}

pub(super) fn preview_visible(actor: &Actor, note: &rbsim::RuntimeNote) -> bool {
    let linger = match note.kind {
        Kind::Long => note.lol_frames,
        Kind::SwitchLong => note.switch_points.last().copied().unwrap_or(0).max(0),
        _ => 0,
    };
    if linger > 0 {
        return actor.c0 >= -(linger + 6);
    }
    // The margin grows with the HI-SPEED factor: the entry runway is 822*k px instead of 822,
    // so entries/exits up to 822*(k-1) further outside the base margin are still in flight.
    let margin = 300 + (822.0 * f64::from(note.geo.speed()) - 822.0).ceil() as i32;
    let playfield_w = PLAY_W as i32;
    let playfield_h = PLAY_H as i32;
    if actor.x < -margin
        || actor.x > playfield_w + margin
        || actor.y < -margin
        || actor.y > playfield_h + margin
    {
        return false;
    }
    let total = actor
        .segments()
        .last()
        .map(|segment| segment.t1)
        .unwrap_or(0.0);
    actor.route_counter() as f32 <= total + 2.0
}
