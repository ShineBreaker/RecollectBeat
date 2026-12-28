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
//! * taps and slides integrate twice on their first moving update and once thereafter;
//!   long and switch-long objects integrate once. Pixel positions use the rounded float sum.
//!
//!   The game's own runner occasionally did two route steps inside one counter frame (measured:
//!   1.000 object steps per counter frame on 99.84 % of the frames of the verified run). The
//!   simulation has a single step clock, so those six frames are the only source of one-step
//!   position differences against that run (see the crate tests).

use crate::route::{
    build_route_commands, segments, sway_slot, ReflecRoute, Route, RouteCommands, RoutePoints,
    Segment,
};
use crate::runtime::RuntimeNote;

/// Judgement state of a long note / switch long note body.
#[derive(Debug, Clone, Default)]
pub struct LongState {
    /// `Some(grade)` once the head was hit.
    pub head: Option<u8>,
    /// The head was missed at `c0 <= -10`.
    pub head_missed: bool,
    /// Start of the current held-contact animation.
    pub contact_frame: Option<i32>,
    /// Consecutive steps outside the hold contact area.
    pub(crate) contact_gap: u8,
    /// Last ON broadcast to the switch body and tail.
    pub switch_light_frame: Option<i32>,
    /// Last OFF broadcast to the switch body and tail.
    pub switch_off_frame: Option<i32>,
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
    /// Number of switch-long transitions already consumed.
    pub body_ticks_done: i32,
    /// Chart frame at which the current switch segment began (head frame or the point's due
    /// frame). Segment-relative tick cadence is derived from it.
    pub seg_start_frame: i32,
}

impl LongState {
    /// Start of the currently lit switch label, shared by input and rendering.
    pub fn switch_lit_since(&self) -> Option<i32> {
        self.switch_light_frame
            .filter(|&on| self.switch_off_frame.is_none_or(|off| on > off))
    }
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
    /// Originating press inherited by a JUST reflection.
    reflec_contact: Option<u64>,
    /// First step of the successful Just Reflec flight.
    pub reflec_frame: Option<i32>,
    reflec_slots: [Option<i32>; 2],
    /// Pinned at the target point: the head of a long / switch-long object stops moving on the
    /// step its `c0` reaches 0 and stays there for the rest of its life, hit or missed
    /// (sampler evidence: an untouched long note stays pinned at its target for the
    /// whole hold). The route integration stops, `c0` keeps decrementing.
    pub pinned: bool,
    /// This object uses the pin rule: long and switch-long kinds.
    pins_at_target: bool,
    /// Route template, rebuilt only when the loader would rebuild it.
    points: RoutePoints,
    cmds: RouteCommands,
    /// integrates twice on its first update, both after the source
    /// waiting beat and on reflected taps/slides. Long states integrate once (/).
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
    pub fn spawn(note: &RuntimeNote, frame: i32) -> Result<Actor, String> {
        let elapsed = frame - note.start_frames;
        let c0 = (note.fly_frames - elapsed).max(10);
        let (points, cmds) = note_route_template(note)?;
        let segs = segments(&points, cmds.as_slice(), c0)?;
        Ok(Actor {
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
            reflec_contact: None,
            reflec_frame: None,
            reflec_slots: [None; 2],
            points,
            cmds,
            extra_step_pending: !note.has_sustained_body(),
            entry: note.entry,
            pinned: false,
            pins_at_target: note.has_sustained_body(),
        })
    }

    /// Rebuild the velocity table for the steps that remain (``).
    fn rebuild(&mut self) -> Result<(), String> {
        let segs = segments(&self.points, self.cmds.as_slice(), self.c0.max(1));
        self.route = Route::new(segs?);
        Ok(())
    }

    /// One step of the object's update: decrement `c0`, then wait or move.
    ///
    /// `bpm` must be the BPM at the object's *arrival* frame, not at the current frame: the
    /// captured 60 Hz run shows notes whose arrival lies after a BPM change using the new BPM for
    /// their whole waiting phase (measured: notes 18/19 start at frame 864 with arrival 1023 and
    /// `progress` grows by 128/3600 per frame, while the BPM change frame is 911).
    pub fn advance(&mut self, frame: i32, bpm: f64) -> Result<(), String> {
        if !self.alive {
            return Ok(());
        }
        self.c0 -= 1;
        if self.waiting {
            let window = crate::runtime::source_entry_steps(self.spawn_frame, bpm);
            let elapsed = frame as f32 - self.spawn_frame as f32;
            if elapsed >= window {
                self.rebuild()?;
                self.waiting = false;
            }
            return Ok(());
        }
        if self.pinned {
            return Ok(());
        }
        if self.pins_at_target && self.c0 <= 0 {
            // Long and switch-long objects arrive on the step c0 reaches 0 (taps arrive at
            // c0 = 1) and stop there for the rest of their life. The position
            // snaps to the exact target point instead of the integrated float position,
            // which may sit a fraction of a step past it.
            let target = self.target_point()?;
            self.x_f = target.0 as f32;
            self.y_f = target.1 as f32;
            self.x = target.0;
            self.y = target.1;
            self.pinned = true;
            return Ok(());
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
        Ok(())
    }

    /// The route's target point (point 4), used as the entry point of reflections.
    pub fn target_point(&self) -> Result<(i32, i32), String> {
        self.points
            .get(4)
            .copied()
            .flatten()
            .ok_or_else(|| format!("actor {} has no route target", self.note_index))
    }

    /// Track a pinned slider head along its inflection polyline as the body progresses.
    pub(crate) fn sync_slider_head(&mut self, note: &crate::RuntimeNote) -> Result<(), String> {
        if self.pinned && note.is_slider() {
            let target = self.target_point()?;
            let elapsed = (-self.c0).max(0) as f32;
            self.x_f = note.slider_x_at(elapsed)?;
            self.x = round_px(self.x_f);
            self.y_f = target.1 as f32;
            self.y = target.1;
        }
        Ok(())
    }

    pub(crate) fn track_reflec_press(&mut self, id: u64) {
        self.reflec_contact = Some(id);
    }

    /// / inspect the inherited touch only at age three.
    pub(crate) fn reflec_swipe(
        &self,
        frame: i32,
        touches: &[crate::Touch],
    ) -> Option<(ReflecRoute, crate::RouteHand)> {
        let id = self.reflec_contact?;
        if frame - self.spawn_frame != 3 {
            return None;
        }
        touches.iter().find_map(|touch| {
            let (contact, x, y) = touch.contact?;
            if id != contact {
                return None;
            }
            ReflecRoute::from_swipe(touch.x as f32 - x as f32, touch.y as f32 - y as f32)
        })
    }

    /// Rebase on the rounded head, retaining the fractional accumulator. The
    /// activation step skips integration (/).
    pub(crate) fn start_reflec(
        &mut self,
        note: &RuntimeNote,
        frame: i32,
        route: ReflecRoute,
        hand: crate::RouteHand,
    ) -> Result<(), String> {
        self.c0 -= 1;
        self.reflec_slots = route.slots(note.final_slot, self.x, note.route_side, hand);
        (self.points, self.cmds) = build_route_commands(
            (self.x, self.y),
            note.final_slot,
            self.reflec_slots.into_iter().flatten(),
            note.route_side,
            note.kind,
            if note.top {
                crate::ObjectPosition::Top
            } else {
                crate::ObjectPosition::Bottom
            },
            note.t190,
            &note.geo,
        )?;
        self.rebuild()?;
        self.reflec_frame = Some(frame);
        Ok(())
    }

    /// Entry point of this actor.
    pub fn entry_point(&self) -> (i32, i32) {
        self.entry
    }

    /// Current segment table (for verification against the game's route memory).
    pub fn segments(&self) -> &[Segment] {
        self.route.segments()
    }

    /// Flight velocity at the most recent route step, including a blend at a corner.
    pub fn velocity(&self) -> (f32, f32) {
        self.route.velocity
    }

    /// True while the first moving update still owes its double integration
    ///. Render interpolation needs it to predict that step's jump.
    pub fn double_step_pending(&self) -> bool {
        self.extra_step_pending
    }

    /// The last segment before the target in the live (possibly rebuilt) route.
    pub fn approach_segment(&self) -> Option<&Segment> {
        let index = self
            .cmds
            .as_slice()
            .iter()
            .skip(1)
            .position(|&point| point == 4)?;
        self.segments().get(index)
    }

    /// Counter value of the route (number of route steps taken).
    pub fn route_counter(&self) -> i32 {
        self.route.counter()
    }

    /// subtracts the last integrated velocity except for type 1, then
    /// truncates both floats. The rounded actor coordinates still drive judgement.
    pub fn impact_position(&self, kind: rbchart::Kind) -> (i32, i32) {
        let (vx, vy) = if kind == rbchart::Kind::Long {
            (0.0, 0.0)
        } else {
            self.route.velocity
        };
        ((self.x_f - vx) as i32, (self.y_f - vy) as i32)
    }

    /// The route stepper signals a sway-slot reflection at the nearest step to the
    /// segment end.
    pub fn wall_reflection_slot(&self, note: &RuntimeNote) -> Option<i32> {
        if !self.alive || self.waiting || self.pinned || self.cmds.as_slice().get(1) != Some(&1) {
            return None;
        }
        if self.reflec_frame.is_some() {
            return self
                .reflec_slots
                .iter()
                .zip(self.segments())
                .find_map(|(&slot, seg)| {
                    slot.filter(|_| self.route_counter() == (seg.t1 + 0.5) as i32)
                });
        }
        let step = (f64::from(self.segments().first()?.t1) + 0.5) as i32;
        if self.route_counter() != step {
            return None;
        }
        sway_slot(note.final_slot, note.entry.0, note.route_side, note.rnd16c)
    }
}

/// Build the route template of a note without an actor (verification use).
pub fn note_route_points(note: &RuntimeNote) -> Result<(RoutePoints, Vec<u8>), String> {
    let (points, cmds) = note_route_template(note)?;
    Ok((points, cmds.as_slice().to_vec()))
}

fn note_route_template(note: &RuntimeNote) -> Result<(RoutePoints, RouteCommands), String> {
    let sway = if note.top {
        None
    } else {
        sway_slot(note.final_slot, note.entry.0, note.route_side, note.rnd16c)
    };
    build_route_commands(
        note.entry,
        note.final_slot,
        sway,
        note.route_side,
        note.kind,
        if note.top {
            crate::ObjectPosition::Top
        } else {
            crate::ObjectPosition::Bottom
        },
        note.t190,
        &note.geo,
    )
}
