//! Decoding Android motion events into raw pointer samples.
//!
//! Every sample carries the event's hardware timestamp (`AMotionEvent_getEventTime`, nanoseconds
//! in the `CLOCK_MONOTONIC` / `System.nanoTime()` time base — the same base as `AChoreographer`
//! frame callbacks and AAudio timestamps). Coordinates are surface pixels; the render thread maps
//! them to logical playfield pixels with the current surface size.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchAction {
    Down,
    Move,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawTouch {
    pub pointer: i32,
    pub action: TouchAction,
    pub x: f32,
    pub y: f32,
    pub event_time_ns: i64,
}

#[cfg(target_os = "android")]
pub(crate) mod ffi {
    use super::{RawTouch, TouchAction};
    use ndk_sys::{
        AInputEvent, AMotionEvent_getAction, AMotionEvent_getEventTime,
        AMotionEvent_getPointerCount, AMotionEvent_getPointerId, AMotionEvent_getX,
        AMotionEvent_getY, AMOTION_EVENT_ACTION_CANCEL, AMOTION_EVENT_ACTION_DOWN,
        AMOTION_EVENT_ACTION_MASK, AMOTION_EVENT_ACTION_MOVE, AMOTION_EVENT_ACTION_POINTER_DOWN,
        AMOTION_EVENT_ACTION_POINTER_INDEX_MASK, AMOTION_EVENT_ACTION_POINTER_INDEX_SHIFT,
        AMOTION_EVENT_ACTION_POINTER_UP, AMOTION_EVENT_ACTION_UP,
    };

    /// Samples produced by one `MotionEvent`. A `MOVE` reports every pointer;
    /// `POINTER_DOWN`/`UP` report only the pointer named by the action index; `CANCEL` releases
    /// every pointer.
    ///
    /// # Safety
    /// `event` must be a valid `AInputEvent` obtained from `AMotionEvent_fromJava` while the Java
    /// `MotionEvent` is still alive.
    pub unsafe fn decode_motion_event(event: *const AInputEvent) -> Vec<RawTouch> {
        let action = AMotionEvent_getAction(event) as u32;
        let masked = action & AMOTION_EVENT_ACTION_MASK;
        let index = ((action & AMOTION_EVENT_ACTION_POINTER_INDEX_MASK)
            >> AMOTION_EVENT_ACTION_POINTER_INDEX_SHIFT) as usize;
        let time = AMotionEvent_getEventTime(event);
        let count = AMotionEvent_getPointerCount(event);
        let sample = |pointer: usize, action: TouchAction| RawTouch {
            pointer: AMotionEvent_getPointerId(event, pointer),
            action,
            x: AMotionEvent_getX(event, pointer),
            y: AMotionEvent_getY(event, pointer),
            event_time_ns: time,
        };
        let all = |action: TouchAction| (0..count).map(|pointer| sample(pointer, action)).collect();
        match masked {
            AMOTION_EVENT_ACTION_DOWN => vec![sample(0, TouchAction::Down)],
            AMOTION_EVENT_ACTION_UP => vec![sample(0, TouchAction::Up)],
            AMOTION_EVENT_ACTION_MOVE => all(TouchAction::Move),
            AMOTION_EVENT_ACTION_POINTER_DOWN => {
                vec![sample(
                    index.min(count.saturating_sub(1)),
                    TouchAction::Down,
                )]
            }
            AMOTION_EVENT_ACTION_POINTER_UP => {
                vec![sample(index.min(count.saturating_sub(1)), TouchAction::Up)]
            }
            AMOTION_EVENT_ACTION_CANCEL => all(TouchAction::Up),
            other => {
                log::debug!("ignoring motion action {other}");
                Vec::new()
            }
        }
    }
}
