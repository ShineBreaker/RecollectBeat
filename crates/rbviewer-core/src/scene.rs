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
    /// Chart width flag. Values 1 and 2 select the small and big wide-note sprites.
    pub isset: u8,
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
    /// Source note index for a reflected object, or -1 for a chart source.
    pub source: i32,
    /// Successor in a chain, or -1 when this object has no successor.
    pub chain_next: i32,
    /// The opponent's special-note visual is active for this object.
    pub gold: bool,
    /// Opponent special-note speed boost for the renderer.
    #[serde(skip_serializing)]
    pub accelerated: bool,
    /// Route speed used by the renderer for that boost.
    #[serde(skip_serializing)]
    pub route_speed: f32,
    /// Switch-long body state. It is on after the head until the first release point, then
    /// alternates at every scheduled switch point.
    #[serde(skip_serializing)]
    pub switch_on: bool,
    /// Hold length in steps (type 1) or the last switch point offset (type 4); 0 for others.
    pub body_steps: i32,
    /// Maximum one-beat body length in pixels. The native body sprite is 312 pixels tall.
    #[serde(skip_serializing)]
    pub body_px: f32,
    /// Current body width in pixels: the tail lags the head by `body_window_steps` logic steps
    /// along the head's own pixel trail, so the body grows while the head flies and retracts
    /// while the head is pinned during the hold (the tail chases the head to the line).
    /// Reflected bodies start at zero here because the trail starts at the entry point.
    #[serde(skip_serializing)]
    pub body_visible_px: f32,
    /// Pixel position of the body's tail end at this frame (`(x, y)`), or `None` when the body
    /// is not visible yet. The tail follows the head's exact trail; the tail-end sprite and the
    /// body quad attach here.
    #[serde(skip_serializing)]
    pub tail_pos: Option<(f32, f32)>,
    /// Number of logic steps represented by the visible one-beat body window.
    #[serde(skip_serializing)]
    pub body_window_steps: f32,
    /// Switch point offsets from the head arrival, in logic steps.
    #[serde(skip_serializing)]
    pub switch_points: Vec<i32>,
    /// True after a switch head, point, or tail judgement has missed.
    #[serde(skip_serializing)]
    pub body_failed: bool,
    /// Angle in radians for the body sprite. The sprite's local long axis points down, so this
    /// aligns it with the final route segment while retaining the game's screen coordinates.
    #[serde(skip_serializing)]
    pub body_angle: f32,
}

/// Everything a renderer needs for one frame.
#[derive(Debug, Clone, Serialize)]
pub struct Scene {
    pub frame: i32,
    /// Continuous play time supplied by the caller, seconds.
    pub time_s: f64,
    pub bpm: f64,
    /// Viewer transport multiplier. The core default is one and the caller may change it.
    pub speed: f32,
    /// Current opponent gauge, exposed for the special-note and HUD renderers.
    pub opponent_gauge: i32,
    /// Whether the opponent has an armed special note in this frame.
    pub opponent_reflect_active: bool,
    pub notes: Vec<SceneNote>,
}
