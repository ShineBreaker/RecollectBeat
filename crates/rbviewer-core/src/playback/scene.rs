//! Scene extraction from the playback engine.

use crate::scene::Scene;

use super::scene_render::{preview_visible, scene_note};
use super::Playback;

impl Playback {
    /// Current visible scene. In game mode this is the real object list; in preview mode it is the
    /// chart-reader list.
    pub fn scene(&self) -> Scene {
        let mut notes = Vec::new();
        let players = self.engine.players();
        let (opponent_gauge, opponent_reflect_active) = players
            .map(|players| (players[1].gauge, players[1].gauge >= 500))
            .unwrap_or((0, false));
        let actors = self.engine.actors();
        if players.is_some() {
            let gold_index = if opponent_reflect_active {
                actors
                    .iter()
                    .filter(|actor| {
                        actor.alive && !actor.head_done && !self.visuals[actor.note_index].local
                    })
                    .min_by_key(|actor| actor.c0)
                    .map(|actor| actor.note_index)
            } else {
                None
            };
            let frame = self.engine.frame();
            for actor in actors {
                if !actor.alive {
                    continue;
                }
                let visual = &self.visuals[actor.note_index];
                if !visual.local && !self.options.show_opponent {
                    continue;
                }
                notes.push(scene_note(
                    actor,
                    visual,
                    self.runtime.note(actor.note_index),
                    gold_index == Some(actor.note_index),
                    &self.trails,
                    frame,
                    self.point_events.get(&actor.note_index).map(Vec::as_slice),
                ));
            }
        } else {
            let frame = self.engine.frame();
            for actor in actors {
                if !preview_visible(actor, self.runtime.note(actor.note_index)) {
                    continue;
                }
                notes.push(scene_note(
                    actor,
                    &self.visuals[actor.note_index],
                    self.runtime.note(actor.note_index),
                    false,
                    &self.trails,
                    frame,
                    None,
                ));
            }
        }
        Scene {
            frame: self.engine.frame(),
            time_s: self.time_s,
            bpm: self.runtime.bpm_at(self.engine.frame()),
            speed: self.visual_speed,
            geo: self.runtime.geo().into(),
            opponent_gauge,
            opponent_reflect_active,
            notes,
        }
    }
}
