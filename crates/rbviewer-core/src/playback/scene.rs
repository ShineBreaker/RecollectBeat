//! Scene extraction from the playback engine.

use crate::scene::{
    is_red_chart_side, CaptionRows, ImpactKind, PlayfieldHalf, Scene, SceneCaption,
    SceneFlashlight, SceneImpact, StageDamage, TopAssist, WallReflection,
};
use rbsim::{Grade, JudgementEvent, Life};

/// Each grade advances a ten-slot ring shared by the two sides. Each slot has a
/// separate actor for each side.
#[derive(Default)]
pub(super) struct ImpactPool {
    next: [usize; 5],
    slots: [[[Option<usize>; 2]; 10]; 5],
    /// One independently restarted field layer on each half.
    field_miss: [Option<usize>; 2],
    /// Latest local bigbang (slide) hit, whatever its grade; restarts the HUD shake.
    bigbang_hit: Option<usize>,
    captions: [[Option<usize>; 6]; 2],
}

impl ImpactPool {
    pub(super) fn insert(
        &mut self,
        index: usize,
        event: &JudgementEvent,
        note: &rbsim::RuntimeNote,
    ) {
        let half = note.route_side;
        let column = (event.x / (rbsim::SCREEN_W / 3)).clamp(0, 2) as usize;
        // routes a TOP miss to an ordinary caption slot.
        let top_slot = note.top && event.grade != Grade::Miss;
        self.captions[half][column + usize::from(top_slot) * 3] = Some(index);
        if note.top && event.grade == Grade::Miss {
            return;
        }
        let grade = event.grade.index();
        let slot = &mut self.next[grade];
        self.slots[grade][*slot][half] = Some(index);
        *slot = (*slot + 1) % 10;
        if event.grade == Grade::Miss {
            self.field_miss[half] = Some(index);
        }
        // Only the local player's hit shakes the HUD. Which cabinet routine raises it is not
        // located yet; the trigger follows the arcade's "bigbang object effect (screen
        // shake)" option (docs/ui-design.md, customize page 4).
        if note.is_local()
            && event.kind == rbsim::EventKind::Hit
            && note.kind == rbchart::Kind::Slide
        {
            self.bigbang_hit = Some(index);
        }
    }
}

use super::scene_render::{
    preview_visible, scene_note, scene_note_into, SceneNoteInput, FLASHLIGHT_FEATHER_PX,
};
use super::Playback;

/// Stage-entry sweep duration for the Flashlight curtain when READY presentation is active,
/// matching the 50-step judgement-line fade-in.
const FLASHLIGHT_ENTRY_STEPS: f32 = 50.0;

/// visits file records backwards, keeping the first five slots
/// within one step of the greatest end found so far. supplies
/// the same offscreen position for every unfilled slot and disables slide offsets.
pub(super) fn finish_beam_positions(
    runtime: &rbsim::Runtime,
) -> Result<[[(i32, i32); 5]; 2], String> {
    let mut positions = [[(-100, 0); 5]; 2];
    let mut count = [0; 2];
    let mut latest = [-1; 2];
    for note in runtime.notes().iter().rev() {
        let player = note.player_index();
        let end = note.finish_slot_frame();
        latest[player] = latest[player].max(end);
        if count[player] < 5 && latest[player] - end <= 1 {
            positions[player][count[player]] = note
                .geo
                .slot_point(note.final_slot, note.route_side, -1)
                .ok_or_else(|| format!("note {} finish slot has no pixel position", note.index))?;
            count[player] += 1;
        }
    }
    Ok(positions)
}

impl Playback {
    pub fn captions(&self, rows: CaptionRows) -> impl Iterator<Item = SceneCaption> + '_ {
        let frame = self.frame();
        self.impact_pool
            .captions
            .iter()
            .enumerate()
            .flat_map(move |(half, slots)| {
                slots.iter().enumerate().filter_map(move |(slot, &index)| {
                    // The phone's configurable caption zone puts TOP and ordinary
                    // text on one row. The most recent event owns the shared slot.
                    if rows == CaptionRows::Merged && slots[(slot + 3) % 6] > index {
                        return None;
                    }
                    let event = &self.engine.judgement_events()[index?];
                    // / return the text actor after 30 steps.
                    (frame - event.frame < 30).then_some(SceneCaption {
                        grade: event.grade,
                        note: event.note_index,
                        frame: event.frame,
                        column: slot % 3,
                        upper: half == 0,
                        top: slot >= 3,
                    })
                })
            })
    }

    /// Local ordinary holds with an active contact loop, including late re-grabs.
    pub fn held_longs(&self) -> impl Iterator<Item = &rbsim::RuntimeNote> {
        self.engine.actors().iter().filter_map(|actor| {
            let note = self.runtime.note(actor.note_index);
            (actor.alive
                && note.is_local()
                && note.kind == rbchart::Kind::Long
                && actor.long.contact_frame.is_some())
            .then_some(note)
        })
    }

    pub(crate) fn bigbang_hit_age(&self) -> Option<i32> {
        self.impact_pool
            .bigbang_hit
            .map(|index| self.frame() - self.engine.judgement_events()[index].frame)
    }

    pub fn failed_age(&self) -> Option<i32> {
        let mod_fail = self.engine.mod_failure_frame();
        let hard_fail = if self.options.gauge_mode.is_hard() {
            self.engine.players().and_then(|players| {
                if self.options.player_side == 2 {
                    players.iter().filter_map(|side| side.failed_frame).min()
                } else {
                    players[0].failed_frame
                }
            })
        } else {
            None
        };
        let failed = mod_fail.into_iter().chain(hard_fail).min()?;
        Some(self.frame() - failed)
    }

    /// Current visible scene. In game mode this is the real object list; in preview mode it is the
    /// chart-reader list.
    pub fn scene(&self) -> Scene {
        self.scene_with_caption_rows(CaptionRows::Separate)
    }

    /// The phone maps TOP and ordinary captions to the same three user-positioned slots.
    pub fn scene_with_caption_rows(&self, rows: CaptionRows) -> Scene {
        self.scene_with_caption_rows_reusing(rows, None)
    }

    /// Build the next snapshot using the preceding snapshot's vector capacities where possible.
    pub fn scene_with_caption_rows_reusing(
        &self,
        rows: CaptionRows,
        previous: Option<Scene>,
    ) -> Scene {
        let mut spares = Vec::new();
        let step_fraction = self.step_fraction();
        self.scene_with_caption_rows_spares(rows, previous, &mut spares, step_fraction)
    }

    /// Build the next snapshot while retaining truncated note objects for later growth.
    pub fn scene_with_caption_rows_reusing_spares(
        &mut self,
        rows: CaptionRows,
        previous: Option<Scene>,
    ) -> Scene {
        let step_fraction = self.step_fraction();
        self.scene_with_caption_rows_at_fraction(rows, previous, step_fraction)
    }

    /// Same extraction as [`Self::scene_with_caption_rows_reusing_spares`], sampled at the
    /// caller's own position inside the current logic step.
    ///
    /// Only the render sampling point moves: the engine cursor, judgement, scoring and the
    /// event logs stay untouched, so the caller can re-sample the same logic step for a display
    /// that refreshes faster than 60 Hz. `step_fraction` must stay inside the current step
    /// (`[0, 1)` of it) — the interpolation is defined inside one step and does not extrapolate
    /// past a boundary.
    pub fn scene_with_caption_rows_at_fraction(
        &mut self,
        rows: CaptionRows,
        previous: Option<Scene>,
        step_fraction: f32,
    ) -> Scene {
        let mut spares = std::mem::take(&mut self.scene_spares);
        let scene = self.scene_with_caption_rows_spares(rows, previous, &mut spares, step_fraction);
        self.scene_spares = spares;
        scene
    }

    fn scene_with_caption_rows_spares(
        &self,
        rows: CaptionRows,
        previous: Option<Scene>,
        spares: &mut Vec<crate::scene::SceneNote>,
        step_fraction: f32,
    ) -> Scene {
        let mut previous = previous;
        let mut notes = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.notes))
            .unwrap_or_default();
        let mut impacts = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.impacts))
            .unwrap_or_default();
        let mut reflec_flights = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.reflec_flights))
            .unwrap_or_default();
        let mut reflec_particles = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.reflec_particles))
            .unwrap_or_default();
        let mut wall_reflections = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.wall_reflections))
            .unwrap_or_default();
        let mut top_assists = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.top_assists))
            .unwrap_or_default();
        let mut captions = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.captions))
            .unwrap_or_default();
        let mut judge_zones = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.judge_zones))
            .unwrap_or_default();
        let mut judge_outlines = previous
            .as_mut()
            .map(|scene| std::mem::take(&mut scene.judge_outlines))
            .unwrap_or_default();
        impacts.clear();
        reflec_flights.clear();
        reflec_particles.clear();
        wall_reflections.clear();
        top_assists.clear();
        captions.clear();
        judge_zones.clear();
        judge_outlines.clear();
        let players = self.engine.players();
        let game_mode = players.is_some();
        let opponent_gauge = players.map_or(0, |players| players[1].gauge);
        let frame = self.frame();
        let show_opponent = self.options.shows_opponent();
        let mods = self.options.mods;
        let combo = players.map_or(0, |players| players[0].combo);
        let stage_tick = self.stage_tick();
        let flashlight = mods.flashlight.then_some(()).and_then(|()| {
            let dual = self.options.player_side == 2;
            let (upper_y, lower_y) = self.motion.flashlight.sample(combo, dual, step_fraction);
            let entry = if self.presentation_frames().is_some() {
                let t =
                    ((stage_tick as f32 + step_fraction) / FLASHLIGHT_ENTRY_STEPS).clamp(0.0, 1.0);
                let inv = 1.0 - t;
                1.0 - inv * inv * inv
            } else {
                1.0
            };
            if entry <= 0.001 {
                return None;
            }
            let feather = FLASHLIGHT_FEATHER_PX * entry;
            if let Some(upper_y) = upper_y {
                let center = crate::layout::PLAY_H * 0.5;
                Some(SceneFlashlight {
                    lower_reveal_y: center + (lower_y - center) * entry,
                    upper_reveal_y: Some(center - (center - upper_y) * entry),
                    feather,
                })
            } else {
                Some(SceneFlashlight {
                    lower_reveal_y: lower_y * entry,
                    upper_reveal_y: None,
                    feather,
                })
            }
        });
        let mut notes_written = 0;
        for actor in self.engine.actors() {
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
                Some(
                    self.point_events
                        .get(actor.note_index)
                        .and_then(Option::as_ref)
                        .map_or(&[][..], Vec::as_slice),
                )
            } else {
                None
            };
            let input = SceneNoteInput {
                actor,
                visual,
                note,
                motion: &self.motion,
                frame,
                point_events,
                step_fraction,
                opponent_alpha: self.opponent_opacity_percent as f32 / 100.0,
                mods,
            };
            if notes_written < notes.len() {
                scene_note_into(&mut notes[notes_written], input);
            } else if let Some(mut spare) = spares.pop() {
                scene_note_into(&mut spare, input);
                notes.push(spare);
            } else {
                notes.push(scene_note(input));
            }
            notes_written += 1;
        }
        while notes.len() > notes_written {
            if let Some(note) = notes.pop() {
                spares.push(note);
            }
        }
        let line_entry = self.judge_line_entry_percent();
        Scene {
            frame,
            difficulty: self.difficulty,
            stage_tick,
            // queues for the next component update.
            background_change_tick: players
                .and_then(|p| p[0].background_threshold_frame)
                .filter(|&crossing| frame > crossing)
                .map(|crossing| frame - crossing - 1),
            //, : brightness rises one point per stage update.
            background_alpha_percent: if self.presentation_frames().is_some() {
                (stage_tick.min(99) + 1) as u8
            } else {
                100
            },
            reflec_flights: {
                self.motion.reflec.flights_into(&mut reflec_flights);
                reflec_flights
            },
            reflec_particles: {
                self.motion.reflec.particles_into(&mut reflec_particles);
                reflec_particles
            },
            ready_tick: self.ready_tick(),
            time_s: self.time_s,
            bpm: self.runtime.field_bpm_at(frame),
            beat_pulse: self.runtime.beat_pulse(frame),
            judge_line_center_percent: line_entry,
            // updates the line before advances the chart
            // clock. The displayed step carries the preceding update.
            judge_line_glow_percent: if frame <= 0 {
                line_entry
            } else {
                self.runtime.judge_line_glow_percent(frame - 1)
            },
            speed: self.visual_speed,
            geo: self.runtime.geo().into(),
            opponent_gauge,
            display_gauges: players.map(|p| [p[0].display_gauge, p[1].display_gauge]),
            score_readouts: std::array::from_fn(|side| {
                let p = &players?[side];
                let local = self.runtime.player_side() as usize;
                if side == 1 && (local >= 2 || self.info.sides[1 - local] == 0) {
                    return None;
                }
                Some(crate::scene::ScoreReadout {
                    score: p.display_score as u32,
                    combo: p.combo,
                    unbroken: p.counters[Grade::Miss.index()] == 0,
                })
            }),
            clear_display: players.map_or(0, |p| p[0].clear_display),
            gauge_mode: self.options.gauge_mode,
            life: players.map_or([Life::default(); 2], |p| [p[0].life, p[1].life]),
            // Single play fails on the local life only; dual play is one round for both
            // players, so the first zero ends it.
            failed_age: self.failed_age(),
            bigbang_hit_age: self.bigbang_hit_age(),
            judge_counts: players.map_or([0; 5], |p| p[0].counters),
            achievement_tenths: players
                .map_or(0, |p| (f64::from(p[0].achievement()) * 1000.0) as u32),
            opponent_reflect_active: opponent_gauge >= 500,
            no_miss: std::array::from_fn(|side| {
                if side == 1 && !show_opponent {
                    return None;
                }
                let player = &players?[side];
                let start = player.no_miss_frame?;
                let [_, great, good, _, _] = player.counters;
                // //: the normal clear lamp
                // reaches 7000 at the difficulty's weighted accuracy threshold.
                (player.clear_basis_points(self.difficulty) >= 7000).then_some(
                    crate::scene::NoMissEffect {
                        age: frame - start,
                        excellent: great == 0 && good == 0,
                        beams: self.finish_beams[side],
                    },
                )
            }),
            notes,
            impacts: {
                self.impacts_into(&mut impacts, frame);
                impacts
            },
            top_assists: {
                top_assists.extend(self.motion.assist_due.iter().enumerate().flat_map(
                    |(half, due)| {
                        due.iter()
                            .enumerate()
                            .filter_map(move |(column, &arrival)| {
                                TopAssist::from_countdown(
                                    arrival? - frame,
                                    column,
                                    if half == 0 {
                                        PlayfieldHalf::Upper
                                    } else {
                                        PlayfieldHalf::Lower
                                    },
                                )
                            })
                    },
                ));
                top_assists
            },
            wall_reflections: {
                wall_reflections.extend(self.motion.reflections.iter().filter_map(
                    |(&(side, slot), &(start, index))| {
                        let note = self.runtime.note(index);
                        if !note.is_local() && !show_opponent {
                            return None;
                        }
                        let (x, y) = note.geo.slot_point(slot, side, -1)?;
                        let x = match slot {
                            0..=8 | 16..=24 if x < rbsim::SCREEN_W / 2 => 0,
                            0..=8 | 16..=24 => rbsim::SCREEN_W,
                            _ => x,
                        };
                        Some(WallReflection {
                            x,
                            y,
                            red: is_red_chart_side(note.side),
                            age: frame - start,
                        })
                    },
                ));
                wall_reflections
            },
            captions: {
                captions.extend(self.captions(rows));
                captions
            },
            stage_damage: self.impact_pool.field_miss.map(|index| {
                index.map(|i| {
                    let event = &self.engine.judgement_events()[i];
                    StageDamage {
                        age: frame - event.frame,
                        red: is_red_chart_side(self.runtime.note(event.note_index).side),
                    }
                })
            }),
            hide_lane_guide: mods.hidden || mods.invisible,
            hide_judge_overlays: mods.hidden || mods.invisible,
            hide_notes: mods.invisible,
            flashlight,
            judge_zones: {
                judge_zones.extend_from_slice(&self.judge_zones);
                judge_zones
            },
            judge_outlines: {
                judge_outlines.extend_from_slice(&self.judge_outlines);
                judge_outlines
            },
        }
    }
    fn impacts_into(&self, impacts: &mut Vec<SceneImpact>, frame: i32) {
        let events = self.engine.judgement_events();
        let mut indexes = [usize::MAX; 100];
        let mut count = 0;
        for index in self.impact_pool.slots.iter().flatten().flatten().flatten() {
            indexes[count] = *index;
            count += 1;
        }
        indexes[..count].sort_unstable();
        impacts.clear();
        impacts.extend(indexes[..count].iter().map(|&index| {
            let event = &events[index];
            let note = self.runtime.note(event.note_index);
            let kind = match (event.grade, note.kind) {
                (Grade::Miss, _) => ImpactKind::Damage,
                (_, rbchart::Kind::Slide) => ImpactKind::Slide,
                (Grade::Keep, _) => ImpactKind::Keep,
                _ => ImpactKind::Hit,
            };
            let upper = note.route_side == 0;
            let y = match (kind, upper) {
                (ImpactKind::Damage, true) => self.runtime.geo().border_line(1),
                (ImpactKind::Damage, false) => self.runtime.geo().border_line(0),
                _ => event.impact_position.1,
            };
            SceneImpact {
                kind,
                age: frame - event.frame,
                x: event.impact_position.0,
                y,
                upper,
            }
        }));
    }
}
