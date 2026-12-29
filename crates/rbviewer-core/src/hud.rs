//! Fixed-width, allocation-free gameplay display snapshot shared by JNI and WASM.

use crate::Playback;
use rbsim::{score::ResultRate, Grade};

pub const WORD_COUNT: usize = 64;

/// The session serial occupies two little-word-order slots. All other fields are signed
/// scalars (including negative lead-in time and early hits). Reserved slots are always zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudFrame([i32; WORD_COUNT]);

impl HudFrame {
    /// Never constructs a Scene, walks the event log or consults the platform clock.
    pub fn capture(playback: &Playback, session: u64) -> Self {
        let mut words = [0; WORD_COUNT];
        words[0] = session as i32;
        words[1] = (session >> 32) as i32;
        words[2] = playback.frame();
        words[22] = playback.bigbang_hit_age().unwrap_or(-1);
        words[23] = (playback.time_s() * 1000.0).round() as i32;
        words[24] = match playback.info().length_ms {
            0 => (playback.end_time() * 1000.0).round() as i32,
            ms => ms.min(i32::MAX as u32) as i32,
        };
        words[25] = (playback.display_speed() * 1000.0).round() as i32;
        words[46] = playback.stage_tick();

        let Some(state) = playback.game_state() else {
            return Self(words);
        };
        let rate = ResultRate::from_achievement(state.achievement);
        words[3] = state.display_score[0];
        words[4] = state.combo[0] as i32;
        words[5] = state.display_score[1];
        words[6] = state.combo[1] as i32;
        words[7] = rate.basis_points().into();
        words[8] = rate.rank() as i32;
        words[9..12].copy_from_slice(&playback.hud_gauges());
        let [local, rival] = state.life;
        words[12..16].copy_from_slice(&[local.current, local.max, rival.current, rival.max]);
        words[16..21].copy_from_slice(&state.counters[0].map(|count| count as i32));

        let options = playback.options();
        let hard = options.gauge_mode.is_hard();
        let side = usize::from(options.player_side);
        // Dual play aggregates both chart halves into player zero.
        let show_rival =
            options.shows_opponent() && side < 2 && playback.info().sides[1 - side] > 0;
        let miss = Grade::Miss.index();
        words[21] = i32::from(hard)
            | (i32::from(state.normal_clear) << 1)
            | (i32::from(state.counters[0][miss] == 0) << 2)
            | (i32::from(state.counters[1][miss] == 0) << 3)
            | (i32::from(show_rival) << 4)
            | (i32::from(hard && local.danger()) << 5);

        let tracker = playback.timing_tracker();
        words[26] = state.timing.samples as i32;
        words[27] = (state.timing.mean_ms * 10.0).round() as i32;
        words[28] = (tracker.unstable_rate() * 10.0).round() as i32;
        let recent = tracker.recent_ms();
        words[29] = recent.len() as i32;
        for (slot, ms) in words[30..46].iter_mut().zip(recent) {
            *slot = (ms * 10.0).round() as i32;
        }
        Self(words)
    }

    /// Platform transport can run before the first simulation step or at a variable rate.
    pub fn with_transport(mut self, chart_time_s: f64, rate: f64) -> Self {
        self.0[23] = (chart_time_s * 1000.0).round() as i32;
        self.0[25] = (rate * 1000.0).round() as i32;
        self
    }

    pub fn is_hard(&self) -> bool {
        self.0[21] & 1 != 0
    }

    pub fn bigbang_hit_age(&self) -> i32 {
        self.0[22]
    }

    /// Signed translation from the resting position in logical playfield pixels.
    pub fn with_shake(mut self, hud_dx: f32, bar_dx: f32) -> Self {
        self.0[47] = (hud_dx * 1000.0).round() as i32;
        self.0[48] = (bar_dx * 1000.0).round() as i32;
        self
    }

    pub fn words(&self) -> [i32; WORD_COUNT] {
        self.0
    }
}
