//! Internal scene projection helpers for playback.
//!
//! This module keeps renderer-facing calculations beside the fixed-step state they consume while
//! leaving the public playback cursor and scene API in `playback.rs`.

use std::collections::{BTreeMap, HashMap};

use rbchart::Kind;
use rbsim::Actor;

use crate::layout::{PLAY_H, PLAY_W};
use crate::scene::{is_red_chart_side, SceneNote};

/// Per-note values the renderer needs but the runtime record does not carry directly.
#[derive(Debug, Clone)]
pub(super) struct NoteVisual {
    pub(super) kind: Kind,
    pub(super) top: bool,
    pub(super) local: bool,
    pub(super) body_steps: i32,
    pub(super) collection_mask: u32,
    /// One-beat length in logic steps at the head arrival.
    pub(super) beat_steps: f32,
}

impl NoteVisual {
    pub(super) fn new(note: &rbsim::RuntimeNote, bpm: f64) -> NoteVisual {
        let body_steps = note.body_frames();
        let beat_steps = if bpm.is_finite() && bpm > 0.0 {
            rbsim::runtime::source_entry_steps(note.start_frames, bpm)
        } else {
            0.0
        };
        NoteVisual {
            kind: note.kind,
            top: note.top,
            local: note.is_local(),
            body_steps,
            collection_mask: 0,
            beat_steps,
        }
    }
}

/// Type 1 body states in 0x1015a5e0, 0x1015a540 and 0x10159b30. Offsets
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
        // 0x1015b250 moves the reflected head before queuing the growth state.
        // Even a direct TOP route has a bodyless first flight step (K106).
        let start = if note.is_source {
            0
        } else {
            ((approach.t0 + 0.5) as i32).max(1)
        };
        if actor.route_counter() <= start {
            return;
        }
        if self.grown == 0 {
            // 0x1015a619 converts 380 / route speed to an integer, then limits
            // growth to the hold duration. Even a zero timer runs the first step.
            let speed = approach.vx.hypot(approach.vy);
            if speed == 0.0 {
                return;
            }
            self.window = ((380.0 / f64::from(speed)) as i32)
                .min(note.body_frames())
                .max(1);
        }
        // K106, run1a note 509: -3.5789473 * 19 rounds to -68 in the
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
        // 0x10159b3f initializes the remaining counter on entry, then 0x10159b51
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
    /// (K106): the displacement is full while the head pins at `c0 = 0`, drops to
    /// `(duration - 2) / duration` on the first retracting step `c0 = -1` because the
    /// counter decrements before drawing (0x10159b51), then loses `1 / duration` per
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

/// 0x1015a470 saves the rounded head before its first growing step.
struct SwitchBody {
    previous_head: (i32, i32),
    origin: Option<(i32, i32)>,
    marker_since: [Option<i32>; 16],
}

impl SwitchBody {
    fn record(&mut self, actor: &Actor, note: &rbsim::RuntimeNote) {
        let previous = std::mem::replace(&mut self.previous_head, (actor.x, actor.y));
        if self.origin.is_some() || actor.waiting {
            return;
        }
        // A source enters growth directly after its waiting beat. 0x1015b0d0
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

/// 0x10157250 converts each coordinate only after subtracting the full
/// displacement. Rounding the velocity product separately moves some joints by a pixel.
/// With `quantize` the result truncates like the game's float-to-int conversion;
/// interpolation keeps the float point so the chain follows the head smoothly.
fn switch_point(head: (f64, f64), velocity: (f32, f32), steps: f64, quantize: bool) -> (f64, f64) {
    let x = head.0 - f64::from(velocity.0) * steps;
    let y = head.1 - f64::from(velocity.1) * steps;
    if quantize {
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
    quantize: bool,
) -> impl Iterator<Item = ((f64, f64), bool, bool)> + 'a {
    let line = note.geo.judge_line(note.route_side);
    let line = f64::from(line);
    // 0x10156d40 draws the lower playfield. Mirror its inequalities for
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
            quantize,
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
        true,
    )
}

/// Fixed-step long-note geometry and stage effects.
#[derive(Default)]
pub(super) struct MotionHistory {
    pub(super) reflec: super::reflec::ReflecPool,
    holds: HashMap<usize, OrdinaryHold>,
    switches: HashMap<usize, SwitchBody>,
    /// Each half and route slot owns a restartable reflection actor (0x10153980).
    pub(super) reflections: BTreeMap<(usize, i32), (i32, usize)>,
    /// Arrival frame of the TOP object counting down at each local ring (0x1014f860).
    pub(super) assist_due: [[Option<i32>; 3]; 2],
}

impl MotionHistory {
    pub(super) fn record(&mut self, frame: i32, actors: &[Actor], runtime: &rbsim::Runtime) {
        self.reflec.record(frame, actors, runtime);
        for actor in actors {
            let note = runtime.note(actor.note_index);
            if actor.alive && note.top && note.is_local() && actor.c0 >= 0 {
                let column = (note.target_point().0 / (rbsim::SCREEN_W / 3)) as usize;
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
                    self.holds
                        .entry(note.index)
                        .or_default()
                        .record(actor, note);
                } else {
                    self.holds.remove(&note.index);
                }
                continue;
            }
            if note.kind != Kind::SwitchLong {
                continue;
            }
            if actor.alive {
                let body = self
                    .switches
                    .entry(note.index)
                    .or_insert_with(|| SwitchBody {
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
                self.switches.remove(&note.index);
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.reflec = Default::default();
        self.switches.clear();
        self.holds.clear();
        self.reflections.clear();
        self.assist_due = Default::default();
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn scene_note(
    actor: &Actor,
    visual: &NoteVisual,
    note: &rbsim::RuntimeNote,
    motion: &MotionHistory,
    frame: i32,
    point_events: Option<&[(bool, i32)]>,
    step_fraction: f32,
    judge_rect: Option<[i32; 4]>,
) -> SceneNote {
    // 0x10158f20 only allocates bodies for playable records. Preview exposes
    // both complete chart parts.
    let playable_art = visual.local || point_events.is_none();
    // Render-only interpolation inside the current logic step. Judgement keeps
    // the stepped integer coordinates; the extrapolation only smooths what a
    // display faster than 60 Hz would otherwise present as a 2/3/3-frame shuffle.
    // Exact step times pass a zero fraction and keep the arcade's rounded pixels.
    let interpolate = step_fraction > 0.0;
    let moving = !actor.waiting && !actor.pinned;
    let (vx, vy) = actor.velocity();
    let (hx, hy) = if !interpolate {
        (actor.x as f32, actor.y as f32)
    } else if moving {
        // 0x1015b3f0 doubles the first moving integration of taps and slides,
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
    let mut tail_pos = None;
    let mut tail_angle = 0.0;
    let mut body_visible_px = 0.0;
    let mut body_px = 0.0;
    let mut body_window_steps = 0.0;
    if playable_art && visual.kind == Kind::Long {
        if let Some(body) = motion.holds.get(&note.index) {
            body_window_steps = body.window as f32;
            body_px = (body.offset.0 as f32).hypot(body.offset.1 as f32);
            let (dx, dy, tx, ty);
            if interpolate {
                // The growing tail anchors at the growth origin while the head pulls
                // away (K106 run4: the tail sits at the entry y for the whole growth),
                // so it does not drift inside a step. Once the length is locked the
                // tail is rigidly attached to the head. After the pin the continuous
                // retraction scale moves it smoothly towards the head.
                let scale =
                    body.tail_scale_continuous(actor.c0 as f32 - step_fraction, visual.body_steps);
                dx = body.offset.0 as f32 * scale;
                dy = body.offset.1 as f32 * scale;
                let locked = body.grown > 0 && body.grown == body.window;
                // While the body grows, the tail stays at the growth origin and only the
                // head moves. Interpolating the head must not drag the tail with it, or the
                // tail jumps back one step at every logic boundary (visible as judder).
                // Once the length is locked, the tail is rigidly attached to the head.
                let base = if locked && moving {
                    (hx, hy)
                } else {
                    (actor.x as f32, actor.y as f32)
                };
                tx = base.0 + dx;
                ty = base.1 + dy;
            } else {
                let (ix, iy) = body.tail_offset(actor.c0, visual.body_steps);
                dx = ix as f32;
                dy = iy as f32;
                tx = (actor.x + ix) as f32;
                ty = (actor.y + iy) as f32;
            }
            // 0x1015c2d0 measures the drawn body from the actual head and tail
            // endpoints. During growth the tail stays at the origin while the
            // interpolated head pulls away, so the visible length must follow
            // that chord rather than the fixed step offset.
            body_visible_px = (hx - tx).hypot(hy - ty);
            // 0x1015c400 uses the incoming velocity before growth. 0x1015c2d0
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
    let mut switch_chain = Vec::new();
    let mut switch_marks = Vec::new();
    let mut switch_rings = Vec::new();
    let mut switch_point_kept = Vec::new();
    let mut collection_points = Vec::new();
    if playable_art && visual.kind == Kind::SwitchLong {
        let origin = motion.switches.get(&note.index).and_then(|b| b.origin);
        let display_steps = note.switch_markers.last().map_or(0, |p| p.offset.max(0));
        body_window_steps = display_steps as f32;
        let mut points = origin.map(|origin| {
            if interpolate {
                switch_geometry(
                    note,
                    (f64::from(origin.0), f64::from(origin.1)),
                    (f64::from(hx), f64::from(hy)),
                    (vx, vy),
                    f64::from(step_fraction - actor.c0 as f32).max(0.0),
                    false,
                )
            } else {
                switch_geometry(
                    note,
                    (f64::from(origin.0), f64::from(origin.1)),
                    (f64::from(actor.x), f64::from(actor.y)),
                    (vx, vy),
                    f64::from((-actor.c0).max(0)),
                    true,
                )
            }
        });
        for (index, marker) in note.switch_markers.iter().enumerate() {
            if let Some((position, exposed, before_line)) = points.as_mut().and_then(Iterator::next)
            {
                let position = (position.0 as f32, position.1 as f32);
                switch_chain.push(position);
                switch_marks.push((exposed && before_line).then_some(position));
                if visual.collection_mask & (2 << index) != 0 {
                    if let Some(start) = motion.switches[&note.index].marker_since[index] {
                        collection_points.push((position, frame - start));
                    }
                }
                // 0x1015710c draws flagged rings even when several unrevealed
                // points coincide at the origin. A closing semicircle has no ring.
                let tail_cap = index + 1 == note.switch_markers.len() && index.is_multiple_of(2);
                if before_line && !tail_cap && marker.flags & 1 != 0 {
                    switch_rings.push(crate::scene::SwitchRing {
                        position,
                        diagonal: marker.flags & 2 != 0,
                    });
                }
            } else {
                switch_marks.push(None);
            }
            // Game mode knows the real outcomes from the judgement log; without a log
            // (preview) the schedule is perfect, so a point counts as kept the moment its
            // crossing time has passed.
            let kept = match point_events {
                Some(events) => events.get(index).map(|&(kept, _)| kept),
                None if frame >= note.arrival() + note.switch_points[index] => Some(true),
                None => None,
            };
            switch_point_kept.push(kept);
        }
        if let Some(&(tx, ty)) = switch_chain.last() {
            body_visible_px = (hx - tx).hypot(hy - ty);
            let full = switch_point(
                (f64::from(hx), f64::from(hy)),
                (vx, vy),
                f64::from(display_steps),
                !interpolate,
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
    // 0x10155f10 gives rival long/slide heads the regular or TOP orb.
    // A non-TOP rival switch keeps its switch artwork without a body.
    let head_kind = if !playable_art && (visual.top || visual.kind != Kind::SwitchLong) {
        Kind::Tap
    } else {
        visual.kind
    };
    // 0x10159e10 hands the preceding point's flag to the pinned head.
    // The head keeps playing through consecutive marked points.
    let mut head_since = (visual.collection_mask & 1 != 0).then_some(actor.spawn_frame);
    if visual.collection_mask != 0 {
        for (i, &(_, at)) in point_events.unwrap_or_default().iter().take(16).enumerate() {
            if i + 1 == note.switch_points.len() {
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
    SceneNote {
        collection_head: head_since.map(|at| frame - at),
        collection_points,
        index: actor.note_index as u32,
        kind: visual.kind.code(),
        head_kind,
        age: frame - actor.spawn_frame,
        slide_variant: note.t190,
        simultaneous_ring: !note.kind.is_slide()
            && note.magic & 1 != 0
            && !(note.is_switch_long() && head_kept.is_some()),
        diagonal_ring: note.magic & 2 != 0,
        switch_rings,
        light_age: if visual.kind == Kind::SwitchLong {
            switch_on_frame.filter(|&on| actor.long.switch_off_frame.is_none_or(|off| on > off))
        } else if playable_art {
            actor.long.contact_frame
        } else {
            None
        }
        .map(|start| frame - start),
        switch_on_age: switch_on_frame.map(|on| frame - on),
        switch_off_age: frame - actor.long.switch_off_frame.unwrap_or(actor.spawn_frame),
        isset: note.isset,
        top: visual.top,
        local: visual.local,
        route_side: note.route_side as u8,
        red: is_red_chart_side(note.side),
        x: hx,
        y: hy,
        target_x: note.target_point().0,
        c0: actor.c0,
        counter: actor.route_counter(),
        waiting: actor.waiting,
        head_done: actor.head_done,
        judge_rect,
        source: note.source,
        chain_next: if note.is_chained() {
            note.chain_next
        } else {
            -1
        },
        // K104 / 0x10155f10 selects this head independently for each record.
        gold: visual.kind == Kind::Tap && !visual.top && !note.reflect_notes.is_empty(),
        // 0x10159e10 advances the head artwork on a judged transition, including a
        // missed transition. Preview has no judgement stream and uses each due step.
        switch_on: point_events.map_or_else(
            || note.switch_segment_on((-actor.c0).max(0)),
            |events| events.len().is_multiple_of(2),
        ),
        body_steps: visual.body_steps,
        body_px,
        body_visible_px,
        tail_pos,
        tail_angle,
        body_window_steps,
        switch_points: note.switch_points.clone(),
        switch_chain,
        switch_marks,
        switch_point_kept,
        head_kept,
        hold_beat_steps: visual.beat_steps,
        body_failed: actor.long.head_missed || actor.long.body_missed,
        // 0x10155800 fixes normal/gold/slide sprites to their participant's
        // orientation. TOP and long heads use the live velocity (0x1015a100).
        body_angle: if visual.top || matches!(head_kind, Kind::Long | Kind::SwitchLong) {
            let (vx, vy) = actor.velocity();
            vx.atan2(vy)
        } else if visual.local {
            0.0
        } else {
            std::f32::consts::PI
        },
    }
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

    #[test]
    fn pinned_tail_matches_the_run1a_short_hold() {
        // K106, note 497. Multiplying the remaining fraction in f64 would
        // move the tail one pixel on each of these sampled steps.
        let hold = OrdinaryHold {
            offset: (-43, -80),
            ..Default::default()
        };
        for (c0, expected) in [(-1, (-38, -72)), (-6, (-27, -52)), (-12, (-15, -28))] {
            assert_eq!(hold.tail_offset(c0, 20), expected);
        }
    }
}
