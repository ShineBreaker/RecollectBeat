//! Hardware-timestamped pointer events, converted into the per-step touch sets `rbsim::Sim`
//! consumes.
//!
//! An event at chart time `t` takes effect in the first logic step that starts at or after `t`
//! (see [`PointerEvent::due_frame`]) — the sampling equivalent of the arcade polling its input
//! once per frame. Events that lie beyond the step being entered stay pending, so a caller that
//! is slightly ahead of the input stream never applies an event early. The caller owns the clock:
//! events are expressed in the same chart time it passes to `Playback::advance_to`.
//!
//! Contact sets are iterated by pointer id, so the same event stream yields the same touch list
//! and therefore the same judgement log, regardless of hash-map iteration order.

use std::collections::BTreeMap;

use rbsim::Touch;

use crate::{frame_at_time, time_at_frame};

/// What one pointer did at one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerAction {
    Down,
    Move,
    Up,
}

/// One pointer sample in logical playfield pixels (768x1360, origin top-left) at chart time
/// `time_s`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerEvent {
    pub pointer: u32,
    pub action: PointerAction,
    pub x: i32,
    pub y: i32,
    pub time_s: f64,
}

impl PointerEvent {
    /// The first logic step whose start time is at or after this event. An event exactly on a
    /// step boundary belongs to that step, matching `rbsim`'s own "press during frame N" tests.
    pub fn due_frame(&self) -> i32 {
        let frame = frame_at_time(self.time_s);
        if time_at_frame(frame) >= self.time_s - 1e-9 {
            frame
        } else {
            frame + 1
        }
    }
}

/// Bounded-size pointer state machine: pending events in, one touch set per logic step out.
///
/// `Down` marks a contact as new for its step (only a new press can claim a tap or slide); a
/// contact that persists is reported as a hold; `Up` releases it. A press and release inside the
/// same step still produce one new press, so a very fast tap is never lost.
#[derive(Debug, Default)]
pub struct PointerTracker {
    latest_position: Option<(i32, i32)>,
    pending: Vec<PointerEvent>,
    contacts: BTreeMap<u32, Touch>,
    touches: Vec<Touch>,
}

impl PointerTracker {
    pub fn new() -> PointerTracker {
        PointerTracker::default()
    }

    /// Queue an event. Timestamps are expected to be non-decreasing, but order is only relied
    /// upon within one step; events are partitioned by due frame, not sorted.
    pub fn push(&mut self, event: PointerEvent) {
        match event.action {
            PointerAction::Down | PointerAction::Move => {
                self.latest_position = Some((event.x, event.y));
            }
            PointerAction::Up => {}
        }
        self.pending.push(event);
    }

    /// Latest pointer position reported by a Down or Move event, cleared on reset.
    pub fn latest_position(&self) -> Option<(i32, i32)> {
        self.latest_position
    }

    /// Events queued but not yet applied.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Forget every pending event and every contact (after a seek, restart or mode change).
    pub fn reset(&mut self) {
        self.latest_position = None;
        self.pending.clear();
        self.contacts.clear();
        self.touches.clear();
    }

    /// The touches active during the logic step that enters `frame`: every event due at or before
    /// `frame` is applied first. Pointers that went down in this step are new presses; the rest
    /// are holds.
    pub fn touches_for_step(&mut self, frame: i32) -> Vec<Touch> {
        self.step_touches(frame).to_vec()
    }

    /// 只读预演 `touches_for_step(frame)`，并把尚未入队的 `extra` 事件当作队列末尾事件一并
    /// 计入。结果（顺序、`is_new`、`contact`）与真实入队后调用 `touches_for_step` 相同，但
    /// 不修改也不复制整个待处理队列与轨迹，只处理当前活动触点和到期事件。
    pub fn peek_touches_for_step_with(&self, frame: i32, extra: PointerEvent) -> Vec<Touch> {
        // 活动触点先按指针顺序复制（对应 BTreeMap 迭代顺序），后续在本地表上按事件演变。
        let mut contacts: Vec<(u32, Touch)> = self
            .contacts
            .iter()
            .map(|(pointer, touch)| (*pointer, *touch))
            .collect();
        let mut taps: Vec<Touch> = Vec::new();
        for event in &self.pending {
            apply_peek_event(&mut contacts, &mut taps, frame, *event);
        }
        apply_peek_event(&mut contacts, &mut taps, frame, extra);
        // 事件按队列顺序应用到本地触点后，再按指针顺序输出，匹配 `step_touches` 的
        // 「活动触点（指针升序）在前、本步完成的轻点在后」。
        contacts.sort_by_key(|(pointer, _)| *pointer);
        let mut result = Vec::with_capacity(contacts.len() + taps.len());
        result.extend(contacts.into_iter().map(|(_, touch)| touch));
        result.extend(taps);
        result
    }

    pub(super) fn step_touches(&mut self, frame: i32) -> &[Touch] {
        self.touches.clear();
        self.pending.retain(|event| {
            if event.due_frame() > frame {
                return true;
            }
            match event.action {
                PointerAction::Down => {
                    let mut touch = Touch::new_press(event.x, event.y);
                    // Hardware pointer ids may be recycled immediately after UP.
                    // An earlier same-step tap is emitted without a continuing contact.
                    let lifetime = (u64::from(event.pointer) << 32) | u64::from(frame as u32);
                    touch.contact = Some((lifetime, event.x, event.y));
                    self.contacts.insert(event.pointer, touch);
                }
                PointerAction::Move => {
                    if let Some(touch) = self.contacts.get_mut(&event.pointer) {
                        (touch.x, touch.y) = (event.x, event.y);
                    }
                }
                PointerAction::Up => {
                    if self
                        .contacts
                        .remove(&event.pointer)
                        .is_some_and(|contact| contact.is_new)
                    {
                        self.touches.push(Touch::new_press(event.x, event.y));
                    }
                }
            }
            false
        });
        let taps = self.touches.len();
        for touch in self.contacts.values_mut() {
            self.touches.push(*touch);
            touch.is_new = false;
        }
        self.touches.rotate_left(taps);
        &self.touches
    }
}

/// 把一个到期事件应用到预演用的本地触点表（语义与 `step_touches` 相同）。
fn apply_peek_event(
    contacts: &mut Vec<(u32, Touch)>,
    taps: &mut Vec<Touch>,
    frame: i32,
    event: PointerEvent,
) {
    if event.due_frame() > frame {
        return;
    }
    match event.action {
        PointerAction::Down => {
            let mut touch = Touch::new_press(event.x, event.y);
            let lifetime = (u64::from(event.pointer) << 32) | u64::from(frame as u32);
            touch.contact = Some((lifetime, event.x, event.y));
            match contacts
                .iter_mut()
                .find(|(pointer, _)| *pointer == event.pointer)
            {
                Some((_, slot)) => *slot = touch,
                None => contacts.push((event.pointer, touch)),
            }
        }
        PointerAction::Move => {
            if let Some((_, touch)) = contacts
                .iter_mut()
                .find(|(pointer, _)| *pointer == event.pointer)
            {
                (touch.x, touch.y) = (event.x, event.y);
            }
        }
        PointerAction::Up => {
            if let Some(position) = contacts
                .iter()
                .position(|(pointer, _)| *pointer == event.pointer)
            {
                let (_, contact) = contacts.remove(position);
                if contact.is_new {
                    taps.push(Touch::new_press(event.x, event.y));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(pointer: u32, action: PointerAction, x: i32, y: i32, time_s: f64) -> PointerEvent {
        PointerEvent {
            pointer,
            action,
            x,
            y,
            time_s,
        }
    }

    fn kinds(touches: &[Touch]) -> Vec<bool> {
        touches.iter().map(|touch| touch.is_new).collect()
    }

    #[test]
    fn due_frame_is_the_first_step_starting_at_or_after_the_event() {
        assert_eq!(event(0, PointerAction::Down, 0, 0, 2.0).due_frame(), 120);
        assert_eq!(
            event(0, PointerAction::Down, 0, 0, 2.0 - 1e-6).due_frame(),
            120
        );
        assert_eq!(
            event(0, PointerAction::Down, 0, 0, 2.0 + 1e-3).due_frame(),
            121
        );
        assert_eq!(
            event(0, PointerAction::Down, 0, 0, -1.0 / 60.0).due_frame(),
            -1
        );
        assert_eq!(event(0, PointerAction::Down, 0, 0, 0.0).due_frame(), 0);
    }

    #[test]
    fn down_is_a_new_press_then_a_hold_until_up() {
        let mut tracker = PointerTracker::new();
        tracker.push(event(7, PointerAction::Down, 10, 20, 1.0));
        assert!(tracker.touches_for_step(59).is_empty(), "not due yet");
        let press = tracker.touches_for_step(60);
        assert_eq!(kinds(&press), vec![true]);
        assert_eq!((press[0].x, press[0].y), (10, 20));
        assert_eq!(kinds(&tracker.touches_for_step(61)), vec![false]);
        tracker.push(event(7, PointerAction::Move, 30, 40, 1.02));
        let moved = tracker.touches_for_step(62);
        assert_eq!(kinds(&moved), vec![false]);
        assert_eq!((moved[0].x, moved[0].y), (30, 40));
        tracker.push(event(7, PointerAction::Up, 30, 40, 1.03));
        assert!(tracker.touches_for_step(63).is_empty());
    }

    #[test]
    fn press_and_release_inside_one_step_keep_the_tap() {
        let mut tracker = PointerTracker::new();
        tracker.push(event(1, PointerAction::Down, 5, 5, 1.0));
        tracker.push(event(1, PointerAction::Up, 5, 5, 1.005));
        let touches = tracker.touches_for_step(60);
        assert_eq!(kinds(&touches), vec![true]);
        assert!(tracker.touches_for_step(61).is_empty());
    }

    #[test]
    fn events_beyond_the_step_stay_pending_and_late_events_apply_next() {
        let mut tracker = PointerTracker::new();
        tracker.push(event(0, PointerAction::Down, 1, 1, 1.0));
        tracker.push(event(1, PointerAction::Down, 2, 2, 2.0));
        assert_eq!(tracker.touches_for_step(60).len(), 1);
        assert_eq!(tracker.pending_len(), 1);
        // Stepping straight past the second event applies it at the first opportunity.
        let late = tracker.touches_for_step(125);
        assert_eq!(kinds(&late), vec![false, true]);
        assert_eq!((late[0].x, late[1].x), (1, 2));
        assert_eq!(tracker.pending_len(), 0);
    }

    #[test]
    fn contacts_are_reported_in_pointer_order_regardless_of_arrival() {
        let mut a = PointerTracker::new();
        a.push(event(9, PointerAction::Down, 90, 90, 1.0));
        a.push(event(3, PointerAction::Down, 30, 30, 1.0));
        let mut b = PointerTracker::new();
        b.push(event(3, PointerAction::Down, 30, 30, 1.0));
        b.push(event(9, PointerAction::Down, 90, 90, 1.0));
        assert_eq!(a.touches_for_step(60), b.touches_for_step(60));
    }

    #[test]
    fn recycled_contact_precedes_completed_taps_and_turns_into_a_hold() {
        let mut tracker = PointerTracker::new();
        tracker.push(event(1, PointerAction::Down, 9, 0, 2.0));
        tracker.push(event(2, PointerAction::Down, 1, 0, 1.0));
        tracker.push(event(2, PointerAction::Up, 2, 0, 1.0));
        tracker.push(event(2, PointerAction::Down, 3, 0, 1.0));
        let touches = tracker.step_touches(60);
        assert_eq!(kinds(touches), [true, true]);
        assert_eq!((touches[0].x, touches[1].x), (3, 2));
        assert_eq!(kinds(tracker.step_touches(61)), [false]);
        assert_eq!(kinds(tracker.step_touches(120)), [true, false]);
    }

    #[test]
    fn reset_forgets_everything() {
        let mut tracker = PointerTracker::new();
        tracker.push(event(0, PointerAction::Down, 1, 1, 5.0));
        tracker.reset();
        assert_eq!(tracker.pending_len(), 0);
        assert!(tracker.touches_for_step(600).is_empty());
    }
}
