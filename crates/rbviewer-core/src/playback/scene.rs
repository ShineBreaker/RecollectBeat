//! Scene extraction from the playback engine.

use crate::scene::{
    is_red_chart_side, ImpactKind, Scene, SceneCaption, SceneImpact, StageDamage, TopAssist,
    WallReflection,
};
use rbsim::{Grade, JudgementEvent, Life};

/// Each grade advances a ten-slot ring shared by the two sides. Each slot has a
/// separate actor for each side (0x10153a50).
#[derive(Default)]
pub(super) struct ImpactPool {
    next: [usize; 5],
    slots: [[[Option<usize>; 2]; 10]; 5],
    /// One independently restarted field layer on each half (0x10150670).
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
        // 0x101539e0 routes a TOP miss to an ordinary caption slot.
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

use super::scene_render::{preview_visible, scene_note};
use super::Playback;

/// 0x1014a130 visits file records backwards, keeping the first five slots
/// within one step of the greatest end found so far. 0x1014f220 supplies
/// the same offscreen position for every unfilled slot and disables slide offsets.
pub(super) fn finish_beam_positions(runtime: &rbsim::Runtime) -> [[(i32, i32); 5]; 2] {
    let mut positions = [[(-100, 0); 5]; 2];
    let mut count = [0; 2];
    let mut latest = [-1; 2];
    for note in runtime.notes().iter().rev() {
        let player = note.player_index();
        let end = note.finish_slot_frame();
        latest[player] = latest[player].max(end);
        if count[player] < 5 && latest[player] - end <= 1 {
            positions[player][count[player]] =
                note.geo.slot_point(note.final_slot, note.route_side, -1);
            count[player] += 1;
        }
    }
    positions
}

impl Playback {
    pub fn captions(&self, merge_rows: bool) -> impl Iterator<Item = SceneCaption> + '_ {
        let frame = self.frame();
        self.impact_pool
            .captions
            .iter()
            .enumerate()
            .flat_map(move |(half, slots)| {
                slots.iter().enumerate().filter_map(move |(slot, &index)| {
                    // The phone's configurable caption zone puts TOP and ordinary
                    // text on one row. The most recent event owns the shared slot.
                    if merge_rows && slots[(slot + 3) % 6] > index {
                        return None;
                    }
                    let event = &self.engine.judgement_events()[index?];
                    // 0x10148510/0x101485a0 return the text actor after 30 steps.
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

    /// Current visible scene. In game mode this is the real object list; in preview mode it is the
    /// chart-reader list.
    pub fn scene(&self) -> Scene {
        self.scene_with_caption_rows(false)
    }

    /// The phone maps TOP and ordinary captions to the same three user-positioned slots.
    pub fn scene_with_caption_rows(&self, merge_rows: bool) -> Scene {
        let mut notes = Vec::new();
        let players = self.engine.players();
        let game_mode = players.is_some();
        let opponent_gauge = players.map_or(0, |players| players[1].gauge);
        let frame = self.frame();
        let step_fraction = self.step_fraction();
        let show_opponent = self.options.shows_opponent();
        for (actor_index, actor) in self.engine.actors().iter().enumerate() {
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
                        .get(&actor.note_index)
                        .map_or(&[][..], Vec::as_slice),
                )
            } else {
                None
            };
            // The judgement's own rectangle, for the draw-your-own-area feature. Computing it
            // here (once, from the engine) keeps the highlight and the judgement from drifting
            // apart; the renderer only paints what it is given.
            let judge_rect = self
                .engine
                .touch_rect(actor_index)
                .map(|rect| [rect.x0, rect.x1, rect.y0, rect.y1]);
            notes.push(scene_note(
                actor,
                visual,
                note,
                &self.motion,
                frame,
                point_events,
                step_fraction,
                judge_rect,
            ));
        }
        let line_entry = self.judge_line_entry_percent();
        let stage_tick = self.stage_tick();
        Scene {
            frame,
            difficulty: self.difficulty,
            stage_tick,
            // 0x10152190 queues 0x10151e80 for the next component update.
            background_change_tick: players
                .and_then(|p| p[0].background_threshold_frame)
                .filter(|&crossing| frame > crossing)
                .map(|crossing| frame - crossing - 1),
            // 0x10152030, 0x10151ef0: brightness rises one point per stage update.
            background_alpha_percent: if self.presentation_frames().is_some() {
                (stage_tick.min(99) + 1) as u8
            } else {
                100
            },
            reflec_flights: self.motion.reflec.flights(),
            reflec_particles: self.motion.reflec.particles(),
            ready_tick: self.ready_tick(),
            time_s: self.time_s,
            bpm: self.runtime.field_bpm_at(frame),
            beat_pulse: self.runtime.beat_pulse(frame),
            judge_line_center_percent: line_entry,
            // 0x1015fcff updates the line before 0x1015fd41 advances the chart
            // clock. The displayed step carries the preceding update (K120).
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
            // players, so the first zero ends it (K211).
            failed_age: players
                .filter(|_| self.options.gauge_mode.is_hard())
                .and_then(|p| {
                    if self.options.player_side == 2 {
                        p.iter().filter_map(|side| side.failed_frame).min()
                    } else {
                        p[0].failed_frame
                    }
                })
                .map(|failed| frame - failed),
            bigbang_hit_age: self
                .impact_pool
                .bigbang_hit
                .map(|index| frame - self.engine.judgement_events()[index].frame),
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
                // 0x101643b0/0x10164450/0x10164540: the normal clear lamp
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
            impacts: self.impacts(frame),
            top_assists: self
                .motion
                .assist_due
                .iter()
                .enumerate()
                .flat_map(|(half, due)| {
                    due.iter()
                        .enumerate()
                        .filter_map(move |(column, &arrival)| {
                            TopAssist::from_countdown(arrival? - frame, column, half == 0)
                        })
                })
                .collect(),
            wall_reflections: self
                .motion
                .reflections
                .iter()
                .filter_map(|(&(side, slot), &(start, index))| {
                    let note = self.runtime.note(index);
                    if !note.is_local() && !show_opponent {
                        return None;
                    }
                    // 0x10148150 puts lateral sway slots on the outer edge, one note
                    // radius beyond the route corner. The slot determines y on either half.
                    let (x, y) = note.geo.slot_point(slot, side, -1);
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
                })
                .collect(),
            captions: self.captions(merge_rows).collect(),
            stage_damage: self.impact_pool.field_miss.map(|index| {
                index.map(|i| {
                    let event = &self.engine.judgement_events()[i];
                    StageDamage {
                        age: frame - event.frame,
                        red: is_red_chart_side(self.runtime.note(event.note_index).side),
                    }
                })
            }),
        }
    }
    fn impacts(&self, frame: i32) -> Vec<SceneImpact> {
        let events = self.engine.judgement_events();
        let mut indexes: Vec<_> = self
            .impact_pool
            .slots
            .iter()
            .flatten()
            .flatten()
            .flatten()
            .copied()
            .collect();
        indexes.sort_unstable();
        indexes
            .into_iter()
            .map(|index| {
                let event = &events[index];
                let note = self.runtime.note(event.note_index);
                let kind = match (event.grade, note.kind) {
                    (Grade::Miss, _) => ImpactKind::Damage,
                    (_, rbchart::Kind::Slide) => ImpactKind::Slide,
                    (Grade::Keep, _) => ImpactKind::Keep,
                    _ => ImpactKind::Hit,
                };
                // 0x1015ecd0 requests slots 0/1 of 0x100a4b90 for damage.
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
            })
            .collect()
    }
}
