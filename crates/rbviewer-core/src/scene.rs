//! Flat render scene: what is visible at one logic step, with no sim internals.

use serde::Serialize;

pub use rbchart::Kind;

/// One visible object. Positions are the game's rounded pixel coordinates in the 768x1360
/// playfield (`x` right, `y` down), exactly the values in the object record's `+0x64/+0x68`.
#[derive(Debug, Clone, Serialize)]
pub struct SceneNote {
    /// Index into the chart's note array.
    pub index: u32,
    /// Chart kind: 0 tap, 1 long, 3 slide, 4 switch long.
    pub kind: u8,
    /// Chart width flag (`isset`): widens the object's judgement rectangle in the arcade. It is
    /// not a sprite selector — wide notes fly as ordinary round notes.
    pub isset: u8,
    pub top: bool,
    /// True for the local player's half (`+0x148 == 0`). In dual play every object is local,
    /// so renderers that need the screen half must use `route_side` instead.
    pub local: bool,
    /// Screen half the object flies in: 0 upper, 1 lower. Matches `local` inverted in single
    /// play; in dual play it is the chart half (0 upper, 1 lower) because every object is
    /// local there.
    pub route_side: u8,
    /// Presentation colour identity: true for the red chart half (side 1), false for the blue
    /// half (side 0). Object colour is a property of the chart side in the original game — the
    /// READY screen's カラーセレクト literally picks which chart half the player plays — so it
    /// does not depend on the local player's side: reflections keep their own half's colour
    /// while flying through the other half. In dual play bottom objects (side 1) are red and
    /// top objects (side 0) blue.
    pub red: bool,
    pub x: f32,
    pub y: f32,
    /// Target pixel x on the judgement line (`RuntimeNote::target_point().0`). The renderer
    /// uses it for the lane-guide beams and judgement-text anchors; -1 means unknown.
    #[serde(skip_serializing)]
    pub target_x: i32,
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
    /// Trail positions of every switch boundary point and the tail end, in point order. They
    /// form the body's milestone chain: body segments run between consecutive chain positions
    /// and alternate on/off starting from on at the head. Before a point's own spawn the trail
    /// lookup pins it at the entry, which is exactly where the body grows from.
    #[serde(skip_serializing)]
    pub switch_chain: Vec<(f32, f32)>,
    /// Draw positions of the boundary circles, or `None` where the circle is not visible: it
    /// has not spawned yet (its own start time is the head start plus its offset) or it has
    /// been consumed past the judgement line. The circle at switch point `i` displays the
    /// state of the segment it *enters*: off (X) for even indices, on for odd ones.
    #[serde(skip_serializing)]
    pub switch_marks: Vec<Option<(f32, f32)>>,
    /// Per-switch-point judgement state: `None` while the action is still undecided,
    /// `Some(true)` once kept, `Some(false)` once missed. The renderer uses it to choose the
    /// segment alpha — unjudged segments draw translucent, kept ones brighten, missed ones
    /// stay dark. In preview there is no judgement log, so points count as kept once their
    /// crossing time has passed; game mode reads the real log, including opponent play.
    #[serde(skip_serializing)]
    pub switch_point_kept: Vec<Option<bool>>,
    /// Whether the head judgement is decided, and how. Same tri-state as the points:
    /// `None` undecided, `Some(true)` hit, `Some(false)` missed.
    #[serde(skip_serializing)]
    pub head_kept: Option<bool>,
    /// One-beat length in steps at the head arrival: the type 1 body window caps at this width
    /// and longer holds slow the tail down proportionally. 0 when the chart has no BPM.
    #[serde(skip_serializing)]
    pub hold_beat_steps: f32,
    /// True after a switch head, point, or tail judgement has missed.
    #[serde(skip_serializing)]
    pub body_failed: bool,
    /// Angle in radians for the body sprite. The sprite's local long axis points down, so this
    /// aligns it with the final route segment while retaining the game's screen coordinates.
    #[serde(skip_serializing)]
    pub body_angle: f32,
}

impl SceneNote {
    /// The validated note kind used by core consumers. The serialized `kind` field stays a raw
    /// code because it is part of the viewer's JSON contract.
    pub fn semantic_kind(&self) -> Option<Kind> {
        Kind::from_code(self.kind)
    }

    /// Whether this object uses the ordinary long-note body.
    pub fn is_long(&self) -> bool {
        self.semantic_kind().is_some_and(Kind::is_long)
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
/// the lines the top objects arrive on, `entry_*` the horizontal bands the objects spawn in. At
/// `hi_speed` 1 they are the arcade constants (1098/204/871/431/276/1026); higher factors recede
/// the opponent half rigidly (by 822 * (k - 1) px) while the local half keeps its arcade pixels,
/// stretching every bottom object's runway to 822 * k px in the same unchanged flight time — a
/// viewer extension, not an arcade behaviour. The renderer must read the lines from here instead
/// of hardcoding them, or the geometry and the simulation disagree as soon as the factor changes.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct SceneGeo {
    pub hi_speed: f32,
    pub line_local: i32,
    pub line_opponent: i32,
    pub aux_local: i32,
    pub aux_opponent: i32,
    pub entry_local: i32,
    pub entry_opponent: i32,
}

impl From<rbsim::Geo> for SceneGeo {
    fn from(geo: rbsim::Geo) -> SceneGeo {
        SceneGeo {
            hi_speed: geo.speed(),
            line_local: geo.judge_line(1),
            line_opponent: geo.judge_line(0),
            aux_local: geo.aux_line(1),
            aux_opponent: geo.aux_line(0),
            entry_local: geo.entry_line(1),
            entry_opponent: geo.entry_line(0),
        }
    }
}

impl Default for SceneGeo {
    /// The arcade geometry (`hi_speed` 1), also the right lines for a blank, chart-less screen.
    fn default() -> SceneGeo {
        rbsim::Geo::arcade().into()
    }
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
    /// HI-SPEED geometry the runtime table was built with.
    pub geo: SceneGeo,
    /// Current opponent gauge, exposed for the special-note and HUD renderers.
    pub opponent_gauge: i32,
    /// Whether the opponent has an armed special note in this frame.
    pub opponent_reflect_active: bool,
    pub notes: Vec<SceneNote>,
}

#[cfg(test)]
mod tests {
    use super::SceneNote;
    use rbchart::Kind;

    fn note(kind: u8) -> SceneNote {
        SceneNote {
            index: 0,
            kind,
            isset: 0,
            top: false,
            local: true,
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
            accelerated: false,
            route_speed: 0.0,
            switch_on: false,
            body_steps: 0,
            body_px: 0.0,
            body_visible_px: 0.0,
            tail_pos: None,
            body_window_steps: 0.0,
            switch_points: Vec::new(),
            switch_chain: Vec::new(),
            switch_marks: Vec::new(),
            switch_point_kept: Vec::new(),
            head_kept: None,
            hold_beat_steps: 0.0,
            body_failed: false,
            body_angle: 0.0,
        }
    }

    #[test]
    fn semantic_kind_is_the_single_scene_kind_decoder() {
        assert_eq!(note(Kind::Tap.code()).semantic_kind(), Some(Kind::Tap));
        assert_eq!(note(Kind::Long.code()).semantic_kind(), Some(Kind::Long));
        assert_eq!(note(Kind::Slide.code()).semantic_kind(), Some(Kind::Slide));
        assert_eq!(
            note(Kind::SwitchLong.code()).semantic_kind(),
            Some(Kind::SwitchLong)
        );
        assert_eq!(note(2).semantic_kind(), None);

        let mut chained = note(Kind::Tap.code());
        chained.chain_next = 3;
        assert_eq!(chained.chain_next_index(), Some(3));
        chained.chain_next = -1;
        assert_eq!(chained.chain_next_index(), None);
    }
}
