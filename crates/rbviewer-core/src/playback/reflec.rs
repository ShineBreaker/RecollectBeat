//! Six Just Reflec actors. Stopping a flight leaves its particles running (K110).

use crate::scene::{is_red_chart_side, ReflecFlight, ReflecParticle};
use rbsim::{Actor, Rng, Runtime};

#[derive(Default)]
struct Slot {
    note: Option<usize>,
    flight: Option<ReflecFlight>,
    particles: Vec<ReflecParticle>,
    cadence: u8,
}

#[derive(Default)]
pub(super) struct ReflecPool {
    slots: [Slot; 6],
    random: Option<Rng>,
}

impl ReflecPool {
    pub fn record(&mut self, frame: i32, actors: &[Actor], runtime: &Runtime) {
        for actor in actors {
            if actor.reflec_frame == Some(frame) {
                if let Some(slot) = self
                    .slots
                    .iter_mut()
                    .find(|s| s.note.is_none() && s.particles.is_empty())
                {
                    slot.note = Some(actor.note_index);
                }
            }
        }
        for slot in &mut self.slots {
            // Particle updates precede the flight update. Alpha starts at 80% and
            // falls by three percentage points per step (0x1015c790/0x1015c920).
            slot.particles.retain(|p| frame - p.start < 27);
            let Some(note_index) = slot.note else {
                continue;
            };
            let Some(actor) = actors
                .iter()
                .find(|a| a.note_index == note_index && a.alive && !a.head_done)
            else {
                slot.note = None;
                slot.flight = None;
                continue;
            };
            let note = runtime.note(note_index);
            let (vx, vy) = actor.velocity();
            let red = is_red_chart_side(note.side);
            slot.flight = Some(ReflecFlight {
                x: actor.x,
                y: actor.y,
                angle: (-vx).atan2(-vy),
                age: frame - actor.reflec_frame.expect("active flight"),
                red,
                top: note.top,
            });
            slot.cadence += 1;
            if slot.cadence == 2 {
                slot.cadence = 0;
                // 0x10065880 draws variant, x and y from the process-global
                // xorshift128 at 0x10371fd0. That stream is never reseeded
                // (K200), so its absolute phase depends on how many cosmetic
                // draws menus and effects made before the match. Start from the
                // canonical words (a fresh-boot session) and keep the draw
                // order identical.
                let rng = self.random.get_or_insert_with(Rng::canonical);
                let variant = rng.below(3) as usize;
                slot.particles.push(ReflecParticle {
                    x: actor.x + rng.below(37) as i32 - 18,
                    y: actor.y + rng.below(37) as i32 - 18,
                    start: frame,
                    variant,
                    red,
                });
            }
        }
    }

    pub fn flights(&self) -> Vec<ReflecFlight> {
        self.slots.iter().filter_map(|s| s.flight).collect()
    }

    pub fn particles(&self) -> Vec<ReflecParticle> {
        self.slots
            .iter()
            .flat_map(|s| s.particles.iter().copied())
            .collect()
    }
}
