# 素材管线与清单（单一真相源）

本文是素材体系的**唯一真相源**：原版素材怎么导入、放在哪、谁消费、缺了什么降级成什么。
其他文档引用本文，不再各自维护一份描述。

回答的根本问题：**仓库本体（公开到 GitHub 的那份）不能含任何原版版权素材，那么要让网页端和
正式游戏跑出接近原版的效果，素材如何流入系统、自制部分要做什么规格。**

## 0. 总览：素材管线全景

```mermaid
flowchart LR
    subgraph 本机游戏数据["本机游戏数据（只读）"]
        A1[graphics_rb6/*.ifs<br/>gmobject/gmparts/music/gmframe/<br/>customize/result/cmn/bg/gmbg]
        A2[graphics_jacket2/*.ifs<br/>曲绘]
        A3[sound/2dx* + sys_sd_rb6<br/>曲目音频与打击音]
    end

    subgraph 导出器["导出器（仓库内，只含代码）"]
        B1[export_assets.py<br/>纹理统一导出]
        B2[export_library.py<br/>曲包/音频/打击音]
    end

    subgraph 数据根["数据根 ~/.local/share/recollectbeat（不进库）"]
        C1[skin/atlas.png+json<br/>游玩区角色图集]
        C2[skin/ui/*.png<br/>界面 chrome 平铺命名空间]
        C3[arcade-export/<br/>全量参考转储 --full]
        C4[fumens/ + library.json<br/>+ sfx/]
    end

    subgraph 消费端
        D1[web viewer<br/>/skin/* 映射]
        D2[Android player<br/>外部目录覆盖优先]
    end

    subgraph 仓库内自制兜底["仓库内自制兜底（可公开）"]
        E1[assets/skin/<br/>自绘游玩图集]
        E2[viewer/www/ui/<br/>手绘 SVG chrome]
        E3[assets/sfx/ui/<br/>CC0 界面音效]
        E4[res/font/game_serif*<br/>霞鹜新致宋子集]
    end

    A1 --> B1
    A2 --> B2
    A3 --> B2
    B1 --> C1
    B1 --> C2
    B1 -- "--full" --> C3
    B2 --> C4
    C1 --> D1
    C1 --> D2
    C2 --> D1
    C2 --> D2
    C4 --> D1
    C4 --> D2
    E1 --> D2
    E1 --> D1
    E2 --> D1
    E2 -.PNG 栅格入库.-> D2
    E3 --> D2
    E4 --> D2
```

**两级皮肤规则（全端一致）**：本机数据根有原版导出时优先使用；没有导出时落回仓库内的自制
素材；自制也缺失时程序化几何兜底。原版字节在任何环节都不进 git。

## 1. 素材分类与存放契约

| 类别 | 存放位置 | 能否入库 | 用途 |
|---|---|---|---|
| 原版参考素材 | 本机数据根（`RB_DATA_DIR`/`RB_SKIN_DIR`），由导出器只读导出 | **绝对不能** | 本机对拍、逐帧比对基准、实机视觉 |
| 自制/授权素材 | 仓库内（`viewer/www/`、`assets/`、`player/app/src/main/`） | 可以，须自有版权或明确授权 | 公开分发、替代原版外观 |

数据根布局（web 与 Android 共享同一份）：

```
~/.local/share/recollectbeat/
  library.json             曲库索引（export_library.py 生成）
  fumens/<歌曲>/           曲包：song.json + notes_*.json + cover.png + audio.ogg
  sfx/                     打击音 OGG
  skin/
    atlas.png / atlas.json 游玩区角色图集（note/判定线/HUD 精灵）
    assets-manifest.json   管线级索引：类别、数量、源档案 SHA-256
    ui/
      <name>.png / .jpg    界面 chrome，扁平命名空间，按原版纹理名寻址
      ui.json              每件的尺寸、文件名、来源 archive、源指纹
  arcade-export/           （--full 才有）每 archive 一目录的全量参考转储
```

Android 侧同一布局在应用私有目录 `files/skin/`（`context.filesDir/skin`）：HyperOS 3 拒绝写应用自己的
`Android/data/<pkg>` 外部目录（EACCES），`getExternalFilesDir()` 不可用。部署方式：设置 → 导入 →
皮肤压缩包（SAF），`adb push` 写不进私有目录。

## 2. 统一导出器 `viewer/scripts/export_assets.py`

单一入口，两个模式：

```sh
# curated（默认）：运行时皮肤可消费的全部语义纹理
python3 -I viewer/scripts/export_assets.py

# 全量参考转储：每个 graphics archive 的全部纹理，供逆向/对照（运行时不消费）
python3 -I viewer/scripts/export_assets.py --full

# 两者都做
python3 -I viewer/scripts/export_assets.py --all
```

旧的 `export_skin.py` / `export_ui.py` 已改为转发到此脚本，仅为兼容保留。
曲包/音频/打击音仍由 `export_library.py` 负责（它不是纹理管线）。

### 2.1 游玩区图集 `skin/atlas.{png,json}`

gmobject.ifs + gmparts.ifs 的 200 个精灵打包成 1024 宽 RGBA 图集：

```
atlas.png    1024×N RGBA（高度取 2 的幂）
atlas.json   {"version":2, "atlas":{"w","h"},
              "sprites":{"<原版纹理名>":{"x","y","w","h"}},
              "roles":{"<语义角色>":"<原版纹理名>"},
              "source":{"<archive>":"<sha256>"}}
```

渲染器**按语义角色寻址**（`note_red`、`chain_local`、`douji_normal`、`line_local`…），
原版图集与自绘图集只要角色名一致即可互换——这是 A/B 对照和两级皮肤的机制基础。
角色缺失时渲染器程序化兜底（几何圆环/色块），不会整片失败。

特殊处理（忠实还原原版混合方式）：
- 长条身/开关身是**色键精灵**：近黑像素转透明
- `eff_douji_classic` 保留素材的 RGBA，在游玩场地上加法合成（K115）。旧版导出器曾把亮度写进 alpha，这种图集的暗部会更淡。

内置普通长条另有五个可选角色。`hold_tail_light_red/blue` 采用 130×130 的尾端画布，包含彩光相对半圆尾缘的偏移；五个方核的弧线、洋红/青蓝光晕、细对角射线与白核尺寸按原版 128×100 发射纹理测量重绘（K202）。`hold_loop_sparks` 将 30 个正方形火花图块按六列五行排布，行优先，每两步一帧。`hold_loop_ring`（180×180）及 `hold_loop_glow`（120×120）分别用于旋转高光与缩放光晕。网页和 Android 读取相同的角色；同部位存在外部动画时优先播放外部片段（K157）。

内置场边 MISS 使用两个可选角色。`miss_sparks` 是七列两行的图块，从左至右依次放入 13 个姿态，每格覆盖 240×240 逻辑像素。`miss_flare` 在 180×180 逻辑像素的画布上绘制单次放射光。它们跟随谱步，独立于长条本体的回缩。导入 `gmexp_effect/exp_damage` 后，由片段控制该次金光的全部图层（K159）。

普通击打与 KEEP 共用自绘 `hit_sparks`。十列三行按行序放置 30 个姿态，每步换图，每格覆盖 250×266 逻辑像素。默认普通击打另取 `hit_column`，在接触点上方叠两束光；另一套普通击打和 KEEP 共用火花层。对应的外部 `exp1_just` 和 `exp_keep` 优先（K160）。

- 大小 slide 的两套击打片段均为 60 步。内置版使用 `slide_burst_*` 的光柱、圆环、光芒与火星，投影环按原版遮罩裁去本地平面的左边 1、上边 11 个像素（K163）。
- TOP 指引的绿光柱和四枚箭头由 `top_assist_bg`、`top_assist_line` 组成。每枚箭头有独立的 36 步亮度包络，同时按环可用 `eff_douji_classic` 和红蓝斜圈（K164）。
- Just Collection 圆环的静态原图名是 `ef_jc_ring`，宽条使用 `ef_jc_bigbang_{00,01,02}` 及带 `s_` 的小宽条系列。自绘的七个对应角色是 `collection_ring`、`collection_wide_{big,small}_{0,1,2}`（K165）。
- READY 优先读取 `gmparts/ready`，其次从图集读取 `ready_text_00…03`、`ready_text_all_00…01` 六幅静态图。内置双行字形使用独立纹理，可与只替换部分角色的皮肤同时使用（K166）。
- 内置分数、连击使用 `hud_digits` 的十列四行与 `hud_labels` 的三列两行。导入完整的 `score_as_small_*`、`combo_{big,small}_as_*` 和对应标题时，以每一行的完整性决定使用哪套素材（K167）。


### 2.2 界面 chrome `skin/ui/`（350 件）

扁平命名空间，键即原版纹理名。覆盖 archive 与内容：

| archive | 内容 | 数量级 |
|---|---|---|
| music.ifs | 曲卡底/光/影/选中框、详情面板、难度球与等级数字、筛选排序、BPM 数字 | ~150 |
| gmframe_00.ifs | 游玩框上下栏、难度徽章、ROUND 数字、红蓝宝珠 | ~15 |
| customize.ifs | 设置羊皮纸面板、勾选框、滑杆、选项卡 | ~20 |
| result.ifs | 结算面板、CLEAR/FAILED 字标、胜负标记、AR/分数数字 | ~80 |
| cmn.ifs | 占位曲绘、触摸涟漪帧 | ~30 |
| bg_00/gmbg_00.ifs | 选曲/游玩背景画（JPEG） | 2 |

特殊编码：`bg_select.jpg`/`bg_play.jpg` 是全屏不透明背景，JPEG 比 PNG 小 8 倍且无可见差别。

### 2.3 全量参考转储 `arcade-export/`

`--full` 把 `graphics_rb6/` 每个 `.ifs` 的全部可解码纹理按 `<archive-stem>/<texture>.png`
转储，附 `manifest.json`（纹理数、跳过数、源指纹）。用途：逆向对照、查找未导入纹理、
验证导出覆盖完整性。**运行时任何端都不消费这棵树**；格式不支持（非 argb8888rev）的纹理由
解码器跳过并计数。

## 3. 消费端契约

### 3.1 web viewer

- `/skin/atlas.*`、`/skin/ui/<name>.png`：serve.py 把 `/skin/*` 映射到 `RB_SKIN_DIR`
- UI 双层叠加：原版 PNG 叠在仓库内手绘 SVG（`/ui/<name>.svg`）之上；PNG 404 时 img 自动换 SVG
- 「原版贴图」开关在两份 atlas 间切换；无导出时禁用并恒用自制

### 3.2 Android player

**几何契约（2026-12-03 起生效）**：自制 SVG 与原版导出贴图**共享同一套分数坐标布局**——
Android 皮肤 ZIP 可放入 `anim/music.anim.json` 和 `anim/textures/music/*.png`。选曲页取 `card_select` 根场景，按自身时序播放。网页从曲库根下的同名路径加载。仅提供静态选中框时，两端可用 `ui/card_select.png` 替换底框。框位于曲卡底图下方，内置上下光带的素材为 `card_select_eff_00` 和 `card_select_eff_01`（K161）。

Android 普通选曲还可按难度替换 `music/card_base_{b,m,h,wh}`。静态皮肤的 `card_base_light` 为 326×156，内置金边以自绘 SVG 生成。等级贴图 `main_difas_*_00` 对应 Lv.1，后续顺序递增。

技能率显示（K194）额外使用两组字形与两张按钮牌：`main_skillas_a_{b,m,h,wh}_00…09`（36×32，系数小于 10 的整幅字形）、`main_skillas_b_{b,m,h,wh}_00…09`（20×32，两位数拆位用）以及 `main_change_bt_00`（紫，等级模式下显示）/`main_change_bt_01`（绿，系数模式下显示）。曲卡数字在原版里绑定 `matching` 档案的 `match_card_difas_*`/`match_skillas_*`，导出档案只有占位字形；皮肤可提供真替换，缺图时客户端回落到 `main_*` 字形。内置 SVG 按原版纹理重测绘制：细衬线斜体白填充加家族色描边，等级字填充高约 24px、描边后总高约 28–30px；描边色 BASIC `#005000`、MEDIUM `#804000`、HARD `#501000`、WHITE HARD `#800090`。

难度球在选曲和结算分别从 `anim/textures/music/` 与 `anim/textures/result/` 读取底图 `main_dif_base_*`、标题 `main_dif_title_*` 和每个难度的 16 张等级图。导出器在两包中各补齐这 72 张程序换绑的纹理。静态皮肤可提供 `time_eff_00.png` 至 `time_eff_55.png`。应用自带的 `difficulty_light.png` 由 `player/scripts/difficulty-light.py` 独立绘制，以同样的帧长和混合方式近似原版光纹。完整片段的定位和层序见[动画格式](anim-format.md)。

单张静态光效帧也可独立替换。例如，只在 `ui/` 放入 `time_eff_43.png`，选曲和结算都会在每个周期的第 86、87 步使用它。某个界面的动画纹理目录有同名图片时优先使用该目录的版本。其余步数继续播放内置光纹，或皮肤提供的整张 `ui/difficulty_light.png`。

结算素材包含 `result_base`、`result_base_01` 两种面板，以及 `result_{you,rival}_{red,blue}`、`friend_card_waku_00` 和 `result_rank_l_00…06`。外部可单独替换 PNG，或同时导入带命名槽位的 `result.anim.json`。内置面板、铭牌、相框和等级均在 `viewer/www/ui` 有自绘源文件。布局槽位、遮罩和 60 Hz 时间线的格式见 [动画格式](anim-format.md)。

曲卡的虚线框、封面框、宝珠框位置在两套皮肤里逐像素一致（SVG 几何已按原版实测对齐：
title x 0.444-0.901 y 0.158-0.283、artist y 0.362-0.487、orb x 0.736-0.901 y 0.566-0.901）。
因此客户端的 Compose 偏移只有一套，两边贴图都不会错位。改动 SVG 布局时必须保持这个契约，
改完跑 `guix shell python python-pillow -- python3 player/scripts/rasterize-ui.py` 重新栅格化。

详情面板 `main_base` 同理（752×270 下测得）：框列 x 0.352-0.658，BPM y 0.093-0.170、
MUSIC y 0.241-0.348、ARTIST y 0.419-0.526、DIFFICULTY y 0.596-0.904（内分隔线 y 0.681）。
文本竖直居中、靠左显示，超长走 marquee 滚动——不裁省略号。

覆盖链（每一级缺失落下一级）：

```
设备外部目录 files/skin/          → 原版导出（adb push 部署，不进包不进库）
APK assets/ + res/                → 自制/授权素材（入库，发布安全）
程序化几何                        → 渲染器兜底
```

- 游玩图集：`files/skin/atlas.{png,json}` → `assets/skin/atlas.*`
- 界面 chrome：`files/skin/ui/<name>.png` → `assets/ui/<name>.png`（手写 SVG 栅格入库）
- 字体：`res/font/game_serif{,_bold}.ttf`（霞鹜新致宋 JIS X 0208 子集，IPA 许可，
  重生成 `player/scripts/subset-font.py`）——不参与皮肤覆盖，恒定使用
- 界面音效：`assets/sfx/ui/`（Kenney CC0，21 件，逐件来源见 MANIFEST.json）

### 3.3 曲包素材（`export_library.py` 域）

```
fumens/<歌曲目录>/
  song.json              曲目元信息与难度表
  notes_<难度>.json      谱面（b/m/h/s/w）
  cover.png              曲绘 212×212（可选）
  audio.ogg              曲目音频 Vorbis q4（可选）
sfx/<sys_shot_*.ogg>     打击音（just/great/good 三件套成组才可收录）
```

无音频时墙钟驱动静音播放；无曲绘显示占位徽章。字段校验见 `docs/chart-format.md` §2.6。

## 4. 缺失降级矩阵

| 缺失项 | 表现 | 还能检查什么 |
|---|---|---|
| 全部原版素材 | 自绘集+自制 SVG 界面 | 全部功能 |
| 游玩图集（两级都缺） | 程序化几何 note/环/线 | 运动轨迹、判定时机、60Hz 步进、哈希 |
| 界面 chrome（两级都缺） | 布局与文字仍在，装饰缺失 | 交互流程 |
| 曲绘 | 自制占位徽章 | 浏览/搜索/选择 |
| 曲目音频 | 静音墙钟播放 | 播放条、seek、调速 |
| 打击音 | 音效开关禁用并提示 | 判定事件日志 |
| 谱面 | 无法播放 | —（唯一硬必需） |

## 5. 怎么确认缺什么

```sh
# 管线级索引（类别/数量/源指纹）
cat ~/.local/share/recollectbeat/skin/assets-manifest.json

# 图集与 chrome 数量
ls ~/.local/share/recollectbeat/skin/atlas.{png,json}
ls ~/.local/share/recollectbeat/skin/ui | wc -l    # curated 全量 ≈ 350

# 曲库与曲包校验
ls ~/.local/share/recollectbeat/library.json
RB_LIBRARY_DIR=~/.local/share/recollectbeat cargo test -p rbchart

# 参考转储（如果跑过 --full）
cat ~/.local/share/recollectbeat/arcade-export/manifest.json
```

## 6. 分发边界

- **公开仓库**：只允许本文件、自制合成谱面、自制/授权贴图音频、代码与导出器。提交前
  `git ls-files` 确认没有 `.ifs` 或原版 `.png/.jpg/.ogg`。
- **导出器本身**可以公开：只读本机游戏目录，不含素材字节。
- 素材规格（尺寸、文件名、角色）是事实性接口描述，公开无版权问题；不要把原版贴图截图
  或转描当"示意图"放进文档。

## 7. 原版素材覆盖状态（2026-12-03 现场）

| 领域 | 覆盖 | 说明 |
|---|---|---|
| 游玩区 note/判定线/HUD 精灵 | ✅ curated 200 件 | gmobject+gmparts 全部语义纹理 |
| 选曲/设置/结算/游玩框 chrome | ✅ curated 350 件 | 5 个 archive+背景 |
| 曲绘 | ✅ | export_library 逐曲导出 cover.png |
| 曲目音频/打击音 | ✅ | export_library 转码 OGG |
| 其余 graphics archive（title/opening/tutorial/stamp 等） | ✅ `--full` 转储 | 运行时不消费，参考用 |
| 原版字体（df-*.ttc） | ❌ 不导入 | 版权字体且 UI 已统一霞鹜新致宋；无需求 |
| 语音/BGM（sys_bgm_*） | ❌ 不导入 | 选曲 BGM 在设计文档中明确不做 |

## 参考

- 曲包结构与字段：`docs/chart-format.md` §2.6
- 复用边界与渲染说明：`viewer/docs/reuse.md`、`viewer/docs/hold-rendering.md`
- 对拍方法与统计：`viewer/docs/verification.md`
- 导出器：`viewer/scripts/export_assets.py`（统一入口）、`export_library.py`（曲包）

## 音效目录契约（sfx）

应用数据目录下的 `sfx/` 分两类，全部是用户可替换的外部音效（不进库）：

```
files/sfx/hit/<名字>/just.ogg|wav|mp3|flac   打击音效族：目录名即选择器显示名
files/sfx/hit/<名字>/great.ogg …             （可选 good/long_on/long_loop/long_end/rival）
files/sfx/hit/<名字>.ogg                     单文件快捷形态：三档判定共用同一文件
files/sfx/ui/select.ogg                      UI 覆盖：文件名（去后缀）= 逻辑键
```

- **打击音效**：扫描 `sfx/hit/`。子目录按原版家族规则读取（`just/great/good` 三档，
  缺失的档位回退 `just`）；单文件视为三档同音。`rival` 是对手半场的命中音：缺失时回退同等级音，
  音量为本地的 0.6 倍（沿用 viewer 的混音，原版的对手音量未实测）。原版 14 族对应
  `clap/default1/electro2/hockey/japan/jinglebell/legacy1-5/pawapuro/tabletennis/tennis`。
  `hit_correct`（JUST 正解音）与 `hit_damage` 不是原版家族的一部分，沿用合成音。
- **UI 音效**：逻辑键 `select cycle confirm back error open close decide countdown result_in`。
  `sfx/ui/<key>.<ext>` 存在即覆盖内置 Kenney CC0 音；原版参照映射（近似，凭文件名语义）：
  select=sys_common_cursor / confirm=sys_common_ok / back=sys_common_cancel /
  error=sys_common_ng / open=sys_window_open / close=sys_window_close /
  decide=sys_decide_music / countdown=sys_stage_count / result_in=sys_vox_resultclear1。
- 解码走 symphonia，容器格式不限（ogg/wav/mp3/flac 均可）；导出管线统一转 OGG。

结算的 NEW RECORD 字标在没有完整动画时使用四幅静态 `sc_newrecord_00…03`（位于皮肤的 `ui/` 或 `anim/textures/result/`）。内置 `record_word` 独立绘制衬线字形，可补缺少的颜色。四个姿态以每两逻辑步一换的速度循环。资料来源为普通结算构造器 `0x100f6890` 与 `result/newrecord` 的八帧原素材（K170）。


结算七级字形可按 `ui/result_rank_l_00.png` 至 `ui/result_rank_l_06.png` 单独替换。AAA+ 和 S 共用四角星素材 `ui/clear_star.png`。缺图时使用随应用提供的自绘字形或星光。完整结算动画与静态图的选用顺序及周期见 [动画格式](anim-format.md)。
