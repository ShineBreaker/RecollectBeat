//! Playback engines used by the external time cursor.
//!
//! The game engine delegates to `rbsim::Sim`; preview mode advances the same actor routes without
//! judgement. Both engines expose the small stepping contract needed by `Playback`.

use rbsim::{Actor, JudgementEvent, OnTimeOpponent, PlayerState, Runtime, Sim};

use super::{Mode, TrailStore};

pub(super) enum Engine {
    Game(Box<Sim>),
    Preview(PreviewEngine),
}

impl Engine {
    pub(super) fn build(runtime: &Runtime, first_frame: i32, mode: Mode) -> Engine {
        match mode {
            Mode::Game => Engine::Game(Box::new(Sim::new(
                runtime.clone(),
                first_frame,
                Box::new(OnTimeOpponent),
            ))),
            Mode::Auto => Engine::Game(Box::new(Sim::new_autoplay(runtime.clone(), first_frame))),
            Mode::Preview => Engine::Preview(PreviewEngine::new(runtime, first_frame)),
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

    pub(super) fn step_to(&mut self, target: i32, runtime: &Runtime, trails: &mut TrailStore) {
        match self {
            Engine::Game(sim) => {
                while sim.frame() < target {
                    sim.step(&[]);
                    trails.record(sim.frame(), sim.actors());
                    sim.compact_dead_actors();
                }
            }
            Engine::Preview(preview) => {
                while preview.frame < target {
                    preview.step(runtime);
                    trails.record(preview.frame, &preview.actors);
                }
            }
        }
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
        let mut spawn_order: Vec<usize> = (0..runtime.len()).collect();
        spawn_order.sort_by_key(|&i| (runtime.note(i).start_frames, i));
        PreviewEngine {
            actors: Vec::with_capacity(runtime.len()),
            spawn_order,
            cursor: 0,
            frame: first_frame - 1,
        }
    }

    fn step(&mut self, runtime: &Runtime) {
        self.frame += 1;
        let frame = self.frame;
        for actor in &mut self.actors {
            let note = runtime.note(actor.note_index);
            actor.advance(frame, runtime.bpm_at(note.arrival()), note.is_source);
        }
        while self.cursor < self.spawn_order.len() {
            let index = self.spawn_order[self.cursor];
            let note = runtime.note(index);
            if note.start_frames > frame {
                break;
            }
            self.actors.push(Actor::spawn(note, frame));
            self.cursor += 1;
        }
    }
}
