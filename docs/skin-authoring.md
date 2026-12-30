# 皮肤作者指南：槽位、参数、布局与配方

本文是 [皮肤包与布局格式](skin-format.md) 的实践篇：按“想改什么 → 用哪个槽位、角色、参数、布局字段”组织。
格式的权威定义、校验规则与宿主差异以 [skin-format.md](skin-format.md) 为准；本文每个字段都注明或对应
`crates/rbskin`、`crates/rbrender` 与 `player/` 里的一处实际读取点。文末列出本次修订对照旧文档更正的
不一致项。

## 1. 工作流

1. 建目录 `<包 ID>/`，写 `skin.json`（`schema_version: 2`），只声明你要改的组件；未声明的角色自动回退内置。
2. 在 Android 选曲页 → 设置 → 皮肤工坊 → 包管理 → 导入该目录打成的 ZIP；或在网页预览器“导入”。
3. 导入校验失败时查看报错/`warnings`（见 [skin-format.md](skin-format.md) 的「校验、诊断与资源边界」）；也可在仓库根用
   `cargo run -p rbtools -- skin inspect <目录>` / `skin validate <目录>` 先在桌面端校验。
4. 在混搭页选组件、参数，布局页逐屏调整；保存预设后按需导出 `.rbpreset.zip`（可只导出引用，也可附带依赖包）。
5. 发布前跑 `rbtools skin validate`，并确认 `skin.json` 未引用本机绝对路径或内置保留 ID。

## 2. 28 个槽位与可用贴图角色

### 2.1 三条解析规则

- **槽位是选择与参数作用域，不是绘制开关。** `resolve_json` 把选中组件里的 `sprites` 按角色名写入一张全局
  `sprites` 表，渲染器只按角色名（`HotRole` / `Role`）查表。把 `tap_local` 放进 `note.hold` 组件在解析层面
  不会报错，渲染器也仍会把它当 `tap_local` 用；但混搭页与预设作用域按组件声明的 `slot` 归类，组件参数
  （`scale`、`dpi_override`、`body_width_scale` 等）也绑定在声明槽位的组件上。请按语义槽位放置角色。
- **重复的活跃角色是致命错误。** 两个被选中的槽位若都提供同一个角色键，`resolve_json` 直接报
  `duplicate active role <角色>`，不会生成方案。
- **逐角色回退。** 导入皮肤缺少某角色时，先看同名 `roles`/`sprites`，再按 `HotRole` 的旧名回退表（见 §2.2），
  最后回退到仓库内置图集；部分槽位没有可用角色时退回程序化几何或系统文字。
- **`effect.engine` 决定该槽位走哪条绘制路径。** `spritesheet` 自动把键注册为
  `<slot 点换下划线>`（如 `fx.hit` → `fx_hit`，带 `per_side` 时为 `fx_hit_local` / `fx_hit_opponent`）；
  `afp` 与 `animations` 走动态归档（见 [anim-format.md](anim-format.md)）；`none` 关闭；`builtin` 固定用内置。
  `effect` 为 `spritesheet`/`afp`/`none`/`builtin` 的槽位，或 `backdrop.engine` 为 `layered_image`/`builtin`
  的 `stage.backdrop`，不会再注册该槽位的 AFP 动画角色（`crates/rbrender/src/renderer/style.rs` `Studio::new`）。

### 2.2 v1 角色名与颜色、上下半场

- 现行角色名以 `*_local` / `*_opponent` 成对出现（如 `tap_local`、`judge_line_opponent`）。**`local` 指谱面红侧，
  `opponent` 指谱面蓝侧**（`notes.rs`：`side_index = usize::from(!note.red)`；`HotRole` 旧名表也一一对应
  `tap_local → obj_normal_red`、`tap_opponent → obj_normal_blue`）。它不等于屏幕上下半场，也不由 play request
  的 `player_side` 决定本地打哪一侧；双侧同色时两边都可能用同一组红/蓝角色。
- 旧（v1）图集里的历史角色名不是 `*_local` / `*_opponent`，而是 `obj_normal_red`、`obj_normal_blue`、
  `long_head_red`、`line_normal_red` 等。渲染器在 `define_hot_roles!`（`crates/rbrender/src/renderer/skin.rs`）
  的 `fallback` 表中给出“现行名 → 旧名”映射；Android 另有一份同名兜底表 `PLAYFIELD_FALLBACKS`
  （`player/.../PlayfieldSkinAtlas.kt`）。旧图集可直接提供这些旧名，导入包提供现行名时优先现行名。
- v1 `atlas.json` 中 `roles` 是“角色名 → `sprites` 里的贴图名”。`roles` 未列出的 `sprites` 以贴图自身名字
  作为角色名；`roles` 项指向不存在的 sprite 在适配阶段报错。v1 文件按文件名/前缀自动划进槽位，规则见
  [skin-format.md](skin-format.md) 的「旧格式兼容」。
- **`effect.per_side` 的 `local` / `opponent` 是屏幕上下半场**：渲染器调用 `spritesheet_fx::draw(..., upper)`
  时用 `upper` 选 `opponent`（上半场）或 `local`（下半场）。这适用于 `fx.hit`、`fx.slide_hit`、`fx.keep`、
  `fx.miss_damage`、`fx.judgement_caption`；**例外**是 `fx.reflec_flight`，它按
  `flight.red == upper_red`（反射物的颜色是否与上半场同色）选 sheet，不是固定按上下半场。
- `fx.hit` 的 `params.opponent_ref` 可以把本地组件的 `local` 与另一个组件的 `opponent` 合成一个组件：
  `fx_hit_local` 的贴图来源是本包，`fx_hit_opponent` 的来源是对方包（`resolve.rs` `Plan::add`）。
- `tint_local` / `tint_opponent` 是 `note.tap` / `note.top` / `note.vo` 的着色参数，只在谱面对象自身没有
  `tint` 时生效（`notes.rs`）。

### 2.3 逐槽位可用角色速查

“主要角色”是渲染器实际读取名字的常用集合；**权威全集**以 `crates/rbrender/src/renderer/skin.rs` 的
`HotRole` 名单、`crates/rbrender/src/animation.rs` 的 `Role` 名单（及 `Role::slot()` 映射）、
`assets/skin/atlas.json` 的 `roles` / `sprites` 与 `PLAYFIELD_FALLBACKS` 为准。角色键本身只要求通过
`check_id`（1–128 字节，ASCII 字母数字与 `- _ .` 空格），不在白名单里的键会被校验接受但不会被渲染器读取。

| 槽位 | 主要 `sprites` 角色 | `animations` 角色（`Role`） | 常用 `params` / `effect` |
|---|---|---|---|
| `note.tap` | `tap_local`、`tap_opponent`、`slide_local`、`slide_opponent`、`gold_local`、`gold_opponent` | — | `scale`、`dpi_override`、`filter`、`rotate_with_angle`、`tint_local`、`tint_opponent` |
| `note.top` | `top_local`、`top_opponent` | — | 同上（`rotate_with_angle` 默认 true） |
| `note.vo` | `vo_local`、`vo_opponent`、`vo_gold_local`、`vo_gold_opponent` | — | 同上 |
| `note.hold` | `long_head_local`、`long_head_opponent`、`long_head_top_local`、`long_head_top_opponent`、`long_head_vo_local`、`long_head_vo_opponent`、`long_head_bg_top`、`long_head_bg_local`、`long_head_bg_opponent`、`long_body_top`、`long_body_local`、`long_body_opponent`、`long_tail_top`、`long_tail_local`、`long_tail_opponent`、`long_tail_bg_top`、`long_tail_bg_local`、`long_tail_bg_opponent`、`hold_tail_light_red`、`hold_tail_light_blue` | `LongTailRed`、`LongTailBlue` | `scale`、`dpi_override`、`body_width_scale`（或别名 `width_scale`）、`body_blend`、`filter` |
| `note.switch_long` | `switch_head_on`、`switch_head_off`、`switch_head_on_highlight`、`switch_head_glint`、`switch_head_off_overlay`、`switch_body_on`、`switch_body_off`、`switch_tail_top`、`switch_tail_local`、`switch_tail_opponent`、`switch_tail_bg_top`、`switch_tail_bg_local`、`switch_tail_bg_opponent` | `SwitchHeadOn`、`SwitchHeadOff`、`SwitchBodyOn`、`SwitchBodyOff`、`SwitchTail`、`SwitchLongTail` | 同 `note.hold` 的通用参数（`body_*` 只作用于名字含 `body` 的精灵） |
| `note.slider` | `slider_left_local`、`slider_left_opponent`、`slider_right_local`、`slider_right_opponent`、`slider_up_local`、`slider_up_opponent`、`slider_body`、`slider_end_local`、`slider_end_opponent` | — | 同 `note.hold` |
| `note.slide_wide` | `wide_big_local`、`wide_big_opponent`、`wide_small_local`、`wide_small_opponent` | `SlideBigRed`、`SlideBigBlue`、`SlideSmallRed`、`SlideSmallBlue` | 同 `note.hold` |
| `note.modifiers` | `chain_local`、`chain_opponent`、`douji_ring`、`douji_ring_classic`、`douji_ring_diagonal_red`、`douji_ring_diagonal_blue`、`collection_ring`、`collection_wide_big_0..2`、`collection_wide_small_0..2` | `Collection`、`CollectionTop`、`CollectionBig`、`CollectionSmall` | `scale`、`filter`、`multi_fx_mode`、`beam_enabled`、`beam_color` |
| `stage.judge_line` | `judge_line_local`、`judge_line_opponent`、`judge_bg_local`、`judge_bg_opponent` | — | `line_height_scale`、`glow_intensity`、`filter` |
| `stage.top_rings` | `line_top_parts`、`line_top_red`、`line_top_blue`、`line_top_red_mark_you`、`line_top_red_mark_rival`、`line_top_blue_mark_you`、`line_top_blue_mark_rival`、`line_top_eff`、`sub_ring_up`、`sub_ring_down`、`sub_ring` | `TopRingGlow` | `ring_spin_speed`、`scale`、`filter`、`proj_mode` |
| `stage.guides` | `top_assist_bg`、`top_assist_line`、`sub_line` | `TopAssistBeam` | `scale`、`filter`、`proj_mode`、`cover_line_color` |
| `stage.backdrop` | `bg_playfield`、`bg_playfield_clear`、`bg_clear_eff`（均由 `backdrop.engine: layered_image` 注入，见 §6.3） | `Background`、`BackgroundClear`、`Background2`、`Background2Clear`、`Background3`、`Background3Clear` | `brightness`、`hide_procedural_decor`、`transition_frames`、`beat_pulse_strength` |
| `stage.panel` | 无贴图角色 | — | `panel_opacity` |
| `stage.frame` | 无贴图角色 | `Frame1`–`Frame6`、`FrameDown` | `scale`、`filter`、`proj_mode`；`effect.engine: none` 可关闭 |
| `fx.judgement_caption` | `judge_just_00`–`judge_just_03`、`judge_great`、`judge_good`、`judge_keep`、`judge_miss`；另支持 `effect` spritesheet | `JudgeJust`、`JudgeGreat`、`JudgeGood`、`JudgeKeep`、`JudgeMiss` | `scale`、`pos_fraction`、`anim_style`、`proj_mode`、`alpha`、`exclusive` |
| `fx.hit` | `hit_sparks`、`hit_column`；`effect` spritesheet（键 `fx_hit` 或 `fx_hit_local` / `fx_hit_opponent`） | `Hit`、`HitAlternate` | `scale`、`alpha`、`proj_mode`、`exclusive`、`opponent_ref`（仅 `fx.hit`） |
| `fx.keep` | `hold_loop_ring`、`hold_loop_glow`、`hold_loop_sparks`；`effect` spritesheet | `Keep`、`HoldLoop` | `scale`、`alpha`、`proj_mode`、`exclusive` |
| `fx.slide_hit` | `slide_sparks`、`slide_burst_flash`、`slide_burst_column`、`slide_burst_orbit`、`slide_burst_streaks`、`slide_burst_embers`；`effect` spritesheet | `SlideHit`、`SlideHitAlternate` | 同 `fx.hit`（无 `opponent_ref`） |
| `fx.miss_damage` | `miss_sparks`、`miss_flare`、`damage_eff_red`、`damage_eff_blue`；`effect` spritesheet | `Damage`、`DamageLowerRed`、`DamageLowerBlue`、`DamageUpperRed`、`DamageUpperBlue`、`StageDamageRed`、`StageDamageBlue` | `scale`、`alpha`、`proj_mode`、`exclusive`、`reduce_flash` |
| `fx.reflec_flight` | 无独立命名的 `sprites` 角色；`effect` spritesheet（按 `flight.red == upper_red` 选侧） | `ReflecFlight`、`ReflecTop`、`WallRed`、`WallBlue` | `scale`、`alpha`、`proj_mode`、`exclusive` |
| `fx.milestone` | `fullcombo_text_00`–`06`、`exc_text_00`–`03`、`danger_font`、`fullcombo_line_red`、`fullcombo_line_blue`、`fullcombo_line_yellow`、`fullcombo_line_green`、`fullcombo_line_purple`；`effect` spritesheet（READY tick） | `FullComboYou`、`FullComboRival`、`FullComboBurstYou`、`FullComboBurstRival`、`ExcellentYou`、`ExcellentRival`、`ExcellentBurstYou`、`ExcellentBurstRival`、`FinishBlack`、`FinishBeamRed`、`FinishBeamBlue`、`FinishBeamYellow`、`FinishBeamGreen`、`FinishBeamPurple`、`Ready`、`Danger`、`DangerEff`、`FailedShutter` | `skip_ready`、`scale`、`alpha`、`proj_mode`、`exclusive` |
| `audio.hit_tap` | — | — | `gain`；`audio` 键：`hit_just`、`hit_great`、`hit_good`、`rival` |
| `audio.hit_special` | — | — | `gain`；`audio` 键：`long_on`、`long_loop`、`long_end`、`bigbang`、`bigbang_rival`、`damage`、`hit_correct` |
| `audio.voice_cues` | — | — | `gain`、`align`、`offset_ms`；`audio` 键：`countdown`、`fc`、`exc`、`decide`、`result_in` |
| `audio.ui` | — | — | `gain`；`audio` 键：`select`、`cycle`、`confirm`、`back`、`error`、`open`、`close`（`SkinAudio.ui` 另查 `ui_<key>` 与 `click`/`switch` 别名） |
| `hud.style` | `hud_digits`、`hud_labels`、`life_labels`；Android 还认散装字形 `score_as_small_<red\|blue>_00..09`、`score_<you\|rival>_<red\|blue>`、`combo_<big\|small>_as_<white\|yellow>_00..09`、`combo_<big\|small>_<white\|yellow>` | `GaugeRed`、`GaugeBlue`、`ClearGauge`、`LifeGaugeYou`、`LifeGaugeRival` | `style`：`modern_glass`、`arcade_bitmap`、`arcade_afp`、`minimal` |
| `ui.chrome` | 通过 `ui` 映射（见 §4）；无通用 `sprites` 角色 | `CardSelect`、`CardBaseBasic`、`CardBaseMedium`、`CardBaseHard`、`CardBaseWhite`、`SelectDifficultyLight`、`ResultDifficultyLight`、`NewRecord`、`RankC`、`RankB`、`RankA`、`RankAA`、`RankAAA`、`RankAAAPlus`、`RankS`、`ResultClearTitle`、`ResultFailedTitle`、`ResultClearEntrance`、`ResultFailedEntrance` | `panel_alpha`、`backdrop_scrim_alpha`；主题由 `theme` 引用提供 |
| `hud.layout` | — | — | 无组件参数；承载布局的是预设/profile 的 `layouts`（见 §5 与 [skin-format.md](skin-format.md) 的「布局与预设」） |

说明：

- `fx.hit` / `fx.slide_hit` / `fx.keep` / `fx.miss_damage` 的 `sprites` 角色是旧版/内置兜底绘制的覆盖点；
  若这些槽位声明了合法的 `effect.engine: spritesheet`，spritesheet 优先并接管该次打击特效。
- `fx.judgement_caption` 的 `judge_*` 角色与 `animations` 的 `Judge*` 同样是内置判定字的覆盖点；`effect`
  为 spritesheet 时优先。
- `hud.style` 的 `GaugeRed` 等动画角色由归档提供（`legacy.rs` 的 `gmparts` 归类）；`fx.milestone` 的
  `Ready` / `Danger` 等由 `gmparts` 归档提供。

## 3. 组件参数（`params`）全量

### 3.1 合并与生效规则

- `params` 可以写在组件、预设（`preset.params[slot]`）与 profile（`profile.params[slot]`）三处：
  选中的引用若与 baseline（`base` / `preset`）里同一槽位的引用相同，先并入 `preset.params`，再被
  `profile.params` 覆盖；否则只应用 `profile.params`（`resolve.rs`）。Android 应用后会把展开结果写回
  `active_profile.json` 的 `params`（`expandedProfile`）。
- 组件 `params` 最终为空时不会写进解析结果（`Component.params` 带 `skip_serializing_if = Dict::is_empty`）；
  而 `style.rs` 只在 `component["params"].is_object()` 时把该组件的 `sprites` 登记到 `sprite_slots`。
  **因此需要 `scale` / `dpi_override` / `body_*` / `line_height_scale` / `filter` 等组件级参数时，`params`
  里至少要有一个键。**（精灵对象自身的 `logical_size` / `dpi_scale` / `anchor` / `blend` / `filter` 不受影响。）
- `params` 中非数值/枚举的字符串参数（`tint_*`、`beam_color`、`cover_line_color`）不会在 Android 参数面板
  显示为控件；仍需直接编辑 `skin.json` 或预设 JSON。`style`、`body_blend`、`filter`、`proj_mode`、`align`、
  `anim_style` 有下拉；布尔键有复选框；其余数值键在面板里显示滑块（`SkinMixer.kt` `parameterNames`）。
- `effect.engine: spritesheet` 的组件还可把 `grid`、`frames`、`fps`、`keyframes`、`loop`、`duration_frames`、
  `logical_size`、`dpi_scale`、`offset`、`anchor`、`blend`、`filter`、`proj_mode`、`scale`、`alpha`、`exclusive`
  写在 `params` 里：`spritesheet_fx.rs` 按 **`params` → `per_side[side]` → `effect` 顶层** 的顺序取字段
  （`Sheet::parse` 的 `field()`）。`rbskin` 的 `validate_effect` 只在 `effect` / `per_side` 层校验这些字段，
  写在 `params` 里的值不受该校验，类型错误时按默认/忽略处理。

### 3.2 全量参数表

| 参数 | 类型 / 取值 | 默认 / 范围（读取处） | 作用槽位 | 效果（代码依据） |
|---|---|---|---|---|
| `scale` | number | 1；`style.rs` clamp 0.01–20（`note.*`、`stage.*`）；impact 0–20；caption 0.01–20；sheet 0–20 | `note.*`、`stage.*`、`fx.*`（impact/caption/spritesheet） | 乘精灵逻辑尺寸或特效尺寸。`style.rs` 只对 `note.` / `stage.` 前缀的槽位在 sprite 级应用；`fx.*` 在 `note_animation.rs`、`spritesheet_fx.rs` 单独读取；`hud.layout`/`ui.chrome` 未读 |
| `dpi_override` | number | ≥0.01（Android 预览 ≥0.1；`style.rs` dpi clamp 0.01–1024） | 带 `sprites` 且 `params` 非空的组件（任意槽位） | 覆盖精灵 `dpi_scale` 并清空 `logical_size`，改按 `像素尺寸 / dpi_override` 计算逻辑尺寸（`style.rs apply`） |
| `body_width_scale`（别名 `width_scale`） | number | 1；clamp 0.01–20 | 任意组件中名字含 `body` 的精灵 | 乘该精灵宽度；`body_width_scale` 优先，缺失时读 `width_scale`（`style.rs apply`） |
| `body_blend` | `"alpha"` \| `"add"` | 无（沿用精灵值）；等于 `"add"` 才置叠加 | 同上（名字含 `body` 的精灵） | 覆盖该精灵的混合方式（`style.rs apply`） |
| `line_height_scale` | number | 1；clamp 0.01–20 | 仅 `stage.judge_line` 的精灵 | 乘该槽位精灵的高度（`style.rs apply`） |
| `filter` | `"nearest"` \| `"linear"` | 沿用精灵值；非 `"nearest"` 视为 linear | 任意带 `sprites` 的组件；也用于 spritesheet `Sheet::parse` | 覆盖该组件所有精灵的采样滤镜（`style.rs apply`） |
| `alpha` | number | 1；clamp 0–1 | `fx.hit`、`fx.slide_hit`、`fx.keep`、`fx.miss_damage`、`fx.judgement_caption`、任意 spritesheet 槽位 | 影响 impact 整体透明度 / spritesheet 帧透明度（`note_animation.rs`、`spritesheet_fx.rs`） |
| `proj_mode` | `planar` \| `upright` \| `upright_text` \| `screen` \| `screen_ortho`（`screen` 等价 `screen_ortho`） | 引用角色默认投影（`style.rs default_projection`） | `fx.*`（动画/impact/spritesheet）与 `stage.top_rings` / `stage.frame` / `stage.guides` 的动画角色 | 覆盖该槽位动画、impact 或 sheet 的投影；对普通 `sprites` 不生效（普通精灵用自身对象上的 `proj_mode`）（`style.rs`、`note_animation.rs`、`spritesheet_fx.rs`） |
| `gain` | number | 1；clamp 0–4 | 任意 `audio.*` 组件（UI 暴露于 `audio.*`） | 写入该组件每条 `audio` 条目的 `gain`（`resolve.rs`） |
| `align` | `"immediate"` \| `"end_at_song_start"` | `immediate`（`countdown` 在 Android 侧默认 `end_at_song_start`） | `audio.voice_cues`（resolve 对任意含 audio 的组件都合并） | 写入 `audio` 条目的对齐方式；`end_at_song_start` 对齐歌曲起播（`resolve.rs`、`SkinAudio.kt`） |
| `offset_ms` | integer | 0；prompt 校验 −60000–60000，Android UI 滑块 −3000–3000 | `audio.voice_cues`（resolve 同样合并到任意含 audio 的组件） | 写入 `audio` 条目的偏移毫秒（`resolve.rs`、`SkinAudio.kt`） |
| `brightness` | number | 1；与场景亮度相乘后 clamp 0–1 | `stage.backdrop` | 乘背景亮度（`backdrop.rs`；预览 `SkinPreview.kt` 也读） |
| `panel_opacity` | number | 0.5（Android 参数面板默认）；代码 clamp 0–1；缺省回退全局设置 | `stage.panel` | 舞台面板不透明度（`backdrop.rs panel_opacity`；预览读） |
| `pos_fraction` | number | 0–1 | `fx.judgement_caption` | 判定字垂直位置：在各自半场的判定线 `line` 与 `aux` 之间插值（`note_animation.rs caption`）；Android 的 `judgement_caption_anchor` 布局也会把位置换算成它 |
| `hide_procedural_decor` | boolean | false | `stage.backdrop` | 为 true 时跳过缓存的原生程序化背景/跑道装饰（`backdrop.rs`；也可写在 `backdrop` 对象上） |
| `transition_frames` | number | 0（缺省即时切换）；非负按帧过渡 | `stage.backdrop` | 通关/状态切换（`background_change_tick`）时的过渡帧数；`params.transition_frames` 优先于 `backdrop.transition_frames`（`backdrop.rs`） |
| `beat_pulse_strength` | number | 1；clamp 0–4 | `stage.backdrop` | 场景节拍脉冲缩放强度（`frame.rs`） |
| `exclusive` | boolean | **true** | 支持 `spritesheet` 的 `fx.*` 槽位 | 为 true 时 spritesheet 在空白帧/已过期帧仍接管该特效池，阻止回退绘制；可在 `params`、`per_side[side]` 或 `effect` 读（`spritesheet_fx.rs`） |
| `rotate_with_angle` | boolean | **true** | `note.tap`、`note.top`、`note.vo` | 为 `false` 时音符贴图不随 `body_angle` 旋转（`notes.rs`；`builtin-bar` 即用此设定） |
| `beam_enabled` | boolean | true | `note.modifiers` | 为 `false` 时不画同时押连接光束（`scene_instances.rs`） |
| `beam_color` | 颜色（`#RRGGBB` 或 `[r,g,b]` 0–1） | 全局 `style.beam_color` | `note.modifiers` | 覆盖同时押光束颜色（`scene_instances.rs`；`style::rgb`） |
| `multi_fx_mode` | `"classic"` \| `"standard"` | 全局 `style.multi_fx` | `note.modifiers` | 选择多押特效风格；组件顶层 `style` 字段可作第二来源（`scene_instances.rs`） |
| `tint_local` / `tint_opponent` | 颜色（`#RRGGBB` 或 `[r,g,b]` 0–1） | 无（默认白色） | `note.tap`、`note.top`、`note.vo` | 谱面对象无自身 `tint` 时的精灵着色（`notes.rs`；`style::rgb`） |
| `anim_style` | `"arcade_word"` \| `"ring_pop"` \| `"bounce"` \| `"scale_bounce"` \| `"fade"` \| `"none"` | 默认路径（同 `arcade_word`） | `fx.judgement_caption` | `ring_pop` / `bounce`（含 `scale_bounce`）/ `fade` / `none` 走内置字形的时间/透明动画；其他值走默认 30 帧字形（`judgement.rs`）；组件顶层 `style` 字段可作第二来源 |
| `reduce_flash` | boolean | false | `fx.miss_damage` | 为 true 时整个半场失误闪烁（`stage_damage`）直接跳过（`note_animation.rs`） |
| `skip_ready` | boolean | false | `fx.milestone` | 为 true 时不画 READY 提示/动画（`note_animation.rs`） |
| `glow_intensity` | number | 1；与固有 glow 相乘后 clamp 0–1 | `stage.judge_line` | 判定线发光条强度（`background.rs`） |
| `ring_spin_speed` | number | 1 | `stage.top_rings` | TOP 环旋转角速度；为 1 时沿用内置 60 帧相位公式（`rings.rs`） |
| `cover_line_color` | 颜色（`#RRGGBB` 或 `[r,g,b]` 0–1） | 无 | `stage.guides` | 给 3D 透视下的跑道遮挡引导线着色（`scene_instances.rs`） |
| `panel_alpha` | number | 1；clamp 0–1（Android 面板默认 0.65） | `ui.chrome` | 写入主题令牌 `panel_alpha`，覆盖 `theme.json` 同名字段（`SkinStudio.loadTheme`、`SkinTokens.kt`） |
| `backdrop_scrim_alpha` | number | 1；clamp 0–1（Android 面板默认 0.9） | `ui.chrome` | 写入主题令牌 `backdrop_scrim_alpha`，覆盖 `theme.json` 同名字段（同上） |
| `opponent_ref` | string `包ID#组件ID` | 空 | 仅 `fx.hit` | 把本组件的 `local` sheet 与指定组件的 `opponent` sheet 合成 `per_side`（`resolve.rs`；要求双方都是合法的 `spritesheet` 组件，否则解析报错） |
| `style` | `modern_glass` \| `arcade_bitmap` \| `arcade_afp` \| `minimal` | 按组件形态推断（有 `animations`/`legacy_archive: gmparts` → `arcade_afp`；有 `sprites` 或 classic → `arcade_bitmap`；否则 `modern_glass`） | `hud.style` | resolve 校验该枚举并提升到组件 `style` 字段；Android HUD 与 Web HUD 读取（`resolve.rs`、`GameplayHud.kt`、`skin-packs.mjs`） |
| `bigbang_shake` | —（**未接线**） | — | 无 | 只出现在 `SkinMixer.parameterKeys` 的标签数组里；没有任何槽位的 `parameterNames` 暴露它，渲染器与 Android 皮肤代码也不读组件的 `params.bigbang_shake`。实际震动由设置项 `PlayerSettings.bigbangShake`（`nativeSetBigbangShake`）控制 |

模式说明：

- 颜色值接受 `#RRGGBB` 六位十六进制字符串，或三元素浮点数组（各分量 0–1）；`blend` 的校验接受
  `normal`，但 `style.rs` 只把 `add` 视为叠加，`normal`/`alpha` 都是普通混合。
- 判定字 `anim_style` 的 `none` 只是不做缩放/淡入动画并立即画字，**不是关闭判定字**；要完全关闭
  `fx.judgement_caption` 需设置 `effect.engine: "none"`（或选择 `builtin#none`）。

### 3.3 Android 参数面板暴露的槽位参数（`SkinMixer.parameterNames`）

| 槽位 | 面板列出的参数 |
|---|---|
| `note.tap`、`note.top`、`note.vo` | `scale`、`dpi_override`、`filter`、`rotate_with_angle` |
| `note.hold`、`note.switch_long`、`note.slider`、`note.slide_wide` 等其余 `note.*` 默认 | `body_width_scale`、`body_blend`、`filter` |
| `note.modifiers` | `scale`、`filter` |
| `stage.judge_line` | `line_height_scale`、`glow_intensity`、`filter` |
| `stage.backdrop` | `brightness`、`hide_procedural_decor` |
| `stage.panel` | `panel_opacity` |
| `stage.top_rings` | `ring_spin_speed`、`scale`、`filter`、`proj_mode` |
| `stage.frame`、`stage.guides` | `scale`、`filter`、`proj_mode` |
| `fx.judgement_caption` | `scale`、`pos_fraction`、`anim_style`、`proj_mode` |
| `fx.milestone` | `skip_ready`、`proj_mode` |
| `fx.miss_damage` | `reduce_flash`、`alpha`、`scale`、`proj_mode` |
| 其余 `fx.*` 默认 | `scale`、`alpha`、`proj_mode`、`exclusive` |
| `audio.voice_cues` | `gain`、`align`、`offset_ms` |
| 其余 `audio.*` 默认 | `gain` |
| `hud.style` | `style` |
| `ui.chrome` | `panel_alpha`、`backdrop_scrim_alpha` |
| `fx.hit` 额外 | `opponent_ref`（仅当同槽位有其他 `spritesheet` 组件时显示） |

映射表之外但从代码读取的参数：`tint_local`、`tint_opponent`、`multi_fx_mode`、`beam_enabled`、
`beam_color`、`cover_line_color`、`transition_frames`、`beat_pulse_strength`、`width_scale`，以及
spritesheet 的 `grid`/`frames`/`fps`/`keyframes` 覆盖。它们只能手写 JSON。

## 4. 界面皮肤：`ui` 键与 `theme.json`

### 4.1 `ui` 映射

`ui.chrome` 组件的 `ui` 是 `键 → 包内文件路径`。键必须通过 `check_id` 且编译时不能含 `/`；值路径在
导入时校验存在（`check_path`）。Android 编译时按文件扩展名拷贝为 `ui/<键>.<扩展名>`；读取顺序为：

1. 所选归档的纹理：`anim/textures/<archive>/<name>.png`
2. 皮肤 UI：`ui/<name>.png` → `.jpg` → `.jpeg` → `.webp`
3. 应用内置资源

`<name>` 来自调用点（`uiBitmap(...)` / `SkinPanelImage(...)`），常见键包括：

| 键名 | 用途 / 读取点 |
|---|---|
| `bg_select` | 选曲/结算/定制页全屏背景（`SelectScreen.kt`、`PlayScreen.kt`、`ResultBoard.kt`、`CustomizeScreen.kt`） |
| `section_card` | 设置/工坊通用卡片底图，受 `nine_slice` 支持（`GameUi.kt` `SkinPanelImage`） |
| `select_close_bt`、`main_decide_bt_base` | 返回/关闭与主确认按钮底图（`PlayScreen.kt`、`SelectScreen.kt`、`ResultBoard.kt`） |
| `card_base_b`、`card_base_m`、`card_base_h`、`card_base_wh`、`card_base_light`、`card_base_sdw`、`card_select`、`card_select_eff_00`、`card_select_eff_01` | 选曲卡片底板/阴影/选中态特效（`CardBase.kt`、`CardSelection.kt`） |
| `difficulty_light`、`main_difas_<难度>_<状态>`、`main_skillas_<后缀>` | 难度灯与技能条（`DifficultySlots.kt`） |
| `mj_none`、`mjs_none` | 无曲绘占位（`PlayScreen.kt`、`ResultBoard.kt`） |
| `result_base`、`result_base_01`、`result_title_clear`、`result_title_failed`、`record_word`、`sc_newrecord_00`–`03`、`result_rank_l_00`–`06`、`result_<名称>_<配色>` | 结算底板/标题/新纪录/评级/横幅（`ResultBoard.kt`、`ResultTitle.kt`、`ResultEntrance.kt`） |
| `result_sc_*`、`result_as_*`、`sc_jc_*`、`sc_ti_just_03`、`sc_ti_jr_03` | 结算分数/评级/得分变化数字族（`ResultNumbers.kt` 动态拼名） |
| `judge_just_00` | 判定字本原字形（`PlayfieldSkinAtlas.kt` 读取，`gmparts` 归档参数） |

键名没有枚举校验：写了不在调用点中的键会正常编译/拷贝，但不会被显示。界面动画角色的 `animations`
（`Role::slot() == "ui.chrome"`）走 `anim/<archive>.anim.json` 归档，纹理从 `anim/textures/<archive>/`
读取；`legacy_music` / `legacy_result` 是 v1 遗留内部字段，v2 手写包不必填。

### 4.2 `theme.json`

`theme` 由预设或 profile 的顶层 `theme` 引用（`包ID#路径`，同包可写裸路径由清单自动加 `包ID#`）。
字段由 Android `SkinTokens.kt` 读取（Web 只读颜色子集，见 §7）：

| 字段 | 类型 / 范围 | 默认 | 说明 |
|---|---|---|---|
| `colors`（也接受顶层直接写颜色键）、`difficulty` | 对象：键 → `#RRGGBB` 或 `#AARRGGBB`（8 位按 `AARRGGBB` 解释） | 内置色 | 颜色 token 表；读取顺序为顶层 → `colors` → `difficulty`（后者覆盖前者同名键） |
| 颜色键（已接线） | 颜色字符串 | 见 `GameUi.kt` | `gold_bright`、`accent_primary`、`gold_dim`、`ink_primary`、`ink_muted`、`surface_deep`、`surface_card`、`surface_elevated`、`accent_secondary`、`local_color`、`opponent_color`、`top_color`、`danger_color`；难度核心色 `b`、`m`、`h`、`s`、`w` |
| `font_serif`、`font_numeric` | 同包内 `.ttf` / `.otf` 路径，文件 1B–16 MiB | 无（回退内置字体） | 解析相对 theme 所在包根目录；`font_numeric` 缺失时回退 `font_serif`，仍缺回退系统/内置衬线 |
| `card_corner_dp` | number 0–64 | 64（使用处另有较小回退值） | 卡片圆角（`GameUi.kt`） |
| `button_corner_dp` | number 0–64 | 64（使用处另有回退值） | 按钮圆角（`GameUi.kt`） |
| `border_width_dp` | number 0–6 | 6（使用处另有回退值） | 玻璃边框宽度（`GameUi.kt`） |
| `text_shadow_enabled` | boolean | true | 是否绘制按钮/文字阴影（`GameUi.kt`） |
| `panel_alpha` | number 0–1 | 1 | 通用卡片/面板不透明度（`GameUi.kt` `GlassCard` 等）；会被 `ui.chrome.params.panel_alpha` 覆盖 |
| `backdrop_scrim_alpha` | number 0–1 | 1 | 设置/弹层遮罩不透明度（`CustomizeScreen.kt`）；会被 `ui.chrome.params.backdrop_scrim_alpha` 覆盖 |
| `nine_slice` | 对象：图名 → `[左, 上, 右, 下]`（每项 0–8192 的整数） | 无（整图拉伸） | 九宫格源像素边距；键按 `substringAfterLast('/')` 去目录并去掉 `.png` 后缀后匹配图名（可写 `section_card` 或 `ui/section_card.png`）。用于 `SkinPanelImage` 与 `drawSkinSlices`（`SkinTokens.kt`） |

注意：`colors` 键没有白名单校验，未被 `GameTheme`/`skinTokens.color` 读取的键不会生效。Android 工坊里
`panel_alpha` / `backdrop_scrim_alpha` 的实际值来自 `ui.chrome` 组件的 `params`（`SkinStudio.loadTheme` 把
它们覆盖到 theme 数据上，即使没有选择 theme 组件也会读组件参数）。

## 5. 布局 authoring 完整参考

### 5.1 文件结构、屏幕与方向

包内布局文件可以包含一个或多个屏向 profile：

```json
{
  "profiles": {
    "gameplay.portrait": { "widgets": [ /* ... */ ] },
    "gameplay.landscape": { "widgets": [ /* ... */ ] },
    "select.portrait": { "widgets": [ /* ... */ ] }
  }
}
```

- 也接受根直接为 `{"widgets":[...]}`（只作用于引用它的那个屏向）或根直接为 widget 数组；Android 编辑器
  保存单屏文件时写 `{"preset": 0, "widgets": [...]}`（`preset` 是 Android 编辑器预设序号，0–3）。
- 屏幕只有 4 个：`gameplay`、`select`、`ready`、`result`。每个屏幕的可用 profile 为
  `<screen>.portrait` 与 `<screen>.landscape`；`gameplay` 另有 `gameplay.dual`（共 9 个）。
- 在预设或 profile 里通过 `layouts` 引用：`{"gameplay": "layouts/play.json", "select": "layouts/play.json"}`。
  Android 选布局时按 `profile.layouts`（当前）→ baseline（`base`/`preset`）解析，解析失败的文件/引用记入
  `warnings` 并继续回退。`layouts` 里只写 `builtin#default`（或留空）表示沿用原生布局。
- Android 的 `layout_snapshots`（profile 顶层）保存 4 屏的全部方向快照，配合
  `layouts.<screen> = "builtin#snapshot-<64位 sha256>"` 使用；宿主会把快照写到
  `<filesDir>/skin-layouts/snapshot-<hash>.json`。包作者直接提供 `layouts` 文件即可，不需要这一步。
- 单个 profile 最多 128 个 widget（`StudioPlan.read` 与 `solve_json` 分别限制）；未知 `type` 在 Android
  读取时被静默丢弃。

### 5.2 单位与坐标系

布局求解器（`crates/rbskin/src/layout.rs` `solve_json`，Android `nativeSolveLayout`、Web `solve_layout`）
输入 `safe`（安全区矩形 `[x, y, w, h]`，dp/CSS px）与可选 `playfield`（`[x, y, w, h]`，由 768×1360 场地
参考框映射，`StudioRect.field()` 用 `min(w/768, h/1360)` 等比居中）。每个 widget：

- `anchor_space: "safe_screen"`（默认）在 `safe` 里定位；`"playfield"` 在 `playfield` 里定位。
- 定位公式：`start = space[axis] + space[size] * anchorFraction`（写了 `anchor` 时），否则 `base[axis]`；
  `pos = start + offset * offsetUnit - size * originFraction`。
- `size` 未写时用 `base` 的宽高；`size` 写了则 `raw = size * sizeUnit`，再乘 `scale`（求解器 clamp
  0.05–8），再夹到 `[min, max]`：`min = max(type 保障最小尺寸, min_size_dp)`（默认 1），`max = safe 尺寸`
  （受保护类型）或 `safe 尺寸 × 4`（其余类型）。
- 单位函数（`place` 内）：`size_unit` / `offset_unit` / `anchor_space=playfield` 时的默认单位不同：
  - `"fraction_of_safe"`：乘 `safe` 对应轴的宽/高（无论空间）。
  - `"dp"`：1 单位 = 1 dp（Web = 1 CSS px）。
  - 未写 `size_unit`/`offset_unit`：若 `anchor_space == "playfield"`，默认 1 单位 = `playfield[轴长] / 768`
    （水平）或 `/ 1360`（垂直）；否则 1 单位 = 1 dp。
- `anchor` / `origin` 均为九宫格名：`top_left`、`top_center`、`top_right`、`center_left`、`center`
  （别名 `center_center`）、`center_right`、`bottom_left`、`bottom_center`、`bottom_right`；缺省
  `anchor = top_left`、`origin = top_left`。`anchor` 是宿主矩形上的对齐点，`origin` 是 widget 自身矩形
  的对齐点。
- `rotation_deg` 取模 360；`alpha` clamp（受保护类型最小 0.15，其余 0–1）；`z_index` clamp −1000–1000；
  `locked` 为 true 时不可拖拽、不可被选中。
- 求解器输出的 `guide_x` / `guide_y` 是吸附参考线，供编辑器绘制；受保护节点被缩放或贴边修正时会清空。

### 5.3 可用 widget `type`

每屏可用类型由 Android `StudioLayout.kt` 的 `studioScreens` 定义（每屏每个内建 `type` 仅一个实例，
`custom_widget` 可多个且用唯一 `instance_id` 区分）：

| 屏幕 | `type` 列表 |
|---|---|
| `gameplay`（17） | `score`、`rival_score`、`combo`、`rival_combo`、`accuracy_rank`、`clear_life_gauge`、`just_reflec_gauge`、`rival_jr_gauge`、`judge_counts`、`timing_error_bar`、`timing_text`、`judgement_caption_anchor`、`song_info`、`song_progress`、`active_mods`、`controls_bar`、`debug_perf` |
| `select`（9） | `brand_header`、`command_bar`、`difficulty_rail`、`folder_breadcrumb`、`song_grid`、`quick_scrollbar`、`detail_panel`、`decide_action`、`settings_button` |
| `ready`（8） | `song_hero`、`hi_speed_console`、`color_selector`、`gauge_selector`、`mod_summary_bar`、`tab_panel`、`action_buttons`、`skip_ready_toggle` |
| `result`（11） | `result_header`、`song_banner`、`clear_status_title`、`rank_emblem`、`score_card`、`rival_score_card`、`judge_breakdown`、`skill_collection_card`、`timing_summary_card`、`analysis_dashboard`、`action_buttons` |
| 任意屏（额外） | `custom_widget`（贴图/文字贴片，`instance_id` 必须唯一） |

### 5.4 widget 通用字段

| 字段 | 类型 | 默认 / 范围 | 说明（读取处） |
|---|---|---|---|
| `type` | string | 必须在当前屏 `studioScreens` 列表或为 `custom_widget` | `StudioPlan.read` 按此过滤；未知类型丢弃 |
| `instance_id` | string | 内建 widget 可省略（默认 `type`）；`custom_widget` 必填唯一（形如 `custom_widget:名称`，名称最多 64 字符） | `StudioPlan.read`：`custom_widget` 取 `instance_id` 冒号后部分构造 `custom_widget:<名>`；求解器要求 id 唯一且非空 |
| `base` | `[x, y, w, h]` | 由宿主实测提供 | 求解器输入，不是文档字段；手写布局文件时会被宿主实测的 `base` 覆盖，请用 `anchor` / `size` 显式指定 |
| `anchor_space` | `"safe_screen"` \| `"playfield"` | `safe_screen` | 决定在 `safe` 还是 `playfield` 空间求解（`layout.rs`） |
| `anchor` | 九宫格名 | `top_left`（不写时走 `base` 起点） | 宿主矩形上的锚点；写了才会覆盖 `base` 定位 |
| `origin` | 九宫格名 | `top_left` | widget 自身的对齐点 |
| `offset` | `[x, y]` | `[0, 0]`，求解器限制 ±100000（超出报错/截断） | 相对 `anchor - origin` 的偏移；单位见 `offset_unit` |
| `offset_unit` | `"dp"` \| `"fraction_of_safe"` | 按空间默认（见 §5.2） | 偏移单位；Android 编辑器保存时会把安全区锚定且非 playfield 的节点的偏移改写为 `fraction_of_safe`，以便跨屏向复用 |
| `size` | `[w, h]` | 缺省用 `base` 宽高；与 `size_unit` 配合 | 求解器限制为正数，`raw * scale` 后夹到最小/最大 |
| `size_unit` | `"dp"` \| `"fraction_of_safe"` | 按空间默认（见 §5.2） | 尺寸单位 |
| `min_size_dp` | `[w, h]` | 无（默认 1） | 最小尺寸下限，求解器与受保护类型取较大值 |
| `scale` | `[sx, sy]` | `[1, 1]`；求解器 clamp 0.05–8；Android 读取时 clamp 0.1–5 | 尺寸乘数，再参与最小/最大夹取 |
| `rotation_deg` | number | 0；取模 360 | 旋转角（Android 编辑器 15° 步进） |
| `alpha` | number | 1；求解器 0–1（受保护类型 ≥0.15） | 透明度 |
| `visible` | boolean | true；受保护类型强制 true | 为 false 的节点不绘制、不可选中 |
| `locked` | boolean | false | 锁定节点不可拖拽、不可批量移动；不影响渲染 |
| `z_index` | integer | 0；clamp −1000–1000 | 同屏叠放次序；受保护类型另有渲染层基线（见 §5.6） |
| `behind_notes` | boolean | gameplay 普通组件与 `custom_widget` 默认 `true`；`controls_bar` 与 `judgement_caption_anchor` 默认 `false`；非 gameplay 强制 `false` | 仅 Android gameplay 屏：默认所有 HUD 组件离屏渲染成位图交给 native，画在判定线/引导束之后、音符之前；交互控件默认留在 Compose 层以保持可点击；显式 `false` 可让单个组件回到音符之上（编辑器属性面板开关，默认显示为开）；无自定义布局时同样生效；编辑态仍由 Compose 绘制并可选中拖动 |
| `props` | object | `{}` | 控件专属字段，见 §5.5；Android 编辑器整对象保留 |
| `size_mode` | string | 仅 Android 编辑器写出，不参与求解/读取 | 值为 `resizable_box`（`studioBoxes`：`song_grid`、`detail_panel`、`tab_panel`、`analysis_dashboard`、`timing_error_bar`、`clear_life_gauge`）或 `auto_scale`；“盒子”在编辑器中按拖拽改变宽高，其余按缩放比例缩放内容 |

### 5.5 `props` 字段（全部读取点）

| widget `type` | 字段 | 类型 / 默认 | 作用（读取处） |
|---|---|---|---|
| `custom_widget` | `text` | string（≤100 字符，编辑器限制） | 显示的文字（一行，`StudioSticker.kt`）；`StudioEditor.kt` 编辑 |
| `custom_widget` | `image` | `"包ID#包内路径"`，路径须以 `.png` 或 `.webp` 结尾且满足 `validPackId` / `safeSkinPath` | 贴片图片（`SkinImage.kt` `stickerRef()`、`StudioSticker.kt`）；Android 从已安装包按最多 384dp 最长边降采样解码，不访问网络；Web 也按同规则校验（≤64 张、8 MP 预算） |
| `song_grid`（select） | `compact` | boolean，默认 false | 紧凑列表模式（`SelectScreen.kt` 两处；Android 属性面板） |
| `song_info`（gameplay） | `cover` | boolean，默认 false | 是否显示小曲绘（`GameplayHud.kt` `SongBadge`） |
| 同上 | `difficulty` | boolean，默认 true | 是否显示难度标签 |
| 同上 | `title` | boolean，默认 true | 是否显示曲名 |
| 同上 | `artist` | boolean，默认 false | 是否显示曲师 |
| `song_progress`（gameplay） | `shape` | 缺省为横条；`"ring"` 圆环；`"remaining"` 剩余时间数字 | 进度显示形态（`GameplayTiming.kt` `SongProgress`；也影响 Android 默认尺寸） |
| `accuracy_rank`（gameplay） | `show_rank`、`show_accuracy`、`show_bar` | boolean，默认 true | 三个子元素开关（`GameplayNumbers.kt` `AccuracyRank`） |
| `timing_error_bar`（gameplay） | `enabled` | boolean，默认取设置 `showTiming` | 是否显示误差条（`GameplayHud.kt`） |
| 同上 | `range_ms` | integer，默认 100 | 误差条时间范围毫秒（`GameplayTiming.kt` `TimingBar`） |
| 同上 | `show_ur` | boolean，默认 true | 是否显示 UR 数值 |
| `timing_text`（gameplay） | `enabled` | boolean，默认取设置 `showTiming` | 是否显示判定时间文本（`GameplayHud.kt`） |
| `debug_perf`（gameplay） | `enabled` | boolean，默认 false | 调试模式下之外的性能浮层开关（`GameplayHud.kt`） |
| `judge_counts`（gameplay） | `vertical` | boolean，默认竖屏判断（`wide` 的相反） | 判定计数纵向/横向排布（`GameplayHud.kt`） |
| 多个 gameplay HUD 控件 | `style` | `modern_glass` \| `arcade_bitmap` \| `arcade_afp` \| `minimal` | 控件级 HUD 绘制风格，覆盖全局 `hud.style`；读取于 `PlayNumber`（`score`、`rival_score`、`combo`、`rival_combo`）、`ClearLifeGauge`、`ReflecGauge`（`just_reflec_gauge`、`rival_jr_gauge`）、`JudgementCounts`（`judge_counts`）的调用参数（`GameplayHud.kt`） |
| `judgement_caption_anchor`（gameplay） | `pos_fraction`、`scale` | 0–1、number | 不是静态 props：`StudioLayoutHost.studioWidgetProps` 按该 widget 的求解位置动态注入 `pos_fraction = (rect.cy - field.y) / field.h`（clamp 0–1），并把 `scale` 设为 `spec.sx`；`GameplayHud.kt` 读它们调用 `nativeSetCaptionLayout` |

Android 属性面板（`StudioEditor.kt`）暴露的编辑项：`custom_widget.text`、`song_grid.compact`、以及
gameplay 屏所有 widget 的 `style` 和 `judge_counts.vertical`、`timing_error_bar.enabled`、
`timing_text.enabled`、`debug_perf.enabled`。其余 props 需直接编辑布局 JSON/预设。除上表外，
`select`/`ready`/`result` 的 widget 目前没有其它 props 读取点；未知 props 会被保留但不生效。

### 5.6 强制保留、最小尺寸与渲染夹取

Android 端“关键节点”（`studioCritical`）不可隐藏、不可把 `alpha` 降到 0.15 以下，求解器也会为其兜底：

| 类型 | 受保护最小尺寸（dp，`layout.rs minimum`） |
|---|---|
| `song_grid` | 160 × 120 |
| `detail_panel` | 220 × 112 |
| `command_bar`、`difficulty_rail` | 200 × 36 |
| `tab_panel` | 160 × 36 |
| `action_buttons` | 120 × 40 |
| `controls_bar`、`settings_button`、`decide_action` | 48 × 36 |

- `studioCritical` 共 9 个 id：`settings_button`、`controls_bar`、`action_buttons`、`decide_action`、
  `tab_panel`、`command_bar`、`difficulty_rail`、`song_grid`、`detail_panel`。它们的 `visible` 恒为 true，
  `alpha` 至少 0.15，旋转前/后都按旋转后包围盒缩放到 `safe` 内，且不能缩到最小触控尺寸以下。
- solver 的 `protect` 只对上面有最小尺寸的 8 种类型生效；`folder_breadcrumb`、`quick_scrollbar` 等虽不在
  `minimum()` 里，但 `StudioLayoutHost.promoted()` 在存在自定义布局时仍会把 `settings_button`、`controls_bar`、
  `command_bar`、`difficulty_rail`、`folder_breadcrumb`、`decide_action`、`action_buttons` 提升到内容层之上，
  并用 `1001 + safety + z` 的层级（`settings_button`/`controls_bar`/`decide_action` 最高）保证可点。
- Android 读取现有布局时的夹取（`StudioSpec.decode`）：`scale` 0.1–5；`offset` ±100000；`alpha` 关键
  节点 0.15–1、其余 0–1；`z_index` ±1000；关键节点 `visible` 强制 true。求解器的 `scale` clamp 更宽
  （0.05–8），手写布局文件会先按求解器规则，再在编辑器打开时按 Android 的夹取范围读回。
- `tab_panel` 的宿主渲染保留原生高度（仅缩放轴），`studioBoxes` 节点按矩形重排；非盒子节点保持原内容尺寸
  按 `scale` 缩放（`StudioLayoutHost.StudioPlaced`）。

### 5.7 编辑器交互语义

- **拖动**：按住 widget 拖动；提交的是求解器约束后的位置（不是指针原始增量）。`locked` 节点不可选不可拖；
  `visible=false` 除 `custom_widget` 外不可选。
- **缩放/旋转**：盒子类型（`studioBoxes`）四角手柄自由拉伸宽高，其余八手柄等比缩放 `scale`（范围 0.1–5）；
  上方手柄旋转，吸附 15° 步进；旋转不改变对侧手柄锚点。
- **吸附**：`snap` 开启且拖动的是未旋转手柄的整节点时，求解器对 `snap_id` 节点在 6 dp 距离内吸附到
  安全区/场地/其他可见节点矩形的边与中心线，并返回 `guide_x`/`guide_y`；无磁吸且 `grid` 为 8 或 16 时
  按网格对齐（网格原点为安全区原点）。Android 编辑器网格按钮以 8 为步进循环（0/8/16）。
- **微调**：方向键每次 1 dp 或 5 dp（`step` 切换）；属性面板可按 ±15° 旋转、±5% 缩放/透明度、±1 层级。
- **多选与批量**：多选模式下可选中多个未锁定可见节点；批量移动一起平移；对齐（左/水平居中/右/顶/垂直居中/底，
  至少 2 个）与分布（水平/垂直，至少 3 个，均分间距而非中心）；对齐/分布结果按每个节点自己的
  `anchor_space` 反算回 `offset`（`StudioPlan.arrange`）。
- **撤销/重做**：一次完整拖拽计一次历史（最多 50 步）；属性/对齐操作同样入栈。
- **保存**：写独立的屏向文件（`StudioLayoutHost.save()`），大于 512 KiB 拒绝保存；Android 读取废弃/不完整
  文件时回退到原包布局（`StudioLayoutHost.readPlan` 的 file → pack → 空布局链路）。
- **重置**：属性面板“重置节点”把它从自定义列表移除，回到原生布局；`custom_widget` 可通过“添加贴片”新建，
  默认锚在安全区中心，贴图 120×120 dp、纯文字 120×32 dp。

## 6. 配方（可直接照做）

以下包都可以原样当作单包 ZIP 导入；未列出的文件不需要创建。所有图像建议 RGBA PNG。

### 6.1 横向扁条音符（参考 `builtin-bar`）

效果目标：普通、滑键、金球、TOP 音符都画成横向扁条，且不随音符角度旋转。做法是用 `dpi_scale`
把 2× 像素图折算成逻辑尺寸，并设 `rotate_with_angle: false`。目录：

```text
my-bar/
├── skin.json
├── sprites/tap_red.png      288×80（2× → 144×40 dp）
├── sprites/tap_blue.png     288×80
├── sprites/gold_red.png     288×80
├── sprites/gold_blue.png    288×80
├── sprites/top_red.png      288×56（2× → 144×28 dp）
├── sprites/top_blue.png     288×56
```

`skin.json`：

```json
{
  "schema_version": 2,
  "id": "my-bar",
  "name": "我的扁条音符",
  "components": [
    {
      "id": "tap-bar",
      "slot": "note.tap",
      "name": "扁条音符",
      "params": {"rotate_with_angle": false, "filter": "linear", "scale": 1.0},
      "sprites": {
        "tap_local": {"src": "sprites/tap_red.png", "dpi_scale": 2},
        "tap_opponent": {"src": "sprites/tap_blue.png", "dpi_scale": 2},
        "slide_local": {"src": "sprites/tap_red.png", "dpi_scale": 2},
        "slide_opponent": {"src": "sprites/tap_blue.png", "dpi_scale": 2},
        "gold_local": {"src": "sprites/gold_red.png", "dpi_scale": 2},
        "gold_opponent": {"src": "sprites/gold_blue.png", "dpi_scale": 2}
      }
    },
    {
      "id": "top-bar",
      "slot": "note.top",
      "name": "扁条 TOP",
      "params": {"rotate_with_angle": false, "filter": "linear"},
      "sprites": {
        "top_local": {"src": "sprites/top_red.png", "dpi_scale": 2},
        "top_opponent": {"src": "sprites/top_blue.png", "dpi_scale": 2}
      }
    }
  ],
  "presets": [
    {
      "id": "bar-notes",
      "name": "扁条音符",
      "slots": {"note.tap": "@self#tap-bar", "note.top": "@self#top-bar"}
    }
  ]
}
```

要点：`dpi_scale: 2` 让 288×80 像素的图按 144×40 dp 绘制（等价于 `logical_size: [144, 40]`）；`params`
必须非空（这里已有 `rotate_with_angle`/`filter`），否则参数不生效；`note.vo`、`note.hold` 等槽位不写时
回退内置圆形/原生长条。仓库内置参考实现见 `assets/skin/packs/builtin-bar/skin.json`（51 张 2×/1× 精灵、
8 个音符槽位组件、预设 `bar-notes`）。

### 6.2 自定义判定线

```text
my-line/
├── skin.json
├── img/line_red.png    1408×20（2× → 704×10 dp）
├── img/line_blue.png   1408×20
├── img/glow_red.png    1408×80
└── img/glow_blue.png   1408×80
```

```json
{
  "schema_version": 2,
  "id": "my-line",
  "name": "自定义判定线",
  "components": [
    {
      "id": "line",
      "slot": "stage.judge_line",
      "name": "发光判定线",
      "params": {
        "glow_intensity": 1.4,
        "line_height_scale": 1.5,
        "filter": "linear"
      },
      "sprites": {
        "judge_line_local": {
          "src": "img/line_red.png",
          "dpi_scale": 2,
          "blend": "alpha"
        },
        "judge_line_opponent": {
          "src": "img/line_blue.png",
          "dpi_scale": 2,
          "blend": "alpha"
        },
        "judge_bg_local": {
          "src": "img/glow_red.png",
          "logical_size": [704, 40],
          "blend": "add"
        },
        "judge_bg_opponent": {
          "src": "img/glow_blue.png",
          "logical_size": [704, 40],
          "blend": "add"
        }
      }
    }
  ],
  "presets": [
    {"id": "line", "name": "发光判定线", "slots": {"stage.judge_line": "@self#line"}}
  ]
}
```

要点：`judge_line_local` 与 `judge_bg_local` 是谱面红侧，`*_opponent` 是谱面蓝侧；`line_height_scale`
同时乘普通线与发光底的高度（clamp 0.01–20）；`glow_intensity` 是发光强度的乘数（最终 clamp 0–1），
默认 1。若背景想保留原生跑道装饰，再给组件加 `params.hide_procedural_decor` 的是 `stage.backdrop`
不是这里。

### 6.3 `layered_image` 双态背景

```text
my-stage/
├── skin.json
├── bg/sky.png      1920×1080
├── bg/morning.png  1920×1080
└── bg/glow.png     1024×512
```

```json
{
  "schema_version": 2,
  "id": "my-stage",
  "name": "晨昏舞台",
  "components": [
    {
      "id": "bg",
      "slot": "stage.backdrop",
      "name": "晨昏双态背景",
      "params": {
        "brightness": 0.9,
        "hide_procedural_decor": true,
        "transition_frames": 30,
        "beat_pulse_strength": 0.5
      },
      "backdrop": {
        "engine": "layered_image",
        "fit": "cover",
        "normal": {"src": "bg/sky.png", "alpha": 1, "blend": "alpha"},
        "clear": {"src": "bg/morning.png", "alpha": 1},
        "clear_overlay": {"src": "bg/glow.png", "alpha": 0.8, "blend": "add"}
      }
    }
  ],
  "presets": [
    {"id": "sky", "name": "晨昏舞台", "slots": {"stage.backdrop": "@self#bg"}}
  ]
}
```

要点：`normal` 必需，`clear` 与 `clear_overlay` 可选；三张图分别注入角色 `bg_playfield`、
`bg_playfield_clear`、`bg_clear_eff`。`fit` 可为 `stretch`、`field`（都拉伸到 768×1360 场地）、`cover`、
`contain`（按图层逻辑尺寸缩放，默认使用图层自身像素/dpi 尺寸）。`transition_frames` 可放 `params` 或
`backdrop`（前者优先），表示状态切换的过渡帧数；`brightness` 只读 `params`，与场景亮度相乘。为 true 的
`hide_procedural_decor` 会隐藏原生程序化背景装饰。声明 `layered_image` 的 `stage.backdrop` 组件不会再注册
该槽位的 AFP 动画角色；需要动画场地背景时不要用此引擎。全屏曲绘存在时，只有显式选择了非 `builtin` 的
场地背景才会画在曲绘之上（`backdrop.rs field_visible`）。

### 6.4 `spritesheet` 击打特效

目录：`fx/hit_red.png`、`fx/hit_blue.png` 各为 8×4 格（如 1024×512），每侧取区间 `[0, 24)` 帧。

```json
{
  "schema_version": 2,
  "id": "my-fx",
  "name": "我的击打特效",
  "components": [
    {
      "id": "hit-fx",
      "slot": "fx.hit",
      "name": "命中火花",
      "params": {"scale": 1.2, "alpha": 1, "exclusive": true},
      "effect": {
        "engine": "spritesheet",
        "fps": 60,
        "blend": "add",
        "filter": "linear",
        "logical_size": [120, 120],
        "per_side": {
          "local": {"src": "fx/hit_red.png", "grid": [8, 4], "frames": [0, 24]},
          "opponent": {"src": "fx/hit_blue.png", "grid": [8, 4], "frames": [0, 24]}
        },
        "keyframes": [
          {"frame": 0, "scale": 0.6, "alpha": 1},
          {"frame": 20, "scale": 1.4, "alpha": 0}
        ]
      }
    }
  ],
  "presets": [
    {"id": "hit", "name": "命中火花", "slots": {"fx.hit": "@self#hit-fx"}}
  ]
}
```

要点：`frames` 为左闭右开 `[start, end)`，且 `end ≤ grid[0] * grid[1]`；播放帧号按
`tick = floor(age * fps / 60)`，`age` 是场景逻辑帧（60 Hz），`fps` 默认 60、允许 0.1–480。`keyframes` 的
`frame` 是**区间内的局部帧号**（`0 .. end-start-1`），不是整张表的绝对帧号；`scale`/`alpha` 在关键帧间
线性插值，超界保持端点值。`exclusive: true`（默认）时即使落在空白/过期帧也由该特效接管特效池，不再
退回内置火花；`duration_frames` 可限制总寿命，`loop: true` 循环播放。无 `per_side` 时整张图同时用于上下
半场（键为 `fx_hit`）；有 `per_side` 时 `local` 用于下半场、`opponent` 用于上半场（`fx.reflec_flight`
例外见 §2.2）。

可选 `fx.hit` 跨包合成（本地 sheet 来自本组件，对手 sheet 来自另一组件）：

```json
{
  "id": "hit-fx",
  "slot": "fx.hit",
  "params": {"opponent_ref": "my-fx#hit-fx-blue"},
  "effect": {
    "engine": "spritesheet",
    "fps": 60,
    "local": null
  }
}
```

上面的写法仅为说明字段，`local` 不是有效字段；正确做法是把本侧的图/区间放在 `effect` 顶层或
`effect.per_side.local`，对方组件在它的 `effect.per_side.opponent` 放另一张图，例如：

```json
{
  "id": "hit-fx",
  "slot": "fx.hit",
  "params": {"opponent_ref": "my-fx#hit-fx-blue", "scale": 1.2},
  "effect": {
    "engine": "spritesheet",
    "fps": 60,
    "src": "fx/hit_red.png",
    "grid": [8, 4],
    "frames": [0, 24]
  }
}
```

```json
{
  "id": "hit-fx-blue",
  "slot": "fx.hit",
  "effect": {
    "engine": "spritesheet",
    "fps": 60,
    "per_side": {
      "local": {"src": "fx/dummy_red.png", "grid": [8, 4], "frames": [0, 24]},
      "opponent": {"src": "fx/hit_blue.png", "grid": [8, 4], "frames": [0, 24]}
    }
  }
}
```

两个组件都必须声明有效的 `spritesheet` `effect`；解析时引用方的 `local` sheet（无 `per_side` 时取
`effect` 顶层）与被引用方的 `opponent` sheet 合成，逐键要求存在，否则 `resolve_json` 报错。被引用方的
`local` sheet 仍需存在（用任意小图占位即可），因此更简洁的等价写法是两边都正常写 `per_side`。

### 6.5 自定义 UI 贴图与主题

目录：

```text
night-chrome/
├── skin.json
├── theme.json
├── ui/bg_select.png      1920×1080
├── ui/panel.png          96×96（九宫格源图）
├── fonts/title.otf
└── fonts/numeric.ttf
```

`skin.json`：

```json
{
  "schema_version": 2,
  "id": "night-chrome",
  "name": "夜航界面",
  "components": [
    {
      "id": "chrome",
      "slot": "ui.chrome",
      "name": "夜航界面",
      "ui": {
        "bg_select": "ui/bg_select.png",
        "section_card": "ui/panel.png"
      },
      "params": {
        "panel_alpha": 0.72,
        "backdrop_scrim_alpha": 0.86
      }
    }
  ],
  "presets": [
    {
      "id": "night",
      "name": "夜航",
      "theme": "theme.json",
      "slots": {"ui.chrome": "@self#chrome"}
    }
  ]
}
```

`theme.json`：

```json
{
  "colors": {
    "gold_bright": "#FFE7A8",
    "accent_primary": "#D9B45E",
    "gold_dim": "#8A6E35",
    "ink_primary": "#F7F3E8",
    "ink_muted": "#B6AC98",
    "surface_deep": "#080C18",
    "surface_card": "#121A30",
    "surface_elevated": "#1B2542",
    "accent_secondary": "#4AA3F0",
    "local_color": "#FF5C93",
    "opponent_color": "#3AB4FF",
    "top_color": "#2BC267",
    "danger_color": "#FF4D55"
  },
  "difficulty": {
    "b": "#2E9E4C",
    "m": "#DE8A1F",
    "h": "#D93B40",
    "s": "#2472D4",
    "w": "#9342CC"
  },
  "font_serif": "fonts/title.otf",
  "font_numeric": "fonts/numeric.ttf",
  "card_corner_dp": 18,
  "button_corner_dp": 16,
  "border_width_dp": 2,
  "text_shadow_enabled": true,
  "panel_alpha": 0.8,
  "backdrop_scrim_alpha": 0.9,
  "nine_slice": {
    "section_card": [18, 18, 18, 18]
  }
}
```

要点：预设里的 `"theme": "theme.json"` 与 `"slots": {"ui.chrome": "@self#chrome"}` 都会被自动补全为
`night-chrome#...`。`panel_alpha`/`backdrop_scrim_alpha` 同时写在 theme 与组件参数时，组件参数覆盖 theme
（`SkinStudio.loadTheme`）；字体路径是相对 **theme 所在包根目录** 的路径，不是相对 theme.json 所在目录。
`nine_slice` 的键只用文件名部分（`section_card` 等价于 `ui/section_card.png`）。Web 端只读取 theme 的
颜色键的一个子集（见 §7），字体与九宫格只在 Android 生效。

### 6.6 布局调整包

目录：

```text
mint-layout/
├── skin.json
├── layouts/mint.json
└── ui/logo.png          240×96
```

`skin.json`（只带布局，不带组件）：

```json
{
  "schema_version": 2,
  "id": "mint-layout",
  "name": "薄荷布局",
  "presets": [
    {
      "id": "mint",
      "name": "薄荷布局",
      "layouts": {
        "gameplay": "layouts/mint.json",
        "select": "layouts/mint.json"
      }
    }
  ]
}
```

`layouts/mint.json`：

```json
{
  "profiles": {
    "gameplay.portrait": {
      "widgets": [
        {
          "type": "combo",
          "anchor_space": "safe_screen",
          "anchor": "center_right",
          "origin": "center_right",
          "offset": [-16, 0],
          "scale": [1.1, 1.1],
          "props": {"style": "minimal"}
        },
        {
          "type": "score",
          "anchor_space": "safe_screen",
          "anchor": "top_left",
          "origin": "top_left",
          "offset": [8, 8],
          "props": {"style": "minimal"}
        },
        {
          "type": "custom_widget",
          "instance_id": "custom_widget:logo",
          "anchor_space": "safe_screen",
          "anchor": "top_center",
          "origin": "top_center",
          "offset": [0, 12],
          "size": [120, 48],
          "props": {"image": "mint-layout#ui/logo.png"}
        }
      ]
    },
    "gameplay.landscape": {
      "widgets": [
        {
          "type": "combo",
          "anchor_space": "safe_screen",
          "anchor": "center_right",
          "origin": "center_right",
          "offset": [-4, 0],
          "props": {"style": "minimal"}
        }
      ]
    },
    "select.portrait": {
      "widgets": [
        {"type": "brand_header", "visible": false},
        {
          "type": "song_grid",
          "anchor_space": "safe_screen",
          "anchor": "top_left",
          "origin": "top_left",
          "offset": [0.02, 0.42],
          "offset_unit": "fraction_of_safe",
          "size": [0.96, 0.57],
          "size_unit": "fraction_of_safe",
          "props": {"compact": true}
        },
        {
          "type": "command_bar",
          "anchor_space": "safe_screen",
          "anchor": "top_left",
          "origin": "top_left",
          "offset": [0.02, 0.075],
          "offset_unit": "fraction_of_safe",
          "size": [0.96, 0.075],
          "size_unit": "fraction_of_safe"
        }
      ]
    }
  }
}
```

要点：求解器只对写进 `widgets` 的节点改变位置；其余节点仍按原生页面流测量并使用实测 `base`。Android gameplay 屏未编辑时，所有默认 `behind_notes` 为 true 的组件（即使没写进 `widgets`）也会按实测 `base` 离屏快照并交给 native 画在音符之下；`controls_bar` 与 `judgement_caption_anchor` 仍留在 Compose 层。`select`
屏隐藏了 `brand_header`（非关键节点可以隐藏），但没有动 `settings_button`/`decide_action` 等关键节点
（即使隐藏也会被强制恢复）。`custom_widget` 的 `instance_id` 写成 `custom_widget:logo` 或 `logo` 等价
（读取时都会归一成 `custom_widget:logo`）；`props.image` 必须指向已安装的包内 `.png`/`.webp` 文件。
`gameplay.landscape` 与 `gameplay.portrait` 分开写，避免把竖屏的像素偏移套到横屏；如果希望同一偏移按
安全区比例复用，可在 `anchor` 节点上把 `'offset_unit'` 设为 `'fraction_of_safe'`（Android 编辑器保存时
也会自动把此类偏移改写为安全区比例）。

## 7. Android 与网页预览器的差异

| 方面 | Android（皮肤工坊） | Web 预览器 |
|---|---|---|
| 编辑能力 | 混搭、参数滑块、预设、逐屏向拖拽布局、贴片添加、图片单文件导入 | 导入与切换皮肤/预设，不提供拖拽编辑；只应用全局 `gameplay` 布局（`skin-packs.mjs preparePreset`） |
| 导入校验 | 共享 `rbskin` 解析器（JNI）；单包要求 `catalog` 仅 1 项；预设包校验 `preset.json` 的 `schema_version: 1` 与 `profile`；单包文件按 `skin.json` 所在目录为根（v2 允许外层目录） | 共享 `rbskin` 解析器（wasm）；`skin-packs.mjs describePack`：`.rbpreset.zip` 被转成合成包 `preset-<指纹>`，并把 `profile.layout_snapshots` 改写为 `@self#layouts/<screen>.json`；带资源扩展名正则 `json|png|webp|wav|ogg|ttf|otf`（不接受 Android 允许的 `jpg/jpeg/mp3/flac/aac/m4a`） |
| 资源格式 | `skin.json` 中 `sprites` 可引用 `png`/`webp`/`jpg`/`jpeg`，音频支持 `wav/ogg/mp3/flac/m4a/aac`；编译前 WebP 转 PNG；引用图片最长边上限 8192、≤16 MP（`imageBounds`） | 源图以 PNG 直接进合图；`.webp` 会先转 PNG；图片最长边 ≤8192 且合图上限由浏览器纹理限制决定（`edge = min(4096, MAX_TEXTURE_SIZE)`） |
| 合图边缘 | 固定 4096（`rbandroid/src/skin.rs complete_into` → `compile_atlas(..., 4096, ...)`） | `min(4096, MAX_TEXTURE_SIZE)`（`main.js`） |
| 截图/壁纸与 UI | `ui/<键>`、`theme.json` 全量 tokens（颜色/字体/圆角/九宫格/透明度）、贴片解码上限 384 dp、`layout_snapshots` + `builtin#snapshot-<hash>` | `ui` 贴图与主题只部分使用：`GameplayHud` 读取 `preset.theme.colors` 或顶层颜色中的 `ink_primary`、`local_color`、`opponent_color`、`gold_bright`、`danger_color`；`preset.style` 来自 `resolved.components["hud.style"].style`；不应用字体、九宫格、圆角、`panel_alpha` 等 UI token（界面 chrome 仍用站点自身样式） |
| 音频事件 | `SkinAudio` 支持全部事件键（打击、特殊、语音、UI 别名），`gain/align/offset_ms` 与格式解码完整 | `decodeCues` 只把 `hit_just`/`hit_great`/`hit_good`/`hit_rival` 映射到内部 `just/great/good/rival`，并支持 `countdown`、`long_end` 等播放调度；UI 点击音与 `fc`/`exc` 等语音未全覆盖 |
| 布局快照 | profile 顶层 `layout_snapshots`，`layouts.<screen>` 可为 `builtin#snapshot-<64hex>`，快照存 `filesDir/skin-layouts/snapshot-<hash>.json` | 读预设时转换成普通 `@self#layouts/<screen>.json` 文件（`describePack`）；不支持 Android 专有的 `skin-layouts` 文件布局 |
| 内置包 | `assets/skin/packs/index.json` 列出的 `builtin-*`（当前 `builtin-bar`），解压到 `filesDir/bundled-skins/<id>`，只读、不可禁用/导出 | 同源静态资产由 `readBuiltinPacks()` 从 `/ui/packs/index.json` 与 `/ui/packs/<id>/{skin.json,atlas.png}` 读取；`builtin` 与 `builtin-*` 保留 |

## 8. 排错速查

| 症状 / 报错 | 原因与改法 |
|---|---|
| `invalid identifier: ...` | 组件/角色/预设 id 超出 `check_id` 规则（1–128 字节、仅 `A-Za-z0-9-_ .`、首尾不能空白或 `.`） |
| `invalid asset path: ...` 或 `missing asset ...` | 路径含 `:` `\` `#`、空段/`..`、段尾点或首尾空白，或文件不在包内/大小写不一致 |
| `unsupported slot ...` | `slot` 不在 28 槽位列表中（拼写错误或写了 `hud.layout` 的组件）；布局请写进 `presets.layouts`/profile 的 `layouts` |
| `duplicate active role ...` | 两个选中的槽位提供了相同角色；改用 `@self#` 只选一个，或删除重复角色 |
| `invalid effect engine` / `invalid HUD style` / `invalid manifest id, version or size` | `effect.engine` 只允许 `spritesheet`/`afp`/`builtin`/`none`；`hud.style.params.style` 只允许四种枚举；`skin.json` 必须 `schema_version: 2` 且 `id` 与包目录名一致 |
| `unknown builtin or required slot: ...` | 对不允许关闭的槽位使用了 `builtin#none`；仅 `fx.*`、`stage.guides`、`stage.frame` 支持 |
| `active atlas exceeds 4096px or 16 MP`（或 16 MP 提示） | 活跃资源超过 16 MP 或 4096 边长；背景类（`bg_playfield`/`bg_playfield_clear`/`bg_clear_eff`）会先自动按 2 倍缩小（>256px 时），其余需减小贴图/裁剪 `rect` |
| 贴图换了但游戏里没变 | 检查是否仍选用了旧的槽位组件；组件 `params` 为空时组件级参数不生效；`exclusive` 覆盖了内置回退；或渲染器不读取该键（见 §2.3） |
| 参数面板看不到某个键 | `parameterNames` 未列出该键（见 §3.3）；直接编辑 `skin.json` 的 `params`/预设 JSON |
| 字体/主题/UI 无变化 | 确认预设或 profile 的 `theme` 指向包内 `theme.json`，且选择了带 `ui` 映射的 `ui.chrome` 组件；Web 端只支持颜色子集 |
| Android 导入预设包后只保存不切换 | `preset.json` 引用的外部包尚未安装；先在包管理页安装缺失包（Android 会列出缺失包名） |
| 布局里改了若干项没生效 | 当前屏/方向没有对应 profile；`type` 拼错被丢弃；节点在 `studioCritical` 被强制恢复；`size`/`offset` 单位写错；Android 布局文件上限 128 个 widget 与 512 KiB |

## 9. 文档↔代码不一致更正对照

本次修订对照旧版 `docs/skin-format.md` 与 README 中的旧皮肤段落，更正了以下说法（细节以正文为准）：

1. **包 ID 长度**：旧文“不超过 96 字符”改为 1–128（`rbskin::check_id` 与 Android `packId` 正则）；补充
   `builtin-*`（Android 保留，忽略大小写）与 `builtin`（核心保留）规则；提示首字符不可为 `.`/空白。
2. **`sprites` 键的来源**：旧文称必须与 `atlas.json` 角色或字形名一致；实际只要求 `check_id`，渲染器按
   `HotRole`/`Role` 名读取，`atlas.json` 只是内置图集的角色表；未识别的键会被忽略。并明确槽位是选择/
   参数作用域，生效靠角色名。
3. **v1 角色的含义**：旧文称“v1 图集中的 local/opponent 是历史角色名”；实际 `*_local`/`*_opponent` 是
   现行角色名（`_local` = 谱面红侧、`_opponent` = 谱面蓝侧），v1 历史名是 `obj_normal_red` 等，由
   `HotRole` 回退表与 `PLAYFIELD_FALLBACKS` 映射；v1 `atlas.json` 的 `roles` 未列出的 sprite 以自身名
   作角色名。
4. **`effect.per_side` 语义**：旧文笼统写“区分下、上半场”；对 `fx.hit`/`fx.slide_hit`/`fx.keep`/
   `fx.miss_damage`/`fx.judgement_caption` 成立，但 `fx.reflec_flight` 按 `flight.red == upper_red` 选侧；
   `opponent_ref` 合成时 `fx_hit_opponent` 的贴图来自被引用包。已分开写明。
5. **解析失败与致命错误**：旧文未说明回退是“带 `warnings` 继续”；补充解析失败（缺包/缺引用/缺文件/
   未知槽位/缺 preset）记入 `warnings` 并逐槽回退 `builtin#default`，但 `duplicate active role`、
   非法 `hud.style`、非法 `fx.hit.opponent_ref`、包里无效的 schema 等会直接导致整包校验失败（包被跳过
   或解析报错）。
6. **`params` 缺口与未接线键**：旧文只列了少量参数；补全全量参数表（含 `glow_intensity`、
   `ring_spin_speed`、`line_height_scale`、`body_width_scale`/`width_scale`、`body_blend`、`dpi_override`、
   `reduce_flash`、`skip_ready`、`pos_fraction`、`anim_style`、`exclusive`、`beam_*`、`multi_fx_mode`、
   `tint_*`、`cover_line_color`、`transition_frames`、`beat_pulse_strength` 等）。并指出
   `bigbang_shake` 只存在于 `SkinMixer.parameterKeys` 的标签表里，没有槽位暴露、渲染器也无读取（实际由
   `PlayerSettings.bigbangShake` 控制），不能当皮肤参数用；同时说明组件 `params` 为空时不参与 sprite
   级参数生效。
7. **spritesheet 字段与覆盖顺序**：补齐 `duration_frames`、`loop`、`offset`、`anchor`、`dpi_scale`、
   `logical_size`、`scale`、`alpha`、`proj_mode`、`blend`、`filter`；写明 `params` → `per_side[side]` →
   `effect` 的字段优先顺序；说明 `keyframes.frame` 是区间局部帧号、`fps` 默认 60、`exclusive` 默认 true、
   `frames` 左闭右开，以及 `rbskin` 的 `validate_effect` 不校验写在 `params` 中的这些键。
8. **`backdrop` 字段补全**：旧文只给了 `normal/clear/clear_overlay/hide_procedural_decor` 示例；补 `fit`
   四种取值、图层 `alpha`/`blend`、`clear_overlay` 以 add 绘制、`transition_frames`/`brightness`/
   `beat_pulse_strength`，说明 `params` 与 `backdrop` 同名键优先级，以及 `layered_image` 组件不会注册该槽位
   AFP 动画角色、曲绘覆盖条件。
9. **音频事件键与参数**：补 `hit_correct`、特殊事件与 `countdown`/`fc`/`exc`/UI 键（`select`、`cycle`、
   `confirm`、`back`、`error`、`open`、`close`、`decide`、`result_in` 及 `ui_*`/`click`/`switch` 别名）；
   补 `align` 默认值、`gain` 0–4、`offset_ms` 范围，以及 `params.gain/align/offset_ms` 写入所有 audio 条目
   的合并行为。
10. **`theme.json` 字段补全**：旧文仅一句；补 `colors`/`difficulty` 层级与 `#AARRGGBB` 规则、13 个已接线
    颜色键与 5 个难度键、字体文件类型/大小/相对包根解析、`card_corner_dp`/`button_corner_dp`/
    `border_width_dp`/`panel_alpha`/`backdrop_scrim_alpha`/`text_shadow_enabled`、`nine_slice` 键归一规则，
    以及 `ui.chrome.params.panel_alpha`/`backdrop_scrim_alpha` 覆盖 theme 同名字段的行径。
11. **`animations` 与 `ui` 字段**：补 `animations` 条目字段（`archive`、`scene`、可选 `proj_mode`；
    `anim/<archive>.anim.json` 与纹理目录约定；与 `effect.engine` 的互斥）；补 `ui` 键的 `check_id` 与
    Android 无 `/` 要求、编译拷贝到 `ui/<键>.<扩展名>`、读取优先级（归档纹理 → `ui/` → 内置）和常见键表。
12. **布局文档缺口**：旧文只给一个示例；补全 4 屏 widget 类型清单、9 个 screen/profile、完整通用字段表
    （`instance_id`、`min_size_dp`、`scale`、`rotation_deg`、`visible`、`locked`、`z_index`、`props`、
    `size_mode`、`base` 输入）、`props` 读取点（`song_info`、`song_progress`、`accuracy_rank`、
    `timing_error_bar`、`judge_counts`、`style`、`judgement_caption_anchor` 动态 `pos_fraction`/`scale` 等）、
    单位默认规则（playfield 的 1 单位 = 场宽/768 或场高/1360，而 `fraction_of_safe` 始终相对安全区）、
    最小尺寸/强制保留表、求解器与 Android 编辑器夹取范围、吸附（6 dp/网格 8·16）、批量对齐/分布、撤销与
    保存限制。
13. **预设与 profile 格式**：补 `profile` 字段（`base`、`preset`、`slots`、`layouts`、`theme`、`params`、
    `layout_snapshots`、`legacy_settings`）与 `preset.params`；说明 Android 保存的是展开后的扁平 profile；
    `layout_snapshots` 与 `builtin#snapshot-<64 位十六进制>` 及 `<filesDir>/skin-layouts/snapshot-<hash>.json`；
    导出 zip 的扩展名/体积/条目限制与只导出被引用包（排除 `builtin` 与 `builtin-*`）；Web 将预设包转
    `preset-<指纹>` 合成包与改写快照的差异。
14. **诊断与预算**：旧文说 `validate`“检查本地预设”但未说清门槛；补 `validate` 逐预设解析必须无
    `warnings` 并以 4096 边长编译合图、`inspect` 输出结构（`catalog/groups/slots/components/sprites/audio/
    ui/animations/layouts/theme/warnings`）；补合图参数（BORDER 2px 外扩、16 MP 输出上限、24 MP 源图上限、
    8192 sprite 上限、128 MiB 压缩源预算、背景按 2 倍逐级缩小且保留逻辑尺寸并产生 `downsampled` 警告）。
15. **README 皮肤段落**：旧段落只描述 v1 的 `atlas.png`/`atlas.json`/`ui/`/`anim/`；已替换为 v2
    `skin.json` 组件包 + 皮肤工坊（ZIP 导入、预设导出、`builtin-bar` 内置包）并链接到本套文档。

以上更正均以代码为准；本文档未改变任何代码行为。
