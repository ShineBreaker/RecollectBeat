# 皮肤工坊：包格式、预设与布局

本文面向玩家和皮肤作者。Android 负责制作与调整布局；Web 预览器负责导入、切换和验证，不提供拖拽编辑。可直接使用内置原创素材，不需要外部游戏文件。

## 玩家入口

1. 在 Android 选曲页打开设置，进入皮肤工坊（也可在设置的「音符与判定」卡片内直接切换内置圆形／扁条音符）。在包管理页导入一个 ZIP。导入后可整包应用，也能按组件混用多个包。包 ID 是稳定标识，不要用同一 ID 导入不同内容。应用随包附带内置可选 v2 包（如 `builtin-bar` 扁条音符），可直接混搭或整组切换；以 `builtin-` 开头的包 ID 为内置保留，不接受外部导入覆盖，也不会被导出为外部依赖。
2. 在混搭页展开分组，选择整组或单个槽位，再打开参数面板。更换长按条不要求一起更换普通音符、判定字或打击音。选择内置表示显式恢复；可关闭的特效另有关闭项。
3. 在预设页保存当前组合。套用另一份预设前可只选一组或几个槽位；未选项保留。分享时优先只导出配置，接收者需要安装相同 ID 的依赖包。仅在拥有再分发权时勾选附带素材。
4. 在布局页选游玩、选曲、准备或结算。游玩中也可先暂停，再在当前画面上进入编辑。编辑不会调整实际判定区域或时间窗。逐屏、逐方向保存，避免横屏位置覆盖竖屏。

## 28 个槽位与四屏布局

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

槽位是选择单位，不等于图片数量。一个组件可只提供部分角色，如 `note.hold` 仅提供 `long_body_local` 和 `long_body_opponent`。v1 图集中的 `local` / `opponent` 是历史角色名，音符颜色看谱面侧；不要用屏幕上下半场猜玩家的谱面侧。`effect.per_side` 的 `local` / `opponent` 区分下、上半场效果。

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

包 ID 建议使用字母或数字开头的 ASCII 字母、数字、点、下划线和连字符，不超过 96 字符，保留 `builtin`。避免路径重名、大小写冲突、符号链接、绝对路径与 `..`。所有路径相对包根，用 `/` 分隔；引用其他已安装包的**组件**用 `包ID#组件ID`，同包可以用 `@self#组件ID`。不执行包内代码，不从网络自动补依赖。

- `sprites` 的键与 `assets/skin/atlas.json` 的角色或渲染器接受的字形名一致。值可以是路径，或含 `src` 的对象。`rect: [x,y,w,h]` 从源图按像素裁切；`logical_size` 指渲染逻辑尺寸，优先于 `dpi_scale`。滤镜 `nearest` / `linear`，混合 `alpha` / `add`。图片尺寸和触控判定无关。便携源格式为 PNG；平台可先将 WebP 转 PNG。
- 旧式 `atlas.json` + `atlas.png` 成对导入，也支持原有 `ui/` 覆盖、`anim/` 归档。兼容适配只登记清单，不改原文件。已知旧归档按语义拆分，未映射的辅助场景不会自动绘制。`v2` 的 `sprites` 可以直接引用 `atlas.png` 的裁剪矩形，不必先手工切成小图。
- 同一槽的显式引用优先于预设/基础包，优先于内置。选中的组件缺少某一幅图时，沿用渲染器逐角色内置及几何回退。组合 TOP 环与拆分环互斥。导入错误和缺依赖应查看诊断，不要把回退当成自制效果已生效。

## 效果与声音

以下是一个 `components` 数组元素。`frames` 左闭右开，`fps` 表示每秒取多少格，播放由逻辑步进驱动。另一组件可复用同一张图的其他区间。`exclusive` 为真时，播完不会突然闪回内置火花。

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

- 可在组件 `animations` 中按语义角色声明 `{"JudgeJust":{"archive":"mint","scene":"letter","proj_mode":"upright_text"}}`。同一包提供 `anim/mint.anim.json` 与 `anim/textures/mint/*.png`，详见[动画格式](anim-format.md)。只引用自己创作或有权使用的素材。场地平面用 `planar`，直立特效用 `upright`，文字用 `upright_text`，屏幕空间用 `screen`。支持的角色对应 `rbrender::animation::Role`，不是任意脚本入口。
- 双态场地：歌曲封面可以作为全屏底图，显式选择的场地背景画在其上方。在 `stage.backdrop` 组件中声明 `"backdrop":{"engine":"layered_image","normal":"sky.png","clear":"morning.png","clear_overlay":{"src":"glow.png","blend":"add"},"hide_procedural_decor":true}`。状态来自现有玩法场景，皮肤不能重定义通关规则。
- `audio` 按声音事件映射。打击键 `hit_just`、`hit_great`、`hit_good`、`rival`；特殊事件 `long_on`、`long_loop`、`long_end`、`bigbang`、`bigbang_rival`、`damage`、`hit_correct`。循环缺失时不使用普通敲击声替代。语音示例 `"audio":{"countdown":{"src":"sfx/start.ogg","align":"end_at_song_start","offset_ms":0,"gain":0.8}}`，对齐的是歌曲起播，不是第一颗音符。建议使用 Ogg Vorbis / WAV。
- `ui.chrome` 的 `ui` 将不含扩展名的键映射到文件，如 `{"bg_select":"ui/night.png"}`。预设的 `theme` 直接指定 `theme.json`，其中 `colors` 为颜色键值，`font_serif` / `font_numeric` 为包内字体路径，`nine_slice` 按图名给出 `[左,上,右,下]` 源像素边距。保留系统字体回退和安全区，不能通过皮肤替换应用行为。

## 布局与预设

`skin.json` 中的预设可写 `"layouts":{"gameplay":"layouts/play.json","result":"layouts/result.json"}`。`play.json` 示例：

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

`anchor` 是宿主矩形的锚点，`origin` 是组件自身的对齐点。支持 `top_left` 到 `bottom_right` 九宫格，中心为 `center`。偏移默认以 dp（网页为 CSS px）计，`size_unit` / `offset_unit` 可为 `fraction_of_safe`。`playfield` 使用 768×1360 场地参考坐标。关键操作节点强制保留，旋转后检查可用区域。每屏有 `portrait` 与 `landscape`，游玩另有 `gameplay.dual`。局内判定字的编辑框控制投影锚点，不会移动实际判定线。布局变更不参与计分或回放输入。

自定义贴片的 `type` 为 `custom_widget`，`instance_id` 使用唯一的 `custom_widget:名称`。`props` 可包含 `text` 和 `image`，例如 `{"image":"mint#disc.png","text":"LIVE"}`。图片仅引用本地包，不会请求网络地址。Android 可以从已安装包或本地文档添加贴片。选中多个节点可一起移动、对齐或分布；锁定项不参与批量移动。

Android 的 `skins/<id>/` 存原包，`active_profile.json` 为当前引用，`previous_profile.json` 用于恢复，`presets/`、`layouts/` 存自定义数据；旧 `skin/` 留作恢复。`.rbpreset.zip` 的根文件是 `preset.json`，含 `schema_version: 1`、`name`、`profile`；附带的依赖包放在 `skins/<id>/`。这是预设格式版本，与 `skin.json` 的版本独立。

## 校验与资源边界

在仓库根执行以下命令，输入是解压后的目录。`inspect` 列出实际选择、资源来源和告警；`validate` 用共享解析器与 PNG 合图器检查本地预设，不能代替设备上的字体、声音、动画与布局实测。

```sh
cargo run -p rbtools -- skin inspect assets/skin
cargo run -p rbtools -- skin validate assets/skin
cargo test -p rbskin
```

仅合成当前方案使用的资源。相同文件的相同裁剪区域共用像素，角色保留各自的度量。合图四边各外扩 2 像素，宿主缓存键包含内容指纹。若超出设备尺寸或 16 MP 总预算，编译器优先按比例缩小场地背景，保留原始逻辑尺寸，警告写在编译清单 `warnings`。不会缩小 HUD 数字或帧表；仍放不下时拒绝发布，保留前一份可用方案。内置回退图集仍单独保留。不要把用户包、缓存、字体或第三方游戏素材提交到仓库。

## 修订记录

- 2026-12-30：补充随包附带的内置可选 v2 皮肤包（`builtin-bar` 扁条音符）及 `builtin-*` 保留包 ID 规则。
- 2026-12-29：按皮肤工坊的组件、预设和布局接口整理，字段以 `crates/rbskin` 及各宿主实际读取规则为准。
