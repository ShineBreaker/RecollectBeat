//! Internal scene projection helpers for playback.
//!
//! This module keeps renderer-facing calculations beside the fixed-step state they consume while
//! leaving the public playback cursor and scene API in `playback.rs`.

use std::collections::BTreeMap;

use rbchart::Kind;
use rbsim::Actor;

use crate::layout::{PLAY_H, PLAY_W};
use crate::playback::FallMode;
use crate::scene::{is_red_chart_side, SceneNote, SliderDir, SliderVertex};

/// Per-note values the renderer needs but the runtime record does not carry directly.
#[derive(Debug, Clone)]
pub(super) struct NoteVisual {
    pub(super) kind: Kind,
    pub(super) top: bool,
    pub(super) vertical: bool,
    pub(super) local: bool,
    pub(super) body_steps: i32,
    pub(super) collection_mask: u32,
    /// One-beat length in logic steps at the head arrival.
    pub(super) beat_steps: f32,
    /// Target pixel x on the judgement line, fixed for the whole flight.
    pub(super) target_x: i32,
    pub(super) fall_mode: FallMode,
    pub(super) synesthesia_tint: Option<[f32; 4]>,
}

impl NoteVisual {
    #[cfg(test)]
    pub(super) fn new(note: &rbsim::RuntimeNote, bpm: f64) -> Result<NoteVisual, String> {
        Self::new_with_mode(note, bpm, FallMode::Arcade, None)
    }

    pub(super) fn new_with_mode(
        note: &rbsim::RuntimeNote,
        bpm: f64,
        fall_mode: FallMode,
        synesthesia_tint: Option<[f32; 4]>,
    ) -> Result<NoteVisual, String> {
        let body_steps = note.body_frames();
        let beat_steps = if bpm.is_finite() && bpm > 0.0 {
            rbsim::runtime::source_entry_steps(note.start_frames, bpm)
        } else {
            0.0
        };
        Ok(NoteVisual {
            kind: note.kind,
            top: note.top,
            vertical: note.is_vertical,
            local: note.is_local(),
            body_steps,
            collection_mask: 0,
            beat_steps,
            target_x: note.target_point()?.0,
            fall_mode,
            synesthesia_tint,
        })
    }
}

/// Full-width Flashlight curtain transition width in logical pixels.
pub(super) const FLASHLIGHT_FEATHER_PX: f32 = 80.0;
/// 60 Hz logic steps for one Flashlight combo-tier glide animation (0.50 s).
const FLASHLIGHT_TRANSITION_STEPS: u32 = 30;
/// Single-play Flashlight reveal line (logical Y, 0..1360): starts high above mid-screen at base
/// combo and glides down to half-screen (`680.0`) as the final state at 200+ combo.
pub(super) const FLASHLIGHT_SINGLE_INITIAL_Y: f32 = 440.0;
pub(super) const FLASHLIGHT_SINGLE_100_Y: f32 = 560.0;
pub(super) const FLASHLIGHT_SINGLE_200_Y: f32 = 680.0;
/// Dual-play Flashlight band boundaries (middle obscured, upper & lower judgement lines visible):
/// starts as a narrower central band and widens to `(480, 880)` as the final state at 200+ combo.
pub(super) const FLASHLIGHT_DUAL_INITIAL_BAND: (f32, f32) = (580.0, 780.0);
pub(super) const FLASHLIGHT_DUAL_100_BAND: (f32, f32) = (530.0, 830.0);
pub(super) const FLASHLIGHT_DUAL_200_BAND: (f32, f32) = (480.0, 880.0);

pub(super) fn flashlight_targets(combo: u32, dual: bool) -> (Option<f32>, f32) {
    if dual {
        let (upper_y, lower_y) = if combo >= 200 {
            FLASHLIGHT_DUAL_200_BAND
        } else if combo >= 100 {
            FLASHLIGHT_DUAL_100_BAND
        } else {
            FLASHLIGHT_DUAL_INITIAL_BAND
        };
        (Some(upper_y), lower_y)
    } else {
        let lower_y = if combo >= 200 {
            FLASHLIGHT_SINGLE_200_Y
        } else if combo >= 100 {
            FLASHLIGHT_SINGLE_100_Y
        } else {
            FLASHLIGHT_SINGLE_INITIAL_Y
        };
        (None, lower_y)
    }
}

fn cubic_ease_out(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Deterministic 60 Hz easing state for the Flashlight curtain across combo-tier transitions
/// (0 / 100 / 200 and combo breaks).
#[derive(Default)]
pub(super) struct FlashlightMotion {
    initialized: bool,
    dual: bool,
    start_lower: f32,
    target_lower: f32,
    curr_lower: f32,
    start_upper: Option<f32>,
    target_upper: Option<f32>,
    curr_upper: Option<f32>,
    elapsed: u32,
}

impl FlashlightMotion {
    pub(super) fn step(&mut self, combo: u32, dual: bool) {
        let (target_upper, target_lower) = flashlight_targets(combo, dual);
        if !self.initialized || self.dual != dual {
            self.initialized = true;
            self.dual = dual;
            self.start_lower = target_lower;
            self.target_lower = target_lower;
            self.curr_lower = target_lower;
            self.start_upper = target_upper;
            self.target_upper = target_upper;
            self.curr_upper = target_upper;
            self.elapsed = FLASHLIGHT_TRANSITION_STEPS;
            return;
        }
        if target_lower != self.target_lower || target_upper != self.target_upper {
            self.start_lower = self.curr_lower;
            self.target_lower = target_lower;
            self.start_upper = self.curr_upper;
            self.target_upper = target_upper;
            self.elapsed = 0;
        }
        if self.elapsed < FLASHLIGHT_TRANSITION_STEPS {
            self.elapsed += 1;
            let eased = cubic_ease_out(self.elapsed as f32 / FLASHLIGHT_TRANSITION_STEPS as f32);
            self.curr_lower = self.start_lower + (self.target_lower - self.start_lower) * eased;
            self.curr_upper = match (self.start_upper, self.target_upper) {
                (Some(start), Some(target)) => Some(start + (target - start) * eased),
                _ => None,
            };
        } else {
            self.curr_lower = self.target_lower;
            self.curr_upper = self.target_upper;
        }
    }

    pub(super) fn sample(&self, combo: u32, dual: bool, step_fraction: f32) -> (Option<f32>, f32) {
        if !self.initialized || self.dual != dual {
            return flashlight_targets(combo, dual);
        }
        if self.elapsed >= FLASHLIGHT_TRANSITION_STEPS {
            return (self.target_upper, self.target_lower);
        }
        let steps = (self.elapsed as f32 + step_fraction.clamp(0.0, 1.0))
            .min(FLASHLIGHT_TRANSITION_STEPS as f32);
        let eased = cubic_ease_out(steps / FLASHLIGHT_TRANSITION_STEPS as f32);
        let lower = self.start_lower + (self.target_lower - self.start_lower) * eased;
        let upper = match (self.start_upper, self.target_upper) {
            (Some(start), Some(target)) => Some(start + (target - start) * eased),
            _ => None,
        };
        (upper, lower)
    }
}

/// Beat-snapped Synesthesia tint for a continuous beat position.
pub(super) fn synesthesia_tint(beat: f32) -> [f32; 4] {
    let fraction = beat.rem_euclid(1.0);
    for (divisor, color) in [
        (1u32, [1.00, 0.82, 0.24, 1.0]),
        (2, [0.98, 0.28, 0.56, 1.0]),
        (3, [0.24, 0.78, 1.00, 1.0]),
        (4, [0.26, 0.90, 0.54, 1.0]),
        (6, [0.72, 0.44, 1.00, 1.0]),
        (8, [0.96, 0.97, 1.00, 1.0]),
    ] {
        let scaled = fraction * divisor as f32;
        if (scaled - scaled.round()).abs() <= 0.08 {
            return color;
        }
    }
    [0.78, 0.80, 0.88, 1.0]
}

/// Type 1 body states in, and. Offsets
/// are stored in whole pixels, independently of the rounded head trajectory.
#[derive(Default)]
struct OrdinaryHold {
    previous_head: (i32, i32),
    previous_velocity: (f32, f32),
    grown: i32,
    window: i32,
    offset: (i32, i32),
}

impl OrdinaryHold {
    fn record(&mut self, actor: &Actor, note: &rbsim::RuntimeNote) {
        let head = (actor.x, actor.y);
        let previous = std::mem::replace(&mut self.previous_head, head);
        let (vx, vy) = std::mem::replace(&mut self.previous_velocity, actor.velocity());
        if actor.waiting || actor.pinned || (self.grown > 0 && self.grown == self.window) {
            return;
        }
        let Some(approach) = actor.approach_segment() else {
            return;
        };
        // moves the reflected head before queuing the growth state.
        // Even a direct TOP route has a bodyless first flight step.
        let start = if note.is_source {
            0
        } else {
            ((approach.t0 + 0.5) as i32).max(1)
        };
        if actor.route_counter() <= start {
            return;
        }
        if self.grown == 0 {
            // converts 380 / route speed to an integer, then limits
            // growth to the hold duration. Even a zero timer runs the first step.
            let speed = approach.vx.hypot(approach.vy);
            if speed == 0.0 {
                return;
            }
            self.window = ((380.0 / f64::from(speed)) as i32)
                .min(note.body_frames())
                .max(1);
        }
        //, run1a note 509: -3.5789473 * 19 rounds to -68 in the
        // cabinet before integer conversion. This displacement is then locked.
        let age = self.grown as f32;
        self.offset = (
            previous.0 - (age * vx) as i32 - head.0,
            previous.1 - (age * vy) as i32 - head.1,
        );
        self.grown += 1;
    }

    fn tail_offset(&self, c0: i32, duration: i32) -> (i32, i32) {
        if c0 >= 0 {
            return self.offset;
        }
        if duration == 0 {
            return (0, 0);
        }
        // initializes the remaining counter on entry, then
        // decrements it before drawing, including on the very first pinned update.
        let fraction = (duration + c0 - 1).max(0) as f32 / duration as f32;
        (
            (self.offset.0 as f32 * fraction) as i32,
            (self.offset.1 as f32 * fraction) as i32,
        )
    }

    /// Scale of the locked tail displacement at the continuous retraction counter.
    ///
    /// Piecewise-linear interpolation of the integer sequence the arcade produces
    /// : the displacement is full while the head pins at `c0 = 0`, drops to
    /// `(duration - 2) / duration` on the first retracting step `c0 = -1` because the
    /// counter decrements before drawing, then loses `1 / duration` per
    /// further step. Within the growth and locked phases the scale stays 1.
    fn tail_scale_continuous(&self, c0: f32, duration: i32) -> f32 {
        if c0 >= 0.0 || duration == 0 {
            return 1.0;
        }
        let duration = duration as f32;
        if c0 > -1.0 {
            1.0 + c0 * (2.0 / duration)
        } else {
            ((duration + c0 - 1.0) / duration).max(0.0)
        }
    }
}

/// saves the rounded head before its first growing step.
struct SwitchBody {
    previous_head: (i32, i32),
    origin: Option<(i32, i32)>,
    marker_since: [Option<i32>; 16],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CoordinateMode {
    Truncate,
    Continuous,
}

impl SwitchBody {
    fn record(&mut self, actor: &Actor, note: &rbsim::RuntimeNote) {
        let previous = std::mem::replace(&mut self.previous_head, (actor.x, actor.y));
        if self.origin.is_some() || actor.waiting {
            return;
        }
        // A source enters growth directly after its waiting beat.
        // tests the last sway time before moving, then queues growth for the next step.
        let start = if note.is_source {
            0
        } else {
            actor.approach_segment().map_or(0, |s| (s.t0 + 0.5) as i32) + 1
        };
        if actor.route_counter() > start {
            self.origin = Some(previous);
        }
    }
}

/// converts each coordinate only after subtracting the full
/// displacement. Rounding the velocity product separately moves some joints by a pixel.
/// With `quantize` the result truncates like the game's float-to-int conversion;
/// interpolation keeps the float point so the chain follows the head smoothly.
fn switch_point(
    head: (f64, f64),
    velocity: (f32, f32),
    steps: f64,
    mode: CoordinateMode,
) -> (f64, f64) {
    let x = head.0 - f64::from(velocity.0) * steps;
    let y = head.1 - f64::from(velocity.1) * steps;
    if mode == CoordinateMode::Truncate {
        (x.trunc(), y.trunc())
    } else {
        (x, y)
    }
}

fn switch_geometry<'a>(
    note: &'a rbsim::RuntimeNote,
    origin: (f64, f64),
    head: (f64, f64),
    velocity: (f32, f32),
    shrink: f64,
    mode: CoordinateMode,
) -> impl Iterator<Item = ((f64, f64), bool, bool)> + 'a {
    let line = note.geo.judge_line(note.route_side);
    let line = f64::from(line);
    // draws the lower playfield. Mirror its inequalities for
    // the upper playable half in dual play and chart preview.
    let ahead = move |y, other| {
        if note.route_side == 1 {
            y > other
        } else {
            y < other
        }
    };

    let mut previous_y = head.1;
    let mut exposed = true;
    note.switch_markers.iter().map(move |marker| {
        let raw = switch_point(
            head,
            velocity,
            (f64::from(marker.offset) - shrink).max(0.0),
            mode,
        );
        exposed &= ahead(previous_y, origin.1);
        previous_y = raw.1;
        let before_line = ahead(line, raw.1);
        let clipped = if !before_line {
            (head.0, line)
        } else if ahead(raw.1, origin.1) {
            raw
        } else {
            origin
        };
        (clipped, exposed, before_line)
    })
}

/// Exact-step switch geometry: integer head, discrete shrink and truncating
/// point conversion, matching the arcade's own 60 Hz evaluation.
fn switch_geometry_stepped<'a>(
    actor: &Actor,
    note: &'a rbsim::RuntimeNote,
    origin: (i32, i32),
) -> impl Iterator<Item = ((f64, f64), bool, bool)> + 'a {
    switch_geometry(
        note,
        (f64::from(origin.0), f64::from(origin.1)),
        (f64::from(actor.x), f64::from(actor.y)),
        actor.velocity(),
        f64::from((-actor.c0).max(0)),
        CoordinateMode::Truncate,
    )
}

/// Fixed-step long-note geometry and stage effects.
#[derive(Default)]
pub(super) struct MotionHistory {
    pub(super) reflec: super::reflec::ReflecPool,
    pub(super) flashlight: FlashlightMotion,
    holds: Vec<Option<OrdinaryHold>>,
    switches: Vec<Option<SwitchBody>>,
    /// Each half and route slot owns a restartable reflection actor.
    pub(super) reflections: BTreeMap<(usize, i32), (i32, usize)>,
    /// Arrival frame of the TOP object counting down at each local ring.
    pub(super) assist_due: [[Option<i32>; 3]; 2],
}

impl MotionHistory {
    pub(super) fn record(
        &mut self,
        frame: i32,
        actors: &[Actor],
        runtime: &rbsim::Runtime,
    ) -> Result<(), String> {
        if self.holds.len() != runtime.len() {
            self.holds.resize_with(runtime.len(), || None);
            self.switches.resize_with(runtime.len(), || None);
        }
        for actor in actors {
            self.reflec.claim(frame, actor);
            let note = runtime.note(actor.note_index);
            if actor.alive && note.top && note.is_local() && actor.c0 >= 0 {
                let column = (note.target_point()?.0 / (rbsim::SCREEN_W / 3)) as usize;
                let due = &mut self.assist_due[note.route_side][column];
                let arrival = frame + actor.c0;
                if due.is_none_or(|old| old <= frame || arrival < old) {
                    *due = Some(arrival);
                }
            }
            if let Some(slot) = actor.wall_reflection_slot(note) {
                self.reflections
                    .insert((note.route_side, slot), (frame, note.index));
            }
            if note.kind == Kind::Long {
                if actor.alive {
                    self.holds[note.index]
                        .get_or_insert_with(OrdinaryHold::default)
                        .record(actor, note);
                } else {
                    self.holds[note.index] = None;
                }
                continue;
            }
            if note.kind != Kind::SwitchLong {
                continue;
            }
            if actor.alive {
                let body = self.switches[note.index].get_or_insert_with(|| SwitchBody {
                    previous_head: actor.entry_point(),
                    origin: None,
                    marker_since: [None; 16],
                });
                body.record(actor, note);
                if let Some(origin) = body.origin {
                    for (since, (_, exposed, before_line)) in body
                        .marker_since
                        .iter_mut()
                        .zip(switch_geometry_stepped(actor, note, origin))
                    {
                        if exposed && before_line {
                            since.get_or_insert(frame);
                        } else {
                            *since = None;
                        }
                    }
                }
            } else {
                self.switches[note.index] = None;
            }
        }
        self.reflec.finish(frame, actors, runtime);
        Ok(())
    }

    pub(super) fn record_flashlight(&mut self, combo: u32, dual: bool) {
        self.flashlight.step(combo, dual);
    }

    pub(super) fn clear(&mut self) {
        self.reflec = Default::default();
        self.flashlight = FlashlightMotion::default();
        for switch in &mut self.switches {
            *switch = None;
        }
        for hold in &mut self.holds {
            *hold = None;
        }
        self.reflections.clear();
        self.assist_due = Default::default();
    }
}

fn empty_scene_note() -> SceneNote {
    SceneNote {
        index: 0,
        kind: 0,
        head_kind: Kind::Tap,
        age: 0,
        collection_head: None,
        collection_points: Vec::new(),
        slide_variant: -1,
        simultaneous_ring: false,
        diagonal_ring: false,
        switch_rings: Vec::new(),
        slider_chain: Vec::new(),
        slider_entry_y: None,
        light_age: None,
        switch_on_age: None,
        switch_off_age: 0,
        isset: 0,
        top: false,
        vertical: false,
        local: false,
        display_alpha: 1.0,
        route_side: 0,
        red: false,
        x: 0.0,
        y: 0.0,
        target_x: -1,
        c0: 0,
        counter: 0,
        waiting: false,
        head_done: false,
        source: -1,
        chain_next: -1,
        gold: false,
        switch_on: false,
        body_steps: 0,
        body_px: 0.0,
        body_visible_px: 0.0,
        tail_pos: None,
        tail_angle: 0.0,
        body_window_steps: 0.0,
        switch_points: Vec::new(),
        switch_chain: Vec::new(),
        switch_marks: Vec::new(),
        switch_point_kept: Vec::new(),
        head_kept: None,
        hold_beat_steps: 0.0,
        body_failed: false,
        body_angle: 0.0,
        visibility_alpha: 1.0,
        hidden_target_y: None,
        tint: None,
    }
}

pub(super) struct SceneNoteInput<'a> {
    pub(super) actor: &'a Actor,
    pub(super) visual: &'a NoteVisual,
    pub(super) note: &'a rbsim::RuntimeNote,
    pub(super) motion: &'a MotionHistory,
    pub(super) frame: i32,
    pub(super) point_events: Option<&'a [(bool, i32)]>,
    pub(super) step_fraction: f32,
    pub(super) opponent_alpha: f32,
    pub(super) mods: rbsim::Mods,
}

pub(super) fn scene_note(input: SceneNoteInput<'_>) -> SceneNote {
    let mut note = empty_scene_note();
    scene_note_into(&mut note, input);
    note
}

pub(super) fn scene_note_into(target: &mut SceneNote, input: SceneNoteInput<'_>) {
    let SceneNoteInput {
        actor,
        visual,
        note,
        motion,
        frame,
        point_events,
        step_fraction,
        opponent_alpha,
        mods,
    } = input;
    target.collection_points.clear();
    target.slider_chain.clear();
    target.slider_entry_y = None;
    target.display_alpha = if visual.local { 1.0 } else { opponent_alpha };
    target.switch_chain.clear();
    target.switch_marks.clear();
    target.switch_points.clear();
    target.switch_rings.clear();
    target.switch_point_kept.clear();
    target.switch_points.extend_from_slice(&note.switch_points);
    // only allocates bodies for playable records. Preview exposes
    // both complete chart parts.
    let playable_art = visual.local || point_events.is_none();
    // Render-only interpolation inside the current logic step. Judgement keeps
    // the stepped integer coordinates; the extrapolation only smooths what a
    // display faster than 60 Hz would otherwise present as a 2/3/3-frame shuffle.
    // Exact step times pass a zero fraction and keep the arcade's rounded pixels.
    let interpolate = step_fraction > 0.0;
    let moving = !actor.waiting && !actor.pinned;
    let target_y = if note.top {
        note.geo.aux_line(note.route_side)
    } else {
        note.geo.judge_line(note.route_side)
    };
    let flight_start = actor.spawn_frame as f32
        + if note.is_source {
            visual.beat_steps
        } else {
            0.0
        };
    let flight_duration =
        (note.arrival() as f32 - flight_start).max(if note.is_source { 1.0 } else { 10.0 });
    let vertical_progress = if note.fly_frames == 0 {
        1.0
    } else if actor.waiting {
        0.0
    } else {
        ((frame as f32 + step_fraction - flight_start) / flight_duration).clamp(0.0, 1.0)
    };
    let vertical_y = note.entry.1 as f32 + (target_y - note.entry.1) as f32 * vertical_progress;
    let (vx, vy) = if visual.fall_mode == FallMode::Vertical {
        (0.0, (target_y - note.entry.1) as f32 / flight_duration)
    } else {
        actor.velocity()
    };
    let (hx, hy) = if visual.fall_mode == FallMode::Vertical {
        (visual.target_x as f32, vertical_y)
    } else if !interpolate {
        (actor.x as f32, actor.y as f32)
    } else if moving {
        // doubles the first moving integration of taps and slides,
        // so the interpolation towards that step anticipates both halves.
        let scale = if actor.double_step_pending() {
            2.0
        } else {
            1.0
        };
        (
            actor.x_f + vx * step_fraction * scale,
            actor.y_f + vy * step_fraction * scale,
        )
    } else {
        (actor.x as f32, actor.y as f32)
    };
    let mut hx = hx;
    let mut hy = hy;
    let mut slider_chain = Vec::new();
    if visual.kind == Kind::Slider {
        let projected = project_slider(
            note,
            actor,
            visual,
            target_y,
            frame,
            step_fraction,
            (hx, hy),
        );
        hx = projected.0;
        hy = projected.1;
        slider_chain = projected.2;
        target.slider_entry_y = Some(note.entry.1 as f32);
    }
    let (visibility_alpha, hidden_target_y) = if mods.invisible {
        (0.0, None)
    } else if mods.hidden {
        match visual.kind {
            Kind::Long => (
                crate::scene::hidden_long_alpha(
                    hy,
                    target_y as f32,
                    note.route_side as u8,
                    actor.waiting,
                    actor.c0,
                    step_fraction,
                    visual.body_steps,
                ),
                None,
            ),
            Kind::SwitchLong | Kind::Slider => (1.0, Some(target_y as f32)),
            _ => (
                crate::scene::hidden_alpha(
                    hy,
                    target_y as f32,
                    note.route_side as u8,
                    actor.waiting,
                ),
                None,
            ),
        }
    } else {
        (1.0, None)
    };
    let mut tail_pos = None;
    let mut tail_angle = 0.0;
    let mut body_visible_px = 0.0;
    let mut body_px = 0.0;
    let mut body_window_steps = 0.0;
    if playable_art && visual.kind == Kind::Long {
        if let Some(body) = motion.holds.get(note.index).and_then(Option::as_ref) {
            body_window_steps = body.window as f32;
            body_px = (body.offset.0 as f32).hypot(body.offset.1 as f32);
            let (dx, dy, tx, ty);
            if interpolate {
                // The growing tail anchors at the growth origin while the head pulls
                // away (run4: the tail sits at the entry y for the whole growth),
                // so it does not drift inside a step. Once the length is locked the
                // tail is rigidly attached to the head. After the pin the continuous
                // retraction scale moves it smoothly towards the head.
                let scale =
                    body.tail_scale_continuous(actor.c0 as f32 - step_fraction, visual.body_steps);
                if visual.fall_mode == FallMode::Vertical {
                    let grown = body.grown.min(body.window) as f32 * scale;
                    dx = 0.0;
                    dy = -vy * grown;
                } else {
                    dx = body.offset.0 as f32 * scale;
                    dy = body.offset.1 as f32 * scale;
                }
                let locked = body.grown > 0 && body.grown == body.window;
                // While the body grows, the tail stays at the growth origin and only the
                // head moves. Interpolating the head must not drag the tail with it, or the
                // tail jumps back one step at every logic boundary (visible as judder).
                // Once the length is locked, the tail is rigidly attached to the head.
                let base = if visual.fall_mode == FallMode::Vertical || (locked && moving) {
                    (hx, hy)
                } else {
                    (actor.x as f32, actor.y as f32)
                };
                tx = base.0 + dx;
                ty = base.1 + dy;
            } else {
                if visual.fall_mode == FallMode::Vertical {
                    dx = 0.0;
                    dy = -vy * body.grown.min(body.window) as f32;
                    tx = hx + dx;
                    ty = hy + dy;
                } else {
                    let (ix, iy) = body.tail_offset(actor.c0, visual.body_steps);
                    dx = ix as f32;
                    dy = iy as f32;
                    tx = (actor.x + ix) as f32;
                    ty = (actor.y + iy) as f32;
                }
            }
            // measures the drawn body from the actual head and tail
            // endpoints. During growth the tail stays at the origin while the
            // interpolated head pulls away, so the visible length must follow
            // that chord rather than the fixed step offset.
            body_visible_px = (hx - tx).hypot(hy - ty);
            // uses the incoming velocity before growth.
            // switches to the integer chord and keeps drawing the cap at zero length.
            let (ax, ay) = if body.grown == 0 {
                (vx, vy)
            } else {
                (-dx, -dy)
            };
            tail_angle = if ax == 0.0 && ay == 0.0 {
                -std::f32::consts::FRAC_PI_2
            } else {
                ax.atan2(ay)
            };
            if body_visible_px > 0.0 {
                tail_pos = Some((tx, ty));
            }
        }
    }
    if playable_art && visual.kind == Kind::SwitchLong {
        let switch_body = motion.switches.get(note.index).and_then(Option::as_ref);
        let origin = switch_body.and_then(|body| body.origin);
        let origin = origin.map(|origin| {
            if visual.fall_mode == FallMode::Vertical {
                (hx as i32, origin.1)
            } else {
                origin
            }
        });
        let display_steps = note.switch_markers.last().map_or(0, |p| p.offset.max(0));
        body_window_steps = display_steps as f32;
        let marker_count = note.switch_markers.len();
        let arrival = note.arrival();
        target.switch_marks.reserve(marker_count);
        target.switch_point_kept.reserve(marker_count);
        let mut points = origin.map(|origin| {
            if interpolate {
                switch_geometry(
                    note,
                    (f64::from(origin.0), f64::from(origin.1)),
                    (f64::from(hx), f64::from(hy)),
                    (vx, vy),
                    f64::from(step_fraction - actor.c0 as f32).max(0.0),
                    CoordinateMode::Continuous,
                )
            } else {
                switch_geometry(
                    note,
                    (f64::from(origin.0), f64::from(origin.1)),
                    (f64::from(actor.x), f64::from(actor.y)),
                    (vx, vy),
                    f64::from((-actor.c0).max(0)),
                    CoordinateMode::Truncate,
                )
            }
        });
        if points.is_some() {
            target.switch_chain.reserve(marker_count);
            target.switch_rings.reserve(marker_count);
            target.collection_points.reserve(marker_count);
        }
        for (index, marker) in note.switch_markers.iter().enumerate() {
            if let Some((position, exposed, before_line)) = points.as_mut().and_then(Iterator::next)
            {
                let position = (position.0 as f32, position.1 as f32);
                target.switch_chain.push(position);
                target
                    .switch_marks
                    .push((exposed && before_line).then_some(position));
                if visual.collection_mask & (2 << index) != 0 {
                    if let Some(start) =
                        switch_body.and_then(|body| body.marker_since.get(index).copied().flatten())
                    {
                        target.collection_points.push((position, frame - start));
                    }
                }
                // draws flagged rings even when several unrevealed
                // points coincide at the origin. A closing semicircle has no ring.
                let tail_cap = index + 1 == note.switch_markers.len() && index.is_multiple_of(2);
                if before_line && !tail_cap && marker.flags & 1 != 0 {
                    target.switch_rings.push(crate::scene::SwitchRing {
                        position,
                        diagonal: marker.flags & 2 != 0,
                    });
                }
            } else {
                target.switch_marks.push(None);
            }
            // Game mode knows the real outcomes from the judgement log; without a log
            // (preview) the schedule is perfect, so a point counts as kept the moment its
            // crossing time has passed.
            let kept = match point_events {
                Some(events) => events.get(index).map(|&(kept, _)| kept),
                None if frame >= arrival + note.switch_points[index] => Some(true),
                None => None,
            };
            target.switch_point_kept.push(kept);
        }
        if let Some(&(tx, ty)) = target.switch_chain.last() {
            body_visible_px = (hx - tx).hypot(hy - ty);
            let full = switch_point(
                (f64::from(hx), f64::from(hy)),
                (vx, vy),
                f64::from(display_steps),
                if interpolate {
                    CoordinateMode::Continuous
                } else {
                    CoordinateMode::Truncate
                },
            );
            body_px = (f64::from(hx) - full.0).hypot(f64::from(hy) - full.1) as f32;
            tail_pos = (body_visible_px > 0.0).then_some((tx, ty));
        }
    }
    // The head tri-state: game mode reads the actor's real judgement, preview falls back to
    // the same perfect-schedule approximation as the points.
    let head_kept = if visual.kind != Kind::SwitchLong {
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
    // gives rival long/slide heads the regular or TOP orb.
    // A non-TOP rival switch keeps its switch artwork without a body.
    // Non-playable rival sliders still draw their full track; ordinary rival holds/slides
    // keep orb heads.
    let head_kind = if !playable_art
        && visual.kind != Kind::Slider
        && (visual.top || visual.kind != Kind::SwitchLong)
    {
        Kind::Tap
    } else {
        visual.kind
    };
    // hands the preceding point's flag to the pinned head.
    // The head keeps playing through consecutive marked points.
    let mut head_since = (visual.collection_mask & 1 != 0).then_some(actor.spawn_frame);
    if visual.collection_mask != 0 {
        let point_count = note.switch_points.len().max(note.slider_points.len());
        for (i, &(_, at)) in point_events.unwrap_or_default().iter().take(16).enumerate() {
            if point_count > 0 && i + 1 == point_count {
                break;
            }
            if visual.collection_mask & (2 << i) == 0 {
                head_since = None;
            } else {
                head_since.get_or_insert(at);
            }
        }
    }
    let switch_on_frame = if point_events.is_none() && note.is_switch_long() && actor.c0 <= 0 {
        let last_point = note
            .switch_points
            .iter()
            .copied()
            .filter(|&p| p <= -actor.c0)
            .max();
        Some(note.arrival() + last_point.unwrap_or(0))
    } else {
        actor.long.switch_light_frame
    };
    target.collection_head = head_since.map(|at| frame - at);
    target.index = actor.note_index as u32;
    target.kind = visual.kind.code();
    target.head_kind = head_kind;
    target.age = frame - actor.spawn_frame;
    target.slide_variant = note.t190;
    target.simultaneous_ring = !note.kind.is_slide()
        && (!note.is_slider() || !actor.pinned)
        && note.magic & 1 != 0
        && !(note.is_switch_long() && head_kept.is_some());
    target.diagonal_ring = note.magic & 2 != 0;
    target.light_age = if visual.kind == Kind::SwitchLong {
        switch_on_frame.filter(|&on| actor.long.switch_off_frame.is_none_or(|off| on > off))
    } else if playable_art || visual.kind == Kind::Slider {
        actor.long.contact_frame
    } else {
        None
    }
    .map(|start| frame - start);
    target.switch_on_age = switch_on_frame.map(|on| frame - on);
    target.switch_off_age = frame - actor.long.switch_off_frame.unwrap_or(actor.spawn_frame);
    target.isset = note.isset;
    target.top = visual.top;
    target.vertical = visual.vertical;
    target.local = visual.local;
    target.route_side = note.route_side as u8;
    target.red = is_red_chart_side(note.side);
    target.x = hx;
    target.y = hy;
    target.target_x = visual.target_x;
    target.c0 = actor.c0;
    target.counter = actor.route_counter();
    target.waiting = actor.waiting;
    target.head_done = actor.head_done;
    target.source = note.source;
    target.chain_next = if note.is_chained() {
        note.chain_next
    } else {
        -1
    };
    // / selects this head independently for each record.
    target.gold = visual.kind == Kind::Tap && !visual.top && !note.reflect_notes.is_empty();
    // advances the head artwork on a judged transition, including a
    // missed transition. Preview has no judgement stream and uses each due step.
    target.switch_on = point_events.map_or_else(
        || note.switch_segment_on((-actor.c0).max(0)),
        |events| events.len().is_multiple_of(2),
    );
    target.body_steps = visual.body_steps;
    target.body_px = body_px;
    target.body_visible_px = body_visible_px;
    target.tail_pos = tail_pos;
    target.tail_angle = tail_angle;
    target.body_window_steps = body_window_steps;
    target.head_kept = head_kept;
    target.hold_beat_steps = visual.beat_steps;
    target.body_failed = actor.long.head_missed || actor.long.body_missed;
    target.visibility_alpha = visibility_alpha;
    target.hidden_target_y = hidden_target_y;
    target.slider_chain = slider_chain;
    target.tint = visual.synesthesia_tint;
    // fixes normal/gold/slide sprites to their participant's
    // orientation. TOP and long heads use the live velocity.
    target.body_angle = if visual.top || matches!(head_kind, Kind::Long | Kind::SwitchLong) {
        vx.atan2(vy)
    } else if visual.local {
        0.0
    } else {
        std::f32::consts::PI
    };
}

/// Project a type-2 slider's control polyline continuously at `frame + step_fraction`.
///
/// Returns `(head_x, head_y, chain)`. Nodes with `visible == true` draw arrow/end-cap sprites;
/// a `visible == false` tail node is an entry-line clip intersection where the body segment stops.
fn project_slider(
    note: &rbsim::RuntimeNote,
    actor: &Actor,
    visual: &NoteVisual,
    target_y: i32,
    frame: i32,
    step_fraction: f32,
    head: (f32, f32),
) -> (f32, f32, Vec<SliderVertex>) {
    let (head_x, head_y) = head;
    fn dir_for_dx(dx: f32) -> SliderDir {
        if dx > 1.0 {
            SliderDir::Right
        } else if dx < -1.0 {
            SliderDir::Left
        } else {
            SliderDir::Up
        }
    }

    let entry_y = note.entry.1 as f32;
    let line_y = target_y as f32;
    let t0 = note.arrival() as f32;
    let now = frame as f32 + step_fraction.clamp(0.0, 1.0);
    let dur_0 = (t0 - (actor.spawn_frame as f32 + visual.beat_steps)).max(1.0);
    let vy = (line_y - entry_y) / dur_0;

    let mut xs = Vec::with_capacity(note.slider_points.len() + 1);
    let mut ts = Vec::with_capacity(note.slider_points.len() + 1);
    xs.push(visual.target_x as f32);
    ts.push(t0);
    for sp in &note.slider_points {
        let Ok(x) = note.slider_point_x(sp.slot) else {
            continue;
        };
        xs.push(x as f32);
        ts.push(t0 + sp.offset as f32);
    }

    if actor.waiting {
        let first_dir = xs
            .get(1)
            .map_or(SliderDir::Up, |&x1| dir_for_dx(x1 - xs[0]));
        return (
            head_x,
            head_y,
            vec![SliderVertex {
                x: head_x,
                y: head_y,
                dir: Some(first_dir),
                visible: true,
            }],
        );
    }

    let t_end = ts[ts.len() - 1];
    if xs.len() < 2 || now >= t_end {
        let x_end = *xs.last().unwrap_or(&(xs[0]));
        return (
            x_end,
            line_y,
            vec![SliderVertex {
                x: x_end,
                y: line_y,
                dir: None,
                visible: true,
            }],
        );
    }

    // Build unclipped points from the active head to the final point on the approach plane.
    let raw: Vec<(f32, f32)> = if now < t0 {
        (0..xs.len())
            .map(|k| (xs[k], line_y - vy * (ts[k] - now)))
            .collect()
    } else {
        let m = ts
            .partition_point(|&t| t <= now)
            .saturating_sub(1)
            .min(xs.len() - 2);
        let span = (ts[m + 1] - ts[m]).max(1e-4);
        let u = ((now - ts[m]) / span).clamp(0.0, 1.0);
        let curr_x = xs[m] + (xs[m + 1] - xs[m]) * u;
        let mut pts = Vec::with_capacity(xs.len() - m);
        pts.push((curr_x, line_y));
        for k in (m + 1)..xs.len() {
            pts.push((xs[k], line_y - vy * (ts[k] - now)));
        }
        pts
    };

    // Clip the polyline at the source entry line: unreached tail points above the entry
    // line have not spawned on the playfield yet.
    let downward = line_y >= entry_y;
    let entered = |y: f32| {
        if downward {
            y >= entry_y - 0.5
        } else {
            y <= entry_y + 0.5
        }
    };
    let mut nodes: Vec<(f32, f32, Option<f32>)> = Vec::new();
    let mut end_clipped = false;
    for (i, &(x, y)) in raw.iter().enumerate() {
        if !entered(y) {
            if i > 0 {
                let (px, py) = raw[i - 1];
                let dy = y - py;
                let t = if dy.abs() < 1e-6 {
                    0.0
                } else {
                    ((entry_y - py) / dy).clamp(0.0, 1.0)
                };
                nodes.push((px + (x - px) * t, entry_y, None));
                end_clipped = true;
            }
            break;
        }
        nodes.push((x, y, raw.get(i + 1).map(|p| p.0)));
    }

    if nodes.is_empty() {
        return (
            raw[0].0,
            raw[0].1,
            vec![SliderVertex {
                x: raw[0].0,
                y: raw[0].1,
                dir: None,
                visible: true,
            }],
        );
    }

    let last = nodes.len() - 1;
    let chain = nodes
        .into_iter()
        .enumerate()
        .map(|(k, (x, y, next_x))| {
            if end_clipped && k == last {
                SliderVertex {
                    x,
                    y,
                    dir: None,
                    visible: false,
                }
            } else if k == last {
                SliderVertex {
                    x,
                    y,
                    dir: None,
                    visible: true,
                }
            } else {
                SliderVertex {
                    x,
                    y,
                    dir: Some(dir_for_dx(next_x.unwrap_or(x) - x)),
                    visible: true,
                }
            }
        })
        .collect();
    (raw[0].0, raw[0].1, chain)
}

pub(super) fn preview_finished(actor: &Actor, note: &rbsim::RuntimeNote) -> bool {
    let linger = note.body_frames();
    if linger > 0 {
        return actor.c0 < -(linger + 6);
    }
    let total = actor.segments().last().map_or(0.0, |segment| segment.t1);
    actor.route_counter() as f32 > total + 2.0
}

pub(super) fn preview_visible(actor: &Actor, note: &rbsim::RuntimeNote) -> bool {
    if note.body_frames() > 0 {
        return true;
    }
    // The margin grows with the HI-SPEED factor: entries/exits beyond the arcade runway can
    // still be in flight while the geometry recedes the opponent half.
    let extra_runway = note.geo.runway_length() - f64::from(rbsim::geometry::RUNWAY_LENGTH);
    let margin = 300 + extra_runway.ceil() as i32;
    let playfield_w = PLAY_W as i32;
    let playfield_h = PLAY_H as i32;
    (-margin..=playfield_w + margin).contains(&actor.x)
        && (-margin..=playfield_h + margin).contains(&actor.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::{Mode, Options, Playback};
    use crate::scene::{hidden_alpha, SliderDir};
    use crate::time_at_frame;
    use rbchart::{Chart, Kind, Note, SoPoint};

    #[test]
    fn pinned_tail_matches_the_run1a_short_hold() {
        //, note 497. Multiplying the remaining fraction in f64 would
        // move the tail one pixel on each of these sampled steps.
        let hold = OrdinaryHold {
            offset: (-43, -80),
            ..Default::default()
        };
        for (c0, expected) in [(-1, (-38, -72)), (-6, (-27, -52)), (-12, (-15, -28))] {
            assert_eq!(hold.tail_offset(c0, 20), expected);
        }
    }

    fn make_chart(format_type: u32, notes: Vec<Note>, sopoints: Vec<SoPoint>) -> Chart {
        let generated = notes.iter().filter(|n| n.is_source()).count() as u32;
        Chart {
            header: rbchart::HEADER_MAGIC,
            format_type,
            startbpm: 120.0,
            length: 120_000,
            numnotes: notes.len() as u32,
            numbpmchanges: 0,
            numgeneratednotes: generated,
            numsopoints: sopoints.len() as u32,
            notes,
            bpmchanges: Vec::new(),
            sopoints,
        }
    }

    fn make_note(kind: Kind, position: i16) -> Note {
        Note {
            starttime: 2_000,
            flytime: 1_000,
            id: 0,
            source: -1,
            numreflectnotes: 0,
            reflectnotes: Vec::new(),
            numalsoreflectednotes: 0,
            side: 1,
            istop: 0,
            kind: kind as u8,
            lolength: if kind == Kind::Long { 500 } else { 0 },
            position,
            isset: 0,
            magicnumber: 0,
            param36: 0,
            chainlastid: -1,
            chainnextid: -1,
            chainid: 0,
            chaindeltatime: 0,
        }
    }

    fn so(id: u16, lane: u16, arrival_ms: i32) -> SoPoint {
        SoPoint {
            noteid: 0,
            id,
            flags: lane,
            starttime: arrival_ms - 300,
            flytime: 300,
        }
    }

    // Offsets after the head arrival are +300ms (+18 steps), +600ms (+36), +900ms (+54).
    // Lanes alternate 0 -> 6 -> 0 -> 6 so segment dx signs alternate and the last segment is Up.
    fn slider_chart(side: u8) -> Chart {
        let mut note = make_note(Kind::Slider, 0);
        note.side = side;
        note.magicnumber = 0x11; // source object (waits one beat at the entry point)
        make_chart(
            14,
            vec![note],
            vec![so(1, 6, 3_300), so(2, 0, 3_600), so(3, 0, 3_900)],
        )
    }

    fn slider_playback(chart: Chart, mode: Mode, player_side: u8, mods: rbsim::Mods) -> Playback {
        Playback::new(
            chart,
            Options {
                mode,
                player_side,
                show_opponent: true,
                mods,
                ..Options::default()
            },
        )
        .unwrap()
    }

    fn sample_slider(
        mode: Mode,
        player_side: u8,
        note_side: u8,
        mods: rbsim::Mods,
        frame: i32,
        fraction: f64,
    ) -> (Playback, crate::scene::SceneNote) {
        let mut playback = slider_playback(slider_chart(note_side), mode, player_side, mods);
        playback
            .advance_to(time_at_frame(frame) + fraction / 60.0)
            .unwrap();
        let scene_note = playback
            .scene()
            .notes
            .into_iter()
            .find(|n| n.index == 0)
            .expect("slider is visible at sampled frame");
        (playback, scene_note)
    }

    fn slider_xs(note: &rbsim::RuntimeNote) -> Vec<f32> {
        std::iter::once(note.target_point().unwrap().0 as f32)
            .chain(
                note.slider_points
                    .iter()
                    .map(|sp| note.slider_point_x(sp.slot).unwrap() as f32),
            )
            .collect()
    }

    fn dir_for_dx(dx: f32) -> SliderDir {
        if dx > 1.0 {
            SliderDir::Right
        } else if dx < -1.0 {
            SliderDir::Left
        } else {
            SliderDir::Up
        }
    }

    #[test]
    fn vertical_flag_follows_note_origin_not_fall_mode() {
        let mut vo_tap = make_note(Kind::Tap, 2);
        vo_tap.magicnumber = 0;
        let mut long_note = make_note(Kind::Long, 3);
        long_note.id = 1;
        let mut random_v13 = make_note(Kind::Tap, -1);
        random_v13.id = 2;
        let mut multi_tap = make_note(Kind::Tap, 4);
        multi_tap.id = 3;
        multi_tap.isset = 2;
        let notes = vec![vo_tap, long_note, random_v13, multi_tap];
        for fall_mode in [FallMode::Arcade, FallMode::Vertical] {
            let mut playback = Playback::new(
                make_chart(14, notes.clone(), Vec::new()),
                Options {
                    mode: Mode::Preview,
                    fall_mode,
                    ..Options::default()
                },
            )
            .unwrap();
            playback.advance_to(time_at_frame(135)).unwrap();
            let scene = playback.scene();
            assert_eq!(scene.notes.len(), 4);
            for visible in &scene.notes {
                let runtime_note = playback.runtime().note(visible.index as usize);
                assert_eq!(
                    visible.vertical, runtime_note.is_vertical,
                    "fall_mode {fall_mode:?} must not alter VO origin"
                );
                assert!(!visible.vertical || !visible.top);
            }
            assert!(scene.notes.iter().any(|n| n.vertical));
        }
        let mut v11 = Playback::new(
            make_chart(11, vec![make_note(Kind::Tap, 0)], Vec::new()),
            Options {
                mode: Mode::Preview,
                fall_mode: FallMode::Vertical,
                ..Options::default()
            },
        )
        .unwrap();
        v11.advance_to(time_at_frame(135)).unwrap();
        assert!(v11.scene().notes.iter().all(|n| !n.vertical));

        let mut slider = slider_playback(slider_chart(1), Mode::Preview, 1, rbsim::Mods::default());
        slider.advance_to(time_at_frame(165)).unwrap();
        let value = serde_json::to_value(&slider.scene().notes[0]).unwrap();
        assert!(value.get("slider_chain").is_none());
        assert!(value.get("vertical").is_none());

        let vo_chart = make_chart(14, vec![make_note(Kind::Tap, 2)], Vec::new());
        let mut vo_playback = Playback::new(
            vo_chart,
            Options {
                mode: Mode::Preview,
                fall_mode: FallMode::Arcade,
                ..Options::default()
            },
        )
        .unwrap();
        vo_playback.advance_to(time_at_frame(135)).unwrap();
        let vo_note = &vo_playback.scene().notes[0];
        assert!(vo_note.vertical && !vo_note.is_slider());
        assert_eq!(vo_note.head_kind, Kind::Tap);
        let vo_json = serde_json::to_value(vo_note).unwrap();
        assert_eq!(vo_json.get("vertical"), Some(&serde_json::json!(true)));
    }

    #[test]
    fn slider_polyline_tracks_waiting_flight_slide_and_end() {
        let (probe, waiting) = sample_slider(Mode::Preview, 1, 1, rbsim::Mods::default(), 122, 0.0);
        let runtime_note = probe.runtime().note(0);
        let t0 = runtime_note.arrival();
        let line_y = runtime_note.geo.judge_line(runtime_note.route_side) as f32;
        let entry_y = runtime_note.entry.1 as f32;
        let xs = slider_xs(runtime_note);
        assert!((xs[1] - xs[0]).abs() > 1.0);
        assert!((xs[2] - xs[3]).abs() < 1e-3);

        assert!(waiting.is_slider());
        assert_eq!(waiting.head_kind, Kind::Slider);
        assert!(waiting.waiting);
        assert_eq!(waiting.slider_entry_y, Some(entry_y));
        assert_eq!(waiting.slider_chain.len(), 1);
        assert!(waiting.slider_chain[0].visible);
        assert_eq!(waiting.slider_chain[0].dir, Some(dir_for_dx(xs[1] - xs[0])));
        assert_eq!(waiting.slider_chain[0].x, waiting.x);
        assert_eq!(waiting.slider_chain[0].y, waiting.y);

        // Flight: tail points that have not crossed the entry line are clipped at entry_y.
        let mut saw_clipped = false;
        for frame in 150..t0 {
            let (_, n) = sample_slider(Mode::Preview, 1, 1, rbsim::Mods::default(), frame, 0.0);
            assert_eq!(n.x, n.slider_chain[0].x);
            assert_eq!(n.y, n.slider_chain[0].y);
            let chain = &n.slider_chain;
            if chain.last().is_some_and(|v| !v.visible) {
                saw_clipped = true;
                assert_eq!(chain.last().unwrap().dir, None);
                assert!((chain.last().unwrap().y - entry_y).abs() < 0.01);
                assert!(chain[..chain.len() - 1]
                    .iter()
                    .all(|v| v.visible && v.dir.is_some()));
                // The clipped tail point sits on the entry line and fades to zero, while the
                // same track reaches full opacity before its judgement line.
                assert_eq!(n.slider_entry_alpha(entry_y), 0.0);
                assert_eq!(n.slider_entry_alpha(line_y), 1.0);
            }
            assert!(chain.iter().all(|v| v.y >= entry_y - 0.5));
        }
        assert!(saw_clipped, "flight chain clips tail above the entry line");

        // Segment directions along the approach plane, with exact dx sign convention.
        for (offset, next_dx) in [(9, xs[1] - xs[0]), (27, xs[2] - xs[1]), (45, xs[3] - xs[2])] {
            let (_, n) = sample_slider(
                Mode::Preview,
                1,
                1,
                rbsim::Mods::default(),
                t0 + offset,
                0.0,
            );
            assert_eq!(n.slider_chain[0].dir, Some(dir_for_dx(next_dx)));
            assert_eq!(n.y, line_y);
            assert_eq!(n.slider_chain[0].y, line_y);
            assert_eq!(n.x, n.slider_chain[0].x);
            let last = n.slider_chain.last().unwrap();
            if last.visible {
                assert_eq!(last.dir, None);
            } else {
                assert!((last.y - entry_y).abs() < 0.01);
            }
        }
        let (_, seg1) = sample_slider(Mode::Preview, 1, 1, rbsim::Mods::default(), t0 + 27, 0.0);
        assert!(seg1.slider_chain.last().unwrap().visible);
        assert_eq!(seg1.slider_chain.last().unwrap().dir, None);

        // Exact midpoint of segment 1 (offset 18..36 steps): head x interpolates linearly.
        let (_, mid) = sample_slider(Mode::Preview, 1, 1, rbsim::Mods::default(), t0 + 27, 0.0);
        assert!((mid.x - (xs[1] + xs[2]) * 0.5).abs() < 0.01);

        // Sub-step display interpolation advances the polyline head continuously.
        let (_, frac) = sample_slider(Mode::Preview, 1, 1, rbsim::Mods::default(), t0 + 27, 0.25);
        let expected_u = (27.25 - 18.0) / 18.0;
        let expected_x = xs[1] + (xs[2] - xs[1]) * expected_u;
        assert!((frac.slider_chain[0].x - expected_x).abs() < 0.05);
        assert!((frac.slider_chain[0].x - mid.x).abs() > 0.01);

        // At or past the last control point time, the track degenerates to a single end node.
        let (_, done) = sample_slider(Mode::Preview, 1, 1, rbsim::Mods::default(), t0 + 54, 0.0);
        assert_eq!(done.slider_chain.len(), 1);
        assert_eq!(done.slider_chain[0].dir, None);
        assert!(done.slider_chain[0].visible);
        assert!((done.slider_chain[0].x - xs[3]).abs() < 0.01);
        assert!((done.slider_chain[0].y - line_y).abs() < 0.01);
    }

    #[test]
    fn opponent_slider_draws_full_track_and_mirrors_entry_clip() {
        // Game mode: rival note (side 0, player_side 1) is non-playable art yet keeps its track.
        let (playback, n) = sample_slider(Mode::Game, 1, 0, rbsim::Mods::default(), 156, 0.0);
        let rt = playback.runtime().note(0);
        assert!(!n.local);
        assert_eq!(n.route_side, 0);
        assert_eq!(n.head_kind, Kind::Slider);
        assert!((n.display_alpha - 1.0).abs() < 1e-4);
        assert!(!n.slider_chain.is_empty());
        let line_y = rt.geo.judge_line(rt.route_side) as f32;
        let entry_y = rt.entry.1 as f32;
        assert!(line_y < entry_y, "upper line sits above its entry line");

        let mut found_upper_clip = false;
        for f in 152..178 {
            let (_, sampled) = sample_slider(Mode::Preview, 1, 0, rbsim::Mods::default(), f, 0.0);
            assert_eq!(sampled.slider_entry_y, Some(entry_y));
            assert_eq!(sampled.slider_entry_alpha(entry_y), 0.0);
            assert_eq!(sampled.slider_entry_alpha(line_y), 1.0);
            assert!(sampled.slider_chain.iter().all(|v| {
                if line_y >= entry_y {
                    v.y >= entry_y - 0.5
                } else {
                    v.y <= entry_y + 0.5
                }
            }));
            if sampled.slider_chain.last().is_some_and(|v| !v.visible) {
                found_upper_clip = true;
                assert!((sampled.slider_chain.last().unwrap().y - entry_y).abs() < 0.01);
            }
        }
        assert!(found_upper_clip);
    }

    #[test]
    fn slider_light_age_ring_contact_and_mods() {
        // AutoPlay produces Hit and PointKeep judgements and never opens a hold loop.
        let mut playback = slider_playback(slider_chart(1), Mode::Auto, 1, rbsim::Mods::default());
        playback.advance_to(time_at_frame(230)).unwrap();
        assert!(playback
            .judgement_events()
            .iter()
            .any(|e| e.kind == rbsim::EventKind::Hit));
        assert!(playback
            .judgement_events()
            .iter()
            .any(|e| e.kind == rbsim::EventKind::PointKeep));
        assert!(playback.held_longs().next().is_none());
        let auto_scene = playback.scene();
        let auto_note = auto_scene.notes.iter().find(|n| n.index == 0).unwrap();
        assert_eq!(auto_note.light_age, None);
        assert!(
            !auto_note.simultaneous_ring,
            "pinned slider hides simultaneous ring"
        );

        // Direct projection with a live local contact exercises light_age and ring state.
        let (probe, _) = sample_slider(Mode::Preview, 1, 1, rbsim::Mods::default(), 150, 0.0);
        let rt_note = probe.runtime().note(0);
        let visual = NoteVisual::new(rt_note, 120.0).unwrap();
        let mut actor = Actor::spawn(rt_note, rt_note.start_frames).unwrap();
        actor.waiting = false;
        actor.pinned = true;
        actor.x = rt_note.target_point().unwrap().0;
        actor.y = rt_note.geo.judge_line(rt_note.route_side);
        actor.long.contact_frame = Some(190);
        let motion = MotionHistory::default();
        let base_input = SceneNoteInput {
            actor: &actor,
            visual: &visual,
            note: rt_note,
            motion: &motion,
            frame: 195,
            point_events: Some(&[][..]),
            step_fraction: 0.0,
            opponent_alpha: 0.6,
            mods: rbsim::Mods::default(),
        };
        let local_note = scene_note(base_input);
        assert_eq!(local_note.light_age, Some(5));
        assert!(!local_note.simultaneous_ring);
        assert!(!local_note.slider_chain.is_empty());

        actor.pinned = false;
        actor.long.contact_frame = None;
        let unpinned = scene_note(SceneNoteInput {
            actor: &actor,
            visual: &visual,
            note: rt_note,
            motion: &motion,
            frame: 195,
            point_events: Some(&[][..]),
            step_fraction: 0.0,
            opponent_alpha: 0.6,
            mods: rbsim::Mods::default(),
        });
        assert!(unpinned.simultaneous_ring);
        assert_eq!(unpinned.light_age, None);

        let hidden = rbsim::Mods {
            hidden: true,
            ..Default::default()
        };
        let (_, h) = sample_slider(Mode::Preview, 1, 1, hidden, 150, 0.0);
        assert_eq!(h.visibility_alpha, 1.0);
        let target_y = h.hidden_target_y.expect("slider uses spatial hidden");
        assert_eq!(
            h.spatial_visibility_at(target_y),
            hidden_alpha(target_y, target_y, h.route_side, false)
        );

        let invisible = rbsim::Mods {
            invisible: true,
            ..Default::default()
        };
        let (_, inv) = sample_slider(Mode::Preview, 1, 1, invisible, 150, 0.0);
        assert_eq!(inv.visibility_alpha, 0.0);
    }
}
