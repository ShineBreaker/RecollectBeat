//! Geometry for one fixed-step AFP timeline, reusable across surface recreation.

use bytemuck::{Pod, Zeroable};
use rbafp::eval::{flatten, Matrix};
use rbafp::{AnimPackage, Scene, SceneInstance};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut, Range};
mod stage_frame;
pub(crate) use stage_frame::FrameSlot;

/// Resource names and roles in the default 1P effect pools (reflecbeat,
///, ). The layer's script still controls its internal children.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize)]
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
    /// `gmparts/shutter`: the wooden failed-play shutter (120 frames, ).
    FailedShutter,
    SwitchLongTail,
    FrameDown,
    StageDamageRed,
    StageDamageBlue,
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

    // : pool flag, plus explicit layer overrides in
    //,, and.
    pub(crate) fn texture_filter(self) -> crate::TextureFilter {
        if matches!(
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
        ) {
            crate::TextureFilter::Linear
        } else {
            crate::TextureFilter::Nearest
        }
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
    // : ordinary result composition's "clear" locator.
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
    // so these helper scenes must not be bound as drawable sprites (REA,
    // ). Their exact masking target is still unproven.
    (GaugeRed, "gmparts", "jr_gauge_tubu_red"),
    (GaugeBlue, "gmparts", "jr_gauge_tubu_blue"),
    (ClearGauge, "gmparts", "cl_gauge"),
    (LifeGaugeYou, "gmparts", "reflesia_life_gauge_you"),
    (LifeGaugeRival, "gmparts", "reflesia_life_gauge_rival"),
    (Danger, "gmparts", "danger"),
    (DangerEff, "gmparts", "danger_eff"),
    (FailedShutter, "gmparts", "shutter"),
    (SwitchLongTail, "gmobject", "eff_long_tail_swich"),
    (FrameDown, "gmframe_00", "frame_down"),
    (StageDamageRed, "gmparts", "exp_damage_red"),
    (StageDamageBlue, "gmparts", "exp_damage_blue"),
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

mod swing;
pub use swing::HudSwing;
pub(crate) use swing::TimelineCycle;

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

mod bindings;

pub fn compile_archive(json: &str, archive: &str) -> Result<CompiledArchive, String> {
    let mut bindings: Vec<_> = BINDINGS
        .iter()
        .filter_map(|&(role, source, name)| (source == archive).then_some((role, name)))
        .collect();
    if bindings.is_empty() {
        bindings = Role::legacy_bindings(archive);
    } else if archive.starts_with("gmframe_") && archive != "gmframe_00" {
        bindings.push((FrameDown, "frame_down"));
    }
    compile_archive_with_bindings(json, archive, &bindings)
}

/// Compile only the selected roles, retaining the archive's layout and swing metadata.
/// Missing optional scenes leave the corresponding role unbound.
pub fn compile_archive_with_bindings(
    json: &str,
    archive: &str,
    bindings: &[(Role, &str)],
) -> Result<CompiledArchive, String> {
    let package = AnimPackage::parse(json).map_err(|error| error.to_string())?;
    if package.archive != archive {
        return Err(format!("expected {archive}, got {}", package.archive));
    }
    let mut result = Vec::new();
    for &(role, name) in bindings {
        if let Some(scene) = package.scene(name) {
            let mut clip = Animation::compile(scene, Some(role))
                .map_err(|error| format!("{archive}/{name}: {error}"))?;
            // Both stage clips use the same red placeholder. The cabinet replaces
            // its texture according to the side palette at load time.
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
    pub(crate) uv: [f32; 2],
    pub(crate) mult: [f32; 4],
    pub(crate) add: [f32; 4],
    pub(crate) w: f32,
    // Zero for local-space vertices. CPU batches use an identity instance instead.
    pub(crate) batch_center: [f32; 2],
    pub(crate) batch_projection: u32,
}

#[derive(Clone)]
pub(crate) struct Draw {
    pub vertices: Range<u32>,
    pub texture: Option<usize>,
    pub frame_slot: Option<FrameSlot>,
    pub blend: Blend,
}

/// Pixel pipelines selected by the gameplay driver.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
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
    pub(crate) const fn pipeline_index(self) -> usize {
        match self {
            Self::Normal => 0,
            Self::Add => 1,
            Self::Multiply => 2,
            Self::DoubleProduct => 3,
            Self::ReverseSubtract => 4,
            Self::Lighten => 5,
            Self::Darken => 6,
            Self::Exclusion => 7,
            Self::KeepPrevious => 0,
        }
    }

    fn afp_code(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Add => 8,
            Self::Multiply => 3,
            Self::DoubleProduct => 13,
            Self::ReverseSubtract => 70,
            Self::Lighten => 5,
            Self::Darken => 6,
            Self::Exclusion => 75,
            Self::KeepPrevious => 9,
        }
    }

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
        if self.ranges.is_empty() {
            return 0..0;
        }
        if age < self.ranges.len() {
            return self.ranges[age].clone();
        }
        if self.repeat_from >= self.ranges.len() {
            return self.ranges[self.ranges.len() - 1].clone();
        }
        self.ranges
            [self.repeat_from + (age - self.repeat_from) % (self.ranges.len() - self.repeat_from)]
            .clone()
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

    /// Every authored frame range, including the idle label when the clip has one.
    pub(crate) fn frame_ranges(&self) -> impl Iterator<Item = &Range<usize>> {
        self.active.ranges.iter().chain(
            self.idle
                .as_ref()
                .into_iter()
                .flat_map(|track| track.ranges.iter()),
        )
    }

    pub fn switch_tick(&self, spawn_age: i32, on_age: Option<i32>, off_age: i32) -> i32 {
        // A missing label leaves the running movie untouched (libafp ).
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

    /// Stable `(start, end)` of the authored draw list sampled for `tick`.
    pub(crate) fn sample_key(&self, tick: i32) -> (usize, usize) {
        let sampled = self.sample(tick);
        (sampled.start, sampled.end)
    }
}

#[derive(Clone)]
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

    /// Visit the transformed and mask-clipped triangles in paint order, without allocating.
    /// XY is relative to the canvas centre (-1..1); UV is normalized to the texture.
    /// `None` means a solid fill (or a profile locator without a selected variant).
    pub fn visit_triangles(
        &self,
        tick: i32,
        mut visit: impl FnMut(Option<usize>, u8, [f32; 4], [f32; 4], [[f32; 4]; 3]),
    ) {
        for draw in &self.draws[self.frames.sample(tick)] {
            let vertices = &self.vertices[draw.vertices.start as usize..draw.vertices.end as usize];
            for tri in vertices.as_chunks::<3>().0 {
                visit(
                    draw.texture,
                    draw.blend.afp_code(),
                    tri[0].mult,
                    tri[0].add,
                    tri.map(|v| [v.position[0], v.position[1], v.uv[0], v.uv[1]]),
                );
            }
        }
    }

    /// Compile a selected scene with the target role's labels, cycle and blend semantics.
    pub fn from_json_for_role(json: &str, scene_name: &str, role: Role) -> Result<Self, String> {
        let package = AnimPackage::parse(json).map_err(|error| error.to_string())?;
        let scene = package
            .scene(scene_name)
            .ok_or_else(|| format!("missing scene {scene_name}"))?;
        Self::compile(scene, Some(role))
    }

    pub fn from_json(json: &str, scene_name: &str) -> Result<Self, String> {
        let package = AnimPackage::parse(json).map_err(|error| error.to_string())?;
        let scene = package
            .scene(scene_name)
            .ok_or_else(|| format!("missing scene {scene_name}"))?;
        Self::compile(scene, None)
    }
}

mod compile;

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
mod tests;
