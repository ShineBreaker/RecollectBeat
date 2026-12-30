//! Stable playback contract types shared by native and web callers.
//!
//! These values describe playback configuration and observable game state. The cursor and engine
//! implementations stay in the parent module.

use serde::Serialize;

use rbsim::JUDGE_AREA_DEFAULT_PERCENT;

use crate::timing::TimingSummary;

/// Seed used by the RecollectBeat verification runs. Random-lane assignment is a load-time
/// function of the seed; the same seed reproduces the same lanes.
pub const DEFAULT_SEED: u32 = 0x6b04_d9dc;

/// Playback mode. See the crate docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Real `rbsim::Sim` with no local input: the local objects miss, the opponent hits on time.
    Game,
    /// All-perfect AutoPlay: both halves are judged at arrival, every long/switch body is kept.
    Auto,
    /// Chart reader: every object is generated, nothing is judged or removed.
    Preview,
}

/// Note flight projection. Arcade preserves the measured route, while Vertical is a deterministic
/// straight-drop presentation for chart reading and optional play mods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallMode {
    Arcade,
    Vertical,
}

impl FallMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Arcade => "arcade",
            Self::Vertical => "vertical",
        }
    }
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Game => "game",
            Mode::Auto => "auto",
            Mode::Preview => "preview",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "game" => Some(Mode::Game),
            "auto" => Some(Mode::Auto),
            "preview" => Some(Mode::Preview),
            _ => None,
        }
    }
}

/// Playback options. Changing any of these rebuilds the runtime table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub seed: u32,
    /// Chart half played by the local player (`request.player_side`): 0 or 1.
    pub player_side: u8,
    /// Draw the opponent's half too. The web game defaults to off; Android normal play turns
    /// it on so the arcade's upper CPU presentation stays visible.
    pub show_opponent: bool,
    pub mode: Mode,
    pub fall_mode: FallMode,
    /// Displayed HI-SPEED factor in `1.0..=3.0` on the arcade's 0.1 grid. The core maps it to
    /// the raw level `s = 0..=20` and uses the original `e48/e4c/e50` geometry; the flight time
    /// in steps is unchanged.
    pub hi_speed: f32,
    /// Gauge rule of the play request (`+0x434`). `Standard` is the CLEAR GAUGE; `Hard` shows
    /// the HP readouts and the DANGER layer. It is a play option, never derived from difficulty.
    pub gauge_mode: rbsim::GaugeMode,
    /// Size of every touch judgement rectangle in percent of the arcade rectangle
    /// (`50..=150`, default 100). Product extension: the arcade has no such setting.
    ///
    /// It is a load-time option (contract F17): the same touches must produce the same judgement
    /// log, so the area is part of the play configuration, never a live toggle. It scales the
    /// half width and half height together and leaves the timing windows alone
    /// (`rbsim::JudgeArea`).
    pub judge_area_percent: u16,
    /// Active play mods. Normalisation syncs `Mode::Auto` and `mods.autoplay`.
    pub mods: rbsim::Mods,
}

/// Stable serialized view of playback options shared by native and web callers.
#[derive(Debug, Clone, Serialize)]
pub struct OptionsSnapshot {
    pub seed: u32,
    pub seed_hex: String,
    pub player_side: u8,
    pub show_opponent: bool,
    pub mode: &'static str,
    pub fall_mode: &'static str,
    pub hi_speed: f32,
    pub gauge: &'static str,
    pub judge_area_percent: u16,
    pub mods: rbsim::ModsSnapshot,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            seed: DEFAULT_SEED,
            player_side: 0,
            show_opponent: false,
            mode: Mode::Game,
            fall_mode: FallMode::Arcade,
            hi_speed: 1.0,
            gauge_mode: rbsim::GaugeMode::Standard,
            judge_area_percent: JUDGE_AREA_DEFAULT_PERCENT,
            mods: rbsim::Mods::default(),
        }
    }
}

impl Options {
    /// Whether the viewer should draw the opponent half. Preview always exposes both halves so
    /// chart reading remains complete even when the explicit display option is off.
    pub const fn shows_opponent(self) -> bool {
        self.show_opponent || matches!(self.mode, Mode::Preview)
    }

    /// The judgement area scale handed to the simulation. [`Options::validate`] has already
    /// rejected out-of-range values; a caller that skipped it gets the arcade area rather than a
    /// panic.
    pub fn judge_area(self) -> rbsim::JudgeArea {
        rbsim::JudgeArea::from_percent(self.judge_area_percent).unwrap_or_default()
    }

    /// Sync Mode::Auto with `mods.autoplay` and FallMode::Vertical with `mods.straight_fall`:
    /// enabling either side enables both, while Preview stays the chart reader.
    pub fn normalized(mut self) -> Self {
        if self.mode == Mode::Auto {
            self.mods.autoplay = true;
        }
        if self.mods.autoplay && self.mode == Mode::Game {
            self.mode = Mode::Auto;
        }
        if self.fall_mode == FallMode::Vertical {
            self.mods.straight_fall = true;
        }
        if self.mods.straight_fall {
            self.fall_mode = FallMode::Vertical;
        }
        self
    }

    pub fn snapshot(self) -> OptionsSnapshot {
        OptionsSnapshot {
            seed: self.seed,
            seed_hex: format!("0x{:08x}", self.seed),
            player_side: self.player_side,
            show_opponent: self.show_opponent,
            mode: self.mode.as_str(),
            fall_mode: self.fall_mode.as_str(),
            hi_speed: self.hi_speed,
            gauge: self.gauge_mode.as_str(),
            judge_area_percent: self.judge_area_percent,
            mods: self.normalized().mods.to_snapshot(),
        }
    }

    /// Validate values that are shared by every playback entry point. `player_side = 2` is the
    /// dual-play sentinel (both halves touch-driven; see `rbsim::Runtime::build_with_speed`).
    pub fn validate(self) -> Result<(), String> {
        if self.player_side > 2 {
            return Err("player_side must be 0, 1 or 2 (dual)".to_owned());
        }
        if !self.hi_speed.is_finite() || !(1.0..=3.0).contains(&self.hi_speed) {
            return Err("hi_speed must be in 1.0..=3.0".to_owned());
        }
        // `rbsim::Geo::new` snaps to the arcade's integer level and asserts the grid. Validate
        // here first so a public caller gets an error instead of a panic. The tolerance covers
        // the f32 round-trip of values such as 2.6 without admitting arbitrary fractions.
        let tenths = (self.hi_speed - 1.0) * 10.0;
        if (tenths - tenths.round()).abs() > 1e-4 {
            return Err("hi_speed must be on the arcade 0.1 grid".to_owned());
        }
        // The judgement area is a product extension with one accepted range; `rbsim::JudgeArea`
        // rejects the same values, so a bad setting must fail here instead of silently playing
        // with the arcade rectangle.
        if rbsim::JudgeArea::from_percent(self.judge_area_percent).is_err() {
            return Err(format!(
                "judge_area_percent must be in {}..={} percent",
                rbsim::JUDGE_AREA_MIN_PERCENT,
                rbsim::JUDGE_AREA_MAX_PERCENT
            ));
        }
        let norm = self.normalized();
        norm.mods.validate()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_matches_the_public_option_shape() {
        let snapshot = Options {
            seed: 0x12ab_34cd,
            player_side: 1,
            show_opponent: true,
            mode: Mode::Preview,
            fall_mode: FallMode::Arcade,
            hi_speed: 2.0,
            gauge_mode: rbsim::GaugeMode::Hard,
            judge_area_percent: 125,
            mods: rbsim::Mods::default(),
        }
        .snapshot();
        assert_eq!(snapshot.seed_hex, "0x12ab34cd");
        assert_eq!(snapshot.mode, "preview");
        assert_eq!(snapshot.player_side, 1);
        assert!(snapshot.show_opponent);
        assert_eq!(snapshot.hi_speed, 2.0);
        assert_eq!(snapshot.gauge, "hard");
        assert_eq!(snapshot.judge_area_percent, 125);
    }

    #[test]
    fn judge_area_percent_is_validated_and_defaults_to_the_arcade_area() {
        assert_eq!(Options::default().judge_area_percent, 100);
        assert_eq!(
            Options::default().judge_area(),
            rbsim::JudgeArea::from_percent(100).unwrap()
        );
        for percent in [50, 100, 150] {
            assert!(Options {
                judge_area_percent: percent,
                ..Options::default()
            }
            .validate()
            .is_ok());
        }
        for percent in [0, 49, 151, u16::MAX] {
            assert_eq!(
                Options {
                    judge_area_percent: percent,
                    ..Options::default()
                }
                .validate(),
                Err("judge_area_percent must be in 50..=150 percent".to_owned())
            );
        }
    }

    #[test]
    fn preview_always_shows_the_opponent_half() {
        assert!(!Options::default().shows_opponent());
        assert!(Options {
            show_opponent: true,
            ..Options::default()
        }
        .shows_opponent());
        assert!(Options {
            mode: Mode::Preview,
            ..Options::default()
        }
        .shows_opponent());
    }

    #[test]
    fn hi_speed_must_be_on_the_arcade_grid() {
        for speed in [1.0, 1.2, 2.6, 3.0] {
            assert!(Options {
                hi_speed: speed,
                ..Options::default()
            }
            .validate()
            .is_ok());
        }
        assert_eq!(
            Options {
                hi_speed: 1.23,
                ..Options::default()
            }
            .validate(),
            Err("hi_speed must be on the arcade 0.1 grid".to_owned())
        );
    }

    #[test]
    fn straight_fall_and_vertical_fall_sync_each_other() {
        let vertical = Options {
            fall_mode: FallMode::Vertical,
            ..Options::default()
        }
        .normalized();
        assert!(vertical.mods.straight_fall);
        assert_eq!(vertical.fall_mode, FallMode::Vertical);
        let straight = Options {
            mods: rbsim::Mods {
                straight_fall: true,
                ..rbsim::Mods::default()
            },
            ..Options::default()
        }
        .normalized();
        assert_eq!(straight.fall_mode, FallMode::Vertical);
        assert!(straight.mods.straight_fall);
        assert!(straight.validate().is_ok());
    }
}

/// A short snapshot of the judgement state, available in game mode only.
#[derive(Debug, Clone, Serialize)]
pub struct GameState {
    pub frame: i32,
    pub score: [i32; 2],
    pub score_target: [i32; 2],
    pub display_score: [i32; 2],
    pub combo: [u32; 2],
    pub max_combo: [u32; 2],
    pub judgement_units: [u32; 2],
    pub reflec_launches: [u32; 2],
    pub reflec_limit: [u32; 2],
    pub gauge: [i32; 2],
    /// HARD/HP life readouts per side in tenths (0 local, 1 rival).
    #[serde(skip)]
    pub life: [rbsim::Life; 2],
    pub achievement: f32,
    pub opponent_achievement: f32,
    pub normal_clear: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mod_failure: Option<rbsim::ModFailure>,
    pub counters: [[u32; 5]; 2],
    pub events: usize,
    pub hash: u64,
    pub timing: TimingSummary,
}
