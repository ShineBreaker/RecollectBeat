//! Object routes: the polyline a note follows, and the per-step velocity table.
//!
//! The game builds a template of points at spawn (`FUN_100a3270`, `FUN_100a46c0`):
//!
//! ```text
//! entry point -> (0, 1 or 2 sway points) -> target point -> (optional wall bounce) -> exit
//! ```
//!
//! and then `FUN_100a42d0` distributes the length from the entry to the target over the object's
//! remaining steps `c0`: each segment gets `t_i = length_i * c0 / total`, and its velocity is the
//! unit direction times `total / c0`. The step function `FUN_100a3ea0` advances a counter; on the
//! step whose counter first passes the current segment's end time it outputs the linear blend of
//! the two neighbouring velocities (weight = end time - (counter - 1)) and moves to the next
//! segment. The pixel position is the rounded sum of the outputs.
//!
//! The template's two-sway-point variant exists in the captured data (ledger K44 mentions
//! `[0,1,2,4,5,6]` route tables for some reflected objects); the fields that select the second
//! sway point are not decoded, so this implementation reproduces the single-sway-point templates
//! that the verified runs contain and documents the gap.

use rbchart::Kind;

use crate::geometry::{lane_slot_from_x, Geo, X_LEFT, X_RIGHT, Y_BOTTOM, Y_TOP};

/// Slot difference table used by the sway-point selector (`0x10292708`).
const SWAY_TABLE: [i32; 7] = [-2, -2, -1, 0, 1, 2, 2];

/// A point of the route template, addressed by the game's point numbers:
/// 0 entry, 1..=3 sway points, 4 target, 5 wall bounce, 6 exit.
pub type RoutePoints = [Option<(i32, i32)>; 7];

/// The sway point's slot (`FUN_100a3270`), or `None` when no sway point is produced.
///
/// `rnd16c` is the reflection bit: 0 selects the left column (slots 2..=5), 1 the right column
/// (slots 18..=21). Values other than 0/1 (the -1 of non-reflection targets) produce no sway
/// point.
pub fn sway_slot(final_slot: i32, entry_x: i32, route_side: usize, rnd16c: i32) -> Option<i32> {
    if rnd16c != 0 && rnd16c != 1 {
        return None;
    }
    if !(9..=15).contains(&final_slot) {
        return None;
    }
    let s = lane_slot_from_x(entry_x, route_side == 1);
    let d = SWAY_TABLE[(final_slot - 9) as usize] - SWAY_TABLE[(s - 9) as usize];
    if rnd16c == 0 {
        Some((3 - d).clamp(2, 5))
    } else {
        Some((d + 0x13).clamp(0x12, 0x15))
    }
}

/// First intersection of the ray from `p` along `d` with the four inner border lines.
/// Coordinates are truncated like the game's float-to-int conversion.
fn boundary_hit(p: (i32, i32), d: (f64, f64)) -> Option<(i32, i32)> {
    let mut best: Option<(f64, i32, i32)> = None; // (t, x, y)
    let mut consider = |t: f64, x: i32, y: i32| {
        if t > 0.0 && best.map(|b| t < b.0).unwrap_or(true) {
            best = Some((t, x, y));
        }
    };
    if d.1 < 0.0 {
        let t = (f64::from(Y_TOP) - f64::from(p.1)) / d.1;
        consider(t, (f64::from(p.0) + d.0 * t) as i32, Y_TOP);
    } else if d.1 > 0.0 {
        let t = (f64::from(Y_BOTTOM) - f64::from(p.1)) / d.1;
        consider(t, (f64::from(p.0) + d.0 * t) as i32, Y_BOTTOM);
    }
    if d.0 < 0.0 {
        let t = (f64::from(X_LEFT) - f64::from(p.0)) / d.0;
        consider(t, X_LEFT, (f64::from(p.1) + d.1 * t) as i32);
    } else if d.0 > 0.0 {
        let t = (f64::from(X_RIGHT) - f64::from(p.0)) / d.0;
        consider(t, X_RIGHT, (f64::from(p.1) + d.1 * t) as i32);
    }
    best.map(|b| (b.1, b.2))
}

/// Build the route template for one object (`FUN_100a3270` + `FUN_100a46c0`).
///
/// The exit/bounce direction is taken from the last template point before the target towards the
/// target. A side-wall hit bounces once for bottom tap/slide objects; long notes (type 1) and top
/// objects end at the wall. (Ledger K44 notes that a few captured long notes carried a bounce
/// point; the decompiled flag is `top == false && kind != Long`, which is what is implemented.
/// The captured 60 Hz run contains long notes without a bounce, so the flag is not contradicted
/// by its data.)
#[allow(clippy::too_many_arguments)]
pub fn build_route(
    entry: (i32, i32),
    final_slot: i32,
    sway: Option<i32>,
    route_side: usize,
    kind: Kind,
    top: bool,
    t190: i32,
    geo: &Geo,
) -> (RoutePoints, Vec<u8>) {
    let mut pts: RoutePoints = [None; 7];
    pts[0] = Some(entry);
    let sway_point = sway.map(|slot| geo.slot_point(slot, route_side, t190));
    if let Some(p) = sway_point {
        pts[1] = Some(p);
    }
    let target = geo.slot_point(final_slot, route_side, t190);
    pts[4] = Some(target);

    let last = sway_point.unwrap_or(entry);
    let mut cmds: Vec<u8> = Vec::with_capacity(6);
    cmds.push(0);
    if sway_point.is_some() {
        cmds.push(1);
    }
    cmds.push(4);

    let dx = f64::from(target.0 - last.0);
    let dy = f64::from(target.1 - last.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len > 0.0 {
        let dir = (dx / len, dy / len);
        if let Some(hit) = boundary_hit(target, dir) {
            let on_x_wall = hit.0 == X_LEFT || hit.0 == X_RIGHT;
            if on_x_wall && !top && kind != Kind::Long {
                pts[5] = Some(hit);
                cmds.push(5);
                let mirrored = (-dir.0, dir.1);
                let exit = boundary_hit(hit, mirrored).unwrap_or(hit);
                pts[6] = Some(exit);
            } else {
                pts[6] = Some(hit);
            }
        } else {
            // A target outside the inner border box (the border slots sit on the outer border)
            // or one of the rare degenerate directions can leave the ray without a forward wall
            // crossing. The fallback keeps the post-target leg flyable in those cases — an
            // unjudged object is culled by the pass line long before the exact exit point could
            // matter anyway. No such flight occurs in the verified captures.
            pts[6] = Some((
                (f64::from(target.0) + dir.0 * len) as i32,
                (f64::from(target.1) + dir.1 * len) as i32,
            ));
        }
    }
    cmds.push(6);
    (pts, cmds)
}

/// One segment of the velocity table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub vx: f32,
    pub vy: f32,
    pub t0: f32,
    pub t1: f32,
}

/// Build the velocity table from the template points (`FUN_100a42d0`).
///
/// `c0` is the number of steps left to the target point; the length from the entry through the
/// sway point to the target is spread evenly over it. Degenerate segments take the previous
/// velocity (the first one falls straight down).
pub fn segments(pts: &RoutePoints, cmds: &[u8], c0: i32) -> Vec<Segment> {
    let mut chain: Vec<u8> = vec![0];
    for &cmd in cmds {
        if cmd != 0 && cmd != 4 && cmd != 5 && cmd != 6 {
            chain.push(cmd);
        }
    }
    chain.push(4);
    let mut total = 0.0f64;
    for pair in chain.windows(2) {
        let a = pts[pair[0] as usize].expect("route point");
        let b = pts[pair[1] as usize].expect("route point");
        total += (f64::from(b.0 - a.0).powi(2) + f64::from(b.1 - a.1).powi(2)).sqrt();
    }
    let c0 = c0.max(1);
    let scale = total / f64::from(c0);
    let mut out: Vec<Segment> = Vec::with_capacity(cmds.len().saturating_sub(1));
    let mut cumulative = 0.0f64;
    for pair in cmds.windows(2) {
        let a = pts[pair[0] as usize].expect("route point");
        let b = pts[pair[1] as usize].expect("route point");
        let dx = f64::from(b.0 - a.0);
        let dy = f64::from(b.1 - a.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let (mut vx, mut vy, t) = if scale == 0.0 || dist == 0.0 {
            (0.0f64, 0.0f64, 0.0f64)
        } else {
            (dx * scale / dist, dy * scale / dist, dist / scale)
        };
        if (vx == 0.0 && vy == 0.0) || t == 0.0 {
            if let Some(prev) = out.last() {
                vx = f64::from(prev.vx);
                vy = f64::from(prev.vy);
            } else {
                vx = 0.0;
                vy = 1.0;
            }
        }
        let t0 = cumulative;
        cumulative += t;
        out.push(Segment {
            vx: vx as f32,
            vy: vy as f32,
            t0: t0 as f32,
            t1: cumulative as f32,
        });
    }
    out
}

/// A route in flight: the segment table plus the game's step counter.
#[derive(Debug, Clone)]
pub struct Route {
    segments: Vec<Segment>,
    counter: i32,
    current: usize,
}

impl Route {
    pub fn new(segments: Vec<Segment>) -> Route {
        Route {
            segments,
            counter: 0,
            current: 0,
        }
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub fn counter(&self) -> i32 {
        self.counter
    }

    /// One step of `FUN_100a3ea0`: advance the counter, output the velocity of this step
    /// (blended across a segment boundary).
    pub fn step(&mut self) -> (f32, f32) {
        self.counter += 1;
        let counter = f64::from(self.counter);
        if self.segments.is_empty() {
            return (0.0, 0.0);
        }
        let cur = self.segments[self.current];
        if counter > f64::from(cur.t1) && self.current + 1 < self.segments.len() {
            let frac = f64::from(cur.t1) - (counter - 1.0);
            let next = self.segments[self.current + 1];
            let vx = f64::from(cur.vx) * frac + f64::from(next.vx) * (1.0 - frac);
            let vy = f64::from(cur.vy) * frac + f64::from(next.vy) * (1.0 - frac);
            self.current += 1;
            (vx as f32, vy as f32)
        } else {
            (cur.vx, cur.vy)
        }
    }
}

/// Integrate a route from `entry` for `steps` steps (verification helper; the game accumulates
/// in float32 and rounds to pixels for drawing).
pub fn trajectory(entry: (i32, i32), segments: &[Segment], steps: i32) -> Vec<(f64, f64)> {
    let mut route = Route::new(segments.to_vec());
    let mut x = f64::from(entry.0);
    let mut y = f64::from(entry.1);
    let mut out = vec![(x, y)];
    for _ in 0..steps.max(0) {
        let (vx, vy) = route.step();
        x += f64::from(vx);
        y += f64::from(vy);
        out.push((x, y));
    }
    out
}

/// The route step at which the target point (4) is reached: the end time of the segment that
/// ends on point 4.
pub fn target_time(segments: &[Segment], cmds: &[u8]) -> f32 {
    let mut best = 0.0f32;
    for (k, seg) in segments.iter().enumerate() {
        if cmds.get(k + 1) == Some(&4) {
            best = best.max(seg.t1);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_route_to_the_lane_arrives_on_time() {
        // local object, lane 5 -> slot 14, entering at (192, 276)
        let (pts, cmds) = build_route(
            (192, 276),
            14,
            None,
            1,
            Kind::Tap,
            false,
            -1,
            &Geo::arcade(),
        );
        assert_eq!(pts[4], Some((192, 1098)));
        let segs = segments(&pts, &cmds, 112);
        assert!((target_time(&segs, &cmds) - 112.0).abs() < 0.01);
        let traj = trajectory((192, 276), &segs, 112);
        assert!((traj[112].0 - 192.0).abs() < 0.01);
        assert!((traj[112].1 - 1098.0).abs() < 0.5);
    }

    #[test]
    fn sway_selects_the_expected_slot() {
        // Entry x = 384 on the local half mirrors to lane 3 (slot 12), while the target lane is
        // 5 (slot 14): d = 2 - 0, rnd16c 0 -> clamp(3 - 2) = slot 2 (left column).
        assert_eq!(sway_slot(14, 384, 1, 0), Some(2));
        // rnd16c 1 -> clamp(2 + 0x13) = slot 0x15 (right column).
        assert_eq!(sway_slot(14, 384, 1, 1), Some(0x15));
        // Entry x = 192 mirrors to lane 5, the same lane as the target: d = 0 -> slot 3.
        assert_eq!(sway_slot(14, 192, 1, 0), Some(3));
        // A non-reflection target has no sway point.
        assert_eq!(sway_slot(14, 384, 1, -1), None);
        // Top slots never get a sway point.
        assert_eq!(sway_slot(26, 384, 1, 0), None);
    }

    #[test]
    fn slope_boundary_blend_is_linear() {
        let segs = vec![
            Segment {
                vx: 0.0,
                vy: 2.0,
                t0: 0.0,
                t1: 1.0,
            },
            Segment {
                vx: 0.0,
                vy: 4.0,
                t0: 1.0,
                t1: 3.0,
            },
        ];
        let mut r = Route::new(segs);
        assert_eq!(r.step(), (0.0, 2.0)); // counter 1, not past t1
        assert_eq!(r.step(), (0.0, 4.0)); // counter 2: first past t1=1, frac = 1-(1) = 0
    }
}
