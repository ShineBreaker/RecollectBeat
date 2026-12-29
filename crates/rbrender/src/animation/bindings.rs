//! The external package chooses a scene for a semantic role. Archive names and
//! picker indices are not GPU resource IDs.
use super::{
    Role::{self, *},
    BINDINGS,
};

impl Role {
    /// Resolve a manifest role (case-sensitive, e.g. `JudgeJust`).
    pub fn named(name: &str) -> Option<Self> {
        use serde::de::value::{Error, StrDeserializer};
        serde::Deserialize::deserialize(StrDeserializer::<Error>::new(name)).ok()
    }

    pub fn slot(self) -> &'static str {
        match self {
            Background | BackgroundClear | Background2 | Background2Clear | Background3
            | Background3Clear => "stage.backdrop",
            Frame1 | Frame2 | Frame3 | Frame4 | Frame5 | Frame6 | FrameDown => "stage.frame",
            SwitchHeadOn | SwitchHeadOff | SwitchBodyOn | SwitchBodyOff | SwitchTail
            | SwitchLongTail => "note.switch_long",
            LongTailRed | LongTailBlue => "note.hold",
            SlideBigRed | SlideBigBlue | SlideSmallRed | SlideSmallBlue => "note.slide_wide",
            Collection | CollectionTop | CollectionBig | CollectionSmall => "note.modifiers",
            TopAssistBeam => "stage.guides",
            TopRingGlow => "stage.top_rings",
            Hit | HitAlternate => "fx.hit",
            SlideHit | SlideHitAlternate => "fx.slide_hit",
            HoldLoop | Keep => "fx.keep",
            Damage | DamageLowerRed | DamageLowerBlue | DamageUpperRed | DamageUpperBlue
            | StageDamageRed | StageDamageBlue => "fx.miss_damage",
            JudgeJust | JudgeGreat | JudgeGood | JudgeMiss | JudgeKeep => "fx.judgement_caption",
            WallRed | WallBlue | ReflecFlight | ReflecTop => "fx.reflec_flight",
            GaugeRed | GaugeBlue | ClearGauge | LifeGaugeYou | LifeGaugeRival => "hud.style",
            FullComboYou | FullComboRival | FullComboBurstYou | FullComboBurstRival
            | ExcellentYou | ExcellentRival | ExcellentBurstYou | ExcellentBurstRival
            | FinishBlack | FinishBeamRed | FinishBeamBlue | FinishBeamYellow | FinishBeamGreen
            | FinishBeamPurple | Ready | Danger | DangerEff | FailedShutter => "fx.milestone",
            _ => "ui.chrome",
        }
    }

    /// Legacy pickers have a finite set of numbered aliases. Studio picks a
    /// package first and binds any numbered archive to the primary roles.
    pub fn legacy_bindings(archive: &str) -> Vec<(Role, &str)> {
        let source = if archive.starts_with("gmframe_") {
            "gmframe_00"
        } else if archive.starts_with("gmbg_") {
            "gmbg_00"
        } else if archive.starts_with("gmexp_") && archive != "gmexp_effect" {
            "gmexp_00"
        } else {
            archive
        };
        BINDINGS
            .iter()
            .filter_map(|&(role, name, scene)| (name == source).then_some((role, scene)))
            .collect()
    }
}
