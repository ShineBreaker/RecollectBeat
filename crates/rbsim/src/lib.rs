//! RecollectBeat play simulation core.
//!
//! Scope: one song, the local player's side plus a hidden opponent, stepped at a fixed
//! 60 Hz logic rate. The core never reads the wall clock, a device or a display refresh
//! rate: every step is caused by its caller, so the same inputs always produce the same
//! judgement log.
//!
//! The modules follow the game's own layering:
//!
//! * [`runtime`] — chart load: milliseconds to steps, lane assignment (random lanes, chain
//!   inheritance, top slots), source-object entry points, the BPM timeline;
//! * [`route`] — route templates and the per-step velocity table;
//! * [`actor`] — one object in flight (spawn, waiting phase, stepping);
//! * [`judge`] — timing windows, grades, touch rectangles, timing buckets;
//! * [`score`] — score, gauge, counters;
//! * [`sim`] — the simulation itself, the opponent policy and the judgement log;
//! * [`geometry`] — screen constants and the slot pixel tables, including the HI-SPEED
//!   option geometry (`Geo`): raw level `s = 0..=20`, displayed `x1.0..x3.0`, with the upper
//!   half receding by `e4c`, the lower border growing by `e48`, and the pass lines following the
//!   moving borders;
//! * [`rng`] — the load-time xorshift128 and destination-area maker.
//!
//!   Explicitly not implemented:
//!
//! * the CPU's choice to send Just Reflec and propagation to chained actors. The local
//!   JUST swipe, its gauge cost, bonus and rebuilt flight are implemented;
//! * the request's top-position randomisation options 1/2/3; verified runs use option 0;
//! * the generic route-kind rewrite triggers. An ordinary judged source does not rewrite
//!   its own route: it disappears and a reflection child spawns in another actor slot at
//!   the source's target point (measured 2026-12-08, note 355 → 368). The local Just
//!   Reflec rewrite path is implemented separately. Long bodies are the exception that
//!   matters for play: their head pins at the target point on the step its `c0` reaches 0
//!   and stays there — hit or not — for the rest of the hold (confirmed by sampler
//!   evidence on untouched long notes). Switch-long objects use the same pin as an
//!   inference from the type-1 evidence (no verified run contains a type 4 object);
//! * the switch long note body is implemented from the single-source description
//!   and is not covered by any verified run.

pub mod actor;
pub mod geometry;
pub mod judge;
pub mod mods;
pub mod report;
pub mod rng;
pub mod route;
pub mod runtime;
pub mod score;
pub mod sim;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectPosition {
    Bottom,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenHalf {
    Upper,
    Lower,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteHand {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneReservation {
    LaneOnly,
    Adjacent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteDuration {
    Brief,
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactState {
    Held,
    Released,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationMode {
    Standard,
    AutoPlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchPointOrder {
    Intermediate,
    Last,
}

pub use actor::Actor;
pub use geometry::{lane_slot_from_x, xslot, Geo, LINE_1P, LINE_2P, SCREEN_H, SCREEN_W};
pub use judge::{
    judge_outlines, judge_zones, Grade, JudgeArea, JudgeOutline, JudgeZone, OutlineShape, Rect,
    Windows, JUDGE_AREA_DEFAULT_PERCENT, JUDGE_AREA_MAX_PERCENT, JUDGE_AREA_MIN_PERCENT, WINDOWS_A,
    WINDOWS_B,
};
pub use mods::{
    rate_multiplier, ModFailure, Mods, ModsSnapshot, PitchMode, RateConfig, RateKind, RateSnapshot,
};
pub use report::RunReport;
pub use rng::{AreaMaker, Rng};
pub use runtime::{BpmPoint, Runtime, RuntimeNote, SliderPoint};
pub use score::{gauge_tier, GaugeMode, Life, PlayerState, ResultRate};
pub use sim::{
    hold_tick_count, CpuOpponent, EventKind, JudgementEvent, JudgementLog, LocalPressProbe,
    OnTimeOpponent, OpponentOutcome, OpponentPolicy, Sim, StepReport, Touch,
};
