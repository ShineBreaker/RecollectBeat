//! Play mods: the 19-mod model, its validation, snapshot form, scoring multipliers and timing windows.

use serde::{Deserialize, Serialize};

use crate::judge::{Window, Windows, WINDOWS_A, WINDOWS_B};

/// One of the six rate-changing mods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateKind {
    HalfTime,
    DoubleTime,
    Nightcore,
    CustomSpeed,
    WindUp,
    WindDown,
}

impl RateKind {
    pub fn id(self) -> &'static str {
        match self {
            RateKind::HalfTime => "half_time",
            RateKind::DoubleTime => "double_time",
            RateKind::Nightcore => "nightcore",
            RateKind::CustomSpeed => "custom_speed",
            RateKind::WindUp => "wind_up",
            RateKind::WindDown => "wind_down",
        }
    }
}

/// Whether the pitch follows the playback rate or is preserved by time stretching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchMode {
    Preserve,
    FollowRate,
}

/// The configured rate of the active rate mod.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RateConfig {
    pub kind: RateKind,
    /// Constant rate for HalfTime/DoubleTime/Nightcore/CustomSpeed.
    pub rate: f32,
    /// Starting rate for WindUp/WindDown (also mirrors `rate` for constant kinds).
    pub initial: f32,
    /// Ending rate for WindUp/WindDown (also mirrors `rate` for constant kinds).
    pub final_rate: f32,
    pub pitch: PitchMode,
}

impl RateConfig {
    pub fn half_time(rate: f32) -> Self {
        Self {
            kind: RateKind::HalfTime,
            rate,
            initial: rate,
            final_rate: rate,
            pitch: PitchMode::Preserve,
        }
    }

    pub fn double_time(rate: f32) -> Self {
        Self {
            kind: RateKind::DoubleTime,
            rate,
            initial: rate,
            final_rate: rate,
            pitch: PitchMode::Preserve,
        }
    }

    pub fn nightcore(rate: f32) -> Self {
        Self {
            kind: RateKind::Nightcore,
            rate,
            initial: rate,
            final_rate: rate,
            pitch: PitchMode::FollowRate,
        }
    }

    pub fn custom_speed(rate: f32) -> Self {
        Self {
            kind: RateKind::CustomSpeed,
            rate,
            initial: rate,
            final_rate: rate,
            pitch: PitchMode::Preserve,
        }
    }

    pub fn wind_up(initial: f32, final_rate: f32) -> Self {
        Self {
            kind: RateKind::WindUp,
            rate: final_rate,
            initial,
            final_rate,
            pitch: PitchMode::FollowRate,
        }
    }

    pub fn wind_down(initial: f32, final_rate: f32) -> Self {
        Self {
            kind: RateKind::WindDown,
            rate: final_rate,
            initial,
            final_rate,
            pitch: PitchMode::FollowRate,
        }
    }

    pub fn default_for(kind: RateKind) -> Self {
        match kind {
            RateKind::HalfTime => Self::half_time(0.75),
            RateKind::DoubleTime => Self::double_time(1.50),
            RateKind::Nightcore => Self::nightcore(1.50),
            RateKind::CustomSpeed => Self::custom_speed(1.00),
            RateKind::WindUp => Self::wind_up(1.00, 1.50),
            RateKind::WindDown => Self::wind_down(1.00, 0.75),
        }
    }

    pub fn validate(self) -> Result<(), String> {
        if !self.rate.is_finite() || !self.initial.is_finite() || !self.final_rate.is_finite() {
            return Err("rate must be finite".to_owned());
        }
        match self.kind {
            RateKind::HalfTime => check_range(self.rate, 0.50, 0.99, "half_time rate")?,
            RateKind::DoubleTime | RateKind::Nightcore => {
                check_range(self.rate, 1.01, 2.00, "double_time/nightcore rate")?
            }
            RateKind::CustomSpeed => check_range(self.rate, 0.50, 2.00, "custom_speed rate")?,
            RateKind::WindUp => {
                check_range(self.initial, 0.50, 2.00, "wind_up initial")?;
                check_range(self.final_rate, 0.50, 2.00, "wind_up final_rate")?;
                if self.initial >= self.final_rate {
                    return Err("wind_up requires initial < final_rate".to_owned());
                }
            }
            RateKind::WindDown => {
                check_range(self.initial, 0.50, 2.00, "wind_down initial")?;
                check_range(self.final_rate, 0.50, 2.00, "wind_down final_rate")?;
                if self.initial <= self.final_rate {
                    return Err("wind_down requires initial > final_rate".to_owned());
                }
            }
        }
        Ok(())
    }

    fn to_snapshot(self) -> RateSnapshot {
        RateSnapshot {
            kind: self.kind,
            rate: Some(self.rate),
            initial: Some(self.initial),
            final_rate: Some(self.final_rate),
            pitch: Some(self.pitch),
        }
    }
}

fn check_range(value: f32, min: f32, max: f32, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(min..=max).contains(&value) {
        return Err(format!("{name} must be in {min:.2}..={max:.2}"));
    }
    Ok(())
}

/// Mod-induced failure reported by the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModFailure {
    SuddenDeath,
    Perfect,
}

impl ModFailure {
    pub fn as_str(self) -> &'static str {
        match self {
            ModFailure::SuddenDeath => "sudden_death",
            ModFailure::Perfect => "perfect",
        }
    }
}

/// The 19 play mods: thirteen boolean toggles and at most one rate mod.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mods {
    pub easy: bool,
    pub straight_fall: bool,
    pub hard_rock: bool,
    pub relax: bool,
    pub infinite_just_reflec: bool,
    pub sudden_death: bool,
    pub perfect: bool,
    pub autoplay: bool,
    pub hidden: bool,
    pub invisible: bool,
    pub flashlight: bool,
    pub synesthesia: bool,
    pub muted: bool,
    pub rate: Option<RateConfig>,
}

const MOD_ORDER: [&str; 19] = [
    "easy",
    "half_time",
    "straight_fall",
    "double_time",
    "nightcore",
    "hard_rock",
    "sudden_death",
    "perfect",
    "hidden",
    "invisible",
    "flashlight",
    "autoplay",
    "relax",
    "custom_speed",
    "infinite_just_reflec",
    "muted",
    "synesthesia",
    "wind_up",
    "wind_down",
];

const RATE_IDS: [(&str, RateKind); 6] = [
    ("half_time", RateKind::HalfTime),
    ("double_time", RateKind::DoubleTime),
    ("nightcore", RateKind::Nightcore),
    ("custom_speed", RateKind::CustomSpeed),
    ("wind_up", RateKind::WindUp),
    ("wind_down", RateKind::WindDown),
];

impl Mods {
    pub fn is_empty(self) -> bool {
        !self.easy
            && !self.straight_fall
            && !self.hard_rock
            && !self.relax
            && !self.infinite_just_reflec
            && !self.sudden_death
            && !self.perfect
            && !self.autoplay
            && !self.hidden
            && !self.invisible
            && !self.flashlight
            && !self.synesthesia
            && !self.muted
            && self.rate.is_none()
    }

    pub fn any(self) -> bool {
        !self.is_empty()
    }

    /// Only Autoplay is unranked; every other mod still records its run.
    pub fn unranked(self) -> bool {
        self.autoplay
    }

    /// Product of the non-rate mod multipliers, floored at `0.01`.
    pub fn static_score_multiplier(self) -> f64 {
        let mut multiplier: f64 = 1.0;
        for (enabled, factor) in [
            (self.easy, 0.80),
            (self.straight_fall, 0.85),
            (self.hard_rock, 1.09),
            (self.sudden_death, 1.00),
            (self.perfect, 1.00),
            (self.hidden, 1.04),
            (self.invisible, 1.25),
            (self.flashlight, 1.20),
            (self.autoplay, 1.00),
            (self.relax, 0.10),
            (self.infinite_just_reflec, 0.85),
            (self.muted, 1.00),
            (self.synesthesia, 0.80),
        ] {
            if enabled {
                multiplier *= factor;
            }
        }
        multiplier.max(0.01)
    }

    /// Score multiplier at one instantaneous playback rate (static mods times the rate curve).
    pub fn score_multiplier_at_rate(self, rate: f64) -> f64 {
        (self.static_score_multiplier() * rate_multiplier(rate)).max(0.01)
    }

    /// Configured score multiplier: constant-rate mods return the exact factor, while
    /// WindUp/WindDown return the midpoint between their start and end multipliers.
    pub fn score_multiplier(self) -> f64 {
        match self.rate {
            Some(rate) if is_ramp_rate(rate.kind) => {
                let (start, end) = self.score_multiplier_range();
                (start + end) * 0.5
            }
            Some(rate) => self.score_multiplier_at_rate(f64::from(rate.rate)),
            None => self.static_score_multiplier(),
        }
    }

    /// Start and end score multipliers; constant-rate and unmodded configs return `(m, m)`.
    pub fn score_multiplier_range(self) -> (f64, f64) {
        match self.rate {
            Some(rate) if is_ramp_rate(rate.kind) => (
                self.score_multiplier_at_rate(f64::from(rate.initial)),
                self.score_multiplier_at_rate(f64::from(rate.final_rate)),
            ),
            _ => {
                let multiplier = self.score_multiplier();
                (multiplier, multiplier)
            }
        }
    }

    pub fn validate(self) -> Result<(), String> {
        if self.easy && self.hard_rock {
            return Err("easy and hard_rock conflict".to_owned());
        }
        if self.sudden_death && self.perfect {
            return Err("sudden_death and perfect conflict".to_owned());
        }
        if self.autoplay && self.relax {
            return Err("autoplay and relax conflict".to_owned());
        }
        if self.invisible && self.hidden {
            return Err("invisible and hidden conflict".to_owned());
        }
        if self.invisible && self.flashlight {
            return Err("invisible and flashlight conflict".to_owned());
        }
        if let Some(rate) = self.rate {
            rate.validate()?;
        }
        Ok(())
    }

    pub fn enabled_ids(self) -> Vec<&'static str> {
        let rate_id = self.rate.map(|rate| rate.kind.id());
        MOD_ORDER
            .iter()
            .copied()
            .filter(|id| match *id {
                "easy" => self.easy,
                "straight_fall" => self.straight_fall,
                "hard_rock" => self.hard_rock,
                "relax" => self.relax,
                "infinite_just_reflec" => self.infinite_just_reflec,
                "sudden_death" => self.sudden_death,
                "perfect" => self.perfect,
                "autoplay" => self.autoplay,
                "hidden" => self.hidden,
                "invisible" => self.invisible,
                "flashlight" => self.flashlight,
                "synesthesia" => self.synesthesia,
                "muted" => self.muted,
                other => rate_id == Some(other),
            })
            .collect()
    }

    pub fn to_snapshot(self) -> ModsSnapshot {
        ModsSnapshot {
            enabled: self.enabled_ids().into_iter().map(str::to_owned).collect(),
            rate: self.rate.map(RateConfig::to_snapshot),
        }
    }

    pub fn from_snapshot(snapshot: &ModsSnapshot) -> Result<Self, String> {
        let mut mods = Mods::default();
        let mut rate_kind: Option<RateKind> = None;
        for id in &snapshot.enabled {
            if let Some((_, kind)) = RATE_IDS.iter().find(|(name, _)| *name == id) {
                if rate_kind.is_some() {
                    return Err("multiple rate mods conflict".to_owned());
                }
                rate_kind = Some(*kind);
                continue;
            }
            match id.as_str() {
                "easy" => mods.easy = true,
                "straight_fall" => mods.straight_fall = true,
                "hard_rock" => mods.hard_rock = true,
                "relax" => mods.relax = true,
                "infinite_just_reflec" => mods.infinite_just_reflec = true,
                "sudden_death" => mods.sudden_death = true,
                "perfect" => mods.perfect = true,
                "autoplay" => mods.autoplay = true,
                "hidden" => mods.hidden = true,
                "invisible" => mods.invisible = true,
                "flashlight" => mods.flashlight = true,
                "synesthesia" => mods.synesthesia = true,
                "muted" => mods.muted = true,
                other => return Err(format!("unknown mod id: {other}")),
            }
        }
        let snapshot_rate = snapshot.rate.as_ref().map(rate_from_snapshot).transpose()?;
        match (rate_kind, snapshot_rate) {
            (Some(kind), Some(config)) => {
                if config.kind != kind {
                    return Err(format!(
                        "rate kind {} does not match enabled mod {}",
                        config.kind.id(),
                        kind.id()
                    ));
                }
                mods.rate = Some(config);
            }
            (Some(kind), None) => mods.rate = Some(RateConfig::default_for(kind)),
            (None, Some(config)) => mods.rate = Some(config),
            (None, None) => {}
        }
        mods.validate()?;
        Ok(mods)
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        if json.trim().is_empty() {
            return Ok(Mods::default());
        }
        let snapshot: ModsSnapshot =
            serde_json::from_str(json).map_err(|error| error.to_string())?;
        Self::from_snapshot(&snapshot)
    }
}

fn is_ramp_rate(kind: RateKind) -> bool {
    matches!(kind, RateKind::WindUp | RateKind::WindDown)
}

/// Per-note score factor for a playback rate. Rates outside `0.50..=2.00` are clamped and
/// non-finite values fall back to `1.00`.
pub fn rate_multiplier(rate: f64) -> f64 {
    if !rate.is_finite() {
        return 1.0;
    }
    let rate = rate.clamp(0.50, 2.00);
    if rate <= 0.75 {
        0.20 + (rate - 0.50) / 0.25 * (0.55 - 0.20)
    } else if rate < 1.00 {
        0.55 + (rate - 0.75) / 0.25 * (1.00 - 0.55)
    } else if rate == 1.00 {
        1.00
    } else {
        1.00 + (rate - 1.00) * 0.46
    }
}

fn rate_from_snapshot(snapshot: &RateSnapshot) -> Result<RateConfig, String> {
    let default = RateConfig::default_for(snapshot.kind);
    let config = match snapshot.kind {
        RateKind::HalfTime | RateKind::DoubleTime | RateKind::Nightcore | RateKind::CustomSpeed => {
            let rate = snapshot.rate.unwrap_or(default.rate);
            RateConfig {
                kind: snapshot.kind,
                rate,
                initial: snapshot.initial.unwrap_or(rate),
                final_rate: snapshot.final_rate.unwrap_or(rate),
                pitch: snapshot.pitch.unwrap_or(default.pitch),
            }
        }
        RateKind::WindUp | RateKind::WindDown => {
            let initial = snapshot
                .initial
                .or(snapshot.rate)
                .unwrap_or(default.initial);
            let final_rate = snapshot
                .final_rate
                .or(snapshot.rate)
                .unwrap_or(default.final_rate);
            RateConfig {
                kind: snapshot.kind,
                rate: snapshot.rate.unwrap_or(final_rate),
                initial,
                final_rate,
                pitch: snapshot.pitch.unwrap_or(default.pitch),
            }
        }
    };
    config.validate()?;
    Ok(config)
}

/// Snapshot of one rate mod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RateSnapshot {
    pub kind: RateKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_rate: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<PitchMode>,
}

/// Snapshot of the active mods.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ModsSnapshot {
    #[serde(default)]
    pub enabled: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<RateSnapshot>,
}

impl ModsSnapshot {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_empty() && self.rate.is_none()
    }
}

/// Easy's A windows: JUST -4..=5, GREAT -7..=7.
pub const EASY_WINDOWS_A: Windows = Windows {
    just: Window { min: -4, max: 5 },
    great: Window { min: -7, max: 7 },
};

/// Easy's B windows: JUST -5..=6, GREAT -7..=7.
pub const EASY_WINDOWS_B: Windows = Windows {
    just: Window { min: -5, max: 6 },
    great: Window { min: -7, max: 7 },
};

/// Hard Rock's A windows: JUST -1..=2, GREAT -4..=4.
pub const HARD_ROCK_WINDOWS_A: Windows = Windows {
    just: Window { min: -1, max: 2 },
    great: Window { min: -4, max: 4 },
};

/// Hard Rock's B windows: JUST -2..=3, GREAT -4..=4.
pub const HARD_ROCK_WINDOWS_B: Windows = Windows {
    just: Window { min: -2, max: 3 },
    great: Window { min: -4, max: 4 },
};

pub fn windows_a(mods: Mods) -> Windows {
    if mods.easy {
        EASY_WINDOWS_A
    } else if mods.hard_rock {
        HARD_ROCK_WINDOWS_A
    } else {
        WINDOWS_A
    }
}

pub fn windows_b(mods: Mods) -> Windows {
    if mods.easy {
        EASY_WINDOWS_B
    } else if mods.hard_rock {
        HARD_ROCK_WINDOWS_B
    } else {
        WINDOWS_B
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Grade, WINDOWS_A, WINDOWS_B};

    fn all_rate_kinds() -> [RateKind; 6] {
        [
            RateKind::HalfTime,
            RateKind::DoubleTime,
            RateKind::Nightcore,
            RateKind::CustomSpeed,
            RateKind::WindUp,
            RateKind::WindDown,
        ]
    }

    #[test]
    fn defaults_match_the_19_mod_contract() {
        let mods = Mods::default();
        assert!(mods.is_empty());
        assert!(!mods.any());
        assert!(!mods.unranked());
        assert!(mods.validate().is_ok());
        assert!(mods.enabled_ids().is_empty());

        let cases = [
            (RateConfig::half_time(0.75), RateKind::HalfTime, 0.75),
            (RateConfig::double_time(1.50), RateKind::DoubleTime, 1.50),
            (RateConfig::nightcore(1.50), RateKind::Nightcore, 1.50),
            (RateConfig::custom_speed(1.00), RateKind::CustomSpeed, 1.00),
            (RateConfig::wind_up(1.00, 1.50), RateKind::WindUp, 1.50),
            (RateConfig::wind_down(1.00, 0.75), RateKind::WindDown, 0.75),
        ];
        for (config, kind, rate) in cases {
            let default = RateConfig::default_for(kind);
            assert_eq!(default.kind, kind);
            assert_eq!(default.rate, rate);
            assert!(default.validate().is_ok());
            assert_eq!(default, config);
        }
        assert_eq!(RateConfig::nightcore(1.5).pitch, PitchMode::FollowRate);
        assert_eq!(RateConfig::double_time(1.5).pitch, PitchMode::Preserve);
        assert_eq!(ModFailure::SuddenDeath.as_str(), "sudden_death");
        assert_eq!(ModFailure::Perfect.as_str(), "perfect");
    }

    #[test]
    fn all_19_mods_round_trip_through_their_snapshot() {
        let mut cases: Vec<(Mods, &str)> = vec![(
            Mods {
                easy: true,
                ..Mods::default()
            },
            "easy",
        )];
        cases.push((
            Mods {
                hard_rock: true,
                ..Mods::default()
            },
            "hard_rock",
        ));
        cases.push((
            Mods {
                straight_fall: true,
                ..Mods::default()
            },
            "straight_fall",
        ));
        cases.push((
            Mods {
                relax: true,
                ..Mods::default()
            },
            "relax",
        ));
        cases.push((
            Mods {
                infinite_just_reflec: true,
                ..Mods::default()
            },
            "infinite_just_reflec",
        ));
        cases.push((
            Mods {
                sudden_death: true,
                ..Mods::default()
            },
            "sudden_death",
        ));
        cases.push((
            Mods {
                perfect: true,
                ..Mods::default()
            },
            "perfect",
        ));
        cases.push((
            Mods {
                autoplay: true,
                ..Mods::default()
            },
            "autoplay",
        ));
        cases.push((
            Mods {
                hidden: true,
                ..Mods::default()
            },
            "hidden",
        ));
        cases.push((
            Mods {
                invisible: true,
                ..Mods::default()
            },
            "invisible",
        ));
        cases.push((
            Mods {
                flashlight: true,
                ..Mods::default()
            },
            "flashlight",
        ));
        cases.push((
            Mods {
                synesthesia: true,
                ..Mods::default()
            },
            "synesthesia",
        ));
        cases.push((
            Mods {
                muted: true,
                ..Mods::default()
            },
            "muted",
        ));
        for kind in all_rate_kinds() {
            cases.push((
                Mods {
                    rate: Some(RateConfig::default_for(kind)),
                    ..Mods::default()
                },
                kind.id(),
            ));
        }
        assert_eq!(cases.len(), 19);
        let mut seen = Vec::new();
        for (mods, id) in cases {
            assert_eq!(mods.enabled_ids(), vec![id]);
            assert_eq!(mods.unranked(), id == "autoplay", "mod {id}");
            assert_eq!(mods.validate(), Ok(()));
            let snapshot = mods.to_snapshot();
            assert_eq!(snapshot.enabled, vec![id.to_owned()]);
            let json = serde_json::to_string(&snapshot).unwrap();
            assert_eq!(Mods::from_json(&json).unwrap(), mods, "mod {id}");
            seen.push(id);
        }
        assert_eq!(seen.len(), 19);
    }

    #[test]
    fn enabled_ids_use_the_canonical_order() {
        let mods = Mods {
            easy: true,
            sudden_death: true,
            muted: true,
            rate: Some(RateConfig::custom_speed(1.5)),
            ..Mods::default()
        };
        assert_eq!(
            mods.enabled_ids(),
            vec!["easy", "sudden_death", "custom_speed", "muted"]
        );
    }

    #[test]
    fn conflict_matrix_reports_each_pair() {
        let pairs = [
            (
                Mods {
                    easy: true,
                    hard_rock: true,
                    ..Mods::default()
                },
                "easy and hard_rock conflict",
            ),
            (
                Mods {
                    sudden_death: true,
                    perfect: true,
                    ..Mods::default()
                },
                "sudden_death and perfect conflict",
            ),
            (
                Mods {
                    autoplay: true,
                    relax: true,
                    ..Mods::default()
                },
                "autoplay and relax conflict",
            ),
            (
                Mods {
                    invisible: true,
                    hidden: true,
                    ..Mods::default()
                },
                "invisible and hidden conflict",
            ),
            (
                Mods {
                    invisible: true,
                    flashlight: true,
                    ..Mods::default()
                },
                "invisible and flashlight conflict",
            ),
        ];
        for (mods, message) in pairs {
            assert_eq!(mods.validate(), Err(message.to_owned()));
        }
    }

    #[test]
    fn every_rate_pair_conflicts_in_the_snapshot() {
        let ids = [
            "half_time",
            "double_time",
            "nightcore",
            "custom_speed",
            "wind_up",
            "wind_down",
        ];
        for i in 0..ids.len() {
            for j in i + 1..ids.len() {
                let snapshot = ModsSnapshot {
                    enabled: vec![ids[i].to_owned(), ids[j].to_owned()],
                    rate: None,
                };
                assert!(
                    Mods::from_snapshot(&snapshot).is_err(),
                    "{}+{} must conflict",
                    ids[i],
                    ids[j]
                );
            }
        }
    }

    #[test]
    fn snapshots_reject_unknown_ids_and_mismatched_rates() {
        let unknown = ModsSnapshot {
            enabled: vec!["secret_mod".to_owned()],
            rate: None,
        };
        assert!(Mods::from_json(&serde_json::to_string(&unknown).unwrap()).is_err());
        assert!(Mods::from_json(r#"{"enabled":["not_a_mod"]}"#).is_err());

        let mismatched = ModsSnapshot {
            enabled: vec!["half_time".to_owned()],
            rate: Some(RateSnapshot {
                kind: RateKind::Nightcore,
                rate: None,
                initial: None,
                final_rate: None,
                pitch: None,
            }),
        };
        assert!(Mods::from_snapshot(&mismatched).is_err());

        let defaulted = Mods::from_json(r#"{"enabled":["double_time"]}"#).unwrap();
        assert_eq!(
            defaulted,
            Mods {
                rate: Some(RateConfig::default_for(RateKind::DoubleTime)),
                ..Mods::default()
            }
        );

        let rate_only = Mods::from_json(r#"{"rate":{"kind":"half_time","rate":0.8}}"#).unwrap();
        assert_eq!(
            rate_only,
            Mods {
                rate: Some(RateConfig::half_time(0.8)),
                ..Mods::default()
            }
        );
        assert_eq!(Mods::from_json("   ").unwrap(), Mods::default());
        assert!(Mods::from_json("{").is_err());
    }

    #[test]
    fn snapshots_reject_conflicting_mod_pairs() {
        for json in [
            r#"{"enabled":["easy","hard_rock"]}"#,
            r#"{"enabled":["sudden_death","perfect"]}"#,
            r#"{"enabled":["autoplay","relax"]}"#,
            r#"{"enabled":["invisible","hidden"]}"#,
            r#"{"enabled":["invisible","flashlight"]}"#,
        ] {
            assert!(Mods::from_json(json).is_err(), "{json}");
        }
    }

    #[test]
    fn rate_config_validation_checks_ranges_and_direction() {
        let valid = [
            RateConfig::half_time(0.50),
            RateConfig::half_time(0.99),
            RateConfig::double_time(1.01),
            RateConfig::double_time(2.00),
            RateConfig::nightcore(1.01),
            RateConfig::nightcore(2.00),
            RateConfig::custom_speed(0.50),
            RateConfig::custom_speed(2.00),
            RateConfig::wind_up(0.50, 1.00),
            RateConfig::wind_down(2.00, 1.00),
        ];
        for config in valid {
            assert_eq!(config.validate(), Ok(()), "{config:?}");
        }
        let invalid = [
            RateConfig::half_time(0.49),
            RateConfig::half_time(1.00),
            RateConfig::double_time(1.00),
            RateConfig::double_time(2.01),
            RateConfig::nightcore(1.00),
            RateConfig::nightcore(2.01),
            RateConfig::custom_speed(0.49),
            RateConfig::custom_speed(2.01),
            RateConfig::wind_up(1.50, 1.00),
            RateConfig::wind_up(1.50, 1.50),
            RateConfig::wind_down(0.75, 1.00),
            RateConfig::wind_down(1.00, 1.00),
            RateConfig {
                rate: f32::NAN,
                ..RateConfig::half_time(0.75)
            },
            RateConfig {
                initial: f32::INFINITY,
                ..RateConfig::wind_up(1.0, 1.5)
            },
        ];
        for config in invalid {
            assert!(config.validate().is_err(), "{config:?}");
        }
    }

    #[test]
    fn timing_windows_follow_easy_and_hard_rock() {
        assert_eq!(windows_a(Mods::default()), WINDOWS_A);
        assert_eq!(windows_b(Mods::default()), WINDOWS_B);
        assert_eq!(
            windows_a(Mods {
                easy: true,
                ..Mods::default()
            }),
            EASY_WINDOWS_A
        );
        assert_eq!(
            windows_b(Mods {
                easy: true,
                ..Mods::default()
            }),
            EASY_WINDOWS_B
        );
        assert_eq!(
            windows_a(Mods {
                hard_rock: true,
                ..Mods::default()
            }),
            HARD_ROCK_WINDOWS_A
        );
        assert_eq!(
            windows_b(Mods {
                hard_rock: true,
                ..Mods::default()
            }),
            HARD_ROCK_WINDOWS_B
        );
        assert_eq!(crate::judge::grade_for_hit(EASY_WINDOWS_A, 4), Grade::Just);
        assert_eq!(crate::judge::grade_for_hit(EASY_WINDOWS_A, 6), Grade::Great);
        assert_eq!(crate::judge::grade_for_hit(EASY_WINDOWS_A, 8), Grade::Good);
        assert_eq!(
            crate::judge::grade_for_hit(HARD_ROCK_WINDOWS_A, 3),
            Grade::Great
        );
        assert_eq!(
            crate::judge::grade_for_hit(HARD_ROCK_WINDOWS_A, -2),
            Grade::Great
        );
        assert_eq!(
            crate::judge::grade_for_hit(HARD_ROCK_WINDOWS_A, 1),
            Grade::Just
        );
    }

    #[test]
    fn rate_multiplier_matches_anchor_points_and_is_monotonic() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(close(rate_multiplier(0.50), 0.20));
        assert!(close(rate_multiplier(0.75), 0.55));
        assert!(close(rate_multiplier(1.00), 1.00));
        assert!(close(rate_multiplier(1.50), 1.23));
        assert!(close(rate_multiplier(2.00), 1.46));
        assert!(close(rate_multiplier(0.20), 0.20));
        assert!(close(rate_multiplier(2.50), 1.46));
        assert!(close(rate_multiplier(f64::NAN), 1.00));
        assert!(close(rate_multiplier(f64::INFINITY), 1.00));
        let mut previous = rate_multiplier(0.50);
        for step in 1..=150 {
            let rate = 0.50 + f64::from(step) * 0.01;
            let next = rate_multiplier(rate);
            assert!(next >= previous, "rate {rate}");
            previous = next;
        }
    }

    #[test]
    fn score_multipliers_stack_and_floor_at_one_percent() {
        assert_eq!(Mods::default().static_score_multiplier(), 1.0);
        assert_eq!(Mods::default().score_multiplier(), 1.0);
        assert_eq!(Mods::default().score_multiplier_range(), (1.0, 1.0));
        assert!(
            (Mods {
                hidden: true,
                ..Mods::default()
            }
            .score_multiplier()
                - 1.04)
                .abs()
                < 1e-12
        );
        assert!(
            (Mods {
                hard_rock: true,
                ..Mods::default()
            }
            .score_multiplier()
                - 1.09)
                .abs()
                < 1e-12
        );
        let stacked = Mods {
            hidden: true,
            hard_rock: true,
            ..Mods::default()
        };
        assert!((stacked.static_score_multiplier() - 1.04 * 1.09).abs() < 1e-12);
        let floored = Mods {
            easy: true,
            straight_fall: true,
            relax: true,
            infinite_just_reflec: true,
            synesthesia: true,
            rate: Some(RateConfig::half_time(0.50)),
            ..Mods::default()
        };
        assert!((floored.static_score_multiplier() - 0.8 * 0.85 * 0.1 * 0.85 * 0.8).abs() < 1e-12);
        assert_eq!(floored.score_multiplier_at_rate(0.50), 0.01);
        assert_eq!(floored.score_multiplier(), 0.01);
        assert_eq!(floored.score_multiplier_range(), (0.01, 0.01));
    }

    #[test]
    fn score_multiplier_range_and_midpoint_for_ramp_rates() {
        let dt = Mods {
            rate: Some(RateConfig::double_time(1.50)),
            ..Mods::default()
        };
        assert!((dt.score_multiplier() - 1.23).abs() < 1e-12);
        assert_eq!(
            dt.score_multiplier_range(),
            (dt.score_multiplier(), dt.score_multiplier())
        );
        let up = Mods {
            rate: Some(RateConfig::wind_up(1.00, 1.50)),
            ..Mods::default()
        };
        let (start, end) = up.score_multiplier_range();
        assert!((start - 1.00).abs() < 1e-12);
        assert!((end - 1.23).abs() < 1e-12);
        assert!((up.score_multiplier() - 1.115).abs() < 1e-12);
        let down = Mods {
            rate: Some(RateConfig::wind_down(1.50, 1.00)),
            ..Mods::default()
        };
        assert_eq!(down.score_multiplier_range(), (end, start));
        assert!((down.score_multiplier() - 1.115).abs() < 1e-12);
    }

    #[test]
    fn unranked_is_true_only_for_autoplay_combinations() {
        let mut mods = Mods {
            easy: true,
            straight_fall: true,
            relax: true,
            infinite_just_reflec: true,
            hidden: true,
            ..Mods::default()
        };
        assert!(!mods.unranked());
        mods.autoplay = true;
        assert!(mods.unranked());
    }
}
