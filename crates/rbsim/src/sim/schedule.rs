//! Internal schedule for automatic note judgements.
//!
//! The simulation keeps opponent and AutoPlay hits pending until their target frame. Keeping the
//! queue operations here makes the frame-processing order explicit and prevents callers from
//! depending on the storage representation.

use crate::judge::Grade;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScheduledJudgement {
    pub(super) frame: i32,
    pub(super) note_index: usize,
    pub(super) grade: Grade,
}

#[derive(Debug, Default)]
pub(super) struct JudgementSchedule {
    entries: Vec<ScheduledJudgement>,
}

pub(super) struct FrameSchedule {
    pub(super) due: Vec<ScheduledJudgement>,
    pub(super) future: Vec<ScheduledJudgement>,
}

impl JudgementSchedule {
    pub(super) fn push(&mut self, frame: i32, note_index: usize, grade: Grade) {
        self.entries.push(ScheduledJudgement {
            frame,
            note_index,
            grade,
        });
    }

    /// Remove the current frame's entries and discard entries that are already late.
    ///
    /// The simulation applies `due` before appending `future` back to the queue. Any entries
    /// created while applying `due` therefore stay ahead of the carried-over future entries, which
    /// matches the previous frame loop's ordering.
    pub(super) fn take_for_frame(&mut self, frame: i32) -> FrameSchedule {
        let entries = std::mem::take(&mut self.entries);
        let mut due = Vec::new();
        let mut future = Vec::with_capacity(entries.len());
        for entry in entries {
            if entry.frame == frame {
                due.push(entry);
            } else if entry.frame > frame {
                future.push(entry);
            }
        }
        FrameSchedule { due, future }
    }

    pub(super) fn finish_frame(&mut self, future: Vec<ScheduledJudgement>) {
        self.entries.extend(future);
    }

    pub(super) fn cancel_note(&mut self, note_index: usize) {
        self.entries.retain(|entry| entry.note_index != note_index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_processing_preserves_due_order_and_new_entries() {
        let mut schedule = JudgementSchedule::default();
        schedule.push(3, 10, Grade::Just);
        schedule.push(4, 11, Grade::Great);

        let frame = schedule.take_for_frame(3);
        assert_eq!(frame.due[0].note_index, 10);

        schedule.push(3, 12, Grade::Good);
        schedule.finish_frame(frame.future);

        let next = schedule.take_for_frame(4);
        assert_eq!(next.due[0].note_index, 11);
        assert!(schedule.take_for_frame(5).due.is_empty());
    }

    #[test]
    fn cancellation_removes_all_entries_for_a_note() {
        let mut schedule = JudgementSchedule::default();
        schedule.push(3, 10, Grade::Just);
        schedule.push(4, 10, Grade::Great);
        schedule.push(5, 11, Grade::Good);
        schedule.cancel_note(10);

        let frame = schedule.take_for_frame(5);
        assert_eq!(frame.due[0].note_index, 11);
        assert!(frame.future.is_empty());
    }

    #[test]
    fn entries_older_than_the_current_frame_are_discarded() {
        let mut schedule = JudgementSchedule::default();
        schedule.push(2, 10, Grade::Just);
        schedule.push(4, 11, Grade::Great);

        let frame = schedule.take_for_frame(3);
        assert!(frame.due.is_empty());
        assert_eq!(frame.future[0].note_index, 11);
    }
}
