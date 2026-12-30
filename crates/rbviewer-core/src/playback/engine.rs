//! Playback engines used by the external time cursor.
//!
//! The game engine delegates to `rbsim::Sim`; preview mode advances the same actor routes without
//! judgement. Both engines expose the small stepping contract needed by `Playback`.

use rbsim::{Actor, JudgementEvent, OnTimeOpponent, PlayerState, Runtime, Sim};

use super::input::PointerTracker;
use super::{Mode, MotionHistory};

pub(super) enum Engine {
    Game(Box<Sim>),
    Preview(PreviewEngine),
}

impl Engine {
    pub(super) fn set_opponent_level(&mut self, level: u8) {
        if let Engine::Game(sim) = self {
            sim.set_opponent_level(level);
        }
    }

    pub(super) fn set_infinite_just_reflec(&mut self, enabled: bool) {
        if let Engine::Game(sim) = self {
            sim.set_infinite_just_reflec(enabled);
        }
    }

    pub(super) fn set_legacy_scoring(&mut self, legacy: bool) {
        if let Engine::Game(sim) = self {
            sim.set_legacy_scoring(legacy);
        }
    }

    pub(super) fn set_opponent_just_reflec(&mut self, enabled: bool) {
        if let Engine::Game(sim) = self {
            sim.set_opponent_just_reflec(enabled);
        }
    }

    /// Build the engine of one playback configuration. `judge_area` is the product extension
    /// that scales every touch judgement rectangle; Preview never judges and ignores it.
    pub(super) fn build(
        runtime: &Runtime,
        first_frame: i32,
        mode: Mode,
        gauge_mode: rbsim::GaugeMode,
        judge_area: rbsim::JudgeArea,
        mods: rbsim::Mods,
        chart_duration_s: f64,
    ) -> Engine {
        let mut engine = match mode {
            Mode::Game => Engine::Game(Box::new(Sim::new(
                runtime.clone(),
                first_frame,
                Box::new(OnTimeOpponent),
            ))),
            Mode::Auto => Engine::Game(Box::new(Sim::new_autoplay(runtime.clone(), first_frame))),
            Mode::Preview => Engine::Preview(PreviewEngine::new(runtime, first_frame)),
        };
        if let Engine::Game(sim) = &mut engine {
            sim.set_gauge_mode(gauge_mode);
            sim.set_judge_area(judge_area);
            sim.set_mods(mods);
            sim.set_chart_duration_s(chart_duration_s);
        }
        engine
    }

    pub(super) fn set_mods(&mut self, mods: rbsim::Mods) {
        if let Engine::Game(sim) = self {
            sim.set_mods(mods);
        }
    }

    /// The fixed touch-judgement zones of the local halves
    /// (`rbsim::Sim::judge_zones`). Preview judges nothing, so it reports none.
    pub(super) fn judge_zones(&self) -> Vec<rbsim::JudgeZone> {
        match self {
            Engine::Game(sim) => sim.judge_zones(),
            Engine::Preview(_) => Vec::new(),
        }
    }

    /// The long-note and slide rectangles of the same halves
    /// (`rbsim::Sim::judge_outlines`); empty in Preview for the same reason.
    pub(super) fn judge_outlines(&self) -> Vec<rbsim::JudgeOutline> {
        match self {
            Engine::Game(sim) => sim.judge_outlines(),
            Engine::Preview(_) => Vec::new(),
        }
    }

    pub(super) fn mod_failure(&self) -> Option<rbsim::ModFailure> {
        match self {
            Engine::Game(sim) => sim.mod_failure(),
            Engine::Preview(_) => None,
        }
    }

    pub(super) fn mod_failure_frame(&self) -> Option<i32> {
        match self {
            Engine::Game(sim) => sim.mod_failure_frame(),
            Engine::Preview(_) => None,
        }
    }

    pub(super) fn frame(&self) -> i32 {
        match self {
            Engine::Game(sim) => sim.frame(),
            Engine::Preview(preview) => preview.frame,
        }
    }

    pub(super) fn actors(&self) -> &[Actor] {
        match self {
            Engine::Game(sim) => sim.actors(),
            Engine::Preview(preview) => &preview.actors,
        }
    }

    pub(super) fn players(&self) -> Option<&[PlayerState; 2]> {
        match self {
            Engine::Game(sim) => Some(sim.players()),
            Engine::Preview(_) => None,
        }
    }

    pub(super) fn judgement_events(&self) -> &[JudgementEvent] {
        match self {
            Engine::Game(sim) => sim.log().events(),
            Engine::Preview(_) => &[],
        }
    }

    pub(super) fn judgement_hash(&self) -> Option<u64> {
        match self {
            Engine::Game(sim) => Some(sim.log().hash()),
            Engine::Preview(_) => None,
        }
    }

    /// Step until the engine reaches `target`. With `input`, every step entering a frame is fed
    /// the touches due for that frame (Game mode only; AutoPlay judges by itself and Preview
    /// does not judge).
    pub(super) fn step_to(
        &mut self,
        target: i32,
        runtime: &Runtime,
        dual: bool,
        trails: &mut MotionHistory,
        mut input: Option<&mut PointerTracker>,
    ) -> Result<(), String> {
        match self {
            Engine::Game(sim) => {
                while sim.frame() < target {
                    let touches = match input.as_deref_mut() {
                        Some(tracker) if !sim.autoplay() => tracker.step_touches(sim.frame() + 1),
                        _ => &[],
                    };
                    sim.step(touches)?;
                    trails.record(sim.frame(), sim.actors(), runtime)?;
                    trails.record_flashlight(sim.players()[0].combo, dual);
                    sim.compact_dead_actors();
                }
            }
            Engine::Preview(preview) => {
                while preview.frame < target {
                    preview.step(runtime)?;
                    trails.record(preview.frame, &preview.actors, runtime)?;
                    trails.record_flashlight(0, dual);
                    preview.actors.retain(|actor| actor.alive);
                }
            }
        }
        Ok(())
    }
}

/// Preview driver: every note is spawned at its chart start, nothing is judged, and an object is
/// culled once its route has been traversed. This is a chart-reading view, not the game.
pub(super) struct PreviewEngine {
    pub(super) actors: Vec<Actor>,
    spawn_order: Vec<usize>,
    cursor: usize,
    pub(super) frame: i32,
}

impl PreviewEngine {
    fn new(runtime: &Runtime, first_frame: i32) -> PreviewEngine {
        let spawn_order = runtime.spawn_order();
        PreviewEngine {
            actors: Vec::new(),
            spawn_order,
            cursor: 0,
            frame: first_frame - 1,
        }
    }

    fn step(&mut self, runtime: &Runtime) -> Result<(), String> {
        self.frame += 1;
        let frame = self.frame;
        for actor in &mut self.actors {
            let note = runtime.note(actor.note_index);
            actor.advance(frame, runtime.bpm_at(note.arrival()))?;
            actor.alive = !super::scene_render::preview_finished(actor, note);
        }
        while self.cursor < self.spawn_order.len() {
            let index = self.spawn_order[self.cursor];
            let note = runtime.note(index);
            if note.start_frames > frame {
                break;
            }
            self.actors.push(Actor::spawn(note, frame)?);
            self.cursor += 1;
        }
        Ok(())
    }
}
