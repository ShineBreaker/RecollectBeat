# 素材清单与自制要求

本文回答一个问题：**仓库本体（公开到 GitHub 的那份）不能含任何原版版权素材，那么要让网页端和正式游戏跑出接近原版的效果，还需要自己实现哪些素材、做到什么规格。**

素材分两类，任何时候都不要混淆：

| 类别 | 存放位置 | 能否入库 | 用途 |
|---|---|---|---|
| 原版参考素材 | 本机数据根（`RB_DATA_DIR` / `RB_SKIN_DIR`），由 `viewer/scripts/export_*.py` 只读导出 | **绝对不能** | 本机对拍、逐帧比对基准 |
| 自制/授权素材 | 可以放进仓库（`viewer/www/` 或 `assets/`） | 可以，须自有版权或明确授权 | 公开演示、替代原版外观 |

当前仓库的界面皮肤是自制素材：`viewer/www/ui/` 下有一套**参考原版视觉体系重新手绘的 SVG**
（羊皮纸面板、金饰卷草、难度宝珠、水晶按钮），随页面分发，没有任何原版字节。本机导出的原版
PNG（`/skin/ui/*.png`）叠在 SVG 之上：存在时覆盖显示，便于与原版 A/B 对照；没有导出时 SVG
就是完整皮肤，不再退化成纯色 CSS。游玩区的 note/判定线仍沿用旧规则：有 atlas 用原版贴图，
没有则是几何示意。

## 0. 快速索引

| 素材 | 是否必需 | 当前来源 | 仓库内现状 | 缺失时表现 | 自制优先级 |
|---|---|---|---|---|---|
| 谱面 JSON | **必需** | 社区自制 / `viewer/tests/fixtures/synthetic.json` | 合成谱面已入库 | 无谱可播 | 已有 |
| 判定对象与判定线 atlas | 可选 | 原版 `gmobject.ifs` / `gmparts.ifs` | 无 | 几何色块示意 | **P1**（自绘集已入库 `assets/skin/`，为 APK 内置兜底；Android 与 web 一致优先用数据根导出） |
| 曲绘 `cover.png` | 可选 | 原版 `graphics_jacket2` | 无 | 曲卡无图 | P1（占位图） |
| 曲目音频 `audio.ogg` | 可选 | 原版 `sound/2dx*` | 无 | 静音，墙钟驱动 | P1（需授权音频） |
| 打击音 `sfx/*.ogg` | 可选 | 原版 `sys_sd_rb6` | 无 | 关闭打击音 | P2（可合成） |
| 界面音效 `assets/sfx/ui/*.ogg` | 可选 | Kenney（CC0） | 21 件 | 静默 | P2（已入库） |
| 界面贴图 `ui/*.svg` | 可选 | **自制 SVG（已入库）** | `viewer/www/ui/` 92 件 | —（自制即默认） | 已完成 |
| 字体 | 可选 | 系统字体 | 无 | 系统 serif/mono | 不需要 |
| 背景画 `bg_select.jpg` | 可选 | 原版 `bg_00.ifs` | 无 | CSS 渐变 | P2 |

优先级含义：**P0** 缺了核心流程跑不起来；**P1** 影响肉眼判断渲染是否正确；**P2** 只影响观感。

## 1. 判定对象与判定线 atlas

### 1.1 文件契约

导出器 `viewer/scripts/export_skin.py` 产出两个文件到 `RB_SKIN_DIR`（默认
`~/.local/share/recollectbeat/skin`）：

```
atlas.png    1024×1024 RGBA，等宽 1024 打包，高度向上取到 2 的幂
atlas.json   {"version":1, "atlas":{"width":1024,"height":1024},
              "sprites":{"<原版纹理名>":{"x","y","w","h"}},
              "roles":{"<语义角色>":"<原版纹理名>"}}
```

页面加载 `/skin/atlas.json` 与 `/skin/atlas.png`；任一 404 就保持几何示意。自制 atlas 只要遵守
同样的 JSON 结构，页面不需要改代码。

### 1.2 角色表（45 个 role，实测尺寸）

| 分组 | role | 当前映射的原版纹理 | 尺寸 |
|---|---|---|---|
| 普通 note | `tap_local` / `tap_opponent` | `obj_normal_red` / `_blue` | 72×72 |
| 滑条 | `slide_local` / `slide_opponent` | 复用普通 note 纹理 | 72×72 |
| 顶部 note | `top_local` / `top_opponent` | `obj_top_red` / `_blue` | 72×72 |
| 金色 note | `gold_local` / `gold_opponent` | `obj_gold_red` / `_blue` | 72×72 |
| 小 wide | `wide_small_local` / `wide_small_opponent` | `obj_bigbang_small_*` | 240×72 |
| 大 wide | `wide_big_local` / `wide_big_opponent` | `obj_bigbang_big_*` | 360×72 |
| 长条头 | `long_head_local` / `long_head_opponent` | `long_head_*` | 72×72 |
| 顶部条头 | `long_head_top_local` / `long_head_top_opponent` | `long_head_top_*` | 72×72 |
| 长条身 | `long_body_local` / `long_body_opponent` / `long_body_top` | `long_body_*` | 92×312 |
| 长条尾 | `long_tail_local` / `long_tail_opponent` / `long_tail_top` | `long_tail_*` | 72×72 |
| 尾背景 | `long_tail_bg_local` / `_opponent` / `_top` | `long_tail_bg_*` | 72×72 |
| 开关尾 | `switch_tail_local` / `_opponent` / `_top` | `long_tail_switch` | 72×72 |
| 开关尾背景 | `switch_tail_bg_local` / `_opponent` / `_top` | `long_tail_bg_switch` | 72×72 |
| 开关头 | `switch_head_on` / `switch_head_off` | `swich_on` / `swich_off_00` | 72×72 |
| 开关身 | `switch_body_on` / `switch_body_off` | `swich_long_body_on` / `_off` | 92×312 |
| 链 | `chain_local` / `chain_opponent` | `eff_chain_red` / `_blue` | 24×46 |
| 同时押环 | `douji_ring` / `douji_ring_classic` | `eff_douji_normal` / `_classic` | 102×102 / 136×136 |
| 判定线 | `judge_line_local` / `judge_line_opponent` | `line_normal_red` / `_blue` | 798×12 |
| 判定线背景 | `judge_bg_local` / `judge_bg_opponent` | `line_normal_*_bg` | 798×72 |
| 顶部辅助 | `top_assist_bg` / `top_assist_line` | `top_assist_bg` / `top_assist_line` | 74×200 / 68×62 |

注意：原版没有独立的 slide 贴图，滑条复用普通 note 的贴图，宽度差异是判定规则而非贴图；自制时
可以给 slide 单独画一张，`atlas.json` 的 `roles` 里把 `slide_local` 指向它即可，不需要改 Rust。

### 1.3 最小自制集（P1）

> 2026-12-02：**自绘集已入库** `assets/skin/`——手写 SVG（`sprites/`）+ `pack.py`
> （rsvg-convert 光栅化 + Pillow 打包，输出确定），覆盖全部 role 含 `sub_ring_up`/`sub_ring_down`。
> 缺 7 个原版对照 role（`wide_small/big_*`、`douji_ring_classic`、`top_assist_*`），渲染器有回退。
>
> **两级皮肤策略（web 与 Android 一致）**：本机数据根有原版导出 atlas 时优先使用——
> web 读 `RB_SKIN_DIR`，Android 读应用外部数据目录 `files/skin/atlas.{png,json}`
> （导出物只留在设备上，随曲包一样不进库不进包）；没有导出时 web 用几何示意、Android 用
> APK 内置自绘集。部署导出到 Android：`adb push` 两个文件到
> `/sdcard/Android/data/io.recollectbeat.player/files/skin/`。


只要 12 个 role 就能覆盖主要视觉判断，其余可以暂时让 `atlas.json` 不写（加载器按 missing 处理，
对应对象回退到几何色块）：

```
tap_local, tap_opponent
long_head_local, long_head_opponent, long_body_local, long_body_opponent
long_tail_local, long_tail_opponent
judge_line_local, judge_line_opponent
chain_local, chain_opponent
```

自制建议：按上表尺寸画纯色圆角矩形 + 描边即可，本地/对手用暖红与冷蓝区分，保持透明背景，
打包成 1024 宽的 PNG。色彩不必贴近原版；重点是形状边界与判定线位置，方便对照运动轨迹。

## 2. 界面贴图

### 2.1 自制 SVG 皮肤（仓库内）

`viewer/www/ui/` 按原版贴图文件名一对一提供 `.svg`：`card_base_b/m/h/wh`、`card_select`、
`card_dif_base_*`、`main_base`、`main_decide_bt_base`、`main_dif`、`main_dif_title`、`main_difas_*`、
`main_dif_base_*`、`main_dif_select`、`mj_none/mjs_none`、`select_close_bt`、`bg_select`。
所有图形都是手写路径：卷草、宝珠、徽章与背景风景只参考原版的构图与配色语言，不临摹具体曲线，
可以安全入库。

加载优先级（原版存在时仍能 A/B 对照）：

- CSS 背景：`url("/skin/ui/x.png")` 叠在 `url("/ui/x.svg")` 之上，PNG 不透明，存在即覆盖；
- `<img>`（难度大字/横幅/等级数字）：`skin.mjs` 的 `installUiFallback` 在加载失败时把
  `/skin/ui/<名>.png` 换成 `/ui/<名>.svg`；
- `--card-select-url` 的洋红淡化处理只作用于原版 PNG blob，SVG 选中框不需要处理。
- 游玩区贴图：`SkinView` 启动时同时解码原版 PNG atlas（如果有导出）与仓库内 `ui/atlas.svg`。
  设置里的「原版贴图」开关在两者之间切换——勾选是原版，取消是自制 SVG；没有导出时开关禁用，
  恒定使用 SVG。几何色块兜底只在两份 atlas 都解码失败时出现，UI 不再可达。

### 2.2 原版导出契约

`viewer/scripts/export_ui.py` 产出 `RB_SKIN_DIR/ui/` 下 124 个 PNG/JPG，文件名固定，`viewer/www/style.css`
与 `viewer/www/main.js` 按文件名直接引用。缺任何一个文件，对应的 CSS 背景与装饰就不显示，
文字与布局仍由 DOM 排布——现在缺的部分由自制 SVG 补上，界面始终完整。

### 2.3 分组表

| 组 | 文件（模式） | 数量 | 典型尺寸 | 用途 | 必需性 |
|---|---|---|---|---|---|
| 曲卡底 | `card_base_{b,m,h,wh}.png` | 4 | 322×152 | 难度卡片羊皮纸底 | P2 |
| 曲卡光/影 | `card_base_light.png`、`card_base_sdw.png` | 2 | 326×156 / 330×160 | 卡片高光与投影 | P3 |
| 选中框 | `card_select.png` | 1 | 318×160 | 当前选中卡片的金框 | P1（选中态可辨） |
| 难度球 | `card_dif_base_{b,m,h,wh}.png` | 4 | 52×52 | 卡片上的难度小球 | P2 |
| 难度大字 | `main_dif_{b,m,h,wh}.png` | 4 | 92×16 | 顶部难度名 | P3（可用文字） |
| 难度小标 | `main_dif_title_{b,m,h,wh}.png` | 4 | 50×24 | 球上方小标 | P3 |
| 难度球底 | `main_dif_base_{b,m,h,wh}.png` | 4 | 58×58 | 大球底 | P2 |
| 等级数字 | `main_difas_{b,m,h,wh}_{00..15}.png` | 64 | 36×32 | 球内等级数字 0–15 | P3（可用文字） |
| 主面板 | `main_base.png` | 1 | 752×270 | 曲目详情面板 | P2 |
| 决定按钮 | `main_decide_bt_base.png` | 1 | 230×80 | DECIDE 按钮底 | P2 |
| 难度选择 | `main_dif_select.png` | 1 | 78×62 | 难度切换装饰 | P3 |
| 信息条 | `info_base.png` | 1 | 738×48 | 曲目信息条 | P3 |
| 上下框 | `frame_up.png`、`frame_down.png` | 2 | 798×174 / 798×232 | 游戏内木质边框 | P2 |
| 设置面板 | `a_base_bg_00/01`、`b_base_bg_00` | 3 | 694×198 / 694×118 / 294×420 | 设置浮层羊皮纸 | P3 |
| 滑杆/勾选 | `a_slider`、`a_volume_line`、`c_object_slider`、`c_object`、`b_check_back/front` | 6 | 10×26 … 72×72 | 音量/对象大小滑杆与勾选 | P3 |
| 设置选中 | `c_bt_sel`、`c_ar_bt_sel`、`b_torina_sel`、`icon_sel` | 4 | 196×138 / 206×48 / 76×88 | 选项卡选中框 | P3 |
| 筛选排序 | `sort_base`、`sort_select_base`、`position_base`、`position_point`、`shibori_bt_select_*` | 7 | — | 筛选/排序按钮 | P3 |
| 占位曲绘 | `mj_none.png`、`mjs_none.png` | 2 | — | 无曲绘时的占位图 | P2 |
| 背景 | `bg_select.jpg` | 1 | 768×1360 | 选曲界面背景画 | P2（可用 CSS 渐变） |

### 2.4 最小自制集（已完成）

上表 P1/P2 的卡片、面板、宝珠、按钮与占位曲绘都已有 SVG 版本（`viewer/www/ui/`）。
`frame_up/frame_down`、设置面板内部装饰（`a_base_bg`、滑杆、勾选）与筛选排序贴图页面没有引用，
暂未制作；如果将来前端用到它们，按同样的命名映射补 SVG 即可。

## 3. 曲包素材

目录结构以 `docs/chart-format.md` §2.6 为准：

```
fumens/<歌曲目录>/
  song.json              曲目元信息与难度表
  notes_<难度>.json      谱面（b/m/h/s/w 等）
  cover.png              曲绘（可选）
  audio.ogg              曲目音频（可选）
sfx/<sys_shot_*.ogg>     打击音（可选，全局共用）
library.json             曲库索引（导出器生成，不入库）
```

### 3.1 曲绘 `cover.png`

- 实测原版导出尺寸：**212×212 RGBA PNG**；
- 自制：任何自有版权/授权的方图，建议 212×212 或 512×512（页面按方图缩放）；
- 没有曲绘时曲卡显示纯色占位，`song.json` 的 `cover` 写 `null`；
- 不可使用游戏内曲绘，除非该作品本身允许再分发。

### 3.2 曲目音频 `audio.ogg`

- 编码：**Vorbis**，`ffmpeg -c:a libvorbis -q:a 4`（质量 4，约 128 kbps 量级）；
- 时长必须覆盖谱面末尾，页面用 `AudioContext.currentTime` 做权威时钟；
- 没有音频时自动退回 `performance.now()` 墙钟，播放与判定仍正常，只是静音；
- 自制/授权音源即可，不需要匹配原版 BPM 文件（BPM 在 `song.json` / 谱面里）。

### 3.3 打击音 `sfx/*.ogg`

导出器把 `sys_shot_<stem>.sd9` 转成 `sys_shot_<stem>.ogg`，按后缀归组；页面从
`/library/sfx/<文件名>` 加载。一个 set 至少要同时有 `just` / `great` / `good` 才会被收录。事件键固定，
自制时按这些键各给一个短音：

| 键 | 触发时机 |
|---|---|
| `just` / `great` / `good` | 对应判定 |
| `long_on` / `long_loop` / `long_end` | 长条开始 / 保持 / 结束；`long_end` 缺失时回退到 `just` |
| `rival` | 对面侧命中 |
| `special.<stem>` | 后缀不匹配上述规则的打击音，原样记录，不参与 set |

最少 3 个（`just` / `great` / `good`）就能组成一个可用 set；全部用合成音（正弦衰减、短噪声）即可，
不需要采样原版。没有打击音时页面关闭音效并给出提示，不影响播放。

### 3.4 界面音效（CC0）

游戏界面的点击、确认、返回、开关、选择、错误与光标移动音已按用途挑选并入库，目录为
`assets/sfx/ui/`。当前共 21 个 OGG，约 169 KiB，全部来自 Kenney 的
[Interface Sounds](https://kenney.nl/assets/interface-sounds) 与
[UI Audio](https://kenney.nl/assets/ui-audio)，两包均以 **CC0-1.0** 发布。CC0 允许商用、修改与
再分发，且不要求署名；逐文件来源、作者、许可证、下载日期、SHA-256 与用途记录在
`assets/sfx/ui/MANIFEST.json`，整体说明见 `assets/sfx/CREDITS.md`。

入库时只复制挑中的 OGG 文件，不搬运整个 Kenney 原包，也不含任何原版游戏音频。判定音、长条、
倒计时与结算音尚未入库，计划按 §3.3 的事件键自行合成。

### 3.5 谱面与 `song.json`

- 谱面是社区自制格式，属于"内容"而不是"贴图素材"，可以入库（`viewer/tests/fixtures/synthetic.json`
  就是自制样例）；
- `song.json` 的字段与校验见 `docs/chart-format.md` §2.6 和 `crates/rbchart/src/package.rs`；
- 曲包里 `notes_<难度>.json` 的文件名是固定的，页面与导入器都按这个名字找。

## 4. 字体与文字

页面只用系统 `serif` / `monospace` 字体栈，没有 `@font-face`，不需要任何字体文件。原版贴图里烘焙
的日文按钮文字（如 `frame_dif_*`）本来就不导出，界面文字由 DOM 绘制，便于本地化与动态数值。

## 5. 缺失时的降级矩阵

| 缺失项 | 页面表现 | 还能检查什么 |
|---|---|---|
| 全部原版素材 | 几何色块 note + 自制 SVG 界面 | 谱面解析、运动轨迹、判定时机、60 Hz 步进、哈希 |
| atlas（对象/判定线） | note 与判定线为抽象色块 | 对象位置、长条长度、同时押环位置 |
| 原版 UI 贴图 | 无影响：界面用仓库内自制 SVG | 布局、筛选、排序、难度切换 |
| 曲绘 | 曲卡显示自制占位徽章 | 曲库浏览、搜索、谱面选择 |
| 曲目音频 | 静音播放，墙钟驱动 | 播放条、seek、A–B 循环、调速 |
| 打击音 | 音效开关禁用并提示 | 判定事件日志 |
| 曲库索引 | 左侧只列文件，或拖入单个 JSON | 单谱面播放 |
| 谱面 fixture | 无法播放任何内容 | —（这是唯一的硬必需项） |

## 6. 怎么确认缺什么

```sh
# 对象/判定线 atlas 是否就绪
ls "$RB_SKIN_DIR/atlas.json" "$RB_SKIN_DIR/atlas.png"

# 界面贴图数量（完整导出是 124 件）
ls "$RB_SKIN_DIR/ui" | wc -l

# 曲库索引与曲包
ls "$RB_LIBRARY_DIR/library.json"
ls "$RB_LIBRARY_DIR/fumens" | wc -l

# 曲包结构校验（含 song.json 字段）
RB_LIBRARY_DIR="$RB_LIBRARY_DIR" cargo test -p rbchart
```

页面左下角状态栏会显示 `skin N sprites` 或 `未导出（几何示意）`；没有曲库时曲库面板给出文件
选择器与拖放入口。

## 7. 分发边界

- **公开仓库**：只允许出现本文件、自制合成谱面、自制贴图/音频（自有版权），以及代码与导出器；
  提交前用 `git ls-files` 确认没有 `.png` / `.jpg` / `.ogg` / `.ifs` 形态的游戏素材。
- **导出器本身**可以公开：它只读本机游戏目录，不包含任何素材字节。
- 素材清单的规格（尺寸、文件名、role）是事实性接口描述，公开没有版权问题；但不要把原版贴图
  截图或转描图当作"示意图"放进文档。

## 参考

- 曲包结构与字段：`docs/chart-format.md` §2.6
- 复用边界与渲染说明：`viewer/docs/reuse.md`、`viewer/docs/hold-rendering.md`
- 对拍方法与统计：`viewer/docs/verification.md`
- 导出器：`viewer/scripts/export_skin.py`、`export_ui.py`、`export_library.py`
