//! Flat render scene: what is visible at one logic step, with no sim internals.

use serde::Serialize;

/// One visible object. Positions are the game's rounded pixel coordinates in the 768x1360
/// playfield (`x` right, `y` down), exactly the values in the object record's `+0x64/+0x68`.
#[derive(Debug, Clone, Serialize)]
pub struct SceneNote {
    /// Index into the chart's note array.
    pub index: u32,
    /// Chart kind: 0 tap, 1 long, 3 slide, 4 switch long.
    pub kind: u8,
    pub top: bool,
    /// True for the local player's half (`+0x148 == 0`).
    pub local: bool,
    pub x: f32,
    pub y: f32,
    /// Steps left until the target point; negative after passing it.
    pub c0: i32,
    /// Route counter (`FUN_100a3ea0` step count).
    pub counter: i32,
    /// Source object still waiting at its entry point.
    pub waiting: bool,
    pub head_done: bool,
    /// Hold length in steps (type 1) or the last switch point offset (type 4); 0 for others.
    pub body_steps: i32,
    /// Length of the drawn body in pixels. This is a viewer estimate derived from the route
    /// distance and the flight time, not an arcade sprite measurement.
    #[serde(skip_serializing)]
    pub body_px: f32,
    /// +1 when the object travels down the screen, -1 when it travels up.
    #[serde(skip_serializing)]
    pub body_dir: f32,
}

/// Everything a renderer needs for one frame.
#[derive(Debug, Clone, Serialize)]
pub struct Scene {
    pub frame: i32,
    /// Continuous play time supplied by the caller, seconds.
    pub time_s: f64,
    pub bpm: f64,
    pub notes: Vec<SceneNote>,
}
