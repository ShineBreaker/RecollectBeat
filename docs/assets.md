# 素材清单与契约

本文档是素材体系的单一真相源：仓库里有什么、玩家能导入什么、运行时按什么顺序加载、
缺了什么降级成什么。

## 1. 仓库内自制素材（可公开分发）

游玩 HUD 字形图集 `crates/rbrender/assets/hud_font.png` 和字形度量表 `crates/rbrender/src/renderer/hud_font_atlas.rs` 来自项目内置字体 `player/app/src/main/res/font/game_serif.ttf`。用 `python3 crates/rbrender/assets/gen_hud_font.py` 重新生成（Pillow、fontTools）。渲染器按目标字高选取相应字号，游玩期间不逐帧生成字形。

仓库不包含任何第三方游戏的原始贴图、音频或字体。入库素材全部可溯源：

| 类别 | 位置 | 来源 |
|---|---|---|
| 游玩区皮肤图集 | `assets/skin/`（`scripts/art/gen_skin_sprites.py` 生成 `sprites/*.svg`，`pack.py` 生成 `atlas.png`/`atlas.json`/`preview.png` 并同步 `viewer/www/ui/atlas.{svg,json}`） | 原创 MD3E × Reflesia 矢量与程序化粒子，确定性打包 |
| 内置可选音符皮肤包 | `assets/skin/packs/builtin-bar/`（`scripts/art/gen_bar_notes.py` 生成 `sprites/bar/*.svg`、打包 `skin.json`/`atlas.png`/`preview-bar.png` 与 `packs/index.json`，并同步 `viewer/www/ui/packs/`） | 原创 MD3E × Liquid Glass 水平扁条音符 v2 皮肤包（51 张 2×/1× 精灵、8 个音符槽位组件与 `bar-notes` 预设） |
| 界面皮肤 SVG | `viewer/www/ui/*.svg`（由 `scripts/art/gen_ui_skin.py` 依据 `DESIGN.md` 生成） | 原创 SVG；`viewer/www/ui/atlas.svg` 是游玩区图集的 SVG 版；`main_change_bt_00/01` 另有 `_en` / `_ja` 多语言变体 SVG |
| 界面皮肤 PNG | `player/app/src/main/assets/ui/*.png` | 由 `player/scripts/rasterize-ui.py` 从上方 SVG 栅格化（清单见 `assets/ui-select/MANIFEST.json`，当前 215 条）；`main_change_bt_00/01` 含基础名（zh-CN）与 `_en` / `_ja` 变体共 6 张 PNG；`difficulty_light.png` 不在该清单，由 `player/scripts/difficulty-light.py` 单独合成 |
| 判定字素材 | `crates/rbrender/assets/lettering.{svg,png}`、`ready.{svg,png}` | 由 `scripts/art/gen_lettering.py` 按 `DESIGN.md` 生成与栅格化 |
| 游戏图标 | `player/app/src/main/res/drawable/ic_launcher_*.xml`、`viewer/www/favicon.svg` | 原创星穹夜幕自适应图标与 Web 图标 |
| 游戏内合成音效 | `assets/sfx/game/*.wav` | `assets/sfx/synth.py` 确定性合成，配方与哈希见 `MANIFEST.json` |
| 界面音效 | `assets/sfx/ui/*.ogg` | Kenney 素材包（CC0-1.0），见 `assets/sfx/CREDITS.md` 与 `MANIFEST.json` |
| 界面衬线字体 | `player/app/src/main/res/font/game_serif.ttf` | 完整霞鹜新致宋（LXGW Neo ZhiSong）字库，IPA Font License 1.0；完整许可文本见 `player/app/src/main/assets/fonts/IPA-LXGWNeoZhiSong.txt` |

全局视觉设计准则与色板/形状规范见 [DESIGN.md](../DESIGN.md)；皮肤精灵的独立绘制说明见 `assets/skin/CREDITS.md`。

内置游玩区图集当前包含 **98 张精灵 / 96 个角色**（`assets/skin/atlas.json` 与 `viewer/www/ui/atlas.json`
一致）。除基础 Tap、Gold、TOP、长按与 Switch 系列外，还提供原生 Vertical Object 精灵角色
（`vo_local`/`vo_opponent`、`vo_gold_local`/`vo_gold_opponent`、`long_head_vo_local`/`long_head_vo_opponent`）
与 Slider 精灵角色（`slider_left_local`/`slider_left_opponent`、`slider_right_local`/`slider_right_opponent`、
`slider_up_local`/`slider_up_opponent`、`slider_body`（92x312）、`slider_end_local`/`slider_end_opponent`），
玩法语义见 [rbplus-format.md](rbplus-format.md) §3.2–3.3。所有精灵均由
`scripts/art/gen_skin_sprites.py` 纯矢量原创生成，不含第三方像素。

多语言皮肤字形只覆盖 `main_change_bt_00/01`（基础名为 zh-CN，`_en` / `_ja` 为英文/日文变体），
生成链路与加载回退顺序见 [i18n.md](i18n.md) §4。界面衬线字体 `game_serif.ttf` 使用完整字库（覆盖
GB2312 简中与 JIS X 0208 日文汉字），仅字体外字符回落系统字体；SVG 栅格化需要构建机安装 SVG 字体栈引用的字体（`LXGW Neo ZhiSong`、
`Noto Serif CJK SC/JP`、`DejaVu Serif` 等），缺失会导致非目标 PNG 哈希漂移。

## 2. 玩家导入素材（运行时由用户提供，仓库不分发）

游戏内容（谱面、皮肤、音效、动画）一律由玩家在设备上导入，网页端在浏览器本地导入；
服务端不预置任何曲库数据。

### 2.1 曲包

一个包就是一个目录（或 ZIP 中的一个目录），结构与 `crates/rbchart` 的
`SongManifest` 一致：

```
<包目录>/
 song.json 必需：id/title/artist/version/levels/charts 等元数据
 notes_<难度>.json 谱面文件（文件名由 song.json 的 charts 映射引用，须位于包目录内）
 audio.<ext> 可选，song.json 的 audio 字段引用
 cover.<ext> 可选，song.json 的 cover 字段引用
```

校验规则（与移动端导入一致）：`charts` 至少一项；谱面/音频/封面文件名不得含路径
分隔符或 `..`，且文件必须真实存在；ZIP 导入只取包根目录下的扁平文件，拒绝不安全路径。
网页端导入入口支持文件夹与 ZIP（见 `viewer/www/importer.mjs`），移动端支持 SAF 文件夹与 ZIP
（`player/.../SongLibrary.kt`），两端语义相同。

### 2.2 皮肤包（ZIP）

新包用 `skin.json` 声明可混搭的组件与预设，详见[皮肤包与布局格式](skin-format.md)。Android 工坊和网页预览器通过 `rbskin` 解析。Android 在 `skins/<id>/` 保留各包，激活时生成独立缓存；旧 `skin/` 留作恢复。下列为旧格式及旧导入器的文件约定：

- `atlas.png`、`atlas.json`、`assets-manifest.json`（只取根级游玩区图集；若 ZIP 仅更新
  `atlas.png` 或 `atlas.json` 其中之一，会自动清理旧的未配对另一半，防止尺寸与坐标错位）
- `ui/<name>.{png,jpg,jpeg,webp}`（界面贴图平铺命名空间；解析时优先判定 `parent == "ui"`，
  因此包内的 `ui/atlas.png` 不会覆盖根级 `atlas.png`。可覆盖内置界面贴图，支持 JPG/WebP 背景图，
  也包含多语言变体名如 `main_change_bt_00_en.png`、`main_change_bt_01_ja.png`。语言为 `en` / `ja`
  时先按变体名走「皮肤覆盖 → 内置素材」查找，未命中再用基础名（zh-CN 基础名）重复同一查找顺序，
  详见 [i18n.md](i18n.md) §4）
- `anim/<name>.anim.json` 与 `anim/textures/<name>/*.png`（外部动画，见 `docs/anim-format.md`）

PNG 解码与容错：Android 端 `decode_png_rgba` 会自动把 RGB、索引色板（含 tRNS）、灰度透明和
16-bit PNG 扩展为 RGBA8，不再因非 RGBA8 整张拒收；`atlas.json` 在进入渲染器前会做尺寸与精灵越界
校验（`validate_skin_manifest`），校验失败时拒绝替换且保留当前皮肤；`load_animations` 按归档与
剪辑逐项容错，单个损坏动画不会中断其余动画加载，问题记录在 `warnings`。

### 2.3 音效包（ZIP）

接受的条目：`hit/<家族>/<名>.ogg` 与 `ui/<名>.ogg` 两棵树（允许整体包一层外目录）。

## 3. 运行时加载顺序

两端一致，每一级缺失落下一级：

1. 玩家导入的素材（Android 应用专属外部目录 `Android/data/<包名>/files` / 浏览器 IndexedDB）；Android 应用直接使用该外部目录，不做内部目录迁移；外部目录为 null、不能创建或不可写时回退内部目录；SAF 文档根提供直接浏览入口；
2. 仓库内置自绘素材（`assets/skin/atlas.{png,json}` 作为双图集渲染的常驻底层兜底，
   导入皮肤缺失的角色逐角色回退到内置图集而非跳回几何兜底）；
3. 程序化几何兜底（纯色块/圆环等），仅在内置图集自身不可用时才触发，不整片失败。

游玩区图集统一用 `atlas.json` 的角色名寻址（`tap_local`、`long_body_local`、`hud_digits`
等），导入图集与自绘图集共享同一契约。Android 端渲染器启动时先装入内置图集（`fallback_atlas`），
再尝试装入导入图集（`atlas`）；若导入图集缺失了某些角色，着色器通过 `FALLBACK_ATLAS` 标志逐精灵
采样内置图集。预览页 `PlayfieldSkinCache` 采用同一双层 `PlayfieldSkinBundle` 语义。
（注：当导入图集已声明组合副环 `SubRing*` 而未拆分 `LineTop*` 时，不会再叠加内置拆分环以免重影。）

**Android 曲库索引（2026-12-29）**：曲包仍以数据根下的 `songs/` 为准，不需要网页端的
`library.json`。应用在私有缓存目录维护 `song-index.bin`，只保存浏览元数据和文件签名，不存成绩。
首次建立、缓存被清除、校验失败、版本或数据根不匹配时，应用在后台重建索引，不改动曲包。
冷启动有可用索引时先显示快照，再核对目录和文件；导入、整理、移动、删除、通过 SAF 写入或应用
回到前台也会触发核对。游玩返回选曲沿用内存快照，不重新扫描。绕过 SAF 且同时保留文件大小和
修改时间的原地改写，单靠文件签名无法识别。

## 4. 本地开发数据根（可选，只写本机）

`viewer/scripts/serve.py` 在本地服务时可把一个用户自备目录当作只读数据根（环境变量
`RB_DATA_DIR`，默认仓库根的 `tmp/recollectbeat/`，该目录已被 `.gitignore` 忽略）：

```
<数据根>/
 library.json 曲库索引（song 列表、sfx 清单）
 fumens/<歌曲>/ song.json + notes_*.json + cover + audio
 skin/atlas.{png,json}、skin/ui/<name>.png
 sfx/ 打击音
 anim/ 外部动画归档
 charts/<版本>/community/ 扁平谱面 JSON 列表（可选）
```

没有数据根时本地服务照常启动，对应功能降级（网页端主要靠页面内导入）。数据根内容
不入库、不要打包分享整个仓库目录。

## 5. 缺失降级矩阵

| 缺失项 | 降级行为 |
|---|---|
| 未导入任何曲包 | 只有合成测试谱面与单文件打开（网页）；Android 曲库为空列表 |
| 未导入皮肤 | 仓库自绘图集（`assets/skin/`）/ 界面 SVG |
| 导入皮肤缺失部分角色 | 逐角色回退至内置自绘图集（`fallback_atlas`），不掉回简陋几何体 |
| 导入皮肤清单校验失败/损坏 | 拒绝导入图集，继续保留当前内置主题；动画逐项跳过并上报 `warnings` |
| 皮肤角色在导入与内置图集中均缺失 | 程序化几何对象 |
| 未导入音效包 | 内置合成音效（游戏内）/ Kenney 界面音效 |
| 字体未覆盖字符（emoji、极罕用字等） | 系统字体回落（Android） |

## 6. 分发边界

- 仓库与发布产物只包含：MIT 代码、自绘素材、CC0 音效、IPA 授权字体、合成音效。
- 任何玩家导入内容都只在玩家设备上，项目不托管、不分发。
- 静态网页部署只发布 `viewer/www`（含构建出的 wasm `pkg/`），不嵌入任何曲库数据；
 内容由访问者在浏览器内导入。
