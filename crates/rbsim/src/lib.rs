//! RecollectBeat play simulation core.
//!
//! Scope (see `docs/tech-profile.md` for the verified behavior; design decisions and the knowledge
//! ledger are kept in the local workspace): one song, the local player's
//! side plus a hidden opponent, stepped at the game's own 60 Hz logic rate. The core never reads the
//! wall clock, a device or a display refresh rate: every step is caused by its caller
//! (contract F17), so the same inputs always produce the same judgement log.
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
//! * [`geometry`] — screen constants and the slot pixel tables, plus the viewer/product HI-SPEED
//!   scaling (`Geo`): the opponent half recedes rigidly so the entry runway multiplies by k
//!   while the local half's lines and the flight time are unchanged. speed = 1 is the only
//!   geometry the arcade uses;
//! * [`rng`] — the load-time xorshift128 and destination-area maker.
//!
//! Explicitly not implemented:
//!
//! * Just Reflec: the gesture condition is unresolved (ledger K64); no gauge is spent and no
//!   bonus points are granted;
//! * the request's top-position randomisation options 1/2/3 (`request+0x430`); the verified runs
//!   use option 0;
//! * the second sway point that some reflected objects carry (ledger K44); the fields that
//!   select it are not decoded;
//! * the post-hit bounce route of a judged object (the route rewrite at `FUN_1015a970`); the
//!   simulation removes a judged object, which is all a play simulation needs. Long bodies are
//!   the exception that matters for play: their head pins at the target point on the step its
//!   `c0` reaches 0 and stays there — hit or not — for the rest of the hold (ledger K62⑤,
//!   confirmed by the run1 sampler on untouched long notes). Switch-long objects use the same
//!   pin as an inference from the type-1 evidence (no verified run contains a type 4 object);
//! * the switch long note body is implemented from the single-source description (ledger K51)
//!   and is not covered by any verified run.

pub mod actor;
pub mod geometry;
pub mod judge;
pub mod rng;
pub mod route;
pub mod runtime;
pub mod score;
pub mod sim;

pub use actor::Actor;
pub use geometry::{
    entry_point, judge_line, lane_slot_from_x, slot_point, xslot, yslot, Geo, LINE_1P, LINE_2P,
    SCREEN_H, SCREEN_W,
};
pub use judge::{Grade, Windows, WINDOWS_A, WINDOWS_B};
pub use rng::{AreaMaker, Rng};
pub use route::{build_route, segments, sway_slot, Route, Segment};
pub use runtime::{BpmPoint, Runtime, RuntimeNote};
pub use score::{gauge_tier, PlayerState};
pub use sim::{
    hold_tick_count, EventKind, JudgementEvent, JudgementLog, OnTimeOpponent, OpponentOutcome,
    OpponentPolicy, Sim, StepReport, Touch,
};
