# RecollectBeat 视觉设计准则（DESIGN.md v2）

本文档定义 RecollectBeat 的全局美术与贴图设计规范。所有游玩区精灵（`assets/skin/sprites/`）、内置字形与量表（`crates/rbrender/assets/`）、选曲与结算界面贴图（`viewer/www/ui/` 与 `player/app/src/main/assets/ui/`）以及游戏启动图标，均以此文档及 `scripts/art/tokens.py` 为单一视觉真相源。

---

## 一、设计哲学：现代扁平为主（85%）× iOS 27 Liquid Glass × Smartisan OS 精工微拟物（15%）× 原版神韵

v2 美术体系旨在彻底摆脱厚重 Web 2.0 塑料反光与生硬矢量剪贴画感，以**当代极简扁平秩序**为基底，在关键触点注入**克制、高品位的精工微拟物与光学玻璃质感**，同时让用户一眼认出原版作品（Reflesia of Eternity，仅作只读风格参考，不提取或复用任何第三方原始素材字节）的独特美学：

1. **现代扁平基底（MD3E 秩序感，约 85%）**：
   - 界面底板采用高明度、低饱和的纯净色面或极轻微单向渐变，靠留白、明度阶梯与 `0.8px–1px` 精细分割线建立清晰的信息层级；
   - 取消厚重多段灰金属边框、取消粗糙虚线框、取消硬切斑马金属渐变。
2. **Smartisan OS 精致微拟物（纸墨、烫金与精密工艺）**：
   - **宣纸 / 美术卡纸**：选曲与结算卡片采用温润象牙棉纸色调（`#FCF9F2` → `#F4EFE3`），辅以 `1px` 顶部受光亮线、柔和微阴影与实体压纹内凹槽（Debossed Flat Slot）；
   - **极简烫金压花**：四角卷草与外框收敛为 `0.9px–1.2px` 纤细拉丝香槟金丝，宛如精装典籍的书角烫金，绝不喧宾夺主；
   - **精密几何切面**：TOP 音符三角、角色翼纹徽章、游戏启动图标采用工整对称的几何微切面与钟表盘刻度韵律。
3. **iOS 27 Liquid Glass（光学通透玻璃质感）**：
   - 难度宝珠、主行动胶囊按钮、游玩区音符与 BigBang 横条采用通透光学玻璃语言：纯净饱和的玻璃核心 + **`1px` 环绕式方向性折射亮边（Specular Rim Hairline）**（左上亮白渐隐至右下柔光）+ 克制的内部通透光韵；
   - **视觉黑名单（明确禁止）**：禁止大块半椭圆白色塑料反光斑、禁止粗重灰黑色外描边、禁止低幼几何剪贴画风景。
4. **原版独特美学灵魂**：
   - 保留高原晴空峡谷（升级为壁纸级空气透视柔焦风景）、羊皮纸手账卡片、四角细金卷草、难度色彩宝石、古典花体书法大首字母（`ARE YOU READY?` / `FULL COMBO` / `EXCELLENT` / `CLEAR` / `FAILED`）、绯红玫瑰 vs 苍穹天蓝双侧通透音符与 *"R"* 徽记。

> **语义约定**：谱面 `side` 仅为谱面半侧标识，不等于屏幕侧或固定颜色；本地色与对手色由运行时 `player_side` 决定，精灵命名中的 `local`/`opponent` 仅对应皮肤角色契约名。

---

## 二、v2 颜色系统（Color Tokens）

所有 hex 色值与 `scripts/art/tokens.py` 保持逐字一致。

### 2.1 Smartisan 暖象牙美术卡纸（Surface & Ink）

| Token | Hex | 用途 |
|---|---|---|
| `surface_lowest` | `#FFFDF9` | 纯净暖白数据槽（BPM / MUSIC / ARTIST / RANK 内凹底） |
| `surface_low` | `#FBF8F1` | 曲目卡片主体、成绩单交替浅行 |
| `surface` | `#F4EFE3` | 详情大面板（`main_base`）、结算主板（`result_base`）主面 |
| `surface_high` | `#EAE2D0` | 封面微凹槽底衬、次级过渡面 |
| `surface_highest` | `#DDD3BC` | 极细结构分割线 |
| `on_surface` | `#262018` | 墨韵深褐（与 `GameTheme.ArcadeInk` `#2A231A` 高度统一） |
| `on_surface_variant` | `#786A54` | 克制字段标签（`BPM` / `MUSIC` / `ARTIST` / `RANK`） |
| `ink_forest` | `#2C4A2B` | 古典黛绿墨色 |

### 2.2 拉丝香槟金（Brushed Champagne Gold）

| Token | Hex | 用途 |
|---|---|---|
| `gold_98` | `#FFFBF0` | 折射高光极点、四芒星芯 |
| `gold_80` | `#E8D29B` | 烫金压花主色、轻细金属高光 |
| `gold_60` | `#C7A65E` | 卡片外框线、细分割圆环 |
| `gold_40` | `#94763B` | 细金丝转折、标题描边 |
| `gold_20` | `#4A3A1B` | 最深古铜阴影（仅用于极细关键轮廓） |

### 2.3 Liquid Glass 行动宝石色

| 角色 | Rim Highlight | Light | Core | Deep |
|---|---|---|---|---|
| **Royal Amethyst（主行动 / 选中）** | `#F5DBFF` | `#B866EB` | `#8A34C9` | `#541B87` |
| **Clear Sapphire（关闭 / 返回）** | `#D6EEFF` | `#4DA3F5` | `#2472D4` | `#14438A` |

### 2.4 游玩区通透语义色（Flat-Glass Playfield）

| 语义角色 | Specular | Light | Core | Rim | Deep |
|---|---|---|---|---|---|
| **Local / Red（绯红琉璃）** | `#FFE6F2` | `#FF70B0` | `#ED2B84` | `#B81562` | `#5C0A32` |
| **Opponent / Blue（苍穹琉璃）** | `#E0F6FF` | `#62C8FF` | `#1894EC` | `#0D64B8` | `#072D61` |
| **Top / Emerald（翡翠星芒）** | `#E6FFE0` | `#6EE87C` | `#27BA50` | `#147F32` | `#0A4019` |
| **Gold / Douji / Switch-ON（流金圣环）** | `#FFF8D6` | `#FFD65C` | `#E8A620` | `#9E690C` | `#4F3304` |
| **Switch-OFF / Miss（秘仪紫晶）** | `#F4E0FF` | `#C478FF` | `#8C3CD6` | `#551C8F` | `#290C4A` |
| **Playfield Nocturne（星穹夜幕）** | — | `#1D2440` | `#151B32` | `#101528` | `#0B0F1E` |

### 2.5 难度语义色（莫兰迪-琉璃平衡）

| 难度键 | Light | Core | Deep | Stroke | Text |
|---|---|---|---|---|---|
| `b` (BASIC) | `#7FE092` | `#2E9E4C` | `#18632D` | `#11451F` | `#1E7536` |
| `m` (MEDIUM) | `#FFD375` | `#DE8A1F` | `#8C4E0B` | `#5C3105` | `#A85E0A` |
| `h` (HARD) | `#FF8E8E` | `#D93B40` | `#85191F` | `#540E12` | `#B32227` |
| `wh` (WHITE HARD) | `#DCA8FF` | `#9342CC` | `#521B80` | `#340F54` | `#7429AD` |

---

### 2.6 从选曲到复盘

竖屏不把分析图压进游玩场地。选曲保留难度宝珠，曲目详情接同谱历史和画像；结算先呈现成绩、再展开复盘。借鉴 RB plus 的信息顺序而非配色与贴图，详见 [iOS 对照与 Android 适配](docs/ui-design.md#移动端成绩与谱面分析)。

复盘沿用 Nocturne 金边弹层，标题保留曲名与难度，香槟金突出评级与目标，粉／青区分双方，同时明确标注 YOU / RIVAL。总览按同一行比较同一指标，偏差与失分用独立刻度，避免把时间、判定权重、技能分混成同一个量。主操作固定在内容滚动区之外。

## 三、五大资产域契约（保持完全向后兼容）

1. **游玩区精灵图集**（`assets/skin/sprites/*.svg` → `assets/skin/atlas.{png,json}` & `viewer/www/ui/atlas.{svg,json}`）：98 张精灵 / 96 角色（含 Vertical Object `vo_*`/`long_head_vo_*` 与 Slider `slider_*` 专属精灵），严格遵守 `crates/rbrender` 行列切分（`hud_digits` 10×4、`hud_labels` 3×2、`life_labels` 4×1、`hit_sparks` 10×3、`hold_loop_sparks` 6×5、`slide_sparks` 10×6、`slide_burst_orbit` 7×2、`slide_burst_embers` 6×2、`miss_sparks` 7×2）。另附内置可选水平扁条音符 v2 皮肤包 `assets/skin/packs/builtin-bar/`（`scripts/art/gen_bar_notes.py` 生成 51 张 2×/1× 精灵并同步至 `viewer/www/ui/packs/builtin-bar/`），按同一 MD3E × Liquid Glass 语汇适配全部 8 个音符与同时押槽位。
2. **内置字形与量表**（`crates/rbrender/assets/{lettering,ready}.{svg,png}`）：严格锁定所有切割矩形与锚点，采用丝滑香槟流金与通透双色玻璃渐变。
3. **选曲 / 结算界面贴图**（`viewer/www/ui/*.svg` → `player/app/src/main/assets/ui/*.png`）：210 张界面 SVG + `difficulty_light.png`（56 帧 46×46）。`bg_select.svg` 采用程序化空气透视柔焦高原晴空底图（JPEG 数据内嵌），其余卡片/按钮/徽章采用纯矢量 Smartisan 宣纸 + Liquid Glass 工艺。
4. **游戏图标**（`ic_launcher_*.xml` & `viewer/www/favicon.svg`）：Smartisan 精密表盘刻度 + 上下纤细光学玻璃判定光弧 + 中央 Liquid Glass 琉璃圆盘与单线 *"R"* 徽记。

---

## 四、全量资产再生与校验流水线

```sh
python3 scripts/art/gen_skin_sprites.py
python3 assets/skin/pack.py
python3 scripts/art/gen_bar_notes.py
python3 scripts/art/gen_lettering.py
python3 scripts/art/gen_ui_skin.py
python3 player/scripts/rasterize-ui.py
python3 player/scripts/difficulty-light.py

cargo fmt --check
cargo test -p rbrender -p rbchart -p rbsim -p rbafp -p rbviewer-core -p rbtime
node viewer/tests/skin.mjs && node viewer/tests/skin-view.mjs && node viewer/tests/architecture.mjs
```
