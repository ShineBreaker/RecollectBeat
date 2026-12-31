//! Platform-independent playback layer for the ReflecBeat chart viewer.
//!
//! This crate owns no window, GPU device, audio device or clock. It wraps the two crates that the
//! real game will also use:
//!
//! * [`rbchart`] parses and validates the community chart JSON;
//! * [`rbsim`] loads the chart into the arcade runtime table and steps it at the game's 60 Hz
//!   logic rate.
//!
//!   The viewer adds two things on top: a playback cursor that maps an externally supplied time to
//!   a logic step (so the caller can use wall time, audio time or a test clock), and a flat scene
//!   description that a renderer can draw. Both `rbchart` and `rbsim` are real workspace crates
//!   from the RecollectBeat repository; this viewer does not reimplement chart parsing or
//!   object motion.
//!
//!   # Two modes
//!
//! * [`Mode::Game`] runs the real simulation (`rbsim::Sim`) with the default on-time opponent.
//!   Without local input every local object misses; with a [`PointerTracker`] fed through
//!   `Playback::advance_to_with_input`, hardware-timestamped touches are judged. Objects appear,
//!   are judged and disappear exactly as the game does. This is the mode used to verify the
//!   browser playback against the native simulation, and the mode the Android player runs.
//! * [`Mode::Preview`] drives the same `rbsim::Actor` routes without judgement, shows both chart
//!   halves and lets every object leave the field. It exists for chart reading; it is not a game
//!   rule.

pub mod analysis;
pub mod hud;
pub mod info;
pub mod layout;
pub mod playback;
pub mod replay;
pub mod scene;
pub mod timing;

pub use timing::{
    calibration, summarize, CalibrationStatus, TimingSummary, TimingTracker, AUDIO_OFFSET_MAX_MS,
    AUDIO_OFFSET_MIN_MS, CALIBRATION_MIN_SAMPLES, MS_PER_STEP,
};

pub use info::{ChartInfo, KindCounts};
pub use playback::{
    automatic_sfx_schedule, AutomaticSfx, CaptureObs, CaptureReport, CollectionDisplay,
    CollectionRecord, FallMode, LocalSoundFrames, Mode, Options, OptionsSnapshot, Playback,
    PointerAction, PointerEvent, PointerTracker, SfxGate, DEFAULT_SEED,
};
pub use rbchart::Difficulty;
pub use rbsim::{ModFailure, Mods, ModsSnapshot, PitchMode, RateConfig, RateKind, RateSnapshot};
pub use scene::{
    CaptionRows, Scene, SceneFlashlight, SceneGeo, SceneJudgeOutline, SceneJudgeZone, SceneNote,
    SliderDir, SliderVertex,
};

/// The arcade game's logic rate. Every step is 1/60 s of chart time.
pub const LOGIC_HZ: f64 = 60.0;

/// Logic step that contains `t` seconds of play time.
///
/// The game converts chart milliseconds with `trunc(ms * 60 / 1000)`. The viewer samples a
/// continuous time (wall or audio clock) and therefore uses `floor`; the small epsilon keeps an
/// exact step boundary such as `arrival / 60` from falling into the previous step through binary
/// rounding.
pub fn frame_at_time(t: f64) -> i32 {
    (t * LOGIC_HZ + 1e-9).floor() as i32
}

/// Time in seconds at the start of logic step `frame`.
pub fn time_at_frame(frame: i32) -> f64 {
    f64::from(frame) / LOGIC_HZ
}

/// Position of the render cursor inside logic step `t`, in `[0, 1)`.
///
/// A display faster than 60 Hz presents the same logic step on two or three consecutive
/// frames (165 Hz distributes them 2/3/3), which shows as judder on moving objects. The scene
/// extractor adds this fraction times the step velocity to the float position so motion stays
/// continuous between logic steps. Exact step times snap to zero, so verification captures keep
/// their bit-exact integer coordinates. Callers that sample at their own display time (the
/// Android display-sampling path) use this with the chart time of that instant instead of the
/// playback cursor.
pub fn step_fraction_at(t: f64) -> f32 {
    let scaled = t * LOGIC_HZ + 1e-9;
    let fraction = scaled - scaled.floor();
    if fraction < 1e-4 {
        0.0
    } else {
        fraction as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_and_frame_round_trip() {
        for frame in [-150, -1, 0, 1, 60, 6595] {
            assert_eq!(frame_at_time(time_at_frame(frame)), frame);
        }
        assert_eq!(frame_at_time(0.0), 0);
        assert_eq!(frame_at_time(1.0 / 60.0), 1);
        assert_eq!(frame_at_time(0.999 / 60.0), 0);
        assert_eq!(frame_at_time(-1.0 / 60.0), -1);
    }
}
