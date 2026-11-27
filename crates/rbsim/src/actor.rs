//! One live object: position, remaining steps and the route in flight.
//!
//! Per-step order observed in the 60 Hz capture (and reproduced here):
//!
//! * the object is created on the step whose frame counter equals its chart start; it appears at
//!   its entry point with the full flight time as `c0` and is not advanced on that step;
//! * on every later step `c0` is decremented, then the object's update function runs;
//! * a chart-source object (`magic & 0x10`) first *waits*: its update computes
//!   `progress = (frame - start) * bpm / 3600` and only when `progress >= 1` does it rebuild its
//!   route with the current `c0` and start moving (no movement on the rebuild step either);
//! * a moving object advances its route counter by one and adds the output velocity; the pixel
//!   position is the rounded float position.
//!
//! The game's own runner occasionally did two route steps inside one counter frame (measured:
//! 1.000 object steps per counter frame on 99.84 % of the frames of the verified run). The
//! simulation has a single step clock, so those six frames are the only source of one-step
//! position differences against that run (see the crate tests).

use rbchart::Kind;

use crate::route::{build_route, segments, sway_slot, Route, RoutePoints, Segment};
use crate::runtime::RuntimeNote;

/// Judgement state of a long note / switch long note body.
#[derive(Debug, Clone, Default)]
pub struct LongState {
    /// `Some(grade)` once the head was hit.
    pub head: Option<u8>,
    /// The head was missed at `c0 <= -10`.
    pub head_missed: bool,
    /// Number of hold ticks already processed.
    pub ticks_done: i32,
    /// The body has ended.
    pub ended: bool,
    /// Whether the last processed tick was held (only for tests/inspection).
    pub held: bool,
    /// `Some(grade)` of the last body event.
    pub last_body: Option<u8>,
    /// A hold tick, switch point, or tail was missed after the head.
    pub body_missed: bool,
    /// Number of switch-long body ticks already processed.
    pub body_ticks_done: i32,
}

/// One object in flight.
#[derive(Debug, Clone)]
pub struct Actor {
    pub note_index: usize,
    pub c0: i32,
    pub spawn_frame: i32,
    /// Rounded pixel position (`+0x64/+0x68`).
    pub x: i32,
    pub y: i32,
    /// Float position (`+0xa8/+0xac`).
    pub x_f: f32,
    pub y_f: f32,
    pub route: Route,
    /// `magic & 0x10` object still in its waiting phase.
    pub waiting: bool,
    pub alive: bool,
    /// True for tap/slide objects once judged, and for long heads once their head is judged.
    pub head_done: bool,
    pub long: LongState,
    /// Pinned at the target point: the head of a long / switch-long object stops moving on the
    /// step its `c0` reaches 0 and stays there for the rest of its life, hit or missed
    /// (ledger K62⑤ and the run1 sampler: the untouched long note 253 stays at y = 1098 for the
    /// whole hold). The route integration stops, `c0` keeps decrementing.
    pub pinned: bool,
    /// This object uses the pin rule: long and switch-long kinds.
    pins_at_target: bool,
    /// Route template, rebuilt only when the loader would rebuild it.
    points: RoutePoints,
    cmds: Vec<u8>,
    /// The game integrates one extra route step on the step after a source object's route
    /// rebuild (measured: the route counter jumps from 0 at the rebuild frame to 2 on the next
    /// frame, with `c0` decreasing only once). Reproducing it makes positions a function of `c0`
    /// identical to the game's.
    extra_step_pending: bool,
    /// Precomputed: no sway point, target slot, etc.
    entry: (i32, i32),
}

fn round_px(v: f32) -> i32 {
    // ftol of a value that is never exactly negative in practice; round half away from zero.
    if v >= 0.0 {
        (v + 0.5) as i32
    } else {
        -((-v + 0.5) as i32)
    }
}

impl Actor {
    /// Create the object as the spawner does: at the entry point, with the steps left to its
    /// arrival (`fly - (frame - start)`, clamped to at least 10), route table built for them.
    ///
    /// Chart-source objects spawn on their chart start step; a reflected object spawns when its
    /// source is judged, which can be later than its chart start, so its flight is shorter.
    pub fn spawn(note: &RuntimeNote, frame: i32) -> Actor {
        let elapsed = frame - note.start_frames;
        let c0 = (note.fly_frames - elapsed).max(10);
        let sway = if note.top {
            None
        } else {
            sway_slot(note.final_slot, note.entry.0, note.route_side, note.rnd16c)
        };
        let (points, cmds) = build_route(
            note.entry,
            note.final_slot,
            sway,
            note.route_side,
            note.kind,
            note.top,
            note.t190,
            &note.geo,
        );
        let segs = segments(&points, &cmds, c0);
        Actor {
            note_index: note.index,
            c0,
            spawn_frame: frame,
            x: note.entry.0,
            y: note.entry.1,
            x_f: note.entry.0 as f32,
            y_f: note.entry.1 as f32,
            route: Route::new(segs),
            waiting: note.is_source,
            alive: true,
            head_done: false,
            long: LongState::default(),
            points,
            cmds,
            extra_step_pending: false,
            entry: note.entry,
            pinned: false,
            pins_at_target: has_long_body(note.kind),
        }
    }

    /// Rebuild the velocity table for the steps that remain (`FUN_100a42d0`).
    fn rebuild(&mut self) {
        let segs = segments(&self.points, &self.cmds, self.c0.max(1));
        self.route = Route::new(segs);
    }

    /// One step of the object's update: decrement `c0`, then wait or move.
    ///
    /// `bpm` must be the BPM at the object's *arrival* frame, not at the current frame: the
    /// captured 60 Hz run shows notes whose arrival lies after a BPM change using the new BPM for
    /// their whole waiting phase (measured: notes 18/19 start at frame 864 with arrival 1023 and
    /// `progress` grows by 128/3600 per frame, while the BPM change frame is 911).
    pub fn advance(&mut self, frame: i32, bpm: f64, is_source: bool) {
        if !self.alive {
            return;
        }
        self.c0 -= 1;
        if self.waiting && is_source {
            let progress = f64::from(frame - self.spawn_frame) * bpm / 3600.0;
            if progress >= 1.0 {
                self.rebuild();
                self.waiting = false;
                self.extra_step_pending = true;
            }
            return;
        }
        if self.pinned {
            return;
        }
        if self.pins_at_target && self.c0 <= 0 {
            // Long and switch-long objects arrive on the step c0 reaches 0 (taps arrive at
            // c0 = 1; ledger K62⑥) and stop there for the rest of their life. The position
            // snaps to the exact target point instead of the integrated float position,
            // which may sit a fraction of a step past it.
            let target = self.target_point();
            self.x_f = target.0 as f32;
            self.y_f = target.1 as f32;
            self.x = target.0;
            self.y = target.1;
            self.pinned = true;
            return;
        }
        let (vx, vy) = self.route.step();
        self.x_f += vx;
        self.y_f += vy;
        if self.extra_step_pending {
            self.extra_step_pending = false;
            let (vx2, vy2) = self.route.step();
            self.x_f += vx2;
            self.y_f += vy2;
        }
        self.x = round_px(self.x_f);
        self.y = round_px(self.y_f);
    }

    /// The route's target point (point 4), used as the entry point of reflections.
    pub fn target_point(&self) -> (i32, i32) {
        self.points[4].unwrap_or(self.entry)
    }

    /// Entry point of this actor.
    pub fn entry_point(&self) -> (i32, i32) {
        self.entry
    }

    /// Current segment table (for verification against the game's route memory).
    pub fn segments(&self) -> &[Segment] {
        self.route.segments()
    }

    /// Counter value of the route (number of route steps taken).
    pub fn route_counter(&self) -> i32 {
        self.route.counter()
    }

    /// Point 4's pixel (the target) of the built template.
    pub fn target_pixel(&self) -> (i32, i32) {
        self.target_point()
    }
}

/// Build the route template of a note without an actor (verification use).
pub fn note_route_points(note: &RuntimeNote) -> (RoutePoints, Vec<u8>) {
    let sway = if note.top {
        None
    } else {
        sway_slot(note.final_slot, note.entry.0, note.route_side, note.rnd16c)
    };
    build_route(
        note.entry,
        note.final_slot,
        sway,
        note.route_side,
        note.kind,
        note.top,
        note.t190,
        &note.geo,
    )
}

/// Target pixel of a note's slot (for reflected-object entries).
pub fn note_target_point(note: &RuntimeNote) -> (i32, i32) {
    note.geo
        .slot_point(note.final_slot, note.route_side, note.t190)
}

/// Whether the note kind uses the long-note body logic.
pub fn has_long_body(kind: Kind) -> bool {
    matches!(kind, Kind::Long | Kind::SwitchLong)
}
