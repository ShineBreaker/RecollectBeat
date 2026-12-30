use super::*;
use rbviewer_core::replay::{InputTrace, TRACE_SCHEMA_VERSION};
use rbviewer_core::CaptionRows;

pub(super) fn judge_column(x: i32) -> usize {
    // Nearest ring centre (128, 384, 640), ties to the left.
    usize::from(x > 256) + usize::from(x > 512)
}

fn snap_to_judge_ring(x: i32) -> i32 {
    [128, 384, 640][judge_column(x)]
}

impl Session {
    pub fn finished_report(&self, started_ns: u64) -> Result<String, String> {
        if self.phase != Phase::Ended
            || self.result.map(|result| result.started_ns as u64) != Some(started_ns)
        {
            return Err("result no longer active".to_owned());
        }
        let raw = self
            .playback
            .run_report_json(0)?
            .ok_or_else(|| "missing result".to_owned())?;
        let mut report: serde_json::Value =
            serde_json::from_str(&raw).map_err(|error| format!("invalid run report: {error}"))?;
        let options = self.playback.options();
        if self.replay_events.is_none() && options.mode == Mode::Game && !options.mods.unranked() {
            let chart_hash = report
                .get("chartHash")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| "run report has no chart hash".to_owned())?
                .to_owned();
            let trace = InputTrace {
                schema_version: TRACE_SCHEMA_VERSION,
                chart_hash,
                difficulty: self.difficulty.clone(),
                player_side: options.player_side,
                seed: options.seed,
                hi_speed: options.hi_speed,
                gauge_mode: options.gauge_mode.as_str().to_owned(),
                show_opponent: options.show_opponent,
                opponent_opacity_percent: self.playback.opponent_opacity_percent(),
                fall_mode: options.fall_mode.as_str().to_owned(),
                judge_area_percent: options.judge_area_percent,
                infinite_just_reflec: options.mods.infinite_just_reflec,
                mods: options.mods.to_snapshot(),
                opponent_level: self.opponent_level,
                opponent_just_reflec: self.playback.opponent_just_reflec(),
                complete: self.input_trace_complete,
                events: self.input_trace.clone(),
            };
            report["inputTrace"] = serde_json::to_value(trace)
                .map_err(|error| format!("input trace serialization: {error}"))?;
        }
        serde_json::to_string(&report).map_err(|error| format!("run report serialization: {error}"))
    }

    /// Full-fidelity snapshot for visual debugging: the playback inputs (they fully determine
    /// the deterministic scene), the chart time, and every visible object with its runtime
    /// entry/target points. A host-side replay with the same inputs must reproduce the same
    /// positions bit for bit; any mismatch means the device is not running the inputs it
    /// reports, and any match means remaining visual differences are in the renderer alone.
    pub fn debug_json(&self) -> Result<String, String> {
        let options = self.playback.options();
        let scene = self.playback.scene();
        let notes: Vec<serde_json::Value> = scene
            .notes
            .iter()
            .map(|n| {
                let runtime = self.playback.runtime().notes().get(n.index as usize);
                let target = runtime.map(|note| note.target_point()).transpose()?;
                Ok(serde_json::json!({
                    "index": n.index,
                    "x": n.x,
                    "y": n.y,
                    "c0": n.c0,
                    "top": n.top,
                    "local": n.local,
                    "kind": n.kind,
                    "head_done": n.head_done,
                    "waiting": n.waiting,
                    "entry": runtime.map(|note| note.entry),
                    "target": target,
                    "final_slot": runtime.map(|note| note.final_slot),
                    "route_side": runtime.map(|note| note.route_side),
                }))
            })
            .collect::<Result<_, String>>()?;
        Ok(serde_json::json!({
            "title": self.title,
            "artist": self.artist,
            "difficulty": self.difficulty,
            "player_side": options.player_side,
            "seed": options.seed,
            "hi_speed": options.hi_speed,
            "mode": options.mode.as_str(),
            "show_opponent": options.show_opponent,
            "gauge": options.gauge_mode.as_str(),
            "mods": options.mods.to_snapshot(),
            "chart_time": (self.chart_time() * 1_000_000.0).round() / 1_000_000.0,
            "playback_frame": self.playback.frame(),
            "surface": [self.surface.0, self.surface.1],
            "notes": notes,
        })
        .to_string())
    }

    /// Same transport sample as the low-frequency state, including live rate and lead-in.
    pub fn hud_frame(&self, session: u64) -> rbviewer_core::hud::HudFrame {
        let t = self.chart_time();
        rbviewer_core::hud::HudFrame::capture(&self.playback, session)
            .with_transport(t, self.clock.tempo().rate_at_chart(t))
    }

    pub fn state_json(&self) -> Result<String, String> {
        self.state_json_with_captions(|_| false)
    }

    pub fn state_json_with_captions(
        &self,
        rendered: impl Fn(Grade) -> bool,
    ) -> Result<String, String> {
        self.state_json_for_field(0, [false; 4], 0, rendered)
    }

    /// `session` is the load serial the shell reports with every snapshot.
    pub(crate) fn state_json_for_field(
        &self,
        session: u64,
        [rank_art, record_art, title_art, rival_art]: [bool; 4],
        entrance_frames: usize,
        rendered: impl Fn(Grade) -> bool,
    ) -> Result<String, String> {
        let state = self.playback.game_state();
        let (life, life_max) = state
            .as_ref()
            .map_or((0, 0), |s| (s.life[0].current, s.life[0].max));
        let counters = state.as_ref().map(|s| s.counters[0]).unwrap_or([0; 5]);
        // One head judgement per object; KEEP counts long-note ticks, not objects.
        let judged = counters[Grade::Just.index()]
            + counters[Grade::Great.index()]
            + counters[Grade::Good.index()]
            + counters[Grade::Miss.index()];
        // Every object the local player judges, reflected and generated ones included.
        let local_objects = self.local_objects;
        // A caption slot lives on the chart clock for 30 steps.
        // The presenter draws scored captions. A session without a surface can still report their text.
        let captions: Vec<_> = self.playback.captions(CaptionRows::Merged).collect();
        let judgements: Vec<_> = captions
            .iter()
            .filter(|caption| {
                let note = self.playback.runtime().note(caption.note);
                note.is_local() && !rendered(caption.grade)
            })
            .map(|caption| {
                let note = self.playback.runtime().note(caption.note);
                let (_, target_y) = note.target_point()?;
                Ok(serde_json::json!({
                    "frame": caption.frame,
                    "note": caption.note,
                    "grade": caption.grade.as_str(),
                    "x": caption.ring_x(),
                    "y": target_y,
                    "line_y": note.geo.judge_line(note.route_side),
                    "aux_y": note.geo.aux_line(note.route_side),
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        // Ordinary KEEP follows contact, which can disappear and restart without a scored
        // event. The switch's persistent caption spans its alternating press/release phases.
        let keeps: Vec<serde_json::Value> = self
            .persistent_keeps()
            .filter(|_| !rendered(Grade::Keep))
            .filter(|note| {
                !captions
                    .iter()
                    .any(|c| c.grade == Grade::Keep && c.note == note.index)
            })
            .map(|note| {
                let (target_x, target_y) = note.target_point()?;
                Ok(serde_json::json!({
                    "note": note.index,
                    "x": snap_to_judge_ring(target_x),
                    "y": target_y,
                    "line_y": note.geo.judge_line(note.route_side),
                    "aux_y": note.geo.aux_line(note.route_side),
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        // writes two independent result records. Dual play aggregates
        // both chart halves into player zero and has no separate rival result.
        let rival = self.result.zip(state.as_ref()).filter(|_| self.player_side() != 2)
            .map(|(r, s)| serde_json::json!({
                "score": s.score_target[1], "max_combo": s.max_combo[1],
                "judgement_units": s.judgement_units[1], "reflec_launches": s.reflec_launches[1],
                "reflec_limit": s.reflec_limit[1], "counters": s.counters[1],
                "rate": r.opponent_rate.basis_points(), "rank": r.opponent_rate.rank_name(),
                "rank_art": rival_art,
            }));
        // The serial is written after the literal: one more key in it overflows the
        // recursion budget of the `json!` macro.
        let mut state = serde_json::json!({
            "collection": self.result.and_then(|r| r.collection),
            "autoplay": self.playback.options().mode == Mode::Auto,
            "phase": self.phase,
            "playing": self.phase == Phase::Playing,
            "ended": self.phase == Phase::Ended,
            "t": (self.chart_time() * 1000.0).round() / 1000.0,
            "frame": self.playback.frame(),
            "score": state.as_ref().map_or(0, |s| s.score_target[0]),
            "combo": state.as_ref().map(|s| s.combo[0]).unwrap_or(0),
            "max_combo": state.as_ref().map(|s| s.max_combo[0]).unwrap_or(0),
            "judgement_units": state.as_ref().map_or(0, |s| s.judgement_units[0]),
            "reflec_launches": state.as_ref().map_or(0, |s| s.reflec_launches[0]),
            "reflec_limit": state.as_ref().map_or(0, |s| s.reflec_limit[0]),
            "gauge": state.as_ref().map(|s| s.gauge[0]).unwrap_or(0),
            "gauge_max": GAUGE_MAX,
            "achievement": state.as_ref().map_or(0.0, |s| s.achievement),
            "result_rate": self.result.map(|r| r.rate.basis_points()),
            "result_rank": self.result.map(|r| r.rate.rank_name()),
            "result_rank_art": rank_art,
            "result_side": self.player_side(),
            "rival": rival,
            "result_record_art": record_art,
            "result_title_art": title_art,
            "result_start_ns": self.result.map(|r| r.started_ns as u64),
            "result_entrance_frames": entrance_frames,
            "result_entrance_lead": RESULT_ENTRANCE_LEAD,
            "result_entrance_skipped": self.result.is_some_and(|r| r.entrance_skipped),
            "display_score": state.as_ref().map_or(0, |s| s.display_score[0]),
            "normal_clear": state.as_ref().is_some_and(|s| s.normal_clear),
            "just": counters[Grade::Just.index()],
            "great": counters[Grade::Great.index()],
            "good": counters[Grade::Good.index()],
            "keep": counters[Grade::Keep.index()],
            "miss": counters[Grade::Miss.index()],
            // Judged heads so far; reflections the opponent sends back can push this past
            // `total`, which counts the chart's own local objects.
            "objects": judged,
            "total": local_objects,
            "judgements": judgements,
            "keeps": keeps,
        });
        state["session"] = session.into();
        state["judge_area_percent"] = self.judge_area_percent.into();
        state["life"] = life.into();
        state["life_max"] = life_max.into();
        let options = self.playback.options();
        state["gauge_mode"] = options.gauge_mode.as_str().into();
        state["unranked"] = (options.mode == Mode::Auto || options.mods.autoplay).into();
        state["score_multiplier"] = serde_json::json!(options.mods.score_multiplier());
        let (start_multiplier, end_multiplier) = options.mods.score_multiplier_range();
        state["score_multiplier_range"] = serde_json::json!([start_multiplier, end_multiplier]);
        state["mods"] = serde_json::json!(options.mods.enabled_ids());
        state["mods_snapshot"] = serde_json::json!(options.mods.to_snapshot());
        state["failure_reason"] =
            serde_json::json!(self.playback.mod_failure().map(rbsim::ModFailure::as_str));
        state["rate"] = serde_json::json!(self.clock.tempo().rate_at_chart(self.chart_time()));
        state["opponent_opacity_percent"] = self.playback.opponent_opacity_percent().into();
        state["opponent_level"] = self.opponent_level.into();
        state["fall_mode"] = self.playback.options().fall_mode.as_str().into();
        // Timing fields are assigned after the literal for the same recursion-budget reason.
        state["timing"] = serde_json::json!(self.playback.timing_summary());
        state["calibration"] = serde_json::json!(self
            .playback
            .calibration_status(self.audio_driven, self.timing_contaminated));
        state["audio_driven"] = self.audio_driven.into();
        state["timing_contaminated"] = self.timing_contaminated.into();
        state["run_offset_ms"] = serde_json::json!(self.run_offset_ms);
        Ok(state.to_string())
    }
}
