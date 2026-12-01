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
        let game_mode = players.is_some();
        let (opponent_gauge, opponent_reflect_active) = players
            .map(|players| (players[1].gauge, players[1].gauge >= 500))
            .unwrap_or((0, false));
        let actors = self.engine.actors();
        let gold_index = if game_mode && opponent_reflect_active {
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
        let show_opponent = self.options.shows_opponent();
        for actor in actors {
            let note = self.runtime.note(actor.note_index);
            let visual = &self.visuals[actor.note_index];
            let visible = if game_mode {
                actor.alive && (visual.local || show_opponent)
            } else {
                preview_visible(actor, note)
            };
            if !visible {
                continue;
            }
            let point_events = if game_mode {
                self.point_events.get(&actor.note_index).map(Vec::as_slice)
            } else {
                None
            };
            notes.push(scene_note(
                actor,
                visual,
                note,
                gold_index == Some(actor.note_index),
                &self.trails,
                frame,
                point_events,
            ));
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
