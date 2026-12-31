//! 十二项高频游玩 HUD 组件的原生 GPU 绘制（位于音符之后的 behind-notes 层）。
//!
//! 每个组件都来自布局四边形 JSON（`widget` + 归一化矩形 + `angle` + `alpha` + 可选 `style`/`props`），
//! 数值实时取自 [`rbviewer_core::hud::HudFrame`]：游玩期不上传任何位图、不回读画面、不逐帧序列化
//! JSON，也不做堆分配。条形、圆角和文字全部走内置字形图集（[`super::hud_font`]），皮肤存在对应
//! 角色时改用皮肤切图；尺寸与配色跟随 Compose 侧 HUD 的 dp/sp 定义。

use rbviewer_core::hud::HudFrame;

use super::hud_font;
use super::hud_under::{HudNativeWidget, HudUnderEntry, HudWidget};
use super::primitives::encode;
use super::skin::{BoundSprite, Skin};
use super::{ColorSpace, Instance, PROJ_SCREEN_ORTHO};

/// Behind-notes texture id that binds the default skin atlas on the quad pipeline.
const ATLAS_ID: u32 = super::hud_under::HUD_ATLAS_ID;

const fn rgb(value: u32) -> [f32; 4] {
    [
        ((value >> 16) & 0xff) as f32 / 255.0,
        ((value >> 8) & 0xff) as f32 / 255.0,
        (value & 0xff) as f32 / 255.0,
        1.0,
    ]
}

const GOLD_BRIGHT: [f32; 4] = rgb(0xE8D29B);
const GOLD_98: [f32; 4] = rgb(0xFFFBF0);
const INK_LIGHT: [f32; 4] = rgb(0xFBF8F1);
const INK_MUTED: [f32; 4] = rgb(0xB8AD98);
const LOCAL_PINK: [f32; 4] = rgb(0xFF70B0);
const OPPONENT_BLUE: [f32; 4] = rgb(0x62C8FF);
const DANGER_RED: [f32; 4] = rgb(0xD93B40);
const MISS_PINK: [f32; 4] = rgb(0xFF6E7E);
const KEEP_GREEN: [f32; 4] = rgb(0xB8E36B);
const LIFE_GREEN: [f32; 4] = rgb(0x4BE08B);
const LIFE_AMBER: [f32; 4] = rgb(0xF5B942);
/// `GameTheme.GlassTrack`：0x990A0E1B。
const GLASS_TRACK: [f32; 4] = [0.039, 0.055, 0.106, 0.6];
/// 条形轨道 0xA8060A16（达成率 / 时序条）。
const BAR_TRACK: [f32; 4] = [0.024, 0.039, 0.086, 0.66];
/// 量表轨道 0xB8060A16（JR / 血量）。
const GAUGE_TRACK: [f32; 4] = [0.024, 0.039, 0.086, 0.72];
/// `OutlinedHudText` 的深色描边 0xCC050812。
const OUTLINE: [f32; 4] = [0.02, 0.031, 0.071, 0.8];
/// CLEAR 量表阶梯：0..70% 为矮段（60% 高度），66..70% 斜坡过渡到满高；两端用圆角。
const CLEAR_LOW_TIER: f32 = 0.6;
const CLEAR_RAMP_START: f32 = 0.66;
const CLEAR_RAMP_END: f32 = 0.70;

/// 数值变化的脉冲峰值与时长（Compose 侧 1.12 → 1.0 / 160ms）。
const PULSE_PEAK: f32 = 1.12;
const PULSE_MS: f32 = 160.0;
/// 基准短边 dp 数：HudFrame 不带 density，用屏幕短边推算 dp 像素。
const BASE_SHORT_DP: f32 = 360.0;
/// 字形帽高与 em 的比例（与 game_serif.ttf 的 cap/em 一致），用于把 Compose 的 sp 换算成帽高像素。
const CAP_RATIO: f32 = 0.72;

const COUNT_LABELS: [&str; 5] = ["JUST", "GREAT", "GOOD", "KEEP", "MISS"];
const COUNT_LABEL_ROLES: [&str; 5] = [
    "cl_gauge_judge_just",
    "cl_gauge_judge_great",
    "cl_gauge_judge_good",
    "cl_gauge_judge_keep",
    "cl_gauge_judge_miss",
];
const COUNT_DIGIT_ROLES: [&str; 10] = [
    "cl_gauge_judge_as_00",
    "cl_gauge_judge_as_01",
    "cl_gauge_judge_as_02",
    "cl_gauge_judge_as_03",
    "cl_gauge_judge_as_04",
    "cl_gauge_judge_as_05",
    "cl_gauge_judge_as_06",
    "cl_gauge_judge_as_07",
    "cl_gauge_judge_as_08",
    "cl_gauge_judge_as_09",
];
const RANK_LABELS: [&str; 7] = ["C", "B", "A", "AA", "AAA", "AAA+", "S"];
const RANK_MARKS: [f32; 6] = [0.55, 0.65, 0.80, 0.90, 0.95, 0.98];

/// 界面语言：决定内置字形图集的本地化标签（与 `strings.xml` 的 zh / en / ja 对齐）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Locale {
    Zh,
    En,
    Ja,
}

impl Locale {
    fn parse(value: Option<&str>) -> Self {
        match value {
            Some(tag) if tag.starts_with("zh") => Self::Zh,
            Some(tag) if tag.starts_with("ja") => Self::Ja,
            _ => Self::En,
        }
    }

    /// 早（`R.string.hud_early`）。
    fn early(self) -> &'static str {
        match self {
            Self::Zh | Self::Ja => "早",
            Self::En => "EARLY",
        }
    }

    /// 晚（`R.string.hud_late`）。
    fn late(self) -> &'static str {
        match self {
            Self::Zh => "晚",
            Self::Ja => "遅",
            Self::En => "LATE",
        }
    }

    /// 对手（`R.string.hud_rival`）。
    fn rival(self) -> &'static str {
        match self {
            Self::Zh => "对手",
            Self::Ja => "相手",
            Self::En => "RIVAL",
        }
    }

    /// 时序文字（`R.string.play_timing_hud`）的三段文案，数字夹在其间。
    fn timing_parts(self) -> [&'static str; 3] {
        match self {
            Self::Zh => ["偏差 ", " ms · 平均 ", " ms · n="],
            Self::Ja => ["ずれ", " ms · 平均", " ms · N="],
            Self::En => ["DEVIATION ", " MS · AVG ", " MS · N="],
        }
    }
}

/// Inputs shared by the whole behind-notes layer.
pub(super) struct HudContext<'a> {
    pub frame: Option<&'a HudFrame>,
    pub skin: Option<&'a Skin>,
    pub width: f32,
    pub height: f32,
    pub srgb: ColorSpace,
    pub glyphs: &'a mut HudGlyphCache,
}

/// Cached skin glyph sets keyed by `(combo, rival, red, gold)`. Rebuilt only when a new skin
/// atlas is installed, so the per-frame path never builds role names.
pub(super) struct HudGlyphCache {
    slots: [GlyphSlot; 16],
    count_sheet: CountSheet,
    pulse: [ComboPulse; 2],
}

#[derive(Default)]
struct CountSheet {
    built: bool,
    digits: [Option<BoundSprite>; 10],
    labels: [Option<BoundSprite>; 5],
}

struct GlyphSlot {
    built: bool,
    set: Option<NumberGlyphs>,
}

/// 连击数值变化时的缩放脉冲状态（本地连击 / 对手连击各一份）。
#[derive(Clone, Copy)]
struct ComboPulse {
    value: i32,
    at_ms: i32,
    scale: f32,
}

impl Default for ComboPulse {
    fn default() -> Self {
        Self {
            value: 0,
            at_ms: i32::MIN / 2,
            scale: 1.0,
        }
    }
}

impl Default for HudGlyphCache {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| GlyphSlot {
                built: false,
                set: None,
            }),
            count_sheet: CountSheet::default(),
            pulse: [ComboPulse::default(); 2],
        }
    }
}

impl HudGlyphCache {
    pub(super) fn invalidate(&mut self) {
        for slot in &mut self.slots {
            slot.built = false;
            slot.set = None;
        }
        self.count_sheet = CountSheet::default();
    }

    /// 连击变化时的脉冲缩放：峰值 1.12，160ms 内回落到 1.0（与 Compose Animatable 一致）。
    /// 时间取自 HudFrame 的乐曲时间，暂停时自然冻结，不引入新的时钟。
    fn pulse(&mut self, rival: bool, value: i32, time_ms: i32) -> f32 {
        let slot = &mut self.pulse[usize::from(rival)];
        if slot.value != value || time_ms < slot.at_ms {
            slot.value = value;
            slot.at_ms = time_ms;
            slot.scale = PULSE_PEAK;
        } else {
            let elapsed = (time_ms - slot.at_ms).max(0) as f32;
            let t = (elapsed / PULSE_MS).clamp(0.0, 1.0);
            slot.scale = PULSE_PEAK - (PULSE_PEAK - 1.0) * t;
        }
        slot.scale
    }

    fn number(
        &mut self,
        skin: &Skin,
        combo: bool,
        rival: bool,
        red: bool,
        gold: bool,
    ) -> Option<NumberGlyphs> {
        let index = usize::from(combo)
            | (usize::from(rival) << 1)
            | (usize::from(red) << 2)
            | (usize::from(gold) << 3);
        let slot = &mut self.slots[index];
        if !slot.built {
            slot.set = build_number_glyphs(skin, combo, rival, red, gold);
            slot.built = true;
        }
        slot.set
    }

    /// The five judgement-count label sprites and ten digit sprites, resolved once per skin.
    fn counts(&mut self, skin: &Skin) -> Option<&CountSheet> {
        if !self.count_sheet.built {
            let sheet = &mut self.count_sheet;
            for (digit, slot) in sheet.digits.iter_mut().enumerate() {
                *slot = skin.bound_or_fallback(COUNT_DIGIT_ROLES[digit]);
            }
            for (label, slot) in sheet.labels.iter_mut().enumerate() {
                *slot = skin.bound_or_fallback(COUNT_LABEL_ROLES[label]);
            }
            sheet.built = true;
        }
        let complete = self.count_sheet.digits.iter().all(Option::is_some)
            && self.count_sheet.labels.iter().all(Option::is_some);
        complete.then_some(&self.count_sheet)
    }
}

#[derive(Clone, Copy)]
struct NumberGlyphs {
    digits: [BoundSprite; 10],
    label: BoundSprite,
}

/// Mirrors the Kotlin `hudGlyphs` resolution: named loose roles first (imported skins), then the
/// bundled `hud_digits` / `hud_labels` sheets. `None` keeps the caller on the built-in font.
fn build_number_glyphs(
    skin: &Skin,
    combo: bool,
    rival: bool,
    red: bool,
    gold: bool,
) -> Option<NumberGlyphs> {
    let color = if combo {
        if gold {
            "yellow"
        } else {
            "white"
        }
    } else if red {
        "red"
    } else {
        "blue"
    };
    let side = if rival { "rival" } else { "you" };
    let size = if rival { "small" } else { "big" };
    let prefix = if combo {
        format!("combo_{size}_as_{color}")
    } else {
        format!("score_as_small_{color}")
    };
    let label_name = if combo {
        format!("combo_{size}_{color}")
    } else {
        format!("score_{side}_{color}")
    };
    if let Some(label) = skin.bound_or_fallback(&label_name) {
        let mut digits = [label; 10];
        let mut complete = true;
        for (digit, slot) in digits.iter_mut().enumerate() {
            match skin.bound_or_fallback(&format!("{prefix}_0{digit}")) {
                Some(bound) => *slot = bound,
                None => {
                    complete = false;
                    break;
                }
            }
        }
        if complete {
            return Some(NumberGlyphs { digits, label });
        }
    }
    let digits_sheet = skin.bound_or_fallback("hud_digits")?;
    let label_sheet = skin.bound_or_fallback("hud_labels")?;
    let row = if combo {
        if gold {
            3
        } else {
            2
        }
    } else if red {
        0
    } else {
        1
    };
    let mut digits = [digits_sheet; 10];
    for (digit, slot) in digits.iter_mut().enumerate() {
        *slot = digits_sheet.cell(row * 10 + digit as u32, 10, 4)?;
    }
    let label_cell = row + u32::from(combo || rival) * 2;
    let label = label_sheet.cell(label_cell, 3, 2)?;
    Some(NumberGlyphs { digits, label })
}

/// Writes the behind-notes layer in array order (the host already sorted by `z`, then id).
pub(super) fn push_hud_layer(
    out: &mut Vec<Instance>,
    entries: &[HudUnderEntry],
    ctx: &mut HudContext<'_>,
) {
    let words = ctx.frame.map(HudFrame::words);
    let values = words.map(HudValues::decode).unwrap_or_default();
    let shake = Shake::decode(words.as_ref(), ctx.width, ctx.height);
    push_resolved(
        out, entries, &values, shake, ctx.width, ctx.height, ctx.srgb, ctx.skin, ctx.glyphs,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Layer inputs, surface geometry and caches differ."
)]
fn push_resolved(
    out: &mut Vec<Instance>,
    entries: &[HudUnderEntry],
    values: &HudValues,
    shake: Shake,
    width: f32,
    height: f32,
    srgb: ColorSpace,
    skin: Option<&Skin>,
    glyphs: &mut HudGlyphCache,
) {
    let surface = [width.max(1.0), height.max(1.0)];
    for entry in entries {
        match entry {
            HudUnderEntry::Texture(quad) => {
                super::hud_under::push_quad_shifted(out, quad, shake.hud)
            }
            HudUnderEntry::Widget(widget) => {
                let (sin, cos) = widget.angle.to_radians().sin_cos();
                let mut painter = Painter {
                    out: &mut *out,
                    center: [
                        widget.x + widget.w * 0.5 + shake.hud,
                        widget.y + widget.h * 0.5,
                    ],
                    surface,
                    box_px: [widget.w * surface[0], widget.h * surface[1]],
                    bounds: [widget.w * surface[0], widget.h * surface[1]],
                    sin_w: sin,
                    cos_w: cos,
                    sin_l: 0.0,
                    cos_l: 1.0,
                    scale: 1.0,
                    alpha: widget.alpha,
                    srgb,
                };
                let mut ctx = Ctx {
                    skin,
                    glyphs: &mut *glyphs,
                };
                emit_widget(&mut painter, &mut ctx, widget, values, &shake);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Shake {
    hud: f32,
    bar: f32,
}

impl Shake {
    /// Logical playfield pixels from `HudFrame` words 47/48 to normalized screen width, matching
    /// the Compose scale `hudShake * unit * density`.
    fn decode(words: Option<&[i32; 64]>, width: f32, height: f32) -> Self {
        let Some(words) = words else {
            return Self::default();
        };
        let unit = (width / 768.0).min(height / 1360.0);
        let scale = unit / width.max(1.0);
        Self {
            hud: words[47] as f32 / 1000.0 * scale,
            bar: words[48] as f32 / 1000.0 * scale,
        }
    }
}

/// Decoded [`HudFrame`] words with the same clamping the Compose `GameplayFrame` applies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct HudValues {
    score: i32,
    combo: i32,
    rival_score: i32,
    rival_combo: i32,
    achievement_bp: i32,
    rank: i32,
    clear: i32,
    jr_local: i32,
    jr_rival: i32,
    life_local: i32,
    life_max_local: i32,
    life_rival: i32,
    life_max_rival: i32,
    counts: [i32; 5],
    hard: bool,
    normal_clear: bool,
    unbroken_local: bool,
    unbroken_rival: bool,
    show_rival: bool,
    danger: bool,
    time_ms: i32,
    duration_ms: i32,
    samples: i32,
    mean_x10: i32,
    ur_x10: i32,
    recent_count: usize,
    recent_x10: [i32; 16],
}

impl HudValues {
    fn decode(words: [i32; 64]) -> Self {
        let flags = words[21];
        let mut recent_x10 = [0i32; 16];
        recent_x10.copy_from_slice(&words[30..46]);
        Self {
            score: words[3],
            combo: words[4],
            rival_score: words[5],
            rival_combo: words[6],
            achievement_bp: words[7].clamp(0, 10_000),
            rank: words[8],
            clear: words[9].clamp(0, 1000),
            jr_local: words[10].clamp(0, 500),
            jr_rival: words[11].clamp(0, 500),
            life_local: words[12].max(0),
            life_max_local: words[13].max(1),
            life_rival: words[14].max(0),
            life_max_rival: words[15].max(1),
            counts: [words[16], words[17], words[18], words[19], words[20]],
            hard: flags & 1 != 0,
            normal_clear: flags & 2 != 0,
            unbroken_local: flags & 4 != 0,
            unbroken_rival: flags & 8 != 0,
            show_rival: flags & 16 != 0,
            danger: flags & 32 != 0,
            time_ms: words[23],
            duration_ms: words[24],
            samples: words[26],
            mean_x10: words[27],
            ur_x10: words[28],
            recent_count: words[29].clamp(0, 16) as usize,
            recent_x10,
        }
    }

    fn last_error_x10(&self) -> Option<i32> {
        self.recent_count
            .checked_sub(1)
            .map(|index| self.recent_x10[index])
    }
}

/// Stack text buffer for HUD numbers and labels: the gameplay path never allocates a `String`.
/// 容量按最长本地化时序文案（中文字符 3 字节）留足。
struct HudText {
    bytes: [u8; 96],
    len: usize,
}

impl HudText {
    const fn new() -> Self {
        Self {
            bytes: [0; 96],
            len: 0,
        }
    }

    fn push_char(&mut self, ch: char) {
        if ch.is_ascii() && self.len < self.bytes.len() {
            self.bytes[self.len] = ch as u8;
            self.len += 1;
        }
    }

    /// 整段 UTF-8 追加；装不下时整段丢弃，绝不截断到半个字符。
    fn push_str(&mut self, text: &str) {
        let bytes = text.as_bytes();
        if self.len + bytes.len() > self.bytes.len() {
            return;
        }
        self.bytes[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
    }

    fn push_u32(&mut self, value: u32) {
        let mut scratch = [0u8; 10];
        let mut digits = 0;
        let mut left = value;
        loop {
            scratch[digits] = b'0' + (left % 10) as u8;
            digits += 1;
            left /= 10;
            if left == 0 {
                break;
            }
        }
        while digits > 0 {
            digits -= 1;
            self.push_char(scratch[digits] as char);
        }
    }

    /// Zero-padded decimal, e.g. score `0001234` or an accuracy percent `05`.
    fn push_padded(&mut self, value: u32, width: usize) {
        let mut scratch = [0u8; 10];
        let mut digits = 0;
        let mut left = value;
        loop {
            scratch[digits] = b'0' + (left % 10) as u8;
            digits += 1;
            left /= 10;
            if left == 0 || digits == 10 {
                break;
            }
        }
        for _ in digits..width {
            self.push_char('0');
        }
        while digits > 0 {
            digits -= 1;
            self.push_char(scratch[digits] as char);
        }
    }

    /// 带符号的一位小数毫秒（对应 Kotlin `formatSignedMs`：`+12.5` / `-4.0` / `0.0`）。
    fn push_signed_tenths(&mut self, x10: i32) {
        if x10 == 0 {
            self.push_str("0.0");
            return;
        }
        self.push_char(if x10 > 0 { '+' } else { '-' });
        let magnitude = x10.unsigned_abs();
        self.push_u32(magnitude / 10);
        self.push_char('.');
        self.push_u32(magnitude % 10);
    }

    /// Tenths value like `UR 12.3`.
    fn push_tenths(&mut self, x10: i32) {
        let value = x10.max(0);
        self.push_u32((value / 10) as u32);
        self.push_char('.');
        self.push_u32((value % 10) as u32);
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

/// Child-quad emitter in widget-box pixel coordinates (origin at the box centre, y down).
struct Painter<'a> {
    out: &'a mut Vec<Instance>,
    center: [f32; 2],
    surface: [f32; 2],
    /// 外部组件盒像素尺寸（判断竖长槽用）。
    box_px: [f32; 2],
    /// 内容盒像素尺寸；竖长槽时与外部盒互换。
    bounds: [f32; 2],
    sin_w: f32,
    cos_w: f32,
    /// 内容盒局部位移（竖长槽为 90°）。
    sin_l: f32,
    cos_l: f32,
    /// 连击脉冲缩放。
    scale: f32,
    alpha: f32,
    srgb: ColorSpace,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

impl Painter<'_> {
    /// 屏幕 dp 估算：HudFrame 不带 density，按短边 360dp 折算并夹在常见手机区间。
    fn dp(&self) -> f32 {
        (self.surface[0].min(self.surface[1]) / BASE_SHORT_DP).clamp(1.5, 4.0)
    }

    /// Compose 的 sp 字号 → 字形帽高像素（图集档位按同一单位选档）。
    fn ink(&self, sp: f32) -> f32 {
        sp * CAP_RATIO * self.dp()
    }

    /// 竖长槽：内容盒旋转 -90°，与 Compose `requiredSize(maxHeight, maxWidth) + rotationZ=-90` 等价。
    fn rotate_quarter(&mut self) {
        self.bounds = [self.box_px[1], self.box_px[0]];
        self.sin_l = 1.0;
        self.cos_l = 0.0;
    }

    fn map(&self, dx: f32, dy: f32) -> [f32; 2] {
        let dx = dx * self.scale;
        let dy = dy * self.scale;
        // 内容盒局部位移在像素空间旋转（竖长槽为 90°）后归一化，再叠加组件自身角度。
        let px = self.cos_l * dx + self.sin_l * dy;
        let py = -self.sin_l * dx + self.cos_l * dy;
        let nx = px / self.surface[0];
        let ny = py / self.surface[1];
        [
            self.center[0] + self.cos_w * nx + self.sin_w * ny,
            self.center[1] + self.cos_w * ny - self.sin_w * nx,
        ]
    }

    fn half(&self, w: f32, h: f32) -> [f32; 2] {
        let w = w * self.scale;
        let h = h * self.scale;
        [
            (self.cos_l.abs() * w + self.sin_l.abs() * h) * 0.5 / self.surface[0],
            (self.sin_l.abs() * w + self.cos_l.abs() * h) * 0.5 / self.surface[1],
        ]
    }

    fn tint(&self, color: [f32; 4]) -> [f32; 4] {
        encode(
            [color[0], color[1], color[2], color[3] * self.alpha],
            self.srgb,
        )
    }

    fn rotation(&self, spin_sin: f32, spin_cos: f32) -> (f32, f32) {
        let cos = self.cos_w * self.cos_l - self.sin_w * self.sin_l;
        let sin = self.sin_w * self.cos_l + self.cos_w * self.sin_l;
        (
            sin * spin_cos + cos * spin_sin,
            cos * spin_cos - sin * spin_sin,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Quad geometry, tint, UV and texture binding vary independently."
    )]
    fn emit(
        &mut self,
        center: [f32; 2],
        half: [f32; 2],
        color: [f32; 4],
        uv: [f32; 4],
        flags: u32,
        texture: u32,
    ) {
        if self.alpha <= 0.0 || half[0] <= 0.0 || half[1] <= 0.0 {
            return;
        }
        let (rotation_sin, rotation_cos) = self.rotation(0.0, 1.0);
        self.out.push(Instance {
            center,
            half,
            color,
            radius: 0.0,
            uv_min: [uv[0], uv[1]],
            uv_max: [uv[2], uv[3]],
            flags,
            rotation_sin,
            rotation_cos,
            perspective: [0.0, 0.0],
            animation_id: 0,
            animation_tick: texture as i32,
            proj_mode: PROJ_SCREEN_ORTHO,
        });
    }

    /// 任意角度图元：`hw`/`hh` 为图元自身轴向的半宽/半高（像素），`spin` 为额外自转。
    #[allow(
        clippy::too_many_arguments,
        reason = "Placement, spin, tint and binding vary independently."
    )]
    fn emit_spin(
        &mut self,
        cx: f32,
        cy: f32,
        hw: f32,
        hh: f32,
        spin_sin: f32,
        spin_cos: f32,
        color: [f32; 4],
        flags: u32,
        texture: u32,
    ) {
        let center = self.map(cx, cy);
        let (rotation_sin, rotation_cos) = self.rotation(spin_sin, spin_cos);
        let half = [
            hw * self.scale / self.surface[0],
            hh * self.scale / self.surface[1],
        ];
        if self.alpha <= 0.0 || half[0] <= 0.0 || half[1] <= 0.0 {
            return;
        }
        let color = self.tint(color);
        self.out.push(Instance {
            center,
            half,
            color,
            radius: 0.0,
            uv_min: [0.0; 2],
            uv_max: [0.0; 2],
            flags,
            rotation_sin,
            rotation_cos,
            perspective: [0.0, 0.0],
            animation_id: 0,
            animation_tick: texture as i32,
            proj_mode: PROJ_SCREEN_ORTHO,
        });
    }

    /// 纯色矩形（`flags == 64`：不采样纹理）。绑定内置字形图集，和同组件的文字共用一次 draw。
    fn rect(&mut self, cx: f32, cy: f32, w: f32, h: f32, color: [f32; 4]) {
        self.rect_bound(cx, cy, w, h, color, hud_font::TEXTURE_ID);
    }

    /// 与皮肤切图相邻的纯色矩形：绑定皮肤图集，避免一次多余的纹理切换。
    fn rect_atlas(&mut self, cx: f32, cy: f32, w: f32, h: f32, color: [f32; 4]) {
        self.rect_bound(cx, cy, w, h, color, ATLAS_ID);
    }

    fn rect_bound(&mut self, cx: f32, cy: f32, w: f32, h: f32, color: [f32; 4], texture: u32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let center = self.map(cx, cy);
        let half = self.half(w, h);
        let color = self.tint(color);
        self.emit(center, half, color, [0.0; 4], 64, texture);
    }

    /// 圆角矩形（半径自动钳制到短边一半；胶囊即 `r = h / 2`）。四角用图集圆盘的四分之一象限，
    /// 因此进度条、JR 五格与达成率条都能有真正的圆角。
    fn round_rect(&mut self, cx: f32, cy: f32, w: f32, h: f32, r: f32, color: [f32; 4]) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.min(w * 0.5).min(h * 0.5);
        if r < 0.75 {
            self.rect(cx, cy, w, h, color);
            return;
        }
        let inner_w = w - r * 2.0;
        let inner_h = h - r * 2.0;
        let disc = hud_font::disc_uv();
        let mid_u = (disc[0] + disc[2]) * 0.5;
        let mid_v = (disc[1] + disc[3]) * 0.5;
        // 每个象限仅占 r × r，半透明部分不允许重复覆盖。
        let ox = (w - r) * 0.5;
        let oy = (h - r) * 0.5;
        if inner_w > 0.0 {
            self.rect(cx, cy, inner_w, h, color);
        }
        if inner_h > 0.0 {
            self.rect(cx - ox, cy, r, inner_h, color);
            self.rect(cx + ox, cy, r, inner_h, color);
        }
        if inner_h == 0.0 {
            self.glyph_sprite([disc[0], disc[1], mid_u, disc[3]], cx - ox, cy, r, h, color);
            self.glyph_sprite([mid_u, disc[1], disc[2], disc[3]], cx + ox, cy, r, h, color);
            return;
        }
        for (dx, dy, uv) in [
            (-ox, -oy, [disc[0], disc[1], mid_u, mid_v]),
            (ox, -oy, [mid_u, disc[1], disc[2], mid_v]),
            (-ox, oy, [disc[0], mid_v, mid_u, disc[3]]),
            (ox, oy, [mid_u, mid_v, disc[2], disc[3]]),
        ] {
            self.glyph_sprite(uv, cx + dx, cy + dy, r, r, color);
        }
    }

    /// 水平渐变胶囊：两端圆角用端点色，中段按位置插值（近似 Compose `Brush.horizontalGradient`）。
    #[allow(
        clippy::too_many_arguments,
        reason = "Bar geometry and the two gradient stops vary independently."
    )]
    fn gradient_pill(&mut self, left: f32, cy: f32, w: f32, h: f32, from: [f32; 4], to: [f32; 4]) {
        const SLICES: usize = 8;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = (h * 0.5).min(w * 0.5);
        if w <= h {
            self.round_rect(left + w * 0.5, cy, w, h, r, from);
            return;
        }
        // 两端半圆：左端用起点色，右端用终点色。
        let disc = hud_font::disc_uv();
        let mid_u = (disc[0] + disc[2]) * 0.5;
        let cap = r * 2.0;
        self.glyph_sprite(
            [disc[0], disc[1], mid_u, disc[3]],
            left + r * 0.5,
            cy,
            r,
            h,
            from,
        );
        self.glyph_sprite(
            [mid_u, disc[1], disc[2], disc[3]],
            left + w - r * 0.5,
            cy,
            r,
            h,
            to,
        );
        // 中间仅绘制一次，避免半透明颜色重复混合。
        let inner_w = w - cap;
        if inner_w <= 0.0 {
            return;
        }
        for index in 0..SLICES {
            let t = (index as f32 + 0.5) / SLICES as f32;
            let slice = inner_w / SLICES as f32;
            let x = left + r + slice * (index as f32 + 0.5);
            let color = [
                from[0] + (to[0] - from[0]) * t,
                from[1] + (to[1] - from[1]) * t,
                from[2] + (to[2] - from[2]) * t,
                from[3] + (to[3] - from[3]) * t,
            ];
            self.rect(x, cy, slice, h, color);
        }
    }

    /// 圆形（用时序条的均值点等小标记）。
    fn disc(&mut self, cx: f32, cy: f32, diameter: f32, color: [f32; 4]) {
        let uv = hud_font::disc_uv();
        self.glyph_sprite(uv, cx, cy, diameter, diameter, color);
    }

    fn sprite(&mut self, bound: &BoundSprite, cx: f32, cy: f32, w: f32, h: f32, color: [f32; 4]) {
        let uv = bound.uv();
        self.sprite_uv(
            uv,
            bound.fallback,
            bound.nearest == Some(true),
            cx,
            cy,
            w,
            h,
            color,
        );
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Sprite geometry, UV and tint vary independently."
    )]
    fn sprite_uv(
        &mut self,
        uv: [f32; 4],
        fallback: bool,
        nearest: bool,
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    ) {
        self.sprite_uv_bound(uv, fallback, nearest, cx, cy, w, h, color, ATLAS_ID);
    }

    /// 内置字形图集里的精灵（圆角圆盘等）：绑定字形图集纹理，与同组件的文字共用一次 draw。
    #[allow(
        clippy::too_many_arguments,
        reason = "Atlas sprite geometry, UV and tint vary independently."
    )]
    fn glyph_sprite(&mut self, uv: [f32; 4], cx: f32, cy: f32, w: f32, h: f32, color: [f32; 4]) {
        self.sprite_uv_bound(uv, false, false, cx, cy, w, h, color, hud_font::TEXTURE_ID);
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Sprite bindings, geometry, UV and tint vary independently."
    )]
    fn sprite_uv_bound(
        &mut self,
        uv: [f32; 4],
        fallback: bool,
        nearest: bool,
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
        texture: u32,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let mut flags = 1u32;
        if fallback {
            flags |= super::FALLBACK_ATLAS;
        }
        if nearest {
            flags |= 32;
        }
        let center = self.map(cx, cy);
        let half = self.half(w, h);
        let color = self.tint(color);
        self.emit(center, half, color, uv, flags, texture);
    }

    /// 内置字形图集文字宽度（按字体度量累加前进量）。
    fn run_width(&self, text: &str, ink: f32) -> f32 {
        text.chars()
            .map(|ch| hud_font::glyph(ch, ink).advance * ink)
            .sum()
    }

    /// 内置字形图集文字：`x` 为左边缘、中心或右边缘（随 `align`），`ink` 为帽高像素。
    /// `stroke` 为描边半宽像素（0 = 不描），用八向（四正四斜）深色副本近似 `OutlinedHudText`
    /// 的描边+投影。
    #[allow(
        clippy::too_many_arguments,
        reason = "Text placement, size, tint and outline are independent."
    )]
    fn text(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        ink: f32,
        color: [f32; 4],
        align: Align,
        stroke: f32,
    ) {
        if ink <= 0.0 || self.alpha <= 0.0 {
            return;
        }
        let width = self.run_width(text, ink);
        let start = match align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        };
        if stroke > 0.0 {
            // 四正 + 四斜的深色副本：只做四正时斜笔画方向的轮廓会留缺口，字看起来发毛。
            let diagonal = stroke * std::f32::consts::FRAC_1_SQRT_2;
            for (ox, oy) in [
                (stroke, 0.0),
                (-stroke, 0.0),
                (0.0, stroke),
                (0.0, -stroke),
                (diagonal, diagonal),
                (diagonal, -diagonal),
                (-diagonal, diagonal),
                (-diagonal, -diagonal),
            ] {
                self.glyphs(text, start + ox, cy + oy, ink, OUTLINE);
            }
        }
        self.glyphs(text, start, cy, ink, color);
    }

    fn glyphs(&mut self, text: &str, start: f32, cy: f32, ink: f32, color: [f32; 4]) {
        // `ink` 是帽高：字形按字体度量贴在同一条基线上，基线位于帽高带的底部。
        let baseline = cy + ink * 0.5;
        let mut pen = start;
        for ch in text.chars() {
            let glyph = hud_font::glyph(ch, ink);
            let advance = glyph.advance * ink;
            if !glyph.blank {
                let cx = pen + (glyph.left + glyph.width * 0.5) * ink;
                let cell_cy = baseline - (glyph.top - glyph.height * 0.5) * ink;
                let center = self.map(cx, cell_cy);
                let half = self.half(glyph.width * ink, glyph.height * ink);
                let color = self.tint(color);
                self.emit(center, half, color, glyph.uv, 1, hud_font::TEXTURE_ID);
            }
            pen += advance;
        }
    }

    /// 数字/文字在盒内居中并防止溢出。
    fn fit_ink(&self, text: &str, ink: f32, max_width: f32) -> f32 {
        let width = self.run_width(text, ink);
        if width > max_width && width > 0.0 {
            ink * max_width / width
        } else {
            ink
        }
    }
}

/// 单组件绘制时共享的皮肤与字形缓存。
struct Ctx<'a> {
    skin: Option<&'a Skin>,
    glyphs: &'a mut HudGlyphCache,
}

/// Emits every child of one native widget. Solid shapes and text bind the built-in atlas; skin
/// sprites bind the skin atlas, so every widget costs at most two texture switches.
fn emit_widget(
    p: &mut Painter<'_>,
    ctx: &mut Ctx<'_>,
    widget: &HudNativeWidget,
    values: &HudValues,
    shake: &Shake,
) {
    // 竖长槽：Compose 的 ClearLifeGauge 会把内容旋转 -90° 横过来画。
    if widget.widget == HudWidget::ClearLifeGauge && p.box_px[1] > p.box_px[0] {
        p.rotate_quarter();
    }
    match widget.widget {
        HudWidget::Score | HudWidget::RivalScore | HudWidget::Combo | HudWidget::RivalCombo => {
            draw_number(p, ctx, values, widget);
        }
        HudWidget::ClearLifeGauge => draw_life_gauge(p, ctx, values, widget, shake),
        HudWidget::JustReflecGauge | HudWidget::RivalJrGauge => {
            draw_reflec_gauge(p, ctx, values, widget)
        }
        HudWidget::JudgeCounts => draw_counts(p, ctx, values, widget),
        HudWidget::AccuracyRank => draw_accuracy(p, values, widget),
        HudWidget::SongProgress => draw_progress(p, values, widget),
        HudWidget::TimingErrorBar => draw_timing_bar(p, values, widget),
        HudWidget::TimingText => draw_timing_text(p, values, widget),
    }
}

/// 数值上方的标签文案（与 Compose `PlayNumber` 的分支顺序一致）。
fn label_text(combo: bool, rival: bool, minimal: bool, locale: Locale) -> &'static str {
    if minimal {
        ""
    } else if combo {
        "COMBO"
    } else if rival {
        locale.rival()
    } else {
        "SCORE"
    }
}

fn draw_number(
    p: &mut Painter<'_>,
    ctx: &mut Ctx<'_>,
    values: &HudValues,
    widget: &HudNativeWidget,
) {
    let combo = matches!(widget.widget, HudWidget::Combo | HudWidget::RivalCombo);
    let rival = matches!(widget.widget, HudWidget::RivalScore | HudWidget::RivalCombo);
    if rival && !values.show_rival {
        return;
    }
    let number = match (combo, rival) {
        (false, false) => values.score,
        (false, true) => values.rival_score,
        (true, false) => values.combo,
        (true, true) => values.rival_combo,
    }
    .max(0);
    if combo && number == 0 {
        return;
    }
    let gold = combo
        && if rival {
            values.unbroken_rival
        } else {
            values.unbroken_local
        };
    let red = !rival && widget.props.red.unwrap_or(true);
    let accent = if red { LOCAL_PINK } else { OPPONENT_BLUE };
    let arcade = widget.style.is_arcade();
    let minimal = widget.style.is_minimal();
    let large = combo && !rival;
    if combo {
        p.scale = ctx.glyphs.pulse(rival, number, values.time_ms);
    }
    let mut text = HudText::new();
    if combo || minimal || arcade {
        text.push_u32(number as u32);
    } else {
        text.push_padded(number as u32, 7);
    }
    let digits_count = text.len.max(1) as f32;
    let set = if arcade {
        ctx.skin
            .and_then(|skin| ctx.glyphs.number(skin, combo, rival, red, gold))
    } else {
        None
    };
    let [bw, bh] = p.bounds;
    if let Some(set) = set {
        // Arcade bitmap numbers: label on the outer edge, digits across the middle.
        let below = combo != rival;
        let label_h = bh * 0.18;
        let digit_h = (bh * 0.76).min(bw * 1.27 / digits_count);
        let advance = digit_h * 0.79;
        let label_y = if below {
            bh * 0.5 - label_h * 0.5
        } else {
            -bh * 0.5 + label_h * 0.5
        };
        p.sprite(
            &set.label,
            0.0,
            label_y,
            bw.min(label_h * 6.0),
            label_h,
            [1.0; 4],
        );
        let digit_y = if below { -bh * 0.12 } else { bh * 0.12 };
        for (index, ch) in text.as_str().bytes().enumerate() {
            let Some(digit) = (ch as char).to_digit(10) else {
                continue;
            };
            let x = (index as f32 - (digits_count - 1.0) * 0.5) * advance;
            p.sprite(
                &set.digits[digit as usize],
                x,
                digit_y,
                advance,
                digit_h,
                [1.0; 4],
            );
        }
        return;
    }
    // 内置字形图集路径：与 Compose 的 Column（标签在上、数值在下、30/20/15/46sp）一致。
    let color = if gold {
        GOLD_BRIGHT
    } else if rival {
        accent
    } else {
        GOLD_98
    };
    let locale = Locale::parse(widget.props.locale.as_deref());
    let dp = p.dp();
    let num_sp = if large {
        46.0
    } else if rival {
        15.0
    } else {
        20.0
    };
    let label_sp = if large { 12.0 } else { 10.0 };
    let stroke = dp * if large { 1.5 } else { 1.0 };
    // 两行整体的高度（Compose lineHeight = fontSize + 2）。
    let label_line = if minimal { 0.0 } else { (label_sp + 2.0) * dp };
    let num_line = (num_sp + 2.0) * dp;
    let block = label_line + num_line;
    let fit = if block > bh && block > 0.0 {
        bh / block
    } else {
        1.0
    };
    let label_ink = label_sp * CAP_RATIO * dp * fit;
    let num_ink = p.fit_ink(text.as_str(), num_sp * CAP_RATIO * dp * fit, bw * 0.94);
    let label_ink = if minimal {
        label_ink
    } else {
        p.fit_ink(
            label_text(combo, rival, minimal, locale),
            label_ink,
            bw * 0.94,
        )
    };
    let total = block * fit;
    let label_cy = -total * 0.5 + label_line * fit * 0.5;
    let num_cy = total * 0.5 - num_line * fit * 0.5;
    if !minimal {
        p.text(
            label_text(combo, rival, minimal, locale),
            0.0,
            label_cy,
            label_ink,
            if rival { accent } else { GOLD_BRIGHT },
            Align::Center,
            dp * 0.8,
        );
    }
    p.text(
        text.as_str(),
        0.0,
        num_cy,
        num_ink,
        color,
        Align::Center,
        stroke,
    );
}

fn life_color(value: i32) -> [f32; 4] {
    if value > 400 {
        LIFE_GREEN
    } else if value >= 200 {
        LIFE_AMBER
    } else {
        DANGER_RED
    }
}

fn life_permille(current: i32, max: i32) -> i32 {
    if max <= 0 {
        0
    } else {
        (i64::from(current.clamp(0, max)) * 1000 / i64::from(max)) as i32
    }
}

fn jr_permille(charge: i32, cell: i32) -> i32 {
    ((charge.clamp(0, 500) - 100 * cell).clamp(0, 100)) * 10
}

fn draw_life_gauge(
    p: &mut Painter<'_>,
    ctx: &mut Ctx<'_>,
    values: &HudValues,
    widget: &HudNativeWidget,
    shake: &Shake,
) {
    let hard = values.hard;
    let versus = hard && values.show_rival;
    let local = if hard {
        life_permille(values.life_local, values.life_max_local)
    } else {
        values.clear
    };
    let color = if hard {
        if values.danger {
            DANGER_RED
        } else {
            life_color(local)
        }
    } else if values.normal_clear || local >= 700 {
        GOLD_BRIGHT
    } else {
        LOCAL_PINK
    };
    let minimal = widget.style.is_minimal();
    let dp = p.dp();
    let [bw, bh] = p.bounds;
    // Compose：标签行在上、条带行在下；非 minimal 时条带占满标签行下方的剩余空间，
    // 保证左右两侧的文字都显示在量表上方、不与条带重叠。
    let label_h = if minimal { 0.0 } else { (10.0 + 2.0) * dp };
    let gap = if minimal { 0.0 } else { 2.0 * dp };
    let bar_h = if minimal {
        bh * 0.5
    } else {
        (bh - label_h - gap).max(0.0)
    };
    let label_cy = -bh * 0.5 + label_h * 0.5;
    let bar_cy = -bh * 0.5 + label_h + gap + bar_h * 0.5;
    if !minimal {
        let ink = p.fit_ink("CLEAR", 10.0 * CAP_RATIO * dp, bw * 0.3);
        // 标签行整体跟随 hudShake（与 Compose 的 translationX 一致）。
        let shift = shake.hud * p.surface[0];
        let label = if hard { "LIFE" } else { "CLEAR" };
        let label_w = p.run_width(label, ink);
        let value_label = if hard {
            let mut text = HudText::new();
            text.push_u32(values.life_local as u32);
            text
        } else {
            let mut text = HudText::new();
            text.push_u32((local as f32 / 10.0).round() as u32);
            text.push_char('%');
            text
        };
        p.text(
            label,
            -bw * 0.5 + shift,
            label_cy,
            ink,
            GOLD_BRIGHT,
            Align::Left,
            dp * 0.8,
        );
        p.text(
            value_label.as_str(),
            bw * 0.5 + shift,
            label_cy,
            ink,
            color,
            Align::Right,
            dp * 0.8,
        );
        if versus {
            let locale = Locale::parse(widget.props.locale.as_deref());
            let mut x = -bw * 0.5 + shift + label_w + ink * 0.9;
            p.text(
                locale.rival(),
                x,
                label_cy,
                ink,
                OPPONENT_BLUE,
                Align::Left,
                dp * 0.8,
            );
            x += p.run_width(locale.rival(), ink) + ink * 0.5;
            let mut rival = HudText::new();
            rival.push_u32(values.life_rival as u32);
            p.text(
                rival.as_str(),
                x,
                label_cy,
                ink,
                GOLD_98,
                Align::Left,
                dp * 0.8,
            );
        }
    }
    // 条带行跟随 hudShake（硬核模式用 barShake）。
    let shift = if hard { shake.bar } else { shake.hud } * p.surface[0];
    let strip_w = if versus { (bw - 2.0 * dp) * 0.5 } else { bw };
    let left = -bw * 0.5 + shift;
    let role = if hard {
        "reflesia_life_gauge_you"
    } else {
        "cl_gauge"
    };
    let has_sprite = ctx
        .skin
        .and_then(|skin| skin.bound_or_fallback(role))
        .is_some();
    if !hard && !has_sprite {
        draw_clear_gauge(p, left, bar_cy, strip_w, bar_h, local, color);
    } else {
        draw_gauge_cell(
            p, ctx.skin, role, left, bar_cy, strip_w, bar_h, local, color, versus, !hard, dp,
        );
    }
    if versus {
        let rival_left = bw * 0.5 - strip_w + shift;
        draw_gauge_cell(
            p,
            ctx.skin,
            "reflesia_life_gauge_rival",
            rival_left,
            bar_cy,
            strip_w,
            bar_h,
            life_permille(values.life_rival, values.life_max_rival),
            OPPONENT_BLUE,
            false,
            false,
            dp,
        );
    }
}

/// CLEAR 量表：带圆角的两段阶梯半透明背景（左端矮段半圆角、右端高段半圆角、66..70% 斜坡），
/// 无描边；进度按同一轮廓从左填充。
fn draw_clear_gauge(
    p: &mut Painter<'_>,
    left: f32,
    center_y: f32,
    width: f32,
    height: f32,
    permille: i32,
    color: [f32; 4],
) {
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let bottom = center_y + height * 0.5;
    let right = left + width;
    clear_stepped_span(
        p,
        left,
        right,
        left,
        right,
        center_y,
        bottom,
        height,
        GAUGE_TRACK,
    );
    let fill_right = left + width * (permille.clamp(0, 1000) as f32 / 1000.0).clamp(0.0, 1.0);
    if fill_right > left {
        clear_stepped_span(
            p,
            left,
            fill_right.min(right),
            left,
            right,
            center_y,
            bottom,
            height,
            color,
        );
    }
}

/// 一段阶梯轮廓 [from, to]：完整圆角端用内置图集的半圆盘，被进度截断的端/斜坡用不重叠的
/// 水平分片逼近，半透明轨道不会被相邻分片叠加加深。
#[allow(
    clippy::too_many_arguments,
    reason = "Stepped gauge geometry and the clipped span vary independently."
)]
fn clear_stepped_span(
    p: &mut Painter<'_>,
    from: f32,
    to: f32,
    left: f32,
    right: f32,
    center_y: f32,
    bottom: f32,
    height: f32,
    color: [f32; 4],
) {
    let width = right - left;
    let low_h = height * CLEAR_LOW_TIER;
    let r_low = low_h * 0.5;
    let r_high = height * 0.5;
    let ramp_start = left + width * CLEAR_RAMP_START;
    let ramp_end = left + width * CLEAR_RAMP_END;
    let left_cap_end = left + r_low;
    let right_cap_start = right - r_high;
    let disc = hud_font::disc_uv();
    let mid_u = (disc[0] + disc[2]) * 0.5;
    let to = to.min(right);
    if to <= from {
        return;
    }
    if from <= left && to >= left_cap_end {
        p.glyph_sprite(
            [disc[0], disc[1], mid_u, disc[3]],
            left + r_low * 0.5,
            bottom - r_low,
            r_low,
            low_h,
            color,
        );
    } else if from < left_cap_end && to > left {
        let a = from.max(left);
        let b = to.min(left_cap_end);
        for index in 0..16 {
            let x0 = a + (b - a) * index as f32 / 16.0;
            let x1 = a + (b - a) * (index + 1) as f32 / 16.0;
            let x = (x0 + x1) * 0.5;
            let dx = x - left_cap_end;
            let half = (r_low * r_low - dx * dx).max(0.0).sqrt();
            p.rect(x, bottom - r_low, x1 - x0, half * 2.0, color);
        }
    }
    let a = from.max(left_cap_end);
    let b = to.min(ramp_start);
    if b > a {
        p.rect((a + b) * 0.5, bottom - low_h * 0.5, b - a, low_h, color);
    }
    let a = from.max(ramp_start);
    let b = to.min(ramp_end);
    if b > a {
        let ramp_w = (ramp_end - ramp_start).max(f32::EPSILON);
        for index in 0..16 {
            let x0 = a + (b - a) * index as f32 / 16.0;
            let x1 = a + (b - a) * (index + 1) as f32 / 16.0;
            let t = (((x0 + x1) * 0.5 - ramp_start) / ramp_w).clamp(0.0, 1.0);
            let h = low_h + (height - low_h) * t;
            p.rect((x0 + x1) * 0.5, bottom - h * 0.5, x1 - x0, h, color);
        }
    }
    let a = from.max(ramp_end);
    let b = to.min(right_cap_start);
    if b > a {
        p.rect((a + b) * 0.5, center_y, b - a, height, color);
    }
    if to >= right && from <= right_cap_start {
        p.glyph_sprite(
            [mid_u, disc[1], disc[2], disc[3]],
            right - r_high * 0.5,
            center_y,
            r_high,
            height,
            color,
        );
    } else if to > right_cap_start && to < right && from < right {
        let a = from.max(right_cap_start);
        let b = to.min(right);
        for index in 0..16 {
            let x0 = a + (b - a) * index as f32 / 16.0;
            let x1 = a + (b - a) * (index + 1) as f32 / 16.0;
            let x = (x0 + x1) * 0.5;
            let dx = x - right_cap_start;
            let half = (r_high * r_high - dx * dx).max(0.0).sqrt();
            p.rect(x, center_y, x1 - x0, half * 2.0, color);
        }
    }
}

/// One gauge bar: rounded dark track plus a left (or right) anchored fill with the same radius,
/// optionally drawn with the skin's gauge sprite cropped to the filled fraction.
#[allow(
    clippy::too_many_arguments,
    reason = "Gauge geometry, value and styling are independent."
)]
fn draw_gauge_cell(
    p: &mut Painter<'_>,
    skin: Option<&Skin>,
    role: &str,
    left: f32,
    center_y: f32,
    width: f32,
    height: f32,
    permille: i32,
    color: [f32; 4],
    reverse: bool,
    clear_mark: bool,
    dp: f32,
) {
    let fraction = (permille.clamp(0, 1000) as f32 / 1000.0).clamp(0.0, 1.0);
    let radius = height * 0.5;
    let sprite = skin.and_then(|skin| skin.bound_or_fallback(role));
    // 有皮肤切图时整条轨道与切图同绑皮肤图集，省掉一次纹理切换。
    if sprite.is_some() {
        p.rect_atlas(left + width * 0.5, center_y, width, height, GAUGE_TRACK);
    } else {
        p.round_rect(
            left + width * 0.5,
            center_y,
            width,
            height,
            radius,
            GAUGE_TRACK,
        );
    }
    let fill = width * fraction;
    if fill > 0.0 {
        let x = if reverse {
            left + width - fill * 0.5
        } else {
            left + fill * 0.5
        };
        match sprite {
            Some(bound) => {
                let mut uv = bound.uv();
                if reverse {
                    uv[0] = uv[2] - (uv[2] - uv[0]) * fraction;
                } else {
                    uv[2] = uv[0] + (uv[2] - uv[0]) * fraction;
                }
                p.sprite_uv(
                    uv,
                    bound.fallback,
                    bound.nearest == Some(true),
                    x,
                    center_y,
                    fill,
                    height,
                    [1.0; 4],
                );
            }
            None => p.round_rect(x, center_y, fill, height, radius, color),
        }
    }
    if clear_mark {
        let mark_x = left + width * 0.7;
        p.rect(mark_x, center_y, (1.5 * dp).max(1.0), height, GOLD_98);
    }
}

fn draw_reflec_gauge(
    p: &mut Painter<'_>,
    ctx: &mut Ctx<'_>,
    values: &HudValues,
    widget: &HudNativeWidget,
) {
    let rival = widget.widget == HudWidget::RivalJrGauge;
    if rival && !values.show_rival {
        return;
    }
    let red = !rival && widget.props.red.unwrap_or(true);
    let tint = if red { LOCAL_PINK } else { OPPONENT_BLUE };
    let charge = if rival {
        values.jr_rival
    } else {
        values.jr_local
    };
    let minimal = widget.style.is_minimal();
    let dp = p.dp();
    let [bw, bh] = p.bounds;
    let ink = 10.0 * CAP_RATIO * dp;
    let gap_label = 4.0 * dp;
    let mut bar_left = -bw * 0.5;
    if !minimal {
        p.text("JR", bar_left, 0.0, ink, tint, Align::Left, dp * 0.8);
        bar_left += p.run_width("JR", ink) + gap_label;
    }
    let bar_w = bw * 0.5 - bar_left;
    if bar_w <= 0.0 {
        return;
    }
    // Compose：Box(height 7dp)，5 格，格间距 2dp（上限为格宽一半）。
    let bar_h = (7.0 * dp).min(bh);
    let gap = (2.0 * dp).min(bar_w / 10.0);
    let cell_w = (bar_w - gap * 4.0) / 5.0;
    if cell_w <= 0.0 {
        return;
    }
    let role = if red {
        "jr_gauge_tubu_red"
    } else {
        "jr_gauge_tubu_blue"
    };
    for cell in 0..5 {
        let left = bar_left + (cell_w + gap) * cell as f32;
        let level = jr_permille(charge, cell);
        draw_gauge_cell(
            p,
            ctx.skin,
            role,
            left,
            0.0,
            cell_w,
            bar_h,
            level,
            if level == 1000 { GOLD_BRIGHT } else { tint },
            false,
            false,
            dp,
        );
    }
}

fn count_colors(vertical: bool) -> [[f32; 4]; 5] {
    // 横向计数用 DangerRed，竖排卡片用 0xFFFF6E7E（与 Compose 两套实现一致）。
    let miss = if vertical { MISS_PINK } else { DANGER_RED };
    [GOLD_BRIGHT, INK_LIGHT, INK_MUTED, KEEP_GREEN, miss]
}

fn draw_counts(
    p: &mut Painter<'_>,
    ctx: &mut Ctx<'_>,
    values: &HudValues,
    widget: &HudNativeWidget,
) {
    let vertical = widget.props.vertical.unwrap_or(false);
    let colors = count_colors(vertical);
    let [bw, bh] = p.bounds;
    if widget.style.is_arcade() {
        if let Some(skin) = ctx.skin {
            // 复用一次解析好的皮肤切图，避免每帧构造角色名。
            if let Some(sheet) = ctx.glyphs.counts(skin) {
                let cell_w = if vertical { bw } else { bw / 5.0 };
                let cell_h = if vertical { bh / 5.0 } else { bh };
                for index in 0..5 {
                    let left = if vertical {
                        -bw * 0.5
                    } else {
                        -bw * 0.5 + cell_w * index as f32
                    };
                    let cy = if vertical {
                        -bh * 0.5 + (index as f32 + 0.5) * cell_h
                    } else {
                        0.0
                    };
                    let h = (cell_h * 0.74).min(cell_w * 0.17).max(1.0);
                    let Some(label) = sheet.labels[index] else {
                        continue;
                    };
                    p.sprite(&label, left + cell_w * 0.28, cy, cell_w * 0.50, h, [1.0; 4]);
                    let mut value = values.counts[index].max(0) as u32;
                    let mut digits_count = 1;
                    let mut remaining = value;
                    while remaining >= 10 {
                        remaining /= 10;
                        digits_count += 1;
                    }
                    let advance = cell_w * 0.36 / digits_count.max(4) as f32;
                    let mut x = left + cell_w * 0.96 - advance * 0.5;
                    while let Some(sprite) = sheet.digits[(value % 10) as usize] {
                        p.sprite(&sprite, x, cy, advance, h, [1.0; 4]);
                        x -= advance;
                        value /= 10;
                        if value == 0 {
                            break;
                        }
                    }
                }
                return;
            }
        }
    }
    let dp = p.dp();
    if vertical {
        // LandscapeCountsCard：104dp 宽、内边距 10/7dp、行距 3dp、标签左数值右（11sp）。
        let pad_x = (10.0 * dp).min(bw * 0.12);
        let pad_y = (7.0 * dp).min(bh * 0.08);
        let gap = 3.0 * dp;
        let row_h = ((bh - pad_y * 2.0 - gap * 4.0) / 5.0).max(1.0);
        let ink = p
            .fit_ink("GREAT", 11.0 * CAP_RATIO * dp, bw * 0.5)
            .min(row_h * 0.8);
        for index in 0..5 {
            let cy = -bh * 0.5 + pad_y + row_h * 0.5 + (row_h + gap) * index as f32;
            p.text(
                COUNT_LABELS[index],
                -bw * 0.5 + pad_x,
                cy,
                ink,
                colors[index],
                Align::Left,
                dp * 0.8,
            );
            let mut text = HudText::new();
            text.push_u32(values.counts[index].max(0) as u32);
            p.text(
                text.as_str(),
                bw * 0.5 - pad_x,
                cy,
                ink,
                colors[index],
                Align::Right,
                dp * 0.8,
            );
        }
        return;
    }
    let cell_w = bw / 5.0;
    // Compose 在整行宽度 < 390dp 时把标签和数值拆成两行。
    let compact = bw / dp < 390.0;
    if compact {
        let label_ink = p.fit_ink("GREAT", 10.0 * CAP_RATIO * dp, cell_w * 0.92);
        let value_ink = 11.0 * CAP_RATIO * dp;
        let label_line = (10.0 + 2.0) * dp;
        let value_line = (11.0 + 2.0) * dp;
        let block = label_line + value_line;
        let fit = if block > bh && block > 0.0 {
            bh / block
        } else {
            1.0
        };
        let total = block * fit;
        for index in 0..5 {
            let cx = -bw * 0.5 + cell_w * (index as f32 + 0.5);
            p.text(
                COUNT_LABELS[index],
                cx,
                -total * 0.5 + label_line * fit * 0.5,
                label_ink * fit,
                colors[index],
                Align::Center,
                dp * 0.8,
            );
            let mut text = HudText::new();
            text.push_u32(values.counts[index].max(0) as u32);
            p.text(
                text.as_str(),
                cx,
                total * 0.5 - value_line * fit * 0.5,
                value_ink * fit,
                colors[index],
                Align::Center,
                dp * 0.8,
            );
        }
        return;
    }
    // 非紧凑：单行 "JUST 46"（11sp）。
    let mut widest = 0.0f32;
    for index in 0..5 {
        let mut text = HudText::new();
        text.push_str(COUNT_LABELS[index]);
        text.push_char(' ');
        text.push_u32(values.counts[index].max(0) as u32);
        widest = widest.max(p.run_width(text.as_str(), 1.0));
    }
    let ink = p
        .fit_ink("GREAT 000", 11.0 * CAP_RATIO * dp, cell_w * 0.94)
        .min(cell_w * 0.94 / widest.max(1.0));
    for index in 0..5 {
        let cx = -bw * 0.5 + cell_w * (index as f32 + 0.5);
        let mut text = HudText::new();
        text.push_str(COUNT_LABELS[index]);
        text.push_char(' ');
        text.push_u32(values.counts[index].max(0) as u32);
        p.text(
            text.as_str(),
            cx,
            0.0,
            ink,
            colors[index],
            Align::Center,
            dp * 0.8,
        );
    }
}

fn draw_accuracy(p: &mut Painter<'_>, values: &HudValues, widget: &HudNativeWidget) {
    let rank = values.rank;
    let label = RANK_LABELS
        .get(rank.clamp(0, 6) as usize)
        .copied()
        .unwrap_or("C");
    let rank_color = match rank {
        4..=6 => GOLD_BRIGHT,
        2 | 3 => LOCAL_PINK,
        _ => INK_LIGHT,
    };
    let show_rank = widget.props.show_rank.unwrap_or(true);
    let show_accuracy = widget.props.show_accuracy.unwrap_or(true);
    let show_bar = widget.props.show_bar.unwrap_or(true);
    let dp = p.dp();
    let [bw, bh] = p.bounds;
    let mut left = -bw * 0.5;
    if show_rank {
        // Compose：headlineSmall 30sp，最小宽 38dp。
        let ink = p.ink(30.0).min(bh * 0.9);
        let width = p.run_width(label, ink).max(38.0 * dp);
        p.text(label, left, 0.0, ink, rank_color, Align::Left, dp * 1.2);
        left += width + 6.0 * dp;
    }
    let column_w = bw * 0.5 - left;
    if column_w <= 0.0 {
        return;
    }
    let line_h = (10.0 + 2.0) * dp;
    let bar_h = (6.0 * dp).min(bh * 0.4);
    let gap = 3.0 * dp;
    let total =
        (if show_accuracy { line_h + gap } else { 0.0 }) + if show_bar { bar_h } else { 0.0 };
    let bp = values.achievement_bp as u32;
    let mut cursor = -total * 0.5;
    if show_accuracy {
        let ink = p.fit_ink("AR 00.00%", 10.0 * CAP_RATIO * dp, column_w * 0.96);
        let mut text = HudText::new();
        text.push_str("AR ");
        text.push_u32(bp / 100);
        text.push_char('.');
        text.push_padded(bp % 100, 2);
        text.push_char('%');
        p.text(
            text.as_str(),
            left + column_w * 0.5,
            cursor + line_h * 0.5,
            ink,
            GOLD_BRIGHT,
            Align::Center,
            dp * 0.8,
        );
        cursor += line_h + gap;
    }
    if show_bar {
        let cy = cursor + bar_h * 0.5;
        let radius = bar_h * 0.5;
        p.round_rect(
            left + column_w * 0.5,
            cy,
            column_w,
            bar_h,
            radius,
            BAR_TRACK,
        );
        let fill = column_w * (bp as f32 / 10_000.0).clamp(0.0, 1.0);
        if fill > 0.0 {
            p.gradient_pill(left, cy, fill, bar_h, LOCAL_PINK, GOLD_BRIGHT);
        }
        for mark in RANK_MARKS {
            let x = left + column_w * mark;
            p.rect(
                x,
                cy,
                (1.0 * dp).max(1.0),
                bar_h,
                [GOLD_98[0], GOLD_98[1], GOLD_98[2], 0.55],
            );
        }
    }
}

fn progress_fraction(time_ms: i32, duration_ms: i32) -> f32 {
    if duration_ms > 0 {
        (time_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn draw_progress(p: &mut Painter<'_>, values: &HudValues, widget: &HudNativeWidget) {
    let shape = widget.props.shape.as_deref().unwrap_or("bar");
    let dp = p.dp();
    let [bw, bh] = p.bounds;
    let fraction = progress_fraction(values.time_ms, values.duration_ms);
    match shape {
        "remaining" => {
            let seconds = (values.duration_ms - values.time_ms.max(0)).max(0) / 1000;
            let mut text = HudText::new();
            text.push_u32((seconds / 60) as u32);
            text.push_char(':');
            text.push_padded((seconds % 60) as u32, 2);
            let ink = p.fit_ink(text.as_str(), p.ink(10.0), bw * 0.94);
            p.text(
                text.as_str(),
                0.0,
                0.0,
                ink,
                INK_LIGHT,
                Align::Center,
                dp * 0.8,
            );
        }
        "ring" => {
            // Compose：半径内缩 2dp 的圆环描边，弧长按进度从 -90° 顺时针展开。
            let thickness = (2.0 * dp).max(1.0);
            let radius = (bw.min(bh) * 0.5 - thickness).max(thickness);
            let segments = 48;
            for index in 0..segments {
                let angle = -std::f32::consts::FRAC_PI_2
                    + index as f32 / segments as f32 * std::f32::consts::TAU;
                let (sin, cos) = angle.sin_cos();
                let lit = (index as f32 + 0.5) / segments as f32 <= fraction;
                let (color, width) = if lit {
                    (GOLD_BRIGHT, thickness)
                } else {
                    (GLASS_TRACK, thickness)
                };
                let seg = (radius * std::f32::consts::TAU / segments as f32 * 1.4).max(width);
                // 切向：局部 +x 指向圆弧切线方向。
                p.emit_spin(
                    radius * cos,
                    radius * sin,
                    seg * 0.5,
                    width * 0.5,
                    -cos,
                    -sin,
                    color,
                    64,
                    hud_font::TEXTURE_ID,
                );
            }
        }
        _ => {
            // Compose 的 drawRect 铺满整个盒高（默认布局 3dp 细条），无圆角。
            p.rect(0.0, 0.0, bw, bh, GLASS_TRACK);
            let fill = bw * fraction;
            if fill > 0.0 {
                p.rect(-bw * 0.5 + fill * 0.5, 0.0, fill, bh, GOLD_BRIGHT);
            }
        }
    }
}

fn error_fraction(error_x10: i32, range_ms: i32) -> f32 {
    let range = range_ms.clamp(10, 500) as f32;
    (0.5 + error_x10 as f32 / (20.0 * range)).clamp(0.0, 1.0)
}

fn deviation_color(delta: i32) -> [f32; 4] {
    if delta < -40 {
        OPPONENT_BLUE
    } else if delta > 40 {
        LOCAL_PINK
    } else {
        GOLD_BRIGHT
    }
}

fn draw_timing_bar(p: &mut Painter<'_>, values: &HudValues, widget: &HudNativeWidget) {
    let range_ms = widget.props.range_ms.unwrap_or(100);
    let show_ur = widget.props.show_ur.unwrap_or(true);
    let locale = Locale::parse(widget.props.locale.as_deref());
    let dp = p.dp();
    let [bw, bh] = p.bounds;
    let ink = 10.0 * CAP_RATIO * dp;
    let stroke = dp * 0.8;
    let gap = 4.0 * dp;
    let early = locale.early();
    let late = locale.late();
    let early_w = p.run_width(early, ink);
    let late_w = p.run_width(late, ink);
    let mut ur = HudText::new();
    ur.push_str("UR ");
    ur.push_tenths(values.ur_x10);
    let bar_left = -bw * 0.5 + early_w + gap;
    let bar_right = bw * 0.5 - late_w - gap;
    if bar_right <= bar_left {
        return;
    }
    let bar_h = (13.0 * dp).min(bh);
    let row_h = bar_h.max(ink);
    // 上排：早 + 条 + 晚；下排：UR 居中放在条下方。两排作为整体在组件盒内垂直居中。
    let (row_cy, ur_cy) = if show_ur {
        let line_gap = 4.0 * dp;
        let total = row_h + line_gap + ink;
        (-total * 0.5 + row_h * 0.5, total * 0.5 - ink * 0.5)
    } else {
        (0.0, 0.0)
    };
    p.text(
        early,
        -bw * 0.5,
        row_cy,
        ink,
        OPPONENT_BLUE,
        Align::Left,
        stroke,
    );
    let bar_w = bar_right - bar_left;
    p.round_rect(
        bar_left + bar_w * 0.5,
        row_cy,
        bar_w,
        bar_h,
        3.0 * dp,
        GAUGE_TRACK,
    );
    // 中线（1dp）。
    p.rect(
        bar_left + bar_w * 0.5,
        row_cy,
        (1.0 * dp).max(1.0),
        bar_h,
        INK_LIGHT,
    );
    let count = values.recent_count;
    for (index, error) in values.recent_x10.iter().enumerate().take(count) {
        let error = *error;
        let x = bar_left + bar_w * error_fraction(error, range_ms);
        let mut color = deviation_color(error);
        color[3] = 0.2 + 0.8 * (index as f32 + 1.0) / count as f32;
        p.rect(
            x,
            row_cy + bar_h * 0.125,
            (2.0 * dp).max(1.0),
            bar_h * 0.75,
            color,
        );
    }
    if values.samples > 0 {
        let size = (5.0 * dp).max(2.0);
        let x = bar_left + bar_w * error_fraction(values.mean_x10, range_ms);
        p.disc(x, row_cy - bar_h * 0.3, size, GOLD_98);
    }
    p.text(
        late,
        bar_right + gap,
        row_cy,
        ink,
        LOCAL_PINK,
        Align::Left,
        stroke,
    );
    if show_ur {
        p.text(
            ur.as_str(),
            0.0,
            ur_cy,
            ink,
            INK_LIGHT,
            Align::Center,
            stroke,
        );
    }
}

fn draw_timing_text(p: &mut Painter<'_>, values: &HudValues, widget: &HudNativeWidget) {
    if values.samples == 0 {
        return;
    }
    let locale = Locale::parse(widget.props.locale.as_deref());
    let parts = locale.timing_parts();
    let last = values.last_error_x10();
    let [bw, bh] = p.bounds;
    let dp = p.dp();
    let mut text = HudText::new();
    text.push_str(parts[0]);
    text.push_signed_tenths(last.unwrap_or(0));
    text.push_str(parts[1]);
    text.push_signed_tenths(values.mean_x10);
    text.push_str(parts[2]);
    text.push_u32(values.samples.max(0) as u32);
    // Compose 的 HudLabel 放在 Box 的左上角（默认 TopStart），11sp。
    let line = (11.0 + 2.0) * dp;
    let fit = if line > bh && line > 0.0 {
        bh / line
    } else {
        1.0
    };
    let ink = p.fit_ink(text.as_str(), 11.0 * CAP_RATIO * dp * fit, bw * 0.96);
    let cy = -bh * 0.5 + line * fit * 0.5;
    let color = deviation_color(last.unwrap_or(0));
    p.text(
        text.as_str(),
        -bw * 0.5,
        cy,
        ink,
        color,
        Align::Left,
        dp * 0.8,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::hud_under::{HudProps, HudStyle, HudUnderQuad};

    fn widget(kind: HudWidget, style: HudStyle) -> HudNativeWidget {
        HudNativeWidget {
            widget: kind,
            x: 0.1,
            y: 0.2,
            w: 0.5,
            h: 0.1,
            angle: 0.0,
            alpha: 1.0,
            style,
            props: HudProps::default(),
        }
    }

    fn values(pairs: &[(usize, i32)]) -> HudValues {
        let mut words = [0i32; 64];
        for (index, value) in pairs {
            words[*index] = *value;
        }
        HudValues::decode(words)
    }

    fn push(
        out: &mut Vec<Instance>,
        entries: &[HudUnderEntry],
        values: &HudValues,
        shake: Shake,
        skin: Option<&Skin>,
        glyphs: &mut HudGlyphCache,
    ) {
        push_resolved(
            out,
            entries,
            values,
            shake,
            1000.0,
            2000.0,
            ColorSpace::Linear,
            skin,
            glyphs,
        );
    }

    fn push_on(
        out: &mut Vec<Instance>,
        entries: &[HudUnderEntry],
        values: &HudValues,
        surface: [f32; 2],
        glyphs: &mut HudGlyphCache,
    ) {
        push_resolved(
            out,
            entries,
            values,
            Shake::default(),
            surface[0],
            surface[1],
            ColorSpace::Linear,
            None,
            glyphs,
        );
    }

    #[test]
    fn hud_text_quads_never_upscale_a_coarse_glyph_atlas() {
        // 可复现的清晰度约束：文本四边形在其绘制像素尺寸下，不得把图集字形放大超过 1.35 倍。
        // 旧实现把 5x7 点阵（墨高 14px）放大到 30-75px 屏幕上，比分超过 2 倍，字形发糊。
        let mut glyphs = HudGlyphCache::default();
        let sized = |kind: HudWidget, w: f32, h: f32| {
            let mut widget = widget(kind, HudStyle::Modern);
            widget.w = w;
            widget.h = h;
            widget
        };
        let mut counts = sized(HudWidget::JudgeCounts, 0.9, 0.08);
        counts.props.vertical = Some(false);
        let entries = [
            HudUnderEntry::Widget(sized(HudWidget::Score, 0.6, 0.12)),
            HudUnderEntry::Widget(sized(HudWidget::Combo, 0.6, 0.18)),
            HudUnderEntry::Widget(sized(HudWidget::AccuracyRank, 0.6, 0.12)),
            HudUnderEntry::Widget(sized(HudWidget::JustReflecGauge, 0.6, 0.06)),
            HudUnderEntry::Widget(counts),
        ];
        let values = values(&[
            (3, 123_456),
            (4, 57),
            (7, 9_870),
            (8, 4),
            (10, 350),
            (16, 12),
            (17, 45),
            (18, 6),
            (19, 0),
            (20, 1),
        ]);
        for surface in [[720.0f32, 1600.0], [1080.0, 2400.0]] {
            let mut out = Vec::new();
            push_on(&mut out, &entries, &values, surface, &mut glyphs);
            let [_, atlas_h] = hud_font::ATLAS_SIZE;
            let mut worst = 0.0f32;
            for instance in &out {
                if instance.animation_tick != hud_font::TEXTURE_ID as i32 || instance.flags != 1 {
                    continue;
                }
                let cell_px = (instance.uv_max[1] - instance.uv_min[1]) * atlas_h as f32;
                let quad_px = instance.half[1] * 2.0 * surface[1];
                worst = worst.max(quad_px / cell_px);
            }
            assert!(worst > 0.0, "文本必须产出实例");
            assert!(
                worst <= 1.35,
                "surface {surface:?}: 文本四边形把图集字形放大了 {worst:.2} 倍"
            );
        }
    }

    #[test]
    fn hud_values_decode_hud_frame_words_with_compose_clamps() {
        let values = values(&[
            (3, 123_456),
            (4, 42),
            (7, 20_000),
            (9, 4_000),
            (10, 900),
            (12, 500),
            (13, 0),
            (16, 7),
            (21, 0b111111),
            (29, 99),
        ]);
        assert_eq!(values.score, 123_456);
        assert_eq!(values.combo, 42);
        assert_eq!(values.achievement_bp, 10_000, "达成率钳制到 100%");
        assert_eq!(values.clear, 1_000, "通关量表钳制到 100%");
        assert_eq!(values.jr_local, 500, "JR 充能钳制到 500");
        assert_eq!(values.life_max_local, 1, "生命上限为 0 时回退到 1");
        assert_eq!(values.counts[0], 7);
        assert!(values.hard && values.normal_clear && values.unbroken_local);
        assert!(values.unbroken_rival && values.show_rival && values.danger);
        assert_eq!(values.recent_count, 16, "最近偏差最多 16 条");
    }

    #[test]
    fn hud_text_builds_numbers_without_allocation() {
        let mut text = HudText::new();
        text.push_padded(1234, 7);
        assert_eq!(text.as_str(), "0001234");
        let mut zero = HudText::new();
        zero.push_u32(0);
        assert_eq!(zero.as_str(), "0");
        let mut positive = HudText::new();
        positive.push_signed_tenths(125);
        assert_eq!(positive.as_str(), "+12.5");
        let mut negative = HudText::new();
        negative.push_signed_tenths(-40);
        assert_eq!(negative.as_str(), "-4.0");
        let mut zero_tenths = HudText::new();
        zero_tenths.push_signed_tenths(0);
        assert_eq!(zero_tenths.as_str(), "0.0");
        let mut tenths = HudText::new();
        tenths.push_tenths(123);
        assert_eq!(tenths.as_str(), "12.3");
        // 中文标签按 UTF-8 整段追加，不丢字。
        let mut cjk = HudText::new();
        cjk.push_str("偏差 ");
        cjk.push_signed_tenths(125);
        assert_eq!(cjk.as_str(), "偏差 +12.5");
    }

    #[test]
    fn native_widget_instances_use_screen_ortho_inside_the_layout_rect() {
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        let entries = [HudUnderEntry::Widget(widget(
            HudWidget::Score,
            HudStyle::Modern,
        ))];
        push(
            &mut out,
            &entries,
            &values(&[(3, 1234)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert!(!out.is_empty(), "分数标签与数字都会产出实例");
        for instance in &out {
            assert_eq!(instance.proj_mode, PROJ_SCREEN_ORTHO);
            assert_eq!(instance.animation_id, 0);
            assert!(instance.center[0] > 0.05 && instance.center[0] < 0.65);
            assert!(instance.center[1] > 0.15 && instance.center[1] < 0.35);
            assert_eq!(instance.animation_tick, hud_font::TEXTURE_ID as i32);
        }
    }

    #[test]
    fn rotation_and_alpha_apply_to_every_child_quad() {
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        let mut entry = widget(HudWidget::SongProgress, HudStyle::Modern);
        entry.angle = 90.0;
        entry.alpha = 0.5;
        let entries = [HudUnderEntry::Widget(entry)];
        push(
            &mut out,
            &entries,
            &values(&[(23, 50), (24, 100)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert_eq!(out.len(), 2, "轨道与填充");
        for instance in &out {
            assert!((instance.rotation_sin - 1.0).abs() < 1e-6);
            assert!(instance.rotation_cos.abs() < 1e-6);
        }
        // 半透明alpha与各图元自身 alpha 相乘：轨道 0.6*0.5，填充 1.0*0.5。
        assert!((out[0].color[3] - 0.3).abs() < 1e-6);
        assert!((out[1].color[3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn shake_offsets_bars_and_snapshot_quads_together() {
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        // HudFrame words[47] = 1000 → 1 逻辑像素；surface 1000x2000 → unit = min(1.3, 1.47)。
        let mut raw = [0i32; 64];
        raw[47] = 1000;
        let shake = Shake::decode(Some(&raw), 1000.0, 2000.0);
        let expected = 1.0 * (1000.0f32 / 768.0).min(2000.0 / 1360.0) / 1000.0;
        assert!((shake.hud - expected).abs() < 1e-7);
        assert_eq!(shake.bar, 0.0);
        let entries = [
            HudUnderEntry::Texture(HudUnderQuad {
                id: 3,
                x: 0.1,
                y: 0.2,
                w: 0.2,
                h: 0.1,
                angle: 0.0,
                alpha: 1.0,
            }),
            HudUnderEntry::Widget(widget(HudWidget::SongProgress, HudStyle::Modern)),
        ];
        push(
            &mut out,
            &entries,
            &values(&[(23, 50), (24, 100)]),
            shake,
            None,
            &mut glyphs,
        );
        let texture = out[0];
        assert_eq!(texture.animation_tick, 3, "快照四边形仍绑定自己的纹理");
        assert!((texture.center[0] - (0.2 + expected)).abs() < 1e-6);
        let track = out[1];
        assert!(
            (track.center[0] - (0.35 + expected)).abs() < 1e-6,
            "原生组件跟随同一震屏位移"
        );
    }

    #[test]
    fn rival_widgets_stay_hidden_until_the_opponent_side_is_visible() {
        let mut glyphs = HudGlyphCache::default();
        let entries = [
            HudUnderEntry::Widget(widget(HudWidget::RivalScore, HudStyle::Modern)),
            HudUnderEntry::Widget(widget(HudWidget::RivalCombo, HudStyle::Modern)),
            HudUnderEntry::Widget(widget(HudWidget::RivalJrGauge, HudStyle::Modern)),
        ];
        let mut out = Vec::new();
        push(
            &mut out,
            &entries,
            &values(&[(5, 1234), (6, 9), (11, 300)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert!(out.is_empty(), "未显示对手半场时不产出任何对手 HUD 实例");

        let mut out = Vec::new();
        push(
            &mut out,
            &entries,
            &values(&[(21, 16), (5, 1234), (6, 9), (11, 300)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert!(!out.is_empty());
    }

    #[test]
    fn gauges_counts_accuracy_and_timing_emit_without_a_skin_atlas() {
        let mut glyphs = HudGlyphCache::default();
        let values = values(&[
            (9, 500),
            (10, 250),
            (16, 10),
            (17, 20),
            (18, 30),
            (19, 40),
            (20, 50),
            (7, 9500),
            (8, 4),
            (12, 800),
            (13, 1000),
            (26, 12),
            (27, 25),
            (28, 74),
            (29, 3),
            (30, -120),
            (31, 40),
            (32, 200),
        ]);
        let entries = [
            HudUnderEntry::Widget(widget(HudWidget::ClearLifeGauge, HudStyle::Modern)),
            HudUnderEntry::Widget(widget(HudWidget::JustReflecGauge, HudStyle::Modern)),
            HudUnderEntry::Widget(widget(HudWidget::JudgeCounts, HudStyle::Modern)),
            HudUnderEntry::Widget(widget(HudWidget::AccuracyRank, HudStyle::Modern)),
            HudUnderEntry::Widget(widget(HudWidget::TimingErrorBar, HudStyle::Modern)),
            HudUnderEntry::Widget(widget(HudWidget::TimingText, HudStyle::Modern)),
        ];
        let mut out = Vec::new();
        push(
            &mut out,
            &entries,
            &values,
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert!(out.len() > 20, "每个组件都贡献实例");
        for instance in &out {
            let id = instance.animation_tick;
            assert!(
                id == ATLAS_ID as i32 || id == hud_font::TEXTURE_ID as i32,
                "只允许默认图集或内置字体绑定"
            );
        }
    }

    #[test]
    fn arcade_style_uses_skin_glyph_roles_instead_of_the_builtin_font() {
        let skin = Skin::builtin();
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        let entries = [HudUnderEntry::Widget(widget(
            HudWidget::Score,
            HudStyle::Arcade,
        ))];
        push(
            &mut out,
            &entries,
            &values(&[(3, 123_456)]),
            Shake::default(),
            Some(&skin),
            &mut glyphs,
        );
        assert_eq!(out.len(), 7, "标签 1 张 + 6 位数字");
        assert!(
            out.iter()
                .all(|instance| instance.animation_tick == ATLAS_ID as i32),
            "内置图集只有 hud_digits/hud_labels，因此全部走皮肤图集"
        );
        assert!(out.iter().all(|instance| instance.flags == 1));
    }

    #[test]
    fn arcade_counts_use_the_cached_role_table() {
        let skin = Skin::builtin();
        let mut glyphs = HudGlyphCache::default();
        let entries = [HudUnderEntry::Widget(widget(
            HudWidget::JudgeCounts,
            HudStyle::Arcade,
        ))];
        let mut out = Vec::new();
        push(
            &mut out,
            &entries,
            &values(&[(16, 1), (17, 2), (18, 3), (19, 4), (20, 5)]),
            Shake::default(),
            Some(&skin),
            &mut glyphs,
        );
        assert!(glyphs.count_sheet.built, "角色表已缓存");
        assert!(!out.is_empty());
        // 内置图集没有 cl_gauge_judge_* 角色，回退到内置字体。
        assert!(out
            .iter()
            .all(|instance| instance.animation_tick == hud_font::TEXTURE_ID as i32));
    }

    #[test]
    fn glyph_cache_only_rebuilds_after_invalidation() {
        let skin = Skin::builtin();
        let mut cache = HudGlyphCache::default();
        // 缓存槽位索引 = combo(1) | rival(2) | red(4) | gold(8)。
        let index = 1 | 4;
        assert!(cache.number(&skin, true, false, true, false).is_some());
        assert!(cache.slots[index].built);
        cache.invalidate();
        assert!(!cache.slots[index].built);
        assert!(cache.slots[index].set.is_none());
        assert!(!cache.count_sheet.built);
    }

    #[test]
    fn progress_and_timing_helpers_match_the_compose_formulas() {
        assert_eq!(progress_fraction(0, 0), 0.0);
        assert_eq!(progress_fraction(500, 1000), 0.5);
        assert_eq!(progress_fraction(2000, 1000), 1.0);
        assert!((error_fraction(0, 100) - 0.5).abs() < 1e-6);
        assert!((error_fraction(-1000, 100) - 0.0).abs() < 1e-6);
        assert!((error_fraction(1000, 100) - 1.0).abs() < 1e-6);
        assert_eq!(jr_permille(150, 1), 500);
        assert_eq!(jr_permille(900, 4), 1000);
        assert_eq!(life_permille(500, 0), 0);
        assert_eq!(life_permille(500, 1000), 500);
    }

    // ---- 圆角 / 颜色 / 旋转 / 脉冲 / 本地化 回归 ----

    /// 判定一个实例是否使用了内置图集的圆盘（圆角/圆形）。
    fn is_disc(instance: &Instance) -> bool {
        instance.animation_tick == hud_font::TEXTURE_ID as i32
            && instance.flags == 1
            && (instance.uv_max[0] > 0.0 || instance.uv_max[1] > 0.0)
            && instance.uv_min[1] >= hud_font::disc_uv()[1] - 1e-6
    }

    #[test]
    fn gauges_and_bars_restore_rounded_ends() {
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        let entries = [HudUnderEntry::Widget(widget(
            HudWidget::JustReflecGauge,
            HudStyle::Modern,
        ))];
        push(
            &mut out,
            &entries,
            &values(&[(10, 450)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        let corners = out.iter().filter(|instance| is_disc(instance)).count();
        assert!(
            corners >= 5 * 4,
            "JR 五格每格至少四个圆角，实际 {corners} 个圆角实例"
        );
        // 满格用金色，未满用粉色（与 Compose 的 `level == 1000 → GoldBright` 一致）。
        let gold = out
            .iter()
            .filter(|i| is_disc(i) && i.color[0] > i.color[2] + 0.2)
            .count();
        let pink = out
            .iter()
            .filter(|i| is_disc(i) && i.color[0] > 0.9 && i.color[2] > 0.6)
            .count();
        assert!(gold > 0, "第 5 格满格应为金色");
        assert!(pink > 0, "未满格应为粉色调");
    }

    #[test]
    fn clear_gauge_keeps_a_rounded_stepped_background() {
        let mut glyphs = HudGlyphCache::default();
        let mut entry = widget(HudWidget::ClearLifeGauge, HudStyle::Modern);
        entry.w = 0.5;
        entry.h = 0.05;
        let mut out = Vec::new();
        push(
            &mut out,
            &[HudUnderEntry::Widget(entry)],
            &values(&[(9, 1000)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        let solid: Vec<&Instance> = out
            .iter()
            .filter(|instance| {
                instance.flags == 64 && instance.animation_tick == hud_font::TEXTURE_ID as i32
            })
            .collect();
        let tallest = solid.iter().map(|i| i.half[1]).fold(0.0f32, f32::max);
        assert!(tallest > 0.0, "应产出条带矩形");
        assert!(out.iter().any(is_disc), "阶梯背景两端应使用圆角圆盘");
        let has_height = |factor: f32| {
            solid
                .iter()
                .any(|i| (i.half[1] / tallest - factor).abs() < 0.02)
        };
        assert!(has_height(1.0), "70..100% 高段为满高");
        assert!(has_height(0.6), "0..70% 矮段为条高的 60%");
    }

    #[test]
    fn timing_bar_places_ur_below_the_bar_centered() {
        let mut glyphs = HudGlyphCache::default();
        let mut entry = widget(HudWidget::TimingErrorBar, HudStyle::Modern);
        entry.props.locale = Some("zh-CN".to_owned());
        let mut out = Vec::new();
        push(
            &mut out,
            &[HudUnderEntry::Widget(entry)],
            &values(&[(28, 12)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        let center_x = 0.1 + 0.5 * 0.5;
        let track = out
            .iter()
            .find(|instance| {
                instance.flags == 64
                    && instance.animation_tick == hud_font::TEXTURE_ID as i32
                    && instance.half[0] > 0.1
            })
            .expect("误差条轨道");
        let bar_cy = track.center[1];
        let below: Vec<&Instance> = out
            .iter()
            .filter(|instance| instance.flags == 1 && instance.center[1] > bar_cy + track.half[1])
            .collect();
        assert!(!below.is_empty(), "UR 文字应位于误差条下方");
        let min_x = below.iter().map(|i| i.center[0]).fold(f32::MAX, f32::min);
        let max_x = below.iter().map(|i| i.center[0]).fold(f32::MIN, f32::max);
        assert!(
            ((min_x + max_x) * 0.5 - center_x).abs() < 0.01,
            "UR 应在组件水平中心"
        );
        assert!(
            out.iter().any(|instance| {
                instance.flags == 1 && (instance.center[1] - bar_cy).abs() < track.half[1]
            }),
            "早/晚标签仍与误差条同行"
        );
    }

    #[test]
    fn vertical_clear_gauge_rotates_content_but_horizontal_does_not() {
        let mut glyphs = HudGlyphCache::default();
        let mut horizontal = widget(HudWidget::ClearLifeGauge, HudStyle::Modern);
        horizontal.x = 0.1;
        horizontal.y = 0.2;
        horizontal.w = 0.5;
        horizontal.h = 0.05;
        let mut out = Vec::new();
        push(
            &mut out,
            &[HudUnderEntry::Widget(horizontal)],
            &values(&[(9, 500)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert!(
            out.iter().all(|i| i.rotation_sin.abs() < 1e-6),
            "横长槽不应旋转"
        );
        let width_span = |out: &Vec<Instance>| {
            let min = out.iter().map(|i| i.center[0]).fold(f32::MAX, f32::min);
            let max = out.iter().map(|i| i.center[0]).fold(f32::MIN, f32::max);
            max - min
        };
        let wide_span = width_span(&out);

        let mut vertical = widget(HudWidget::ClearLifeGauge, HudStyle::Modern);
        vertical.x = 0.4;
        vertical.y = 0.1;
        vertical.w = 0.1;
        vertical.h = 0.5;
        let mut out = Vec::new();
        push(
            &mut out,
            &[HudUnderEntry::Widget(vertical)],
            &values(&[(9, 500)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert!(!out.is_empty());
        // 竖长槽内容旋转 -90°（本实现约定下 sin=1、cos=0），且内容沿屏幕竖直方向展开。
        assert!(
            out.iter().all(|i| (i.rotation_sin - 1.0).abs() < 1e-6),
            "竖长槽必须整体旋转 90°"
        );
        // 内容盒的宽轴（0.5 屏高）变成屏幕竖直方向：条带的最长边必须落在 y 轴上。
        let tallest = out.iter().map(|i| i.half[1]).fold(0.0f32, f32::max);
        let widest_horizontal = out.iter().map(|i| i.half[0]).fold(0.0f32, f32::max);
        assert!(
            tallest > widest_horizontal * 2.0,
            "竖长槽的长边应沿屏幕竖直方向：{tallest} vs {widest_horizontal}"
        );
        // 横长槽的相反检查（同一盒，只是宽高互换）。
        assert!(wide_span > 0.0 && !out.is_empty(), "横长槽内容宽度为正");
    }

    #[test]
    fn combo_pulse_decays_from_peak_within_160_ms() {
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        let entries = [HudUnderEntry::Widget(widget(
            HudWidget::Combo,
            HudStyle::Modern,
        ))];
        let width_at =
            |glyphs: &mut HudGlyphCache, out: &mut Vec<Instance>, combo: i32, time: i32| {
                out.clear();
                push(
                    out,
                    &entries,
                    &values(&[(4, combo), (23, time)]),
                    Shake::default(),
                    None,
                    glyphs,
                );
                out.iter().map(|i| i.half[0]).fold(0.0f32, f32::max)
            };
        let peak = width_at(&mut glyphs, &mut out, 42, 1_000);
        let mid = width_at(&mut glyphs, &mut out, 42, 1_080);
        let settled = width_at(&mut glyphs, &mut out, 42, 1_200);
        assert!(
            peak > mid && mid > settled,
            "命中脉冲必须在 160ms 内回落：{peak} > {mid} > {settled}"
        );
        assert!((peak / settled - 1.12).abs() < 0.01, "峰值缩放为 1.12");
        // 数值变化会重新触发脉冲。
        let again = width_at(&mut glyphs, &mut out, 43, 1_260);
        assert!((again / settled - 1.12).abs() < 0.02);
    }

    #[test]
    fn localized_labels_follow_the_locale_prop() {
        let mut glyphs = HudGlyphCache::default();
        let count_quads = |glyphs: &mut HudGlyphCache, locale: &str| {
            let mut entry = widget(HudWidget::TimingErrorBar, HudStyle::Modern);
            entry.props.locale = Some(locale.to_owned());
            let mut out = Vec::new();
            push(
                &mut out,
                &[HudUnderEntry::Widget(entry)],
                &values(&[(26, 4), (28, 12)]),
                Shake::default(),
                None,
                glyphs,
            );
            out.len()
        };
        let zh = count_quads(&mut glyphs, "zh");
        let en = count_quads(&mut glyphs, "en");
        let ja = count_quads(&mut glyphs, "ja");
        assert!(zh > 0 && en > 0 && ja > 0, "三种语言都应产出实例");
        // 中文/日文标签比 EARLY/LATE 少字，四向描边后实例数不同，但绝不为空。
        assert_ne!(zh, en, "中文标签不能退化成 ENGLISH 文案");
        assert_eq!(Locale::parse(Some("zh-CN")), Locale::Zh);
        assert_eq!(Locale::parse(Some("ja")), Locale::Ja);
        assert_eq!(Locale::parse(None), Locale::En);
        assert_eq!(Locale::Zh.early(), "早");
        assert_eq!(Locale::Zh.late(), "晚");
        assert_eq!(Locale::Zh.rival(), "对手");
    }

    #[test]
    fn every_localized_hud_label_is_in_the_glyph_atlas() {
        // 表外字符只会推进笔位、不出图（`blank`），新增文案却漏进图集时 HUD 会整字消失。
        // 这里把 widget 可能写出的全部固定文案（三语）都过一遍图集查表。
        let mut samples: Vec<String> = Vec::new();
        for locale in [Locale::Zh, Locale::En, Locale::Ja] {
            samples.push(locale.early().to_owned());
            samples.push(locale.late().to_owned());
            samples.push(locale.rival().to_owned());
            for part in locale.timing_parts() {
                samples.push(part.to_owned());
            }
        }
        for label in COUNT_LABELS {
            samples.push(label.to_owned());
        }
        for label in RANK_LABELS {
            samples.push(label.to_owned());
        }
        for fixed in [
            "CLEAR",
            "LIFE",
            "COMBO",
            "SCORE",
            "AR 00.00%",
            "JR",
            "UR 12.3",
            "0123456789",
            "+-.:/=·",
        ] {
            samples.push(fixed.to_owned());
        }
        for sample in samples {
            for ch in sample.chars() {
                if ch == ' ' {
                    assert!(hud_font::glyph(ch, 24.0).blank, "空格只前进不出图");
                    continue;
                }
                assert!(
                    !hud_font::glyph(ch, 24.0).blank,
                    "文案 {sample:?} 的字符 {ch:?} 不在内置字形图集里"
                );
            }
        }
    }

    #[test]
    fn timing_text_format_matches_the_localized_strings() {
        let mut glyphs = HudGlyphCache::default();
        let mut entry = widget(HudWidget::TimingText, HudStyle::Modern);
        entry.props.locale = Some("zh".to_owned());
        let mut out = Vec::new();
        push(
            &mut out,
            &[HudUnderEntry::Widget(entry)],
            &values(&[(26, 47), (27, -30), (29, 1), (30, -45)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        // 文案含"偏差/平均/n="等汉字，实例数远多于纯 ASCII 版本。
        let cjk_quads = out.len();
        let mut entry = widget(HudWidget::TimingText, HudStyle::Modern);
        entry.props.locale = Some("en".to_owned());
        let mut ascii = Vec::new();
        push(
            &mut ascii,
            &[HudUnderEntry::Widget(entry)],
            &values(&[(26, 47), (27, -30), (29, 1), (30, -45)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert!(cjk_quads > 0 && !ascii.is_empty());
        assert!(cjk_quads > ascii.len() / 2);
    }

    #[test]
    fn text_runs_carry_a_dark_outline_for_readability() {
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        let entries = [HudUnderEntry::Widget(widget(
            HudWidget::Score,
            HudStyle::Modern,
        ))];
        push(
            &mut out,
            &entries,
            &values(&[(3, 1234)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        let dark = out
            .iter()
            .filter(|i| i.animation_tick == hud_font::TEXTURE_ID as i32 && i.color[0] < 0.2)
            .count();
        let bright = out
            .iter()
            .filter(|i| i.animation_tick == hud_font::TEXTURE_ID as i32 && i.color[0] > 0.5)
            .count();
        assert!(
            dark >= bright * 8,
            "每个字形八点描边：{dark} 深色 vs {bright} 亮色"
        );
    }

    #[test]
    fn judge_counts_switch_layout_and_miss_color_by_orientation() {
        let mut glyphs = HudGlyphCache::default();
        let mut vertical = widget(HudWidget::JudgeCounts, HudStyle::Modern);
        vertical.props.vertical = Some(true);
        let mut vertical_out = Vec::new();
        push(
            &mut vertical_out,
            &[HudUnderEntry::Widget(vertical)],
            &values(&[(16, 1), (17, 2), (18, 3), (19, 4), (20, 5)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        let mut horizontal = widget(HudWidget::JudgeCounts, HudStyle::Modern);
        horizontal.props.vertical = Some(false);
        let mut horizontal_out = Vec::new();
        push(
            &mut horizontal_out,
            &[HudUnderEntry::Widget(horizontal)],
            &values(&[(16, 1), (17, 2), (18, 3), (19, 4), (20, 5)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        // MISS 的配色随排版切换：竖排卡片 0xFFFF6E7E，横排计数 DangerRed。
        let has_color = |out: &Vec<Instance>, want: [f32; 4]| {
            out.iter()
                .any(|i| (i.color[0] - want[0]).abs() < 1e-3 && (i.color[1] - want[1]).abs() < 1e-3)
        };
        assert!(
            has_color(&vertical_out, MISS_PINK),
            "竖排卡片 MISS 使用 0xFFFF6E7E"
        );
        assert!(!has_color(&vertical_out, DANGER_RED));
        assert!(
            has_color(&horizontal_out, DANGER_RED),
            "横排计数 MISS 使用 DangerRed"
        );
        assert!(!has_color(&horizontal_out, MISS_PINK));
        // 竖排是五行列表：实例在 y 上分散；横排紧凑两行：只有上下两层的字形。
        let levels = |out: &Vec<Instance>| {
            let mut ys: Vec<i64> = out.iter().map(|i| (i.center[1] * 1000.0) as i64).collect();
            ys.sort_unstable();
            ys.dedup();
            ys.len()
        };
        assert!(
            levels(&vertical_out) > levels(&horizontal_out),
            "竖排五行应比横排两层更分散：{} vs {}",
            levels(&vertical_out),
            levels(&horizontal_out)
        );
    }

    #[test]
    fn accuracy_bar_fills_with_a_gradient_pill_and_rank_marks() {
        let mut glyphs = HudGlyphCache::default();
        let mut out = Vec::new();
        let entries = [HudUnderEntry::Widget(widget(
            HudWidget::AccuracyRank,
            HudStyle::Modern,
        ))];
        push(
            &mut out,
            &entries,
            &values(&[(7, 9_500), (8, 5)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        let pink = out
            .iter()
            .filter(|i| (i.color[0] - LOCAL_PINK[0]).abs() < 0.02 && i.color[2] > 0.6)
            .count();
        let gold = out
            .iter()
            .filter(|i| (i.color[0] - GOLD_BRIGHT[0]).abs() < 0.06 && i.color[2] > 0.5)
            .count();
        assert!(pink > 0, "渐变条左端从粉色起");
        assert!(gold > 0, "渐变条右端过渡到金色");
        assert!(
            out.iter().filter(|i| is_disc(i)).count() >= 4,
            "两端必须有圆角"
        );
    }

    #[test]
    fn song_progress_bar_fills_the_whole_box_height() {
        let mut glyphs = HudGlyphCache::default();
        let mut entry = widget(HudWidget::SongProgress, HudStyle::Modern);
        entry.h = 0.02;
        let mut out = Vec::new();
        push(
            &mut out,
            &[HudUnderEntry::Widget(entry)],
            &values(&[(23, 250), (24, 1000)]),
            Shake::default(),
            None,
            &mut glyphs,
        );
        assert_eq!(out.len(), 2);
        // 轨道铺满盒高：盒高 0.02 * 2000 = 40px，半高 20px → 归一化 20 / 2000 = 0.01。
        assert!((out[0].half[1] - 0.01).abs() < 1e-6);
        assert!(
            (out[1].half[0] / out[0].half[0] - 0.25).abs() < 1e-5,
            "填充比例 25%"
        );
    }
}
