//! Gameplay substitutions for gmframe's named movie clips (K134, 0x1014c440).

use rbviewer_core::Difficulty;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FrameSlot {
    Round,
    Difficulty,
    Player,
    Rival,
    PlayerOrb,
    RivalOrb,
}

impl FrameSlot {
    pub fn from_art(movie: &str, texture: &str) -> Option<Self> {
        Some(match (movie, texture) {
            ("frame_round", "frame_round_03") => Self::Round,
            ("frame_dif", "frame_dif_b") => Self::Difficulty,
            ("player_you", "player_you_red") => Self::Player,
            ("player_rival", "player_rival_red") => Self::Rival,
            ("orb_you", "orb_red") => Self::PlayerOrb,
            ("orb_rival", "orb_red") => Self::RivalOrb,
            _ => return None,
        })
    }

    pub fn textures(self) -> &'static [&'static str] {
        match self {
            Self::Round => &["frame_round_00"],
            Self::Difficulty => &["frame_dif_b", "frame_dif_m", "frame_dif_h", "frame_dif_wh"],
            Self::Player => &["player_you_red", "player_you_blue"],
            Self::Rival => &["player_rival_red", "player_rival_blue"],
            Self::PlayerOrb | Self::RivalOrb => &["orb_red", "orb_blue"],
        }
    }

    pub fn variant(
        self,
        (rival_red, player_red): (bool, bool),
        difficulty: Difficulty,
    ) -> Option<usize> {
        Some(match self {
            Self::Round => 0,
            Self::Difficulty => match difficulty {
                Difficulty::Basic => 0,
                Difficulty::Medium => 1,
                Difficulty::Hard => 2,
                Difficulty::WhiteHard => 3,
                Difficulty::Special => return None,
            },
            Self::Player | Self::PlayerOrb => usize::from(!player_red),
            Self::Rival | Self::RivalOrb => usize::from(!rival_red),
        })
    }
}

pub(super) fn profile_locator(name: &str) -> bool {
    matches!(
        name,
        "name_you"
            | "name_rival"
            | "torina_you"
            | "torina_rival"
            | "shop_you"
            | "shop_rival"
            | "area_you"
            | "area_rival"
            | "characard_s_you"
            | "characard_s_rival"
    )
}
