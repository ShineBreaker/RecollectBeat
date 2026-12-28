//! Flat render scene: what is visible at one logic step, with no sim internals.

use serde::Serialize;

pub use rbchart::Kind;
pub use rbsim::{GaugeMode, Grade, Life};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionRows {
    Separate,
    Merged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayfieldHalf {
    Upper,
    Lower,
}

/// Direction of a slider polyline segment from one node toward the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderDir {
    Left,
    Right,
    Up,
}

/// One projected control point of a type-2 slider polyline. Non-terminal nodes carry an
/// arrow sprite; the terminal visible node draws the rounded end cap, and a node with
/// `visible == false` marks an entry-line clip intersection (not drawn as a node).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderVertex {
    pub x: f32,
    pub y: f32,
    pub dir: Option<SliderDir>,
    pub visible: bool,
}

/// Spatial Hidden fade-out window in logical pixels measured along the note's approach direction
/// from its target judgement line (or TOP ring line): starts fading at roughly one third of the
/// playfield height (`PLAY_H / 3`) before the line and reaches zero shortly before arrival.
/// Lower-line (`route_side == 1`) and upper-line (`route_side == 0`) distances are computed
/// independently against each note's own target line.
pub const HIDDEN_FADE_START_PX: f32 = crate::layout::PLAY_H / 3.0;
pub const HIDDEN_FADE_END_PX: f32 = crate::layout::PLAY_H * 0.08;
/// Minimum visibility floor an ordinary hold (`Kind::Long`) dims to while approaching its
/// judgement line under Hidden; once pinned (`c0 <= 0`) it fades smoothly from this level to
/// zero across the hold duration.
pub const HIDDEN_LONG_APPROACH_FLOOR: f32 = 0.72;
/// Fraction of an ordinary hold's `body_steps` over which Hidden fades the held body to zero.
pub const HIDDEN_LONG_HOLD_FADE_END: f32 = 0.85;
/// Length of the spatial entry fade-in band (logical pixels) measured inward from a type-2
/// slider's entry line. Trailing body slices, inflection arrows and the terminal cap ramp
/// smoothly from zero at the entry line to full opacity over this distance.
pub const SLIDER_ENTRY_FADE_PX: f32 = 220.0;

/// Spatial Hidden visibility alpha at logical height `y` approaching `target_y` on `route_side`.
pub fn hidden_alpha(y: f32, target_y: f32, route_side: u8, waiting: bool) -> f32 {
    if waiting {
        return 1.0;
    }
    let distance = if route_side == 1 {
        target_y - y
    } else {
        y - target_y
    };
    if distance >= HIDDEN_FADE_START_PX {
        1.0
    } else if distance <= HIDDEN_FADE_END_PX {
        0.0
    } else {
        (distance - HIDDEN_FADE_END_PX) / (HIDDEN_FADE_START_PX - HIDDEN_FADE_END_PX)
    }
}

/// Hidden visibility alpha for an ordinary hold (`Kind::Long`).
///
/// While approaching (`c0 > 0`), the hold dims gently inside the final 1/3 screen down to
/// [`HIDDEN_LONG_APPROACH_FLOOR`] so head contact and body retraction remain readable. Once
/// pinned at the judgement line (`c0 <= 0`), it gradually fades out across the hold duration.
pub fn hidden_long_alpha(
    y: f32,
    target_y: f32,
    route_side: u8,
    waiting: bool,
    c0: i32,
    step_fraction: f32,
    body_steps: i32,
) -> f32 {
    if waiting {
        return 1.0;
    }
    if body_steps <= 0 {
        return hidden_alpha(y, target_y, route_side, false);
    }
    if c0 > 0 {
        let approach = hidden_alpha(y, target_y, route_side, false);
        HIDDEN_LONG_APPROACH_FLOOR + (1.0 - HIDDEN_LONG_APPROACH_FLOOR) * approach
    } else {
        let held_steps = (-c0 as f32 + step_fraction.clamp(0.0, 1.0)).max(0.0);
        let progress = (held_steps / body_steps as f32).clamp(0.0, 1.0);
        let remain = (1.0 - progress / HIDDEN_LONG_HOLD_FADE_END).clamp(0.0, 1.0);
        HIDDEN_LONG_APPROACH_FLOOR * remain
    }
}

/// : record +0x118 indexes the red/blue head sprite table in.
pub const fn is_red_chart_side(side: u8) -> bool {
    side == 0
}

/// One visible object. Positions are the game's rounded pixel coordinates in the 768x1360
/// playfield (`x` right, `y` down), exactly the values in the object record's `+0x64/+0x68`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SceneNote {
    /// Index into the chart's note array.
    pub index: u32,
    /// Chart kind: 0 tap, 1 long, 3 slide, 4 switch long.
    pub kind: u8,
    /// Artwork selected for the head, independently of the object's judgement kind.
    #[serde(skip_serializing)]
    pub head_kind: Kind,
    /// Fixed steps since the actor spawned, including its wait at entry.
    #[serde(skip_serializing)]
    pub age: i32,
    /// Age of a historical Just Collection marker on the head or a switch boundary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_head: Option<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collection_points: Vec<((f32, f32), i32)>,
    /// Slide size selector from the runtime record (+0x190).
    #[serde(skip_serializing)]
    pub slide_variant: i32,
    #[serde(skip_serializing)]
    pub simultaneous_ring: bool,
    #[serde(skip_serializing)]
    pub diagonal_ring: bool,
    /// Visible switch action markers with simultaneous-hit artwork.
    #[serde(skip_serializing)]
    pub switch_rings: Vec<SwitchRing>,
    /// Projected type-2 slider polyline from head to tail; empty for non-sliders.
    #[serde(skip_serializing)]
    pub slider_chain: Vec<SliderVertex>,
    /// Entry-line y of a type-2 slider track. The renderer fades trailing body slices,
    /// inflection arrows and the terminal cap inward from this line with
    /// [`SceneNote::slider_entry_alpha`] so the clipped track emerges smoothly instead of
    /// popping in at the playfield boundary.
    #[serde(skip)]
    pub slider_entry_y: Option<f32>,
    /// Elapsed steps on the current switch light or held-contact timeline.
    #[serde(skip_serializing)]
    pub light_age: Option<i32>,
    /// Last ON command, including after a missed point. An external clip may omit OFF.
    #[serde(skip_serializing)]
    pub switch_on_age: Option<i32>,
    /// Elapsed steps since initialization or the last failed switch action.
    #[serde(skip_serializing)]
    pub switch_off_age: i32,
    /// Chart width flag (`isset`): widens the object's judgement rectangle in the arcade. It is
    /// not a sprite selector — wide notes fly as ordinary round notes.
    pub isset: u8,
    pub top: bool,
    /// Vertical origin flag from v13+ `position` rules. Independent of `FallMode`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vertical: bool,
    /// True for the local player's half (`+0x148 == 0`). In dual play every object is local,
    /// so renderers that need the screen half must use `route_side` instead.
    pub local: bool,
    #[serde(skip)]
    pub display_alpha: f32,
    /// Screen half the object flies in: 0 upper, 1 lower. Matches `local` inverted in single
    /// play; in dual play it is the chart half (0 upper, 1 lower) because every object is
    /// local there.
    pub route_side: u8,
    /// Palette of the object's chart half, including during reflected flight.
    pub red: bool,
    pub x: f32,
    pub y: f32,
    /// Target pixel x on the judgement line (`RuntimeNote::target_point.0`). The renderer
    /// uses it for the lane-guide beams and judgement-text anchors; -1 means unknown.
    #[serde(skip_serializing)]
    pub target_x: i32,
    /// Steps left until the target point; negative after passing it.
    pub c0: i32,
    /// Route counter (`` step count).
    pub counter: i32,
    /// Source object still waiting at its entry point.
    pub waiting: bool,
    pub head_done: bool,
    /// Source note index for a reflected object, or -1 for a chart source.
    pub source: i32,
    /// Successor in a chain, or -1 when this object has no successor.
    pub chain_next: i32,
    /// The ordinary tap's reflection list selects the gold-rimmed head.
    pub gold: bool,
    /// Switch-long body state. It is on after the head until the first release point, then
    /// alternates at every scheduled switch point.
    #[serde(skip_serializing)]
    pub switch_on: bool,
    /// Hold length in steps (type 1) or the last switch point offset (type 4); 0 for others.
    pub body_steps: i32,
    /// Full body span in logical pixels; the visible part retracts during a hold.
    #[serde(skip_serializing)]
    pub body_px: f32,
    /// Length of the strip drawn between the two endpoints.
    #[serde(skip_serializing)]
    pub body_visible_px: f32,
    /// Tail-end sprite anchor, when the endpoints are apart.
    #[serde(skip_serializing)]
    pub tail_pos: Option<(f32, f32)>,
    /// Rotation of the ordinary hold end cap and its attached particles.
    #[serde(skip_serializing)]
    pub tail_angle: f32,
    /// Type 1 growth timer from the live route, or full switch duration.
    #[serde(skip_serializing)]
    pub body_window_steps: f32,
    /// Switch point offsets from the head arrival, in logic steps.
    #[serde(skip_serializing)]
    pub switch_points: Vec<i32>,
    /// Positions of the switch segment ends, projected from the live head and
    /// velocity and clipped to the growth origin and judgement line.
    #[serde(skip_serializing)]
    pub switch_chain: Vec<(f32, f32)>,
    /// Visible endpoint artwork. Even indices carry an X, odd indices carry ON.
    /// The final even index uses a semicircle. Its visibility follows the same clipping.
    #[serde(skip_serializing)]
    pub switch_marks: Vec<Option<(f32, f32)>>,
    /// Per-switch-point judgement state: `None` while the action is still undecided,
    /// `Some(true)` once kept, `Some(false)` once missed. Preview reports scheduled outcomes.
    /// Body illumination is shared across all segments and uses the label ages below.
    #[serde(skip_serializing)]
    pub switch_point_kept: Vec<Option<bool>>,
    /// Whether the head judgement is decided, and how. Same tri-state as the points:
    /// `None` undecided, `Some(true)` hit, `Some(false)` missed.
    #[serde(skip_serializing)]
    pub head_kept: Option<bool>,
    /// One beat in steps at head arrival, used for the source object's entry animation.
    #[serde(skip_serializing)]
    pub hold_beat_steps: f32,
    /// True after a switch head, point, or tail judgement has missed.
    #[serde(skip_serializing)]
    pub body_failed: bool,
    /// Sprite angle from +Y: velocity for TOP and long artwork, fixed by participant for
    /// ordinary and gold orbs.
    #[serde(skip_serializing)]
    pub body_angle: f32,
    /// Visibility modifier alpha (Hidden / Invisible); 1.0 with no visual mod.
    #[serde(skip)]
    pub visibility_alpha: f32,
    /// When `Some(target_y)`, partial spatial Hidden is active for this note (`SwitchLong`):
    /// individual segments, markers and the head fade independently by distance to `target_y`
    /// rather than hiding the entire switch object at once.
    #[serde(skip)]
    pub hidden_target_y: Option<f32>,
    /// Synesthesia colour tint; None with no Synesthesia mod.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwitchRing {
    pub position: (f32, f32),
    pub diagonal: bool,
}

/// Rounded terminal alpha after each ordinary-hold retraction step. The bit patterns are the
/// exact result of repeatedly subtracting `0.15` in `f32` and clamping at zero.
const TERMINAL_HOLD_ALPHA: [f32; 8] = [
    1.0,
    f32::from_bits(0x3f59_999a),
    f32::from_bits(0x3f33_3334),
    f32::from_bits(0x3f0c_ccce),
    f32::from_bits(0x3ecc_cccf),
    f32::from_bits(0x3e80_0002),
    f32::from_bits(0x3dcc_ccd4),
    0.0,
];

impl SceneNote {
    /// Entry opacity over the source object's waiting beat.
    pub fn entry_alpha(&self) -> f32 {
        if self.waiting && self.hold_beat_steps > 0.0 {
            (self.age as f32 / self.hold_beat_steps).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// The ordinary hold stays bright while its tail approaches the pinned head.
    /// The terminal state reduces actor alpha by 0.15 per step (/).
    pub fn opacity(&self) -> f32 {
        if self.kind == Kind::Long.code() && self.body_steps > 0 {
            // The cabinet subtracts 0.15f at each update. Its rounded alpha
            // also applies to the cap throughout all seven terminal steps.
            let steps = (1 - self.body_steps - self.c0).clamp(0, 7) as usize;
            return self.entry_alpha()
                * self.display_alpha
                * self.visibility_alpha.clamp(0.0, 1.0)
                * TERMINAL_HOLD_ALPHA[steps];
        }
        self.entry_alpha() * self.display_alpha * self.visibility_alpha.clamp(0.0, 1.0)
    }

    /// Spatial visibility multiplier at logical height `y` for notes that apply partial Hidden
    /// (`SwitchLong`). Returns `1.0` when partial Hidden is inactive.
    pub fn spatial_visibility_at(&self, y: f32) -> f32 {
        match self.hidden_target_y {
            Some(target_y) => hidden_alpha(y, target_y, self.route_side, self.waiting),
            None => 1.0,
        }
    }

    /// Smoothstep fade-in for a type-2 slider's trailing artwork measured inward from its
    /// entry line. Returns `1.0` while waiting (the head fades in over the entry beat via
    /// [`SceneNote::entry_alpha`]), for non-sliders, and beyond the fade band.
    pub fn slider_entry_alpha(&self, y: f32) -> f32 {
        if self.waiting {
            return 1.0;
        }
        let Some(entry_y) = self.slider_entry_y else {
            return 1.0;
        };
        let depth = if self.route_side == 1 {
            y - entry_y
        } else {
            entry_y - y
        };
        let t = (depth / SLIDER_ENTRY_FADE_PX).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// The validated note kind used by core consumers. The serialized `kind` field stays a raw
    /// code because it is part of the viewer's JSON contract.
    pub fn semantic_kind(&self) -> Option<Kind> {
        Kind::from_code(self.kind)
    }

    /// Whether this object uses the ordinary long-note body.
    pub fn is_long(&self) -> bool {
        self.semantic_kind().is_some_and(Kind::is_long)
    }

    /// Whether this object is a type-2 slider track.
    pub fn is_slider(&self) -> bool {
        self.semantic_kind().is_some_and(Kind::is_slider)
    }

    /// Whether this object uses the alternating switch-long body.
    pub fn is_switch_long(&self) -> bool {
        self.semantic_kind().is_some_and(Kind::is_switch_long)
    }

    /// Whether this object uses the slide note presentation.
    pub fn is_slide(&self) -> bool {
        self.semantic_kind().is_some_and(Kind::is_slide)
    }

    /// Following note index for a chain link, or `None` when the raw field carries its `-1`
    /// sentinel.
    pub fn chain_next_index(&self) -> Option<u32> {
        (self.chain_next >= 0).then_some(self.chain_next as u32)
    }
}

/// Screen geometry of the playfield at the current HI-SPEED factor.
///
/// Every value is a pixel y on the 768x1360 playfield. `line_*` are the judgement lines, `aux_*`
/// the lines the top objects arrive on, `entry_*` the bands the objects enter from. At
/// `hi_speed` 1 they are the arcade constants (1098/204/871/431/276/1026); the arcade's own
/// level model then moves the upper half by `e4c`, the lower border by `e48`, and extends the
/// shared runway to `822 + e4c`. The renderer must read the lines from here instead of
/// hardcoding them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SceneGeo {
    pub hi_speed: f32,
    /// `e50`: lower ordinary-caption inset, `min(14*s, 140)`.
    pub caption_inset: i32,
    pub line_local: i32,
    pub line_opponent: i32,
    pub aux_local: i32,
    pub aux_opponent: i32,
    pub entry_local: i32,
    pub entry_opponent: i32,
    /// Semantic border slots for wall hits and local MISS sparks; these move with HI-SPEED.
    pub border_local: i32,
    pub border_opponent: i32,
}

impl From<rbsim::Geo> for SceneGeo {
    fn from(geo: rbsim::Geo) -> SceneGeo {
        SceneGeo {
            hi_speed: geo.speed(),
            caption_inset: geo.e50(),
            line_local: geo.judge_line(1),
            line_opponent: geo.judge_line(0),
            aux_local: geo.aux_line(1),
            aux_opponent: geo.aux_line(0),
            entry_local: geo.entry_line(1),
            entry_opponent: geo.entry_line(0),
            // `Geo::border_line` follows the original border-slot side numbering, which is
            // reversed from the screen-half names used by this scene: side 0 is the lower
            // border and side 1 the upper border.
            border_local: geo.border_line(0),
            border_opponent: geo.border_line(1),
        }
    }
}

impl Default for SceneGeo {
    /// The arcade geometry (`hi_speed` 1), also the right lines for a blank, chart-less screen.
    fn default() -> SceneGeo {
        rbsim::Geo::arcade().into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImpactKind {
    Hit,
    Slide,
    Keep,
    Damage,
}

/// A judgement effect persists independently of the actor that triggered it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneImpact {
    pub kind: ImpactKind,
    pub age: i32,
    pub x: i32,
    pub y: i32,
    pub upper: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageDamage {
    pub age: i32,
    pub red: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallReflection {
    pub x: i32,
    pub y: i32,
    pub red: bool,
    pub age: i32,
}

/// One local TOP assist beam. scrubs a 60-step cycle and sets
/// opacity in integer percent in the 90 steps before the object's arrival.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopAssist {
    pub x: i32,
    pub upper: bool,
    pub tick: i32,
    pub alpha_percent: i32,
}

impl TopAssist {
    pub fn from_countdown(remaining: i32, column: usize, half: PlayfieldHalf) -> Option<Self> {
        if !(1..=90).contains(&remaining) {
            return None;
        }
        let elapsed = 90 - remaining;
        Some(Self {
            x: [128, 384, 640][column],
            upper: half == PlayfieldHalf::Upper,
            tick: elapsed % 60,
            alpha_percent: (remaining.min(elapsed) * 100 / 15).min(100),
        })
    }
}

/// One of the six caption actors on a screen half.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneCaption {
    pub grade: Grade,
    pub note: usize,
    pub frame: i32,
    pub column: usize,
    pub upper: bool,
    pub top: bool,
}

impl SceneCaption {
    pub fn ring_x(&self) -> i32 {
        [128, 384, 640][self.column]
    }

    pub fn arcade_position(&self, geo: SceneGeo) -> (f32, f32) {
        // /: quarters of the screen width for the
        // ordinary slots, TOP ring centres for the other three.
        let x = if self.top {
            self.ring_x()
        } else {
            [192, 384, 576][self.column]
        };
        let y = match (self.upper, self.top) {
            (true, true) => geo.aux_opponent + 80,
            (true, false) => geo.line_opponent + 80,
            (false, true) => geo.aux_local - 70,
            // : only the lower ordinary lanes subtract e50. The lower TOP
            // rows and both upper rows use the fixed 70/80 offsets.
            (false, false) => geo.line_local - 70 - geo.caption_inset,
        };
        (x as f32, y as f32)
    }
}

/// One side's no-miss effect. Beam origins are the terminal chart slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoMissEffect {
    pub age: i32,
    pub excellent: bool,
    pub beams: [(i32, i32); 5],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReflecFlight {
    pub x: i32,
    pub y: i32,
    pub angle: f32,
    pub age: i32,
    pub red: bool,
    pub top: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReflecParticle {
    pub x: i32,
    pub y: i32,
    pub start: i32,
    pub variant: usize,
    pub red: bool,
}

/// One player’s ordinary-mode HUD counters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoreReadout {
    pub score: u32,
    pub combo: u32,
    pub unbroken: bool,
}

/// One fixed touch-judgement zone (`rbsim::judge_zones`): the rectangle a press is judged in
/// for an ordinary tap standing on its arrival point. Product extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneJudgeZone {
    /// The zone lies on the upper half of the screen; solo play only ever has the lower half.
    pub upper: bool,
    /// The zone of the TOP objects, standing on a judgement ring instead of a lane on the
    /// judgement line.
    pub top: bool,
    /// Inclusive playfield pixels `[x0, x1, y0, y1]`.
    pub rect: [i32; 4],
}

impl From<rbsim::JudgeZone> for SceneJudgeZone {
    fn from(zone: rbsim::JudgeZone) -> SceneJudgeZone {
        SceneJudgeZone {
            upper: zone.route_side == 0,
            top: zone.top,
            rect: [zone.rect.x0, zone.rect.x1, zone.rect.y0, zone.rect.y1],
        }
    }
}

/// One dashed outline (`rbsim::judge_outlines`): the rectangle a press is judged in for a long
/// note or a slide standing on its arrival point. Product extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneJudgeOutline {
    /// A long note's rectangle; otherwise a slide's.
    pub long: bool,
    /// Inclusive playfield pixels `[x0, x1, y0, y1]`.
    pub rect: [i32; 4],
}

impl From<rbsim::JudgeOutline> for SceneJudgeOutline {
    fn from(outline: rbsim::JudgeOutline) -> SceneJudgeOutline {
        SceneJudgeOutline {
            long: outline.shape == rbsim::OutlineShape::Long,
            rect: [
                outline.rect.x0,
                outline.rect.x1,
                outline.rect.y0,
                outline.rect.y1,
            ],
        }
    }
}

/// Full-width vertical curtain visibility mask for the Flashlight mod, in logical playfield
/// coordinates (768x1360).
///
/// In single play (`upper_reveal_y == None`), everything above `lower_reveal_y` is covered in
/// pure black (fading over `feather` pixels into the visible lower half around the judgement
/// line). In dual play (`upper_reveal_y == Some(_)`), the middle band between `upper_reveal_y`
/// and `lower_reveal_y` is obscured so both the upper and lower judgement lines remain visible.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SceneFlashlight {
    pub lower_reveal_y: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upper_reveal_y: Option<f32>,
    pub feather: f32,
}

/// Everything a renderer needs for one frame.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    pub frame: i32,
    #[serde(skip_serializing)]
    pub difficulty: rbchart::Difficulty,
    #[serde(skip_serializing)]
    pub stage_tick: i32,
    #[serde(skip_serializing)]
    pub background_alpha_percent: u8,
    /// Age of the second background movie, starting on the update after crossing 70%.
    #[serde(skip_serializing)]
    pub background_change_tick: Option<i32>,
    #[serde(skip_serializing)]
    pub ready_tick: Option<i32>,
    /// Continuous play time supplied by the caller, seconds.
    pub time_s: f64,
    pub bpm: f64,
    #[serde(skip_serializing)]
    pub beat_pulse: f32,
    #[serde(skip_serializing)]
    pub judge_line_center_percent: u8,
    #[serde(skip_serializing)]
    pub judge_line_glow_percent: u8,
    /// Viewer transport multiplier. The core default is one and the caller may change it.
    pub speed: f32,
    /// HI-SPEED geometry the runtime table was built with.
    pub geo: SceneGeo,
    /// Current opponent gauge.
    pub opponent_gauge: i32,
    /// Local and rival Just Reflec charge after the fixed-step display update.
    pub display_gauges: Option<[i32; 2]>,
    /// Gauge rule of this play (`request +0x434`, stage `+0x33b0`). The HARD HUD and the
    /// DANGER layer select on it; it is never derived from the chart difficulty.
    #[serde(skip_serializing)]
    pub gauge_mode: GaugeMode,
    /// HARD/HP life readouts per side (0 local, 1 rival) in tenths. Tracked for every rule
    /// like the arcade; only the HARD HUD renders them.
    #[serde(skip_serializing)]
    pub life: [Life; 2],
    /// HARD failure: chart steps since the local life reached zero. `None` while alive or
    /// under the standard CLEAR gauge. Draws `gmparts/shutter` (``, ).
    #[serde(skip_serializing)]
    pub failed_age: Option<i32>,
    /// Chart steps since the local player last hit a bigbang (slide) object, the trigger of
    /// the HUD shake. `None` until the first one.
    #[serde(skip_serializing)]
    pub bigbang_hit_age: Option<i32>,
    #[serde(skip_serializing)]
    pub score_readouts: [Option<ScoreReadout>; 2],
    pub clear_display: i32,
    #[serde(skip_serializing)]
    pub judge_counts: [u32; 5],
    pub achievement_tenths: u32,
    /// Legacy viewer diagnostic indicating a full opponent gauge (500).
    pub opponent_reflect_active: bool,
    pub notes: Vec<SceneNote>,
    #[serde(skip_serializing)]
    pub reflec_flights: Vec<ReflecFlight>,
    #[serde(skip_serializing)]
    pub reflec_particles: Vec<ReflecParticle>,
    #[serde(skip_serializing)]
    pub impacts: Vec<SceneImpact>,
    /// Last visible damage on the upper and lower borders, independent of the hit pool.
    #[serde(skip_serializing)]
    pub stage_damage: [Option<StageDamage>; 2],
    #[serde(skip_serializing)]
    pub no_miss: [Option<NoMissEffect>; 2],
    #[serde(skip_serializing)]
    pub wall_reflections: Vec<WallReflection>,
    #[serde(skip_serializing)]
    pub top_assists: Vec<TopAssist>,
    #[serde(skip_serializing)]
    pub captions: Vec<SceneCaption>,
    /// Fixed touch-judgement zones of the halves the local player plays, for the renderer's
    /// judgement-area overlay. Product extension: [`SceneJudgeZone`] says what a zone is. The
    /// renderer paints them as given and must not recompute them, or the drawn area could
    /// disagree with what the judgement accepts. Preview judges nothing and reports none.
    #[serde(skip_serializing)]
    pub judge_zones: Vec<SceneJudgeZone>,
    /// The long-note and slide rectangles of the same halves, drawn as dashed outlines next to
    /// the zones. Product extension: [`SceneJudgeOutline`] says what one is. Empty in Preview.
    #[serde(skip_serializing)]
    pub judge_outlines: Vec<SceneJudgeOutline>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_lane_guide: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_judge_overlays: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_notes: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flashlight: Option<SceneFlashlight>,
}

#[cfg(test)]
mod tests {
    use super::{SceneCaption, SceneGeo, SceneNote, SLIDER_ENTRY_FADE_PX, TERMINAL_HOLD_ALPHA};
    use rbchart::Kind;
    use rbsim::Grade;

    fn note(kind: u8) -> SceneNote {
        SceneNote {
            collection_head: None,
            collection_points: Vec::new(),
            index: 0,
            kind,
            head_kind: Kind::from_code(kind).unwrap_or(Kind::Tap),
            age: 0,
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
            local: true,
            display_alpha: 1.0,
            route_side: 1,
            red: true,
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

    #[test]
    fn slider_entry_alpha_ramps_from_the_entry_line_into_each_half() {
        let mut upper = note(Kind::Slider.code());
        upper.route_side = 0;
        upper.slider_entry_y = Some(1026.0);
        assert_eq!(upper.slider_entry_alpha(1026.0), 0.0);
        assert_eq!(upper.slider_entry_alpha(1100.0), 0.0);
        assert!((upper.slider_entry_alpha(1026.0 - SLIDER_ENTRY_FADE_PX) - 1.0).abs() < 1e-6);
        assert_eq!(upper.slider_entry_alpha(204.0), 1.0);
        assert!((upper.slider_entry_alpha(1026.0 - 0.5 * SLIDER_ENTRY_FADE_PX) - 0.5).abs() < 1e-5);
        // The entry beat fades the waiting head via `entry_alpha`, not the spatial band.
        upper.waiting = true;
        assert_eq!(upper.slider_entry_alpha(1026.0), 1.0);

        let mut lower = note(Kind::Slider.code());
        lower.route_side = 1;
        lower.slider_entry_y = Some(276.0);
        assert_eq!(lower.slider_entry_alpha(276.0), 0.0);
        assert_eq!(lower.slider_entry_alpha(100.0), 0.0);
        assert!((lower.slider_entry_alpha(276.0 + SLIDER_ENTRY_FADE_PX) - 1.0).abs() < 1e-6);
        assert_eq!(lower.slider_entry_alpha(1098.0), 1.0);

        // Non-sliders (no entry line) stay fully opaque.
        let tap = note(Kind::Tap.code());
        assert_eq!(tap.slider_entry_alpha(1026.0), 1.0);
    }

    #[test]
    fn scene_note_opacity_applies_entry_hold_fade_and_opponent_alpha() {
        let mut tap = note(Kind::Tap.code());
        tap.local = false;
        tap.display_alpha = 0.4;
        assert_eq!(tap.opacity(), 0.4);
        tap.waiting = true;
        tap.age = 5;
        tap.hold_beat_steps = 10.0;
        assert_eq!(tap.opacity(), 0.2);

        let mut hold = note(Kind::Long.code());
        hold.local = false;
        hold.display_alpha = 0.7;
        hold.body_steps = 10;
        hold.c0 = -1;
        assert_eq!(hold.opacity(), 0.7 * TERMINAL_HOLD_ALPHA[0]);
    }

    #[test]
    fn semantic_kind_is_the_single_scene_kind_decoder() {
        assert_eq!(note(Kind::Tap.code()).semantic_kind(), Some(Kind::Tap));
        assert_eq!(note(Kind::Long.code()).semantic_kind(), Some(Kind::Long));
        assert_eq!(note(Kind::Slide.code()).semantic_kind(), Some(Kind::Slide));
        assert_eq!(
            note(Kind::Slider.code()).semantic_kind(),
            Some(Kind::Slider)
        );
        assert_eq!(
            note(Kind::SwitchLong.code()).semantic_kind(),
            Some(Kind::SwitchLong)
        );
        assert_eq!(note(5).semantic_kind(), None);

        let mut chained = note(Kind::Tap.code());
        chained.chain_next = 3;
        assert_eq!(chained.chain_next_index(), Some(3));
        chained.chain_next = -1;
        assert_eq!(chained.chain_next_index(), None);
    }

    #[test]
    fn terminal_hold_alpha_table_matches_repeated_subtraction() {
        let mut expected = 1.0_f32;
        for &actual in &TERMINAL_HOLD_ALPHA {
            assert_eq!(actual.to_bits(), expected.to_bits());
            expected = (expected - 0.15).max(0.0);
        }
        let mut hold = note(Kind::Long.code());
        hold.body_steps = 20;
        hold.c0 = 1 - hold.body_steps;
        assert_eq!(hold.opacity(), 1.0);
        hold.c0 = 1 - hold.body_steps - 3;
        assert_eq!(hold.opacity(), TERMINAL_HOLD_ALPHA[3]);
        hold.c0 = 1 - hold.body_steps - 7;
        assert_eq!(hold.opacity(), 0.0);
        hold.c0 = 1 - hold.body_steps - 20;
        assert_eq!(hold.opacity(), 0.0);
    }

    #[test]
    fn lower_ordinary_captions_follow_the_hi_speed_inset() {
        let arcade = SceneGeo::from(rbsim::Geo::arcade());
        let fast = SceneGeo::from(rbsim::Geo::from_level(10).expect("valid HI-SPEED level"));
        assert_eq!((arcade.caption_inset, fast.caption_inset), (0, 140));
        assert_eq!((arcade.border_local, fast.border_local), (1222, 1346));
        assert_eq!((arcade.border_opponent, fast.border_opponent), (80, -814));
        let caption = |upper, top| SceneCaption {
            grade: Grade::Good,
            note: 0,
            frame: 0,
            column: 1,
            upper,
            top,
        };
        assert_eq!(caption(false, false).arcade_position(arcade).1, 1028.0);
        assert_eq!(caption(false, false).arcade_position(fast).1, 888.0);
        // applies e50 only to the lower ordinary lanes.
        assert_eq!(caption(false, true).arcade_position(fast).1, 801.0);
        assert_eq!(caption(true, false).arcade_position(fast).1, -610.0);
        assert_eq!(caption(true, true).arcade_position(fast).1, -383.0);
    }
}
