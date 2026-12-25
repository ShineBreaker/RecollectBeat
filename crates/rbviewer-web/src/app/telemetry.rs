use rbviewer_core::automatic_sfx_schedule;
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

use super::{js_error, Viewer};
use crate::wire::{self, CaptureCoordinates};

#[wasm_bindgen]
impl Viewer {
    /// Onset counts for the transport timeline, computed from the runtime table.
    pub fn timeline_json(&self, bins: u32) -> String {
        let bins = bins.clamp(1, 4096) as usize;
        match &self.playback {
            Some(playback) => json!({
                "bins": bins,
                "first_time": playback.first_time(),
                "end_time": playback.end_time(),
                "counts": playback.note_density(bins),
            })
            .to_string(),
            None => json!({
                "bins": bins,
                "first_time": 0.0,
                "end_time": 0.0,
                "counts": [],
            })
            .to_string(),
        }
    }

    /// Judgement rows from an append-only event-log offset.
    pub fn events_json(&self, since: u32) -> String {
        wire::events_json(self.playback.as_ref(), self.sfx_gate.as_ref(), since)
    }

    /// Packed judgement rows for the browser's per-frame polling path.
    pub fn events_packed(&self, since: u32) -> Vec<f64> {
        wire::events_packed(self.playback.as_ref(), self.sfx_gate.as_ref(), since)
    }

    /// Packed one-shot schedule generated from a detached deterministic run.
    pub fn sfx_schedule_packed(&mut self) -> Result<Vec<f64>, JsValue> {
        if let Some(schedule) = &self.sfx_schedule {
            return Ok(schedule.clone());
        }
        let schedule = self
            .playback
            .as_ref()
            .map(automatic_sfx_schedule)
            .transpose()
            .map_err(js_error)?
            .unwrap_or_default();
        let mut packed = Vec::with_capacity(1 + schedule.len() * wire::PACKED_SFX_STRIDE);
        packed.push(schedule.len() as f64);
        for event in schedule {
            packed.push(f64::from(event.frame));
            packed.push(f64::from(event.player));
            packed.push(f64::from(event.key));
            packed.push(f64::from(u8::from(event.hit)));
        }
        self.sfx_schedule = Some(packed.clone());
        Ok(packed)
    }

    /// Packed Nightcore drum schedule `[count, (chart_s, voice_code) * count]`.
    pub fn nightcore_schedule_packed(&self) -> Vec<f64> {
        let Some(playback) = &self.playback else {
            return vec![0.0];
        };
        let beats = playback.runtime().nightcore_beats(playback.end_frame());
        let mut packed = Vec::with_capacity(1 + beats.len() * 2);
        packed.push(beats.len() as f64);
        for (chart_s, kind) in beats {
            packed.push(chart_s);
            packed.push(f64::from(kind));
        }
        packed
    }

    /// Compare the current chart with pixel-coordinate arcade capture rows.
    pub fn validate_capture(
        &mut self,
        observations_json: &str,
        frame_offset: i32,
    ) -> Result<String, JsValue> {
        let playback = self
            .playback
            .as_mut()
            .ok_or_else(|| js_error("no chart loaded"))?;
        let observations = wire::parse_capture_rows(observations_json, CaptureCoordinates::Pixel)?;
        let report = playback
            .compare_capture(&observations, frame_offset)
            .map_err(js_error)?;
        self.render();
        serde_json::to_string(&report).map_err(|error| js_error(error.to_string()))
    }

    /// Compare the current chart with float-coordinate route capture rows.
    pub fn validate_route_capture(&mut self, observations_json: &str) -> Result<String, JsValue> {
        let playback = self
            .playback
            .as_mut()
            .ok_or_else(|| js_error("no chart loaded"))?;
        let observations = wire::parse_capture_rows(observations_json, CaptureCoordinates::Float)?;
        let report = playback
            .compare_route_float(&observations)
            .map_err(js_error)?;
        self.render();
        serde_json::to_string(&report).map_err(|error| js_error(error.to_string()))
    }

    /// Lightweight HUD snapshot without the game-state arrays.
    pub fn hud_json(&self) -> String {
        let mode = self.options.mode.as_str();
        let Some(playback) = &self.playback else {
            return json!({
                "loaded": false,
                "options": { "mode": mode },
                "timing": Value::Null,
            })
            .to_string();
        };
        let local = self
            .last_scene
            .as_ref()
            .map(|scene| scene.notes.iter().filter(|note| note.local).count())
            .unwrap_or(0);
        let total = self
            .last_scene
            .as_ref()
            .map(|scene| scene.notes.len())
            .unwrap_or(0);
        let bpm = self
            .last_scene
            .as_ref()
            .map(|scene| scene.bpm)
            .unwrap_or_else(|| playback.runtime().field_bpm_at(playback.frame()));
        let hash = match playback.hash() {
            Some(hash) => json!(format!("0x{hash:016x}")),
            None => Value::Null,
        };
        let game = playback
            .game_state()
            .map(|state| json!({ "events": state.events, "mod_failure": state.mod_failure }));
        json!({
            "loaded": true,
            "frame": playback.frame(),
            "bpm": bpm,
            "hash": hash,
            "visible": { "local": local, "opponent": total - local },
            "game": game,
            "options": { "mode": mode },
            "timing": playback.timing_summary(),
        })
        .to_string()
    }

    /// Shared calibration eligibility for the current run. `audio_driven` and `contaminated`
    /// come from the page's timing run state; `null` when no chart is loaded.
    pub fn calibration_json(&self, audio_driven: bool, contaminated: bool) -> String {
        match &self.playback {
            Some(playback) => {
                json!(playback.calibration_status(audio_driven, contaminated)).to_string()
            }
            None => "null".to_owned(),
        }
    }
}
