# 皮肤工坊：包格式、预设与布局

本文面向玩家和皮肤作者。Android 负责制作与调整布局；Web 预览器负责导入、切换和验证，不提供拖拽编辑。可直接使用内置原创素材，不需要外部游戏文件。本文给出包格式、校验规则与资源边界；逐槽位的可用角色、参数默认值、布局字段表与宿主差异见[皮肤作者指南](skin-authoring.md)。

## 玩家入口

1. 在 Android 选曲页打开设置，进入皮肤工坊（也可在设置的「音符与判定」卡片内直接切换内置圆形／扁条音符）。在包管理页导入一个 ZIP。导入后可整包应用，也能按组件混用多个包。包 ID 是稳定标识，不要用同一 ID 导入不同内容。应用随包附带内置可选 v2 包（如 `builtin-bar` 扁条音符），可直接混搭或整组切换；以 `builtin-` 开头的包 ID 为内置保留，不接受外部导入覆盖，也不会被导出为外部依赖。
2. 在混搭页展开分组，选择整组或单个槽位，再打开参数面板。更换长按条不要求一起更换普通音符、判定字或打击音。选择内置表示显式恢复；可关闭的特效另有关闭项。
3. 在预设页保存当前组合。套用另一份预设前可只选一组或几个槽位；未选项保留。分享时优先只导出配置，接收者需要安装相同 ID 的依赖包。仅在拥有再分发权时勾选附带素材。
4. 在布局页选游玩、选曲、准备或结算。游玩中也可先暂停，再在当前画面上进入编辑。编辑不会调整实际判定区域或时间窗。逐屏、逐方向保存，避免横屏位置覆盖竖屏。

## 槽位与角色

| 组 | 标识 |
|---|---|
| 音符 | `note.tap`、`note.top`、`note.vo` |
| 长按与滑键 | `note.hold`、`note.switch_long`、`note.slider`、`note.slide_wide`、`note.modifiers` |
| 判定线与辅助 | `stage.judge_line`、`stage.top_rings`、`stage.guides` |
| 场地 | `stage.backdrop`、`stage.panel`、`stage.frame` |
| 判定字 | `fx.judgement_caption` |
| 击打与演出 | `fx.hit`、`fx.keep`、`fx.slide_hit`、`fx.miss_damage`、`fx.reflec_flight`、`fx.milestone` |
| 音效 | `audio.hit_tap`、`audio.hit_special`、`audio.voice_cues`、`audio.ui` |
| 界面 | `hud.style`、`ui.chrome`、`hud.layout`（下设 `gameplay`、`select`、`ready`、`result`） |

槽位是选择与参数的作用域，不是绘制开关。`hud.layout` 只作为布局分组，布局正文写在 `presets.layouts` 或 profile 的 `layouts` 中，不写成组件。解析器把选中组件的 `sprites` 按角色名写入全局表，渲染器只按角色名（`HotRole` / `Role`）读取：因此 `sprites` 的键只需通过 `check_id`（1–128 字节，仅 ASCII 字母、数字、`-`、`_`、`.` 与空格，首尾不能有空白，首字符不能是 `.`，末尾不能是 `.`）；`assets/skin/atlas.json` 只是内置图集的角色表，未识别的键会被接受但不会绘制。一个组件可只提供部分角色，如 `note.hold` 仅提供 `long_body_local` 和 `long_body_opponent`。

现行角色名以 `*_local` / `*_opponent` 成对出现：`local` 指谱面红侧，`opponent` 指谱面蓝侧，与屏幕上下半场及 play request 的 `player_side` 无关。v1 图集的历史角色名是 `obj_normal_red`、`obj_normal_blue` 等，由 `HotRole` 回退表与 `PLAYFIELD_FALLBACKS` 映射到现行角色；v1 `atlas.json` 的 `roles` 未列出的 sprite 以贴图自身名字作为角色名。

`effect.per_side` 的 `local` / `opponent` 在 `fx.hit`、`fx.slide_hit`、`fx.keep`、`fx.miss_damage`、`fx.judgement_caption` 中分别用于下半场与上半场；`fx.reflec_flight` 例外，按 `flight.red == upper_red` 选侧。`fx.hit` 的 `params.opponent_ref` 跨包合成时，对手侧贴图取自被引用包（要求双方都是合法 `spritesheet`）。

## 最小可用包

建立目录 `mint`，放一张自己绘制的 `disc.png` 和下面的 `skin.json`，将两者放在 ZIP 根。未提供的角色走内置回退。只有一组组件时可以不写 `presets`，解析器为每个槽位选择第一个组件，生成 `default` 预设。

```json
{
  "schema_version": 2,
  "id": "mint",
  "name": "薄荷",
  "components": [
    {
      "id": "disc",
      "name": "薄荷圆点",
      "slot": "note.tap",
      "sprites": {
        "tap_local": {"src": "disc.png", "logical_size": [72, 72], "anchor": [0.5, 0.5], "filter": "linear"}
      }
    }
  ],
  "presets": [{"id": "light", "name": "薄荷 · 浅色", "slots": {"note.tap": "@self#disc"}}]
}
```

包 ID 为 1–128 字节，只接受 ASCII 字母、数字、`-`、`_`、`.` 与空格；首字符不能是 `.` 或空白，末尾不能是 `.`，首尾也不能有空白。`builtin` 为核心保留，`builtin-*` 为 Android 内置包保留（忽略大小写）：不接受外部导入覆盖，也不会被导出为外部依赖。避免路径重名、大小写冲突、符号链接、绝对路径与 `..`。所有路径相对包根，用 `/` 分隔（不超过 512 字符、最多 16 段、每段不超过 240 字符，且不含 `:`、`\`、`#`、控制字符、空段或 `..`）；引用其他已安装包的**组件**用 `包ID#组件ID`，同包可以用 `@self#组件ID`。不执行包内代码，不从网络自动补依赖。

- `sprites` 的值可以是路径，或含 `src` 的对象。`rect: [x,y,w,h]` 从源图按像素裁切；`logical_size` 指渲染逻辑尺寸，优先于 `dpi_scale`；`anchor`、`offset`、`blend`（`alpha`/`add`/`normal`，仅 `add` 视为叠加）、`filter`（`nearest`/`linear`）与 `proj_mode` 均可写在精灵对象上。图片尺寸和触控判定无关。便携源格式为 PNG；平台可先将 WebP 转 PNG。
- 同一槽的显式引用优先于预设/基础包，优先于内置。选中的组件缺少某一幅图时，沿用渲染器逐角色内置及几何回退。组合 TOP 环与拆分环互斥。槽位解析失败（缺包、引用不到该槽位的组件等）会记入 `warnings`，并继续尝试下一引用直到 `builtin#default`；缺少 preset/base、profile 中出现未知槽位也会记入 `warnings`。包内清单错误（缺文件、`unsupported slot`、非法 schema 等）会使该包被跳过并记入 `warnings`。`duplicate active role`、非法 `hud.style`、非法 `fx.hit.opponent_ref` 属于致命错误，解析直接报错、不生成方案。导入错误和缺依赖应查看诊断，不要把回退当成自制效果已生效。

## 旧格式兼容

旧式 `atlas.json` + `atlas.png` 成对导入，也支持原有 `ui/` 覆盖、`anim/` 归档与 `sfx/` 音效。兼容适配只登记清单，不改原文件。v1 文件按文件名/前缀自动划入槽位（规则在 `crates/rbskin/src/legacy.rs`，如 `judge_line*`/`judge_bg*`/`line_normal*` → `stage.judge_line`，`hit_*` → `fx.hit`，`hold_loop*` → `fx.keep`，`bg_*` → `stage.backdrop`，`ui/<键>` → `ui.chrome`）。v1 `atlas.json` 的 `roles` 是「角色名 → sprites 贴图名」，未列出的 sprite 以自身名字作为角色名。已知旧归档按语义拆分，未映射的辅助场景不会自动绘制。`v2` 的 `sprites` 可以直接引用 `atlas.png` 的裁剪矩形，不必先手工切成小图。

## 参数（`params`）

`params` 可写在组件、预设（`preset.params[槽位]`）与 profile（`profile.params[槽位]`）三处：选中的引用若与 baseline（`base` / `preset`）中同一槽位的引用相同，先并入 `preset.params`，再被 `profile.params` 覆盖；否则只应用 `profile.params`。Android 应用后会把展开结果写回 `active_profile.json` 的 `params`。

组件 `params` 最终为空时不会写进解析结果，`style.rs` 也只在组件存在 `params` 对象时登记其 `sprites`；因此需要 `scale` / `dpi_override` / `body_*` / `line_height_scale` / `filter` 等组件级参数时，`params` 中至少要有一个键。精灵对象自身的 `logical_size` / `dpi_scale` / `anchor` / `blend` / `filter` 不受影响。

全量参数、默认值与 clamp 范围见[皮肤作者指南](skin-authoring.md)的参数表。常见键包括 `scale`、`dpi_override`、`body_width_scale`（别名 `width_scale`）、`body_blend`、`line_height_scale`、`filter`、`alpha`、`proj_mode`、`pos_fraction`、`anim_style`、`glow_intensity`、`ring_spin_speed`、`beam_enabled`、`beam_color`、`multi_fx_mode`、`tint_local`/`tint_opponent`、`cover_line_color`、`exclusive`、`reduce_flash`、`skip_ready`、`brightness`、`panel_opacity`、`transition_frames`、`beat_pulse_strength`、`panel_alpha`、`backdrop_scrim_alpha`、`opponent_ref`、`style` 等；`tint_*`、`beam_color`、`cover_line_color` 等字符串参数不会在 Android 参数面板显示为控件。

`bigbang_shake` 只存在于 Android `SkinMixer.parameterKeys` 的标签表，没有槽位暴露，渲染器也不读取；实际震屏由设置项 `PlayerSettings.bigbangShake` 控制，不能当作皮肤参数使用。

## 效果与声音

### 帧表特效（`spritesheet`）

`effect.engine` 决定该槽位走哪条绘制路径：`spritesheet`、`afp`、`builtin`、`none`；`none` 关闭（`builtin#none` 只允许 `fx.*`、`stage.guides`、`stage.frame`）。`spritesheet` 会自动把键注册为 `<槽位点换下划线>`（如 `fx.hit` → `fx_hit`；带 `per_side` 时为 `fx_hit_local` / `fx_hit_opponent`）。

以下是一个 `components` 数组元素。`frames` 左闭右开 `[start, end)` 且 `end ≤ grid[0] * grid[1]`，`fps` 表示每秒取多少格，播放由逻辑步进驱动。

```json
{
  "slot": "fx.hit", "id": "spray",
  "effect": {
    "engine": "spritesheet", "fps": 60, "exclusive": true,
    "logical_size": [96, 96], "blend": "add", "proj_mode": "upright",
    "per_side": {
      "local": {"src": "fx/mint.png", "grid": [8, 4], "frames": [0, 16]},
      "opponent": {"src": "fx/plum.png", "grid": [8, 4], "frames": [16, 32]}
    },
    "keyframes": [{"frame": 0, "scale": 0.7}, {"frame": 15, "scale": 1.2, "alpha": 0}]
  }
}
```

- 字段完整集合：`src`、`grid`、`frames`、`fps`（默认 60，允许 0.1–480）、`duration_frames`、`loop`、`offset`、`anchor`、`dpi_scale`、`logical_size`、`scale`、`alpha`、`proj_mode`、`blend`、`filter`、`exclusive`、`keyframes`。播放帧号按 `tick = floor(age * fps / 60)` 计算，`age` 为 60 Hz 场景逻辑帧。`exclusive` 默认 true，为 true 时即使落在空白/过期帧也接管该特效池，不回退内置火花；`duration_frames` 可限制总寿命，`loop: true` 循环播放。
- `keyframes.frame` 是区间内的局部帧号（`0 .. end-start-1`），不是整张表的绝对帧号；`scale` / `alpha` 在关键帧间线性插值，超界保持端点值。另一组件可复用同一张图的其他区间。
- 字段覆盖顺序为 `params` → `per_side[side]` → `effect` 顶层，依次取第一个出现的值。`grid` / `frames` / `fps` / `keyframes` / `loop` / `duration_frames` 等可写在 `params` 中，但 `rbskin` 的 `validate_effect` 不校验 `params` 里的这些键，类型错误会按默认或忽略处理，需要作者自行保证合法。
- 无 `per_side` 时整张图同时用于上下半场（键 `fx_hit`）；有 `per_side` 时 `local` 用于下半场、`opponent` 用于上半场（`fx.reflec_flight` 选侧见上）。`fx.hit` 的跨包 `opponent_ref` 合成见皮肤作者指南。

### 双态背景（`backdrop`）

- 双态场地在 `stage.backdrop` 组件中声明，例如 `"backdrop":{"engine":"layered_image","fit":"cover","normal":{"src":"sky.png","alpha":1,"blend":"alpha"},"clear":{"src":"morning.png"},"clear_overlay":{"src":"glow.png","alpha":0.8,"blend":"add"},"hide_procedural_decor":true}`。`normal` 必需，`clear` 与 `clear_overlay` 可选；`normal`、`clear`、`clear_overlay` 分别注入 `bg_playfield`、`bg_playfield_clear`、`bg_clear_eff`，其中 `clear_overlay` 以 `add` 绘制。
- `fit` 取 `stretch`、`field`（两者都拉伸到 768×1360 场地）、`cover`、`contain`（按图层逻辑尺寸缩放，默认使用图层像素/dpi 尺寸）；图层可写 `alpha` 与 `blend`。
- `params` 可写 `brightness`（只读 `params`，与场景亮度相乘后 clamp 0–1）、`hide_procedural_decor`、`transition_frames`、`beat_pulse_strength`（0–4）；`transition_frames` 也可写在 `backdrop` 上，两处都有时 `params` 优先。
- 声明 `layered_image` 的 `stage.backdrop` 组件不会再注册该槽位的 AFP 动画角色；需要动画场地背景时不要用此引擎。状态来自现有玩法场景，皮肤不能重定义通关规则。全屏曲绘存在时，只有显式选择了非 `builtin` 的场地背景才会画在曲绘之上。

### 音频（`audio`）

- `audio` 按声音事件映射。打击键 `hit_just`、`hit_great`、`hit_good`、`rival`；特殊事件 `long_on`、`long_loop`、`long_end`、`bigbang`、`bigbang_rival`、`damage`、`hit_correct`；语音键 `countdown`、`fc`、`exc`、`decide`、`result_in`；UI 键 `select`、`cycle`、`confirm`、`back`、`error`、`open`、`close`（Android 另查 `ui_<key>` 与 `click` / `switch` 别名）。
- 字段：`src`、`gain`（0–4，默认 1）、`align`（`immediate` 默认；`countdown` 在 Android 侧默认 `end_at_song_start`）、`offset_ms`（校验范围 −60000–60000，Android UI 滑块 −3000–3000）。`params.gain` / `params.align` / `params.offset_ms` 会写入该组件的所有 `audio` 条目。
- 循环缺失时不使用普通敲击声替代。语音示例 `"audio":{"countdown":{"src":"sfx/start.ogg","align":"end_at_song_start","offset_ms":0,"gain":0.8}}`，`end_at_song_start` 对齐的是歌曲起播，不是第一颗音符。建议使用 Ogg Vorbis / WAV。

### 动画归档（`animations`）

- 可在组件 `animations` 中按语义角色声明条目，如 `{"JudgeJust":{"archive":"mint","scene":"letter","proj_mode":"upright_text"}}`。条目字段为 `archive`、`scene` 与可选的 `proj_mode`；同一包提供 `anim/<archive>.anim.json` 与 `anim/textures/<archive>/*.png`，详见[动画格式](anim-format.md)。
- `effect.engine` 与 `animations` 互斥：`effect.engine` 为 `spritesheet`、`afp`、`none` 或 `builtin` 的槽位不会再注册该槽位的 AFP 动画角色；按语义角色绑定动画归档请用 `animations`。
- 只引用自己创作或有权使用的素材。场地平面用 `planar`，直立特效用 `upright`，文字用 `upright_text`，屏幕空间用 `screen`（等价 `screen_ortho`）。支持的角色对应 `rbrender::animation::Role`，不是任意脚本入口。

### 界面贴图与主题（`ui` 与 `theme.json`）

- `ui.chrome` 的 `ui` 将不含扩展名的键映射到包内文件，如 `{"bg_select":"ui/night.png"}`。键必须通过 `check_id`，编译时不能含 `/`；值路径导入时校验存在。Android 编译时按文件扩展名拷贝为 `ui/<键>.<扩展名>`，读取顺序为：所选归档的纹理（`anim/textures/<archive>/<name>.png`）→ 皮肤 UI（`ui/<name>.png` → `.jpg` → `.jpeg` → `.webp`）→ 应用内置资源。键名没有枚举校验，写了未在调用点使用的键不会显示；常见键表见皮肤作者指南。
- 预设或 profile 的顶层 `theme` 指定 `theme.json`（同包可写裸路径，由清单自动加 `包ID#`）。`colors`（也接受顶层直接写颜色键）与 `difficulty` 是颜色表，值为 `#RRGGBB` 或 `#AARRGGBB`（8 位按 `AARRGGBB` 解释），读取顺序为顶层 → `colors` → `difficulty`（后者覆盖前者同名键）。
- 已接线颜色键共 13 个：`gold_bright`、`accent_primary`、`gold_dim`、`ink_primary`、`ink_muted`、`surface_deep`、`surface_card`、`surface_elevated`、`accent_secondary`、`local_color`、`opponent_color`、`top_color`、`danger_color`；难度核心色 5 个：`b`、`m`、`h`、`s`、`w`。`colors` 没有白名单校验，未接线的颜色键不会生效。
- `font_serif` / `font_numeric` 为同包内 `.ttf` / `.otf` 路径（文件 1 B–16 MiB），解析相对 theme 所在包根目录；`font_numeric` 缺失时回退 `font_serif`，仍缺回退系统/内置衬线。圆角与边框：`card_corner_dp`、`button_corner_dp`（0–64），`border_width_dp`（0–6），`text_shadow_enabled`（默认 true）。`panel_alpha` / `backdrop_scrim_alpha`（0–1）可被 `ui.chrome.params` 的同名字段覆盖（即使没有选择 theme 组件，Android 工坊也会读取组件参数）。
- `nine_slice` 按图名给出 `[左,上,右,下]` 源像素边距（每项 0–8192 的整数）；键只用文件名部分（`section_card` 等价于 `ui/section_card.png`）。保留系统字体回退和安全区，不能通过皮肤替换应用行为。Web 端只读取颜色子集（见皮肤作者指南的宿主差异表）。

## 布局与预设

`skin.json` 中的预设可写 `"layouts":{"gameplay":"layouts/play.json","result":"layouts/result.json"}`。布局文件可包含多个屏向 profile 的 `profiles` 对象，也接受根直接为 `{"widgets":[...]}` 或 widget 数组；Android 编辑器保存单屏文件时写 `{"preset": 0, "widgets": [...]}`。`play.json` 示例：

```json
{
  "profiles": {
    "gameplay.landscape": {
      "widgets": [
        {"type":"combo","instance_id":"combo","anchor_space":"safe_screen","anchor":"center_right","origin":"center_right","offset":[-24,0],"scale":[1.1,1.1],"props":{"style":"minimal"}}
      ]
    }
  }
}
```

- 屏幕只有 4 个：`gameplay`、`select`、`ready`、`result`。每个屏幕有 `<screen>.portrait` 与 `<screen>.landscape`，`gameplay` 另有 `gameplay.dual`（共 9 个 profile）。单个 profile 最多 128 个 widget；未知 `type` 在 Android 读取时被静默丢弃。四屏可用 widget `type` 清单、完整字段与 `props` 读取点见皮肤作者指南的布局参考（如 `song_info`、`song_progress`、`accuracy_rank`、`timing_error_bar`、`judge_counts`、`style`，以及 `judgement_caption_anchor` 由求解位置动态注入的 `pos_fraction` / `scale`）。
- `anchor` 是宿主矩形的锚点，`origin` 是组件自身的对齐点；支持 `top_left` 到 `bottom_right` 九宫格，中心为 `center`（别名 `center_center`），缺省均为 `top_left`。widget 通用字段包括 `type`、`instance_id`、`anchor_space`（`safe_screen` 默认 / `playfield`）、`anchor`、`origin`、`offset`、`offset_unit`、`size`、`size_unit`、`min_size_dp`、`scale`、`rotation_deg`、`alpha`、`visible`、`locked`、`z_index`、`behind_notes`（仅 Android gameplay 屏生效；缺省时普通组件与 `custom_widget` 为 `true`，由 native 屏幕空间层画在判定线/引导束之后、音符之前；12 个动态组件从 `HudFrame` 原生实例绘制，静态组件只在内容变化时软绘上传；`controls_bar` 与 `judgement_caption_anchor` 为 `false`；显式 `false` 仍尊重，非 gameplay 屏强制 `false`；无自定义布局时同样生效，编辑态仍回到 Compose 层）、`props`（动态组件可含 `style`、显示开关和 `locale`）、`size_mode`（仅 Android 编辑器写出）；`base` 是宿主实测输入，手写布局会被实测覆盖，应改用 `anchor` / `size`。`instance_id` 对 `custom_widget` 必填且唯一（形如 `custom_widget:名称`）。
- 12 个动态组件的文字走内置 HUD 字形图集：`crates/rbrender/assets/hud_font.png`（RGBA8 白色墨迹 + 直通 alpha），度量表 `crates/rbrender/src/renderer/hud_font_atlas.rs`，两者由 `python3 crates/rbrender/assets/gen_hud_font.py` 从项目内置的 `player/app/src/main/res/font/game_serif.ttf` 生成（需 Pillow 与 fontTools，和皮肤图集同一套依赖）。加粗时保留笔画填充（`stroke_filled=True`），外描边仍由渲染器绘制。图集按帽高分 7 档（14–112px），文本实例按目标像素高度选能覆盖它的最小档位，因此只从更细的档位缩小、不再放大低分辨率点阵；字宽（advance）、左右字距与基线全部取自字体度量，汉字与拉丁共用同一 em（与 Compose 侧 `fontSize.sp` 一致），`locale` 决定汉字标签。空格与表外字符只推进笔位、不出图。`style` 为 `arcade_bitmap` / `arcade_afp` 时仍优先皮肤切图（`hud_digits` / `hud_labels` 与 `cl_*` 角色），皮肤没有切图才回退这张图集。字形只在 device 初始化时上传一次（内嵌 PNG 解码），播放期不生成、不上传，surface 重建走同一路径；图集里另带一枚解析抗锯齿圆盘，圆角条与圆形标记与文字共用一次纹理绑定。
- 偏移默认以 dp（网页为 CSS px）计，`size_unit` / `offset_unit` 可为 `fraction_of_safe`（始终相对安全区）。`anchor_space: "playfield"` 且未写单位时，1 单位 = 场宽/768（水平）或场高/1360（垂直）；`playfield` 使用 768×1360 场地参考坐标（`min(w/768, h/1360)` 等比居中）。求解器 `scale` clamp 0.05–8，Android 编辑器读回 clamp 0.1–5；`rotation_deg` 取模 360。
- 关键操作节点（`studioCritical` 共 9 个：`settings_button`、`controls_bar`、`action_buttons`、`decide_action`、`tab_panel`、`command_bar`、`difficulty_rail`、`song_grid`、`detail_panel`）强制保留：`visible` 恒为 true、`alpha` 至少 0.15、不可隐藏或缩到最小触控尺寸以下；受保护最小尺寸表见皮肤作者指南。旋转后按旋转后包围盒缩放到 `safe` 内。局内判定字的编辑框控制投影锚点，不会移动实际判定线。
- Android 编辑器支持多选、批量移动、对齐（左/水平居中/右/顶/垂直居中/底，至少 2 个）与分布（水平/垂直，至少 3 个）；拖动吸附在 6 dp 内对齐安全区/场地/其他可见节点的边与中心线，无磁吸时可按 8 或 16 网格对齐；锁定项不参与批量移动；撤销/重做最多 50 步；布局文件上限 128 个 widget 与 512 KiB。编辑不会调整实际判定区域或时间窗，布局变更不参与计分或回放输入。
- 自定义贴片 `type` 为 `custom_widget`，`instance_id` 使用唯一的 `custom_widget:名称`（名称最多 64 字符）。`props` 可包含 `text`（≤100 字符）和 `image`，例如 `{"image":"mint#disc.png","text":"LIVE"}`。图片仅引用本地已安装包内的 `.png` / `.webp` 文件，不会请求网络地址；Android 可以从已安装包或本地文档添加贴片（按最长边 384 dp 解码，Web 上限 64 张 / 8 MP）。选中多个节点可一起移动、对齐或分布；锁定项不参与批量移动。
- 预设条目字段：`id`、`name`、`slots`（槽位 → `包ID#组件ID`，同包可用 `@self#组件ID`）、`theme`、`layouts`、`params`（按槽位）。profile 字段：`base`、`preset`、`slots`、`layouts`、`theme`、`params`、`layout_snapshots`、`legacy_settings`；Android 保存的是展开后的扁平 profile（写回 `active_profile.json` 的 `params` 等）。
- `layout_snapshots`（profile 顶层）保存 4 屏全部方向的快照，配合 `layouts.<screen> = "builtin#snapshot-<64 位十六进制 sha256>"` 使用；宿主把快照写到 `<filesDir>/skin-layouts/snapshot-<hash>.json`。包作者直接提供 `layouts` 文件即可，不需要这一步。
- Android 的 `skins/<id>/` 存原包，`active_profile.json` 为当前引用，`previous_profile.json` 用于恢复，`presets/`、`layouts/` 存自定义数据；旧 `skin/` 留作恢复。单包导入要求至多一个 `skin.json`，v2 单包文件以 `skin.json` 所在目录为根（允许外层目录）。`.rbpreset.zip` 的根文件是 `preset.json`，含 `schema_version: 1`、`name`、`profile`；附带的依赖包放在 `skins/<id>/`。导出只包含被引用的外部包，排除 `builtin` 与 `builtin-*`；仅在拥有再分发权时附带素材。压缩包条目上限 8192、总计 512 MiB、单个资源 96 MiB（Android 导入/导出限制）。这是预设格式版本，与 `skin.json` 的版本独立。
- Web 预览器把 `.rbpreset.zip` 转成合成包 `preset-<指纹>`，并把 `profile.layout_snapshots` 改写为 `@self#layouts/<screen>.json`；它只接受资源扩展名 `json|png|webp|wav|ogg|ttf|otf` 的包（不接受 Android 允许的 `jpg/jpeg/mp3/flac/aac/m4a`）。

## 校验、诊断与资源边界

在仓库根执行以下命令，输入是解压后的目录。`inspect` 输出解析结果 `catalog`、`groups`、`slots`、`components`、`sprites`、`audio`、`ui`、`animations`、`layouts`、`theme` 与 `warnings`；`validate` 逐个预设解析，要求每个预设的 `warnings` 为空，并以 4096 边长编译合图（单个资源文件上限 64 MiB），不能代替设备上的字体、声音、动画与布局实测。

```sh
cargo run -p rbtools -- skin inspect assets/skin
cargo run -p rbtools -- skin validate assets/skin
cargo test -p rbskin
```

合图只合成当前方案使用的资源：相同文件的相同裁剪区域共用像素，角色保留各自的度量；每张图四边各外扩 2 像素。输出上限 16 MP、边长 4096（Android 固定 4096，Web 为 `min(4096, MAX_TEXTURE_SIZE)`），源图上限 24 MP，sprite 上限 8192，所有被读取源文件的压缩字节预算 128 MiB。超出时优先把角色名全为 `bg_playfield` / `bg_playfield_clear` / `bg_clear_eff` 且最长边大于 256 像素的场地背景按 2 倍逐级缩小，保留原始逻辑尺寸并产生 `downsampled` 警告；不会缩小 HUD 数字或帧表。仍放不下时拒绝发布，保留前一份可用方案。内置回退图集仍单独保留；宿主缓存键包含内容指纹。不要把用户包、缓存、字体或第三方游戏素材提交到仓库。

## 修订记录

- 2026-12-30：按代码更正包 ID、角色语义、解析失败、参数、spritesheet/背景/音频/主题、布局、预设导出与资源边界的过时描述，并补充与[皮肤作者指南](skin-authoring.md)的交叉引用。
- 2026-12-30：补充随包附带的内置可选 v2 皮肤包（`builtin-bar` 扁条音符）及 `builtin-*` 保留包 ID 规则。
- 2026-12-29：按皮肤工坊的组件、预设和布局接口整理，字段以 `crates/rbskin` 及各宿主实际读取规则为准。
