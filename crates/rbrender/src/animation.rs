//! Geometry for one fixed-step AFP timeline, reusable across surface recreation.

use bytemuck::{Pod, Zeroable};
use rbafp::eval::{flatten, Matrix};
use rbafp::{AnimPackage, Scene, SceneInstance};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut, Range};
mod stage_frame;
pub(crate) use stage_frame::FrameSlot;

/// Resource names and roles in the default 1P effect pools (reflecbeat 0x10164a10,
/// 0x10155f10, 0x10165540). The layer's script still controls its internal children.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Role {
    Background = 1,
    SwitchHeadOn,
    SwitchHeadOff,
    SwitchBodyOn,
    SwitchBodyOff,
    SwitchTail,
    Hit,
    SlideHit,
    Keep,
    Damage,
    HoldLoop,
    LongTailRed,
    LongTailBlue,
    SlideBigRed,
    SlideBigBlue,
    SlideSmallRed,
    SlideSmallBlue,
    DamageLowerRed,
    DamageLowerBlue,
    DamageUpperRed,
    DamageUpperBlue,
    JudgeMiss,
    JudgeJust,
    JudgeGreat,
    JudgeGood,
    JudgeKeep,
    WallRed,
    WallBlue,
    TopAssistBeam,
    TopRingGlow,
    FullComboYou,
    FullComboRival,
    FullComboBurstYou,
    FullComboBurstRival,
    ExcellentYou,
    ExcellentRival,
    ExcellentBurstYou,
    ExcellentBurstRival,
    FinishBlack,
    FinishBeamRed,
    FinishBeamBlue,
    FinishBeamYellow,
    FinishBeamGreen,
    FinishBeamPurple,
    Ready,
    ReflecFlight,
    ReflecTop,
    GaugeRed,
    GaugeBlue,
    ClearGauge,
    HitAlternate,
    SlideHitAlternate,
    BackgroundClear,
    Background2,
    Background2Clear,
    Background3,
    Background3Clear,
    Frame1,
    Frame2,
    Frame3,
    Frame4,
    Frame5,
    Frame6,
    Collection,
    CollectionTop,
    CollectionBig,
    CollectionSmall,
    RankC,
    RankB,
    RankA,
    RankAA,
    RankAAA,
    RankAAAPlus,
    RankS,
    NewRecord,
    ResultClearTitle,
    ResultFailedTitle,
    ResultClearEntrance,
    ResultFailedEntrance,
    CardSelect,
    CardBaseBasic,
    CardBaseMedium,
    CardBaseHard,
    CardBaseWhite,
    SelectDifficultyLight,
    ResultDifficultyLight,
    /// `gmparts/reflesia_life_gauge_you`: 241-frame leftward HP fill for the local side.
    LifeGaugeYou,
    /// `gmparts/reflesia_life_gauge_rival`: 241-frame rightward HP fill for the rival.
    LifeGaugeRival,
    /// `gmparts/danger`: the two scrolling DANGER! bands (60 frames).
    Danger,
    /// `gmparts/danger_eff`: the pulsing DANGER overlay (60 frames).
    DangerEff,
    /// `gmparts/shutter`: the wooden failed-play shutter (120 frames, 0x10160620).
    FailedShutter,
}

use Role::*;
impl Role {
    pub const MENU_MOVIES: [Role; 6] = [
        CardSelect,
        CardBaseBasic,
        CardBaseMedium,
        CardBaseHard,
        CardBaseWhite,
        SelectDifficultyLight,
    ];
    pub const RESULT_RANKS: [Role; 7] = [RankC, RankB, RankA, RankAA, RankAAA, RankAAAPlus, RankS];
    pub(crate) const STAGE_FRAMES: [Role; 6] = [Frame1, Frame2, Frame3, Frame4, Frame5, Frame6];

    // K145: 0x10164a10 pool flag, plus explicit layer overrides in
    // 0x101569e0, 0x1014bc20, 0x10152210 and 0x1014ec50.
    pub(crate) fn linear_filter(self) -> bool {
        matches!(
            self,
            SwitchHeadOn
                | SwitchHeadOff
                | SwitchBodyOn
                | SwitchBodyOff
                | SwitchTail
                | LongTailRed
                | LongTailBlue
                | ReflecFlight
                | ReflecTop
                | SlideBigRed
                | SlideBigBlue
                | SlideSmallRed
                | SlideSmallBlue
                | Collection
                | CollectionTop
                | CollectionBig
                | CollectionSmall
                | Ready
                | Background
                | BackgroundClear
                | Background2
                | Background2Clear
                | Background3
                | Background3Clear
                | FullComboYou
                | FullComboRival
                | FullComboBurstYou
                | FullComboBurstRival
                | ExcellentYou
                | ExcellentRival
                | ExcellentBurstYou
                | ExcellentBurstRival
        )
    }

    pub(crate) fn caption(grade: rbviewer_core::scene::Grade) -> Self {
        use rbviewer_core::scene::Grade;
        match grade {
            Grade::Just => JudgeJust,
            Grade::Great => JudgeGreat,
            Grade::Good => JudgeGood,
            Grade::Keep => JudgeKeep,
            Grade::Miss => JudgeMiss,
        }
    }
}
pub const BINDINGS: &[(Role, &str, &str)] = &[
    // K155: ordinary result composition's "clear" locator (0x100c3070).
    (ResultClearTitle, "result", "clear_01"),
    (ResultFailedTitle, "result", "failed_01"),
    (ResultClearEntrance, "result", "clear_00"),
    (ResultFailedEntrance, "result", "failed_00"),
    (CardSelect, "music", "card_select"),
    (CardBaseBasic, "music", "card_base_b"),
    (CardBaseMedium, "music", "card_base_m"),
    (CardBaseHard, "music", "card_base_h"),
    (CardBaseWhite, "music", "card_base_wh"),
    (SelectDifficultyLight, "music", "main_dif_select_eff"),
    (ResultDifficultyLight, "result", "main_dif_select_eff"),
    (NewRecord, "result", "newrecord"),
    (RankC, "result", "result_rank_l_00"),
    (RankB, "result", "result_rank_l_01"),
    (RankA, "result", "result_rank_l_02"),
    (RankAA, "result", "result_rank_l_03"),
    (RankAAA, "result", "result_rank_l_04"),
    (RankAAAPlus, "result", "result_rank_l_05"),
    (RankS, "result", "result_rank_l_06"),
    (Frame1, "gmframe_00", "gmframe"),
    (Frame2, "gmframe_01", "gmframe"),
    (Frame3, "gmframe_02", "gmframe"),
    (Frame4, "gmframe_03", "gmframe"),
    (Frame5, "gmframe_04", "gmframe"),
    (Frame6, "gmframe_05", "gmframe"),
    (Background, "gmbg_00", "gmbg_00"),
    (BackgroundClear, "gmbg_00", "gmbg_01"),
    (Background2, "gmbg_01", "gmbg_00"),
    (Background2Clear, "gmbg_01", "gmbg_01"),
    (Background3, "gmbg_02", "gmbg_00"),
    (Background3Clear, "gmbg_02", "gmbg_01"),
    (Collection, "gmobject", "eff_justcollection"),
    (CollectionTop, "gmobject", "eff_justcollection_top"),
    (CollectionBig, "gmobject", "eff_justcollection_bigbang_b"),
    (CollectionSmall, "gmobject", "eff_justcollection_bigbang_s"),
    (SwitchHeadOn, "gmobject", "swich_on"),
    (SwitchHeadOff, "gmobject", "swich_off"),
    (SwitchBodyOn, "gmobject", "swich_long_body_on"),
    (SwitchBodyOff, "gmobject", "swich_long_body_off"),
    (SwitchTail, "gmobject", "long_tail_bg_switch"),
    (SlideBigRed, "gmobject", "obj_bigbang_big_red"),
    (SlideBigBlue, "gmobject", "obj_bigbang_big_blue"),
    (SlideSmallRed, "gmobject", "obj_bigbang_small_red"),
    (SlideSmallBlue, "gmobject", "obj_bigbang_small_blue"),
    (LongTailRed, "gmobject", "eff_long_tail_red"),
    (LongTailBlue, "gmobject", "eff_long_tail_blue"),
    (Hit, "gmexp_00", "exp1_just"),
    (SlideHit, "gmexp_00", "exp1_bigbang"),
    (HitAlternate, "gmexp_01", "exp1_just"),
    (SlideHitAlternate, "gmexp_01", "exp1_bigbang"),
    (Keep, "gmexp_effect", "exp_keep"),
    (Damage, "gmexp_effect", "exp_damage"),
    (HoldLoop, "gmexp_effect", "exp_loop"),
    (DamageLowerRed, "gmparts", "damage_eff_you"),
    (DamageLowerBlue, "gmparts", "damage_eff_you"),
    (DamageUpperRed, "gmparts", "damage_eff_rival"),
    (DamageUpperBlue, "gmparts", "damage_eff_rival"),
    (JudgeMiss, "gmparts", "judge_miss"),
    (JudgeJust, "gmparts", "judge_just"),
    (JudgeGreat, "gmparts", "judge_great"),
    (JudgeGood, "gmparts", "judge_good"),
    (JudgeKeep, "gmparts", "judge_keep"),
    (WallRed, "gmparts", "exp_kabe_red"),
    (WallBlue, "gmparts", "exp_kabe_blue"),
    (TopAssistBeam, "gmobject", "top_assist"),
    (TopRingGlow, "gmparts", "line_top_eff"),
    (FullComboYou, "gmexp_effect", "fullcombo_text_you"),
    (FullComboRival, "gmexp_effect", "fullcombo_text_rival"),
    (FullComboBurstYou, "gmexp_effect", "exp_fullcombo_you"),
    (FullComboBurstRival, "gmexp_effect", "exp_fullcombo_rival"),
    (ExcellentYou, "gmexp_effect", "exc_text_you"),
    (ExcellentRival, "gmexp_effect", "exc_text_rival"),
    (ExcellentBurstYou, "gmexp_effect", "exp_exc_you"),
    (ExcellentBurstRival, "gmexp_effect", "exp_exc_rival"),
    (FinishBlack, "gmexp_effect", "black"),
    (FinishBeamRed, "gmexp_effect", "fullcombo_line_red"),
    (FinishBeamBlue, "gmexp_effect", "fullcombo_line_blue"),
    (FinishBeamYellow, "gmexp_effect", "fullcombo_line_yellow"),
    (FinishBeamGreen, "gmexp_effect", "fullcombo_line_green"),
    (FinishBeamPurple, "gmexp_effect", "fullcombo_line_purple"),
    (Ready, "gmparts", "ready"),
    (ReflecFlight, "gmobject", "eff_justreflec"),
    (ReflecTop, "gmobject", "eff_justreflec_top"),
    // eff_just_head_{red,blue}_01 carry the exported aep_mask_dummy tag: their only
    // geometry is a 16x16 magenta placeholder and they reference no textures. The
    // visible head ring is the eff_just_head_{red,blue} texture inside eff_justreflec,
    // so these helper scenes must not be bound as drawable sprites (REA 0x1015cb90,
    // 0x1015ccd0). Their exact masking target is still unproven.
    (GaugeRed, "gmparts", "jr_gauge_tubu_red"),
    (GaugeBlue, "gmparts", "jr_gauge_tubu_blue"),
    (ClearGauge, "gmparts", "cl_gauge"),
    (LifeGaugeYou, "gmparts", "reflesia_life_gauge_you"),
    (LifeGaugeRival, "gmparts", "reflesia_life_gauge_rival"),
    (Danger, "gmparts", "danger"),
    (DangerEff, "gmparts", "danger_eff"),
    (FailedShutter, "gmparts", "shutter"),
];

#[derive(Default)]
pub struct AnimationAssets {
    clips: BTreeMap<Role, AnimationAsset>,
    pub hud_swing: Option<HudSwing>,
    /// Bigbang shake of the HARD HUD body (`gmparts/gmbase_01`).
    pub hard_hud_swing: Option<HudSwing>,
    /// The same shake for `gmbase_01`'s versus HP bar, which rides a curve of its own.
    pub hard_bar_swing: Option<HudSwing>,
}

impl AnimationAssets {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Deref for AnimationAssets {
    type Target = BTreeMap<Role, AnimationAsset>;

    fn deref(&self) -> &Self::Target {
        &self.clips
    }
}

impl DerefMut for AnimationAssets {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.clips
    }
}

impl<'a> IntoIterator for &'a AnimationAssets {
    type Item = (&'a Role, &'a AnimationAsset);
    type IntoIter = std::collections::btree_map::Iter<'a, Role, AnimationAsset>;

    fn into_iter(self) -> Self::IntoIter {
        self.clips.iter()
    }
}

/// Horizontal motion of the ten HUD children placed by `gmparts/gmbase_00`.
///
/// CStage creates this layer during stage setup (REA 0x10153e80). The layer is a
/// normal AFP movie, so its root advances once per display step. The authored
/// root timeline has 36 steps: five at x=384, then a decaying swing that reaches
/// 344 on step 8, 420 on step 15 and 381.55 on step 35. A `do_action` on root
/// frame 2 stops the timeline there, so none of the swing plays by itself; the
/// labels `off` (frame 1) and `on` (frame 4) are its jump targets. A shake is a
/// jump to `on`: the swing plays once, the timeline wraps onto the stopped frame
/// and the HUD is back at rest. That reading follows from the timeline alone and
/// is not sampled on the cabinet.
///
/// The shake is the cabinet's "bigbang object effect (screen shake)", the switch
/// of customize page 4 (docs/ui-design.md). It plays for a local bigbang hit and
/// at no other time (user ruling, 2026-12-11); the routine that issues the jump
/// is not located. The playback scene reports the age of the latest such hit as
/// `bigbang_hit_age`. A hit that lands mid-swing restarts the sequence, as a second
/// jump to `on` would; whether the cabinet restarts or ignores it is not sampled.
///
/// The HARD layout (`gmparts/gmbase_01`, REA 0x10153e80 `obj+0x00 == 2`) tracks
/// `reflesia_gauge_you` for the body. Its versus bar (`reflesia_life_gauge_line`)
/// is placed on a curve of its own: 0.35/0.65/0.95 px right of the body on frames
/// 5-7, then never more than 0.55 px off it for the rest of the swing, so it has
/// its own sample list.
#[derive(Clone, Debug)]
pub struct HudSwing {
    /// Translation at the `off` label: the centre while no shake runs.
    rest: f32,
    /// Translations from the `on` label to the end of the timeline.
    xs: Vec<f32>,
}

impl HudSwing {
    const MOVIE: &'static str = "cl_gauge_you";
    pub const HARD_MOVIE: &'static str = "reflesia_gauge_you";
    pub const HARD_BAR_MOVIE: &'static str = "reflesia_life_gauge_line";
    /// Labels of `gmbase_00`/`gmbase_01` (`off: 1, on: 4`).
    const OFF: usize = 1;
    const ON: usize = 4;
    /// Whole root timelines of the reference material, frame 0 to 35.
    const BUILTIN_X: [f32; 36] = [
        384.0, 384.0, 384.0, 384.0, 384.0, 373.65, 363.35, 353.05, 344.0, 354.85, 365.7, 376.55,
        387.4, 398.25, 409.1, 420.0, 411.65, 402.95, 394.2, 385.45, 376.7, 368.0, 372.5, 377.6,
        382.7, 387.8, 392.9, 398.0, 393.45, 388.85, 384.2, 379.6, 375.0, 376.7, 379.1, 381.55,
    ];
    /// `gmbase_01`'s versus bar: 374/364/354 on frames 5-7, then a decay of its own
    /// from frame 16 that ends at 381.75.
    const BUILTIN_BAR_X: [f32; 36] = [
        384.0, 384.0, 384.0, 384.0, 384.0, 374.0, 364.0, 354.0, 344.0, 354.85, 365.7, 376.55,
        387.4, 398.25, 409.1, 420.0, 411.3, 402.65, 394.0, 385.3, 376.65, 368.0, 373.0, 378.0,
        383.0, 388.0, 393.0, 398.0, 393.35, 388.75, 384.2, 379.6, 375.0, 377.25, 379.5, 381.75,
    ];

    fn from_timeline(timeline: &[f32]) -> Self {
        Self {
            rest: timeline[Self::OFF],
            xs: timeline[Self::ON..].to_vec(),
        }
    }

    pub fn builtin() -> Self {
        Self::from_timeline(&Self::BUILTIN_X)
    }

    /// The HARD HUD body shares gmbase_00's swing, but the sample list comes from
    /// `gmbase_01` so an external skin can author a different one.
    pub fn builtin_hard() -> Self {
        Self::from_timeline(&Self::BUILTIN_X)
    }

    pub fn builtin_hard_bar() -> Self {
        Self::from_timeline(&Self::BUILTIN_BAR_X)
    }

    pub fn compile(scene: &Scene) -> Result<Self, String> {
        Self::compile_movie(scene, Self::MOVIE)
    }

    /// Sample the authored translation of `movie` once per frame.
    ///
    /// The swing is a plain TRANSFORM sequence in the authored frame rows. It is read
    /// statically instead of from a running `SceneInstance`: gmbase_00/01 carry a
    /// `do_action` that stops their root timeline at frame 3, so a stepped movie reports
    /// the rest pose only.
    pub fn compile_movie(scene: &Scene, movie_name: &str) -> Result<Self, String> {
        use rbafp::IrTag;
        let frame_tags = |index: usize| {
            scene
                .frames
                .get(index)
                .and_then(|frame| {
                    scene
                        .tags
                        .get(frame.start as usize..(frame.start + frame.count) as usize)
                })
                .unwrap_or_default()
        };
        let label = |name: &str| {
            scene
                .labels
                .get(name)
                .copied()
                .map(usize::from)
                .filter(|&frame| frame < scene.frames.len())
                .ok_or_else(|| format!("{} lacks the {name:?} label", scene.name))
        };
        let (on, off) = (label("on")?, label("off")?);
        let mut depth = None;
        let mut tx = 0.0;
        for tag in frame_tags(0) {
            if let IrTag::PlaceObject(place) = tag {
                if place.movie_name.as_deref() == Some(movie_name) {
                    depth = Some(place.depth);
                    tx = place.transform.tx;
                }
            }
        }
        let depth = depth.ok_or_else(|| format!("{} lacks {movie_name}", scene.name))?;
        let mut timeline = Vec::with_capacity(scene.frames.len());
        for index in 0..scene.frames.len() {
            for tag in frame_tags(index) {
                if let IrTag::PlaceObject(place) = tag {
                    if place.update && place.depth == depth && place.matrix_parts.translate {
                        tx = place.transform.tx;
                    }
                }
            }
            timeline.push(tx);
        }
        Ok(Self {
            rest: timeline[off],
            xs: timeline[on..].to_vec(),
        })
    }

    /// HUD centre x `tick` steps after a shake started. A negative tick (no shake yet)
    /// and ticks past the last sample are the resting position.
    pub fn at(&self, tick: i32) -> f32 {
        usize::try_from(tick)
            .ok()
            .and_then(|index| self.xs.get(index))
            .copied()
            .unwrap_or(self.rest)
    }

    pub fn len(&self) -> usize {
        self.xs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.xs.is_empty()
    }
}

// Compare complete movie state so a stopped root can still have a running child.
// Check frame zero for one full root period, then allow an introductory sequence.
struct TimelineCycle {
    root_frames: usize,
    checkpoint: Option<(usize, rbafp::ClipInstance)>,
    next: usize,
}

impl TimelineCycle {
    fn new(root_frames: usize) -> Self {
        Self {
            root_frames,
            checkpoint: None,
            next: 0,
        }
    }

    fn observe(
        &mut self,
        tick: usize,
        root: &rbafp::ClipInstance,
    ) -> Result<Option<usize>, String> {
        if let Some((start, state)) = &self.checkpoint {
            if state == root {
                return Ok(Some(*start));
            }
        }
        if tick >= 4 * (u16::MAX as usize + 1) {
            return Err("timeline exceeds the compiled frame budget".into());
        }
        if tick == self.next {
            self.checkpoint = Some((tick, root.clone()));
            self.next = if tick == 0 {
                self.root_frames
            } else {
                tick * 2
            };
        }
        Ok(None)
    }
}

mod card;
mod score_panel;
pub use card::{builtin_card_light, builtin_card_touch, CardTouch, CARD_PITCH};
pub use score_panel::ScorePanel;

pub struct CompiledArchive {
    pub clips: Vec<(Role, Animation)>,
    pub card_touch: Option<CardTouch>,
    pub card_pitch: Option<[f32; 2]>,
    pub result_layouts: std::collections::BTreeMap<&'static str, ScorePanel>,
    pub hud_swing: Option<HudSwing>,
    pub hard_hud_swing: Option<HudSwing>,
    pub hard_bar_swing: Option<HudSwing>,
}

pub fn compile_archive(json: &str, archive: &str) -> Result<CompiledArchive, String> {
    let package = AnimPackage::parse(json).map_err(|error| error.to_string())?;
    if package.archive != archive {
        return Err(format!("expected {archive}, got {}", package.archive));
    }
    let mut result = Vec::new();
    for &(role, source, name) in BINDINGS {
        if source != archive {
            continue;
        }
        if let Some(scene) = package.scene(name) {
            let mut clip = Animation::compile(scene, Some(role))
                .map_err(|error| format!("{archive}/{name}: {error}"))?;
            // Both stage clips use the same red placeholder. The cabinet replaces
            // its texture according to the side palette at load time (0x10150750).
            if matches!(role, DamageLowerBlue | DamageUpperBlue) {
                for texture in &mut clip.textures {
                    if texture == "damage_eff_red" {
                        *texture = "damage_eff_blue".into();
                    }
                }
            }
            result.push((role, clip));
        }
    }
    let card_touch = if archive == "music" {
        package
            .scene("card")
            .map(card::read_touch)
            .transpose()?
            .flatten()
    } else {
        None
    };
    let panels: &[&str] = match archive {
        "result" => &[
            "result",
            "music_main",
            "result_score_00",
            "result_score_01",
            "music_main_dif",
        ],
        "music" => &["main", "main_dif"],
        _ => &[],
    };
    let hud_swing = if archive == "gmparts" {
        package
            .scene("gmbase_00")
            .map(HudSwing::compile)
            .transpose()
            .map_err(|error| format!("gmparts/gmbase_00: {error}"))?
    } else {
        None
    };
    // The HARD layout is a separate movie; a skin without it keeps the builtin shake.
    let (hard_hud_swing, hard_bar_swing) = if archive == "gmparts" {
        match package.scene("gmbase_01") {
            Some(scene) => (
                Some(
                    HudSwing::compile_movie(scene, HudSwing::HARD_MOVIE)
                        .map_err(|error| format!("gmparts/gmbase_01: {error}"))?,
                ),
                Some(
                    HudSwing::compile_movie(scene, HudSwing::HARD_BAR_MOVIE)
                        .map_err(|error| format!("gmparts/gmbase_01: {error}"))?,
                ),
            ),
            None => (None, None),
        }
    } else {
        (None, None)
    };
    Ok(CompiledArchive {
        result_layouts: panels
            .iter()
            .copied()
            .filter_map(|name| package.scene(name).map(|scene| (name, scene)))
            .map(|(name, scene)| Ok::<_, String>((name, ScorePanel::read(scene)?)))
            .collect::<Result<_, _>>()?,
        card_pitch: if archive == "music" {
            package
                .scene("card_all")
                .map(card::read_pitch)
                .transpose()?
                .flatten()
        } else {
            None
        },
        clips: result,
        card_touch,
        hud_swing,
        hard_hud_swing,
        hard_bar_swing,
    })
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 2],
    uv: [f32; 2],
    mult: [f32; 4],
    add: [f32; 4],
    w: f32,
}

#[derive(Clone)]
pub(crate) struct Draw {
    pub vertices: Range<u32>,
    pub texture: Option<usize>,
    pub frame_slot: Option<FrameSlot>,
    pub blend: Blend,
}

/// Pixel pipelines selected by the gameplay driver (K112, 0x1002c2c0).
#[derive(Clone, Copy)]
pub(crate) enum Blend {
    Normal,
    Add,
    Multiply,
    DoubleProduct,
    ReverseSubtract,
    Lighten,
    Darken,
    Exclusion,
    /// Mode 9 reaches the driver's default branch, which preserves the last state.
    KeepPrevious,
}

impl Blend {
    fn from_afp(mode: u8) -> Option<Self> {
        Some(match mode {
            0 => Self::Normal,
            8 => Self::Add,
            3 => Self::Multiply,
            13 => Self::DoubleProduct,
            70 => Self::ReverseSubtract,
            5 => Self::Lighten,
            6 => Self::Darken,
            75 => Self::Exclusion,
            9 => Self::KeepPrevious,
            _ => return None,
        })
    }
}

#[derive(Clone, Default)]
struct FrameTrack {
    ranges: Vec<Range<usize>>,
    repeat_from: usize,
}

impl FrameTrack {
    fn sample(&self, age: usize) -> Range<usize> {
        let index = if age < self.ranges.len() {
            age
        } else {
            self.repeat_from + (age - self.repeat_from) % (self.ranges.len() - self.repeat_from)
        };
        self.ranges[index].clone()
    }
}

#[derive(Clone, Default)]
pub(crate) struct AnimationFrames {
    active: FrameTrack,
    idle: Option<FrameTrack>,
    off_label: bool,
    on_label: bool,
}

impl AnimationFrames {
    pub fn len(&self) -> usize {
        self.active.ranges.len()
    }

    pub fn switch_tick(&self, spawn_age: i32, on_age: Option<i32>, off_age: i32) -> i32 {
        // A missing label leaves the running movie untouched (libafp 0x100b2050).
        if let Some(age) = on_age.filter(|&age| self.on_label && (!self.off_label || age < off_age))
        {
            return age;
        }
        let age = if self.off_label { off_age } else { spawn_age };
        !age
    }

    // Negative ticks encode elapsed OFF time as -1 - age.
    pub fn sample(&self, tick: i32) -> Range<usize> {
        if tick < 0 {
            self.idle
                .as_ref()
                .unwrap_or(&self.active)
                .sample((!tick) as usize)
        } else {
            self.active.sample(tick as usize)
        }
    }
}

pub struct Animation {
    pub textures: Vec<String>,
    pub(crate) frame_textures: BTreeMap<FrameSlot, Vec<usize>>,
    required_textures: usize,
    pub(crate) origin: [f32; 2],
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) draws: Vec<Draw>,
    pub(crate) frames: AnimationFrames,
    pub size: [f32; 2],
}

impl Animation {
    /// Dynamic alternatives can be absent in older skin packages.
    pub fn missing_variant(&self, index: usize) -> Option<std::sync::Arc<AnimationImage>> {
        (index >= self.required_textures).then(|| {
            std::sync::Arc::new(AnimationImage {
                width: 1,
                height: 1,
                pixels: vec![0; 4],
            })
        })
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub fn from_json(json: &str, scene_name: &str) -> Result<Self, String> {
        let package = AnimPackage::parse(json).map_err(|error| error.to_string())?;
        let scene = package
            .scene(scene_name)
            .ok_or_else(|| format!("missing scene {scene_name}"))?;
        Self::compile(scene, None)
    }

    fn compile(scene: &Scene, role: Option<Role>) -> Result<Self, String> {
        if scene.fps != 60.0 || !scene.unhandled.is_empty() {
            return Err(format!("unsupported animation metadata in {}", scene.name));
        }
        let [left, right, top, bottom] = scene.rect.map(|value| value as f32);
        let size = [right - left, bottom - top];
        if size.iter().any(|extent| *extent <= 0.0) {
            return Err("empty scene canvas".into());
        }
        let mut result = Self {
            textures: Vec::new(),
            required_textures: 0,
            frame_textures: BTreeMap::new(),
            origin: [left, top],
            vertices: Vec::new(),
            draws: Vec::new(),
            frames: AnimationFrames::default(),
            size,
        };
        let switched = matches!(
            role,
            Some(SwitchHeadOn | SwitchHeadOff | SwitchBodyOn | SwitchBodyOff | SwitchTail)
        );
        result.frames.off_label = switched && scene.labels.contains_key("off");
        result.frames.on_label = switched && scene.labels.contains_key("on");
        let labels: &[Option<&str>] = if result.frames.off_label || result.frames.on_label {
            &[Some("off"), Some("on")]
        } else if switched {
            &[Some("on")]
        } else {
            &[None]
        };
        let mut leaves = Vec::new();
        // These layers play while their gameplay actor is active (K128–129,
        // K134, 0x1015bf30/0x1015cb90/0x10155a00). A short root may hold
        // a longer running child.
        let complete_cycle = switched
            || role.is_some_and(|r| Role::RESULT_RANKS.contains(&r))
            || role.is_some_and(|r| Role::STAGE_FRAMES.contains(&r))
            || matches!(
                role,
                Some(
                    CardSelect
                        | SelectDifficultyLight
                        | ResultDifficultyLight
                        | NewRecord
                        | ResultClearTitle
                        | ResultFailedTitle
                        | Collection
                        | CollectionTop
                        | CollectionBig
                        | CollectionSmall
                        | HoldLoop
                        | LongTailRed
                        | LongTailBlue
                        | TopRingGlow
                        | Background
                        | BackgroundClear
                        | Background2
                        | Background2Clear
                        | Background3
                        | Background3Clear
                        | SlideBigRed
                        | SlideBigBlue
                        | SlideSmallRed
                        | SlideSmallBlue
                        | ReflecFlight
                        | ReflecTop
                )
            );
        for &label in labels {
            let mut instance = SceneInstance::new(scene).map_err(|error| error.to_string())?;
            if let Some(label) = label.filter(|label| scene.labels.contains_key(*label)) {
                // 0x101569e0 / 0x101568e0 dispatch deep-goto-play-label (0xf09).
                instance
                    .root
                    .goto_label(label, true)
                    .map_err(|error| error.to_string())?;
            }
            let mut track = FrameTrack::default();
            let mut cycle = TimelineCycle::new(scene.frames.len());
            loop {
                instance.step().map_err(|error| error.to_string())?;
                if complete_cycle {
                    let index = track.ranges.len();
                    if let Some(start) = cycle.observe(index, &instance.root)? {
                        track.repeat_from = start;
                        break;
                    }
                }
                leaves.clear();
                flatten(
                    &instance.root,
                    &instance.registry,
                    Matrix::IDENTITY,
                    &mut leaves,
                    &|id| {
                        scene
                            .shapes
                            .get(&id.to_string())
                            .and_then(|shape| shape.bounds)
                    },
                );
                let range = result.append_frame(scene, &leaves, role)?;
                track.ranges.push(range);
                if !complete_cycle && track.ranges.len() == scene.frames.len() {
                    break;
                }
            }
            if label == Some("off") {
                result.frames.idle = Some(track);
            } else {
                result.frames.active = track;
            }
        }
        result.required_textures = result.textures.len();
        for (&slot, indices) in &mut result.frame_textures {
            for &name in slot.textures() {
                let index = result
                    .textures
                    .iter()
                    .position(|t| t == name)
                    .unwrap_or_else(|| {
                        result.textures.push(name.into());
                        result.textures.len() - 1
                    });
                indices.push(index);
            }
        }
        // Clip masks are evaluated in scene coordinates before this normalization. The GPU
        // uses the same centre/extent/rotation instance as the corresponding gameplay sprite.
        for vertex in &mut result.vertices {
            vertex.position = [
                (vertex.position[0] - left) * 2.0 / size[0] - 1.0,
                (vertex.position[1] - top) * 2.0 / size[1] - 1.0,
            ];
        }
        Ok(result)
    }
    fn append_frame(
        &mut self,
        scene: &Scene,
        leaves: &[rbafp::eval::DisplayLeaf],
        role: Option<Role>,
    ) -> Result<Range<usize>, String> {
        let first = self.draws.len();
        let stage_frame = role.is_some_and(|r| Role::STAGE_FRAMES.contains(&r));
        for leaf in leaves {
            let shape = &scene.shapes[&leaf.shape_id.to_string()];
            for param in &shape.render_params {
                if param.flags & 1 == 0 {
                    continue;
                }
                let name = leaf.movie_name.as_deref().unwrap_or("");
                // The cabinet hides these locating quads and draws profile content
                // separately. An authored bitmap in a skin is already usable as-is.
                if stage_frame && param.texture.is_none() && stage_frame::profile_locator(name) {
                    continue;
                }
                let frame_slot = if stage_frame {
                    param
                        .texture
                        .as_deref()
                        .and_then(|t| FrameSlot::from_art(name, t))
                } else {
                    None
                };
                if let Some(slot) = frame_slot {
                    self.frame_textures.entry(slot).or_default();
                }
                // K126/K128/K130: impact, ring glow and both stage damage movies
                // set AFP 8 on the root. All child fills inherit it.
                let blend = match role {
                    Some(
                        Hit
                        | HitAlternate
                        | SlideHit
                        | SlideHitAlternate
                        | Keep
                        | Damage
                        | TopRingGlow
                        | DamageLowerRed
                        | DamageLowerBlue
                        | DamageUpperRed
                        | DamageUpperBlue
                        | SelectDifficultyLight
                        | ResultDifficultyLight,
                    ) => Blend::Add,
                    _ => Blend::from_afp(leaf.blend)
                        .ok_or_else(|| format!("unsupported AFP blend mode {}", leaf.blend))?,
                };
                if param.mode != 4
                    || !matches!(param.flags, 3 | 9 | 67)
                    || param.indices.len() != usize::from(param.tri_count)
                    || !param.indices.len().is_multiple_of(3)
                {
                    return Err(format!(
                        "unsupported material or triangle data on shape {}",
                        leaf.shape_id
                    ));
                }
                let start = self.vertices.len() as u32;
                // A named slot uses the driver's selected image. Its authoring
                // placeholder (e.g. frame_round_03) need not exist in the skin.
                let texture =
                    if let Some(name) = param.texture.as_ref().filter(|_| frame_slot.is_none()) {
                        if name.is_empty()
                            || name.contains(['/', '\\'])
                            || matches!(name.as_str(), "." | "..")
                        {
                            return Err(format!("invalid texture name {name:?}"));
                        }
                        Some(
                            match self.textures.iter().position(|existing| existing == name) {
                                Some(index) => index,
                                None => {
                                    self.textures.push(name.clone());
                                    self.textures.len() - 1
                                }
                            },
                        )
                    } else {
                        None
                    };
                let color = param.blend_color.as_deref().unwrap_or(&[1.0; 4]);
                let base: &[f32; 4] = color.try_into().map_err(|_| "invalid RGBA color")?;
                for indices in param.indices.as_chunks::<3>().0 {
                    let mut vertices = Vec::with_capacity(3);
                    for index in indices {
                        let index = usize::from(*index);
                        let &[x, y] = shape
                            .vertex_points
                            .get(index)
                            .ok_or("invalid vertex index")?;
                        let w = leaf.world.weight(x, y);
                        if !(w.is_finite() && w > 0.0) {
                            return Err("geometry crosses the AFP camera plane".into());
                        }
                        let (x, y) = leaf.world.apply(x, y);
                        let uv = if param.texture.is_some() {
                            *param
                                .local_uv
                                .get(index)
                                .ok_or("missing local texture coordinates")?
                        } else {
                            [0.0; 2]
                        };
                        vertices.push(Vertex {
                            position: [x, y],
                            w,
                            uv,
                            mult: std::array::from_fn(|channel| {
                                leaf.mult_color[channel] * base[channel]
                            }),
                            add: leaf.add_color,
                        });
                    }
                    for mask in &leaf.masks {
                        clip_polygon(&mut vertices, mask);
                    }
                    for pair in vertices.get(1..).unwrap_or_default().windows(2) {
                        if self.vertices.len() >= 2_000_000 {
                            return Err("animation geometry exceeds buffer limit".into());
                        }
                        self.vertices.extend([vertices[0], pair[0], pair[1]]);
                    }
                }
                if start != self.vertices.len() as u32 {
                    self.draws.push(Draw {
                        vertices: start..self.vertices.len() as u32,
                        texture,
                        frame_slot,
                        blend,
                    });
                }
            }
        }

        Ok(first..self.draws.len())
    }
}

fn clip_polygon(vertices: &mut Vec<Vertex>, points: &[(f32, f32); 4]) {
    let cross = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| ax * by - ay * bx;
    let area: f32 = (0..4)
        .map(|index| cross(points[index], points[(index + 1) % 4]))
        .sum();
    if area == 0.0 {
        vertices.clear();
        return;
    }
    for edge in 0..4 {
        let (x, y) = points[edge];
        let (next_x, next_y) = points[(edge + 1) % 4];
        let distance = |vertex: Vertex| {
            cross(
                (next_x - x, next_y - y),
                (vertex.position[0] - x, vertex.position[1] - y),
            ) * area.signum()
        };
        clip_edge(vertices, distance);
    }
}

fn clip_edge(vertices: &mut Vec<Vertex>, distance: impl Fn(Vertex) -> f32) {
    if vertices.iter().all(|v| distance(*v) >= 0.0) {
        return;
    }
    let input = std::mem::take(vertices);
    let Some(mut previous) = input.last().copied() else {
        return;
    };
    for current in input {
        let before = distance(previous);
        let after = distance(current);
        if (before >= 0.0) != (after >= 0.0) {
            let weight = before / (before - after);
            let lerp = |left: [f32; 2], right: [f32; 2]| {
                std::array::from_fn(|i| left[i] + weight * (right[i] - left[i]))
            };
            vertices.push(Vertex {
                position: lerp(previous.position, current.position),
                w: 1.0 / ((1.0 - weight) / previous.w + weight / current.w),
                uv: std::array::from_fn(|i| {
                    ((1.0 - weight) * previous.uv[i] / previous.w
                        + weight * current.uv[i] / current.w)
                        / ((1.0 - weight) / previous.w + weight / current.w)
                }),
                ..current
            });
        }
        if after >= 0.0 {
            vertices.push(current);
        }
        previous = current;
    }
}

pub struct AnimationImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct AnimationAsset {
    pub animation: Animation,
    pub images: Vec<std::sync::Arc<AnimationImage>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builtin_hud_swing_shakes_from_the_on_label_and_returns_to_rest() {
        let swing = HudSwing::builtin();
        assert_eq!(swing.len(), 32);
        // Root frames 5, 8, 15, 19, 21 and 35 of the reference timeline.
        for (tick, expected) in [
            (1, 373.65),
            (4, 344.0),
            (11, 420.0),
            (15, 385.45),
            (17, 368.0),
            (31, 381.55),
        ] {
            assert_eq!(swing.at(tick), expected, "tick {tick}");
        }
        // The `on` frame itself is still the rest pose, and so is everything after the
        // last sample: no shake and a finished shake both read as centred.
        for tick in [0, 32, 100, -1] {
            assert_eq!(swing.at(tick), 384.0, "tick {tick}");
        }
    }

    #[test]
    fn installed_gmbase_swing_is_shared_by_all_hud_children() {
        let Some(root) = std::env::var_os("RB_ANIM_DIR") else {
            return;
        };
        let path = std::path::Path::new(&root).join("gmparts.anim.json");
        let package = AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        let scene = package.scene("gmbase_00").unwrap();
        let swing = HudSwing::compile(scene).unwrap();
        assert_eq!(swing.len(), 32);
        const HUD_MOVIES: [&str; 10] = [
            "jr_gauge_rival",
            "cl_gauge_you",
            "score_as_rival",
            "score_rival",
            "score_as_you",
            "score_you",
            "combo_as_rival",
            "combo_rival",
            "combo_as_you",
            "combo_you",
        ];
        // All children share the authored swing. The root timeline stops at frame 3
        // because of the scene's `do_action`, so the sample comes from the authored rows.
        for tick in -1..=swing.len() as i32 {
            for name in HUD_MOVIES {
                let child = HudSwing::compile_movie(scene, name)
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                assert_eq!(child.at(tick), swing.at(tick), "{name} tick {tick}");
            }
            // The builtin table is the reference timeline value for value.
            assert_eq!(swing.at(tick), HudSwing::builtin().at(tick), "tick {tick}");
        }
    }

    #[test]
    fn hard_bar_swing_rides_its_own_curve() {
        let body = HudSwing::builtin_hard();
        let bar = HudSwing::builtin_hard_bar();
        // Root frames 5, 6 and 7: the bar starts 0.35/0.65/0.95 px right of the body.
        assert_eq!((body.at(1), bar.at(1)), (373.65, 374.0));
        assert_eq!((body.at(2), bar.at(2)), (363.35, 364.0));
        assert_eq!((body.at(3), bar.at(3)), (353.05, 354.0));
        // From root frame 16 the bar decays on its own and ends at 381.75, not 381.55.
        assert_eq!((body.at(12), bar.at(12)), (411.65, 411.3));
        assert_eq!((body.at(18), bar.at(18)), (372.5, 373.0));
        assert_eq!((body.at(31), bar.at(31)), (381.55, 381.75));
        // Where the two curves meet, and after the swing.
        for tick in [0, 4, 8, 11, 32, 60] {
            assert_eq!(body.at(tick), bar.at(tick), "tick {tick}");
        }
    }

    #[test]
    fn installed_gmbase_01_swings_come_from_its_own_children() {
        let Some(root) = std::env::var_os("RB_ANIM_DIR") else {
            return;
        };
        let path = std::path::Path::new(&root).join("gmparts.anim.json");
        let package = AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        let scene = package.scene("gmbase_01").unwrap();
        let body = HudSwing::compile_movie(scene, HudSwing::HARD_MOVIE).unwrap();
        let bar = HudSwing::compile_movie(scene, HudSwing::HARD_BAR_MOVIE).unwrap();
        assert_eq!((body.len(), bar.len()), (32, 32));
        // Both builtin tables are the authored timelines value for value.
        for tick in -1..=body.len() as i32 {
            assert_eq!(
                body.at(tick),
                HudSwing::builtin_hard().at(tick),
                "body tick {tick}"
            );
            assert_eq!(
                bar.at(tick),
                HudSwing::builtin_hard_bar().at(tick),
                "bar tick {tick}"
            );
        }
    }

    #[test]
    fn gmbase_without_the_jump_labels_is_rejected() {
        let scene = |labels: serde_json::Value| {
            serde_json::from_value::<Scene>(json!({
                "name":"gmbase_00","exported_name":"gmbase_00","fps":60,
                "rect":[0,768,0,1360],"width":768,"height":1360,"labels":labels,
                "frames":[{"start":0,"count":1}],
                "tags":[{"kind":"place_object","tag_id":127,"index":0,"object_id":1,"depth":10,
                    "update":false,"source_tag_id":1,"label_name":null,"blend":null,
                    "movie_name":HudSwing::MOVIE,"projection":"none",
                    "transform":{"a":1,"b":0,"c":0,"d":1,"tx":384,"ty":0,"tz":0},
                    "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
                    "has_transform":true,"has_color":false,"has_blend":false,
                    "has_rotation_origin":false,"unhandled_flags":0}]
            }))
            .unwrap()
        };
        let error = HudSwing::compile(&scene(json!({}))).unwrap_err();
        assert!(error.contains("\"on\" label"), "{error}");
        let error = HudSwing::compile(&scene(json!({"on": 0}))).unwrap_err();
        assert!(error.contains("\"off\" label"), "{error}");
    }

    fn nested_color_scene() -> Scene {
        let place = |source, index| {
            json!({
                "kind":"place_object","tag_id":127,"index":index,"object_id":1,"depth":1,
                "source_tag_id":source,"update":false,"projection":"none",
                "transform":{"a":1,"b":0,"c":0,"d":1,"tx":0,"ty":0,"tz":0},
                "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
                "has_transform":true,"has_color":false,"has_blend":false,
                "has_rotation_origin":false,"unhandled_flags":0
            })
        };
        let mut green = place(1, 1);
        green["update"] = json!(true);
        green["has_color"] = json!(true);
        green["color_parts"] = json!({"mult":true});
        green["mult_color"] = json!([0, 1, 0, 1]);
        serde_json::from_value(json!({
            "name":"swich_long_body_on","exported_name":"swich_long_body_on","fps":60,
            "rect":[0,8,0,8],"width":8,"height":8,"labels":{"on":4,"off":0},
            "frames":[{"start":0,"count":4},{"start":4,"count":0},{"start":4,"count":0},
                      {"start":4,"count":0},{"start":4,"count":0}],
            "tags":[
                {"kind":"shape","tag_id":132,"index":0,"shape_id":1,"reference":"tile"},
                {"kind":"define_sprite","tag_id":121,"index":1,"sprite_id":2,"labels":{},
                 "frames":[{"start":0,"count":1},{"start":1,"count":1},{"start":2,"count":0}],
                 "tags":[place(1,0),green]},
                {"kind":"define_sprite","tag_id":121,"index":2,"sprite_id":3,"labels":{},
                 "frames":[{"start":0,"count":1},{"start":1,"count":0},{"start":1,"count":0}],
                 "tags":[place(2,0)]},place(3,3)],
            "shapes":{"1":{"bounds":[0,8,0,8],"vertex_points":[[0,0],[8,0],[0,8]],
                 "render_params":[{"mode":4,"flags":9,"tex_index":0,"tex2_index":0,"tri_count":3,
                 "indices":[0,1,2],"rgba":"ffffffff","blend_color":[1,1,1,1]}]}}
        }))
        .unwrap()
    }

    #[test]
    fn looping_materials_follow_children_beyond_a_single_root_frame() {
        let mut scene = nested_color_scene();
        scene.labels.clear();
        scene.frames.truncate(1);
        for role in [
            HoldLoop,
            LongTailRed,
            LongTailBlue,
            TopRingGlow,
            Background,
            SlideSmallBlue,
            CardSelect,
        ] {
            let clip = Animation::compile(&scene, Some(role)).unwrap();
            for tick in [0, 1, 2, 3, 10_000, 1, 0] {
                let draw = &clip.draws[clip.frames.sample(tick).start];
                let expected = if tick % 3 == 0 {
                    [1.; 4]
                } else {
                    [0., 1., 0., 1.]
                };
                assert_eq!(
                    clip.vertices[draw.vertices.start as usize].mult, expected,
                    "{role:?} at {tick}"
                );
            }
        }
        assert_eq!(
            Animation::compile(&scene, Some(Ready))
                .unwrap()
                .frame_count(),
            1
        );
    }

    #[test]
    fn just_reflec_head_mask_dummies_are_not_visible_bindings() {
        assert!(
            !BINDINGS
                .iter()
                .any(|(_, _, name)| name.starts_with("eff_just_head_")),
            "eff_just_head_*_01 carry the aep_mask_dummy export tag, not drawable art"
        );
    }

    #[test]
    fn unplaced_sprite_definitions_stay_out_of_the_display_list() {
        let scene: Scene = serde_json::from_value(json!({
            "name":"eff_just_head_red_01","exported_name":"eff_just_head_red_01","fps":60,
            "rect":[0,16,0,16],"width":16,"height":16,"labels":{},
            "frames":[{"start":0,"count":1},{"start":1,"count":0}],
            "tags":[
                {"kind":"shape","tag_id":132,"index":0,"shape_id":5,
                 "reference":"eff_just_head_red_01_shape5"},
                {"kind":"define_sprite","tag_id":121,"index":1,"sprite_id":6,"labels":{},
                 "frames":[{"start":0,"count":1}],
                 "tags":[{
                     "kind":"place_object","tag_id":127,"index":0,"object_id":1,"depth":1,
                     "source_tag_id":5,"update":false,"projection":"affine",
                     "transform":{"a":1,"b":0,"c":0,"d":1,"tx":0,"ty":0,"tz":0},
                     "mult_color":[1,1,1,1],"add_color":[0,0,0,0],
                     "color_present":false,"has_transform":true,"has_color":false,
                     "has_blend":false,"has_rotation_origin":false,"unhandled_flags":0
                 }]}
            ],
            "shapes":{"5":{
                "bounds":[0,16,0,16],
                "vertex_points":[[0,0],[16,0],[0,16],[16,16]],
                "render_params":[{"mode":4,"flags":9,"tex_index":255,"tex2_index":255,
                    "tri_count":6,"rgba":"ff00ffff","blend_color":[1,0,1,1],
                    "indices":[0,1,2,2,1,3]}]
            }},
            "exported_tags":{"aep_mask_dummy":6,"aeplibset":3,"eff_just_head_red_01":8}
        }))
        .unwrap();
        let clip = Animation::compile(&scene, None).unwrap();
        assert!(
            clip.draws.is_empty(),
            "a sprite that the root never places must not emit leaf draws"
        );
    }

    #[test]
    fn switch_labels_seek_the_new_display_list_before_drawing() {
        let scene = nested_color_scene();
        let clip = Animation::compile(&scene, Some(Role::SwitchBodyOn)).unwrap();
        let color = |range: &Range<usize>| {
            clip.vertices[clip.draws[range.start].vertices.start as usize].mult
        };
        assert_eq!(color(&clip.frames.sample(-1)), [1.; 4]);
        assert_eq!(color(&clip.frames.sample(-2)), [0., 1., 0., 1.]);
        assert_eq!(color(&clip.frames.sample(-6)), [1.; 4]);
        // Both children were placed at frame zero. At frame four each has
        // reached offset 4 % 3, where the inner triangle is green.
        assert_eq!(color(&clip.frames.sample(0)), [0., 1., 0., 1.]);
        let mut frames = clip.frames;
        // A MISS at age 30 follows an ON command at age 20.
        assert_eq!(frames.switch_tick(31, Some(11), 1), !1);
        frames.off_label = false;
        assert_eq!(frames.switch_tick(31, Some(11), 1), 11);
        assert_eq!(frames.switch_tick(31, None, 1), !31);
        frames.on_label = false;
        assert_eq!(frames.switch_tick(31, Some(11), 1), !31);
    }

    #[test]
    fn installed_switch_labels_preserve_the_visible_frames() {
        let Some(root) = std::env::var_os("RB_ANIM_DIR") else {
            return;
        };
        let path = std::path::Path::new(&root).join("gmobject.anim.json");
        let package = AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        for &(role, _, name) in BINDINGS {
            let count = match role {
                SwitchHeadOn | SwitchHeadOff => 40,
                SwitchBodyOn | SwitchBodyOff | SwitchTail => 30,
                _ => continue,
            };
            let clip = Animation::compile(package.scene(name).unwrap(), Some(role)).unwrap();
            if matches!(role, SwitchBodyOn | SwitchBodyOff | SwitchTail) {
                for (tick, base) in [(!0, 128), (0, 255), (16, 255), (!8, 128), (0, 255)] {
                    let draws = &clip.draws[clip.frames.sample(tick)];
                    let draw = draws.iter().find(|draw| draw.texture.is_some()).unwrap();
                    let vertex = &clip.vertices[draw.vertices.start as usize];
                    assert_eq!(
                        (vertex.mult[3] * 255.0).round() as u8,
                        base,
                        "{name} {tick}"
                    );
                }
            }
            let distinct_frames = |off| {
                let mut seen = std::collections::HashSet::new();
                for age in 0..180 {
                    let tick = if off { !age } else { age };
                    let draws = &clip.draws[clip.frames.sample(tick)];
                    let frame: Vec<_> = draws
                        .iter()
                        .map(|d| {
                            let r = d.vertices.start as usize..d.vertices.end as usize;
                            (
                                d.texture,
                                d.blend as u8,
                                bytemuck::cast_slice::<_, u8>(&clip.vertices[r]),
                            )
                        })
                        .collect();
                    seen.insert(frame);
                }
                seen.len()
            };
            // Counted independently by stepping and flattening the two labels (K124).
            assert_eq!(distinct_frames(true), 1, "{name} off");
            assert_eq!(distinct_frames(false), count, "{name} on");
        }
    }

    #[test]
    fn installed_stage_frames_preserve_the_independent_timer_cycle() {
        let Some(root) = std::env::var_os("RB_ANIM_DIR") else {
            return;
        };
        for &(role, archive, _) in BINDINGS
            .iter()
            .filter(|(r, _, _)| Role::STAGE_FRAMES.contains(r))
        {
            let path = std::path::Path::new(&root).join(format!("{archive}.anim.json"));
            if !path.is_file() {
                continue;
            }
            let (_, clip) = compile_archive(&std::fs::read_to_string(path).unwrap(), archive)
                .unwrap()
                .clips
                .into_iter()
                .find(|(r, _)| *r == role)
                .unwrap();
            let timer = |tick| {
                clip.draws[clip.frames.sample(tick)]
                    .iter()
                    .filter_map(|d| d.texture.map(|index| &clip.textures[index]))
                    .find(|name| name.starts_with("timer_eff_"))
                    .unwrap()
            };
            let period: std::collections::BTreeSet<_> = (0..112).map(timer).collect();
            assert_eq!(period.len(), 56, "{archive}");
            for tick in 0..224 {
                assert_eq!(timer(tick), timer(tick + 112), "{archive} at {tick}");
            }
            assert_eq!(clip.frame_textures.len(), 6, "{archive} named slots");
        }
    }

    #[test]
    fn installed_full_scene_geometry() {
        let Some(root) = std::env::var_os("RB_FULL_ANIM_DIR") else {
            return;
        };
        let mut count = 0;
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with(".anim.json")
            {
                continue;
            }
            let package = AnimPackage::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            for scene in package.scenes {
                let clip = Animation::compile(&scene, None)
                    .unwrap_or_else(|error| panic!("{}/{}: {error}", package.archive, scene.name));
                assert_eq!(clip.frame_count(), scene.frames.len());
                count += 1;
            }
        }
        assert_eq!(count, 652);
    }

    #[test]
    fn stage_effects_with_additive_roots_apply_it_to_the_whole_movie() {
        let scene = serde_json::from_value(json!({
            "name":"exp_damage","exported_name":"exp_damage","fps":60,
            "rect":[10,30,10,30],"width":20,"height":20,
            "frames":[{"start":1,"count":1}],
            "tags":[
                {"kind":"shape","tag_id":132,"index":0,"shape_id":1,"reference":"triangle"},
                {"kind":"place_object","tag_id":127,"index":1,"object_id":1,"depth":1,
                 "update":false,"source_tag_id":1,"projection":"none",
                 "transform":{"a":1,"d":1,"b":0,"c":0,"tx":20,"ty":20,"tz":0},
                 "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
                 "has_transform":true,"has_color":false,"has_blend":false,
                 "has_rotation_origin":false,"unhandled_flags":0}
            ],
            "shapes":{"1":{"bounds":[0,20,0,20],"vertex_points":[[0,0],[20,0],[10,20]],
                "render_params":[{"mode":4,"flags":9,"tex_index":0,"tex2_index":0,
                "tri_count":3,"indices":[0,1,2],"rgba":"000000ff","blend_color":[0,0,0,1]}]}}
        }))
        .unwrap();
        for role in [
            Hit,
            HitAlternate,
            SlideHit,
            SlideHitAlternate,
            Keep,
            Damage,
            TopRingGlow,
            DamageLowerRed,
            DamageLowerBlue,
            DamageUpperRed,
            DamageUpperBlue,
        ] {
            let clip = Animation::compile(&scene, Some(role)).unwrap();
            assert!(matches!(clip.draws[0].blend, Blend::Add));
            assert!(clip.vertices.iter().all(|v| v.mult == [0.0, 0.0, 0.0, 1.0]));
            assert!(clip.vertices.iter().any(|v| v.position[1] < 0.0));
            assert!(clip.vertices.iter().any(|v| v.position[1] > 0.0));
        }
        let standalone = Animation::compile(&scene, None).unwrap();
        assert!(matches!(standalone.draws[0].blend, Blend::Normal));
    }
}
