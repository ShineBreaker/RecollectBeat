# UI 设计规格

本文档记录客户端界面布局与功能的实施规格（选曲、カスタマイズ、READY、游玩画面）。
拿不准的一律标注「未知/近似」，不许猜。

## 一、界面事实清单

### 选曲（MUSIC SELECT）
- 顶部横幅：左「MUSIC SELECT」标题、右「ROUND 1ST」、最右蓝色水晶球倒计时（TIME 69）。
- 玩家卡条：1P 中央角色立绘 + 两侧空位面板（対戦占位），下方排序胶囊「トータルスコア順」。
- 中央信息面板：左侧封面大图，右侧 BPM / MUSIC / ARTIST / DIFFICULTY 字段，
 难度用**彩色宝珠按钮**（BASIC 绿、MEDIUM 黄橙、HARD 红、WHITE HARD 白），
 选中难度等级数字放在宝珠内；右下大紫胶囊「この楽曲で遊ぶ」。
- 分类标签行：あ行/か行/さ行…十行索引 + 全ての楽曲 + タイトル順。
- 曲面板：2 列网格，每格封面小图 + MUSIC/ARTIST/DIFFICULTY + 难度宝珠（小号）。
- 底部：カスタマイズ / マッチング待ち一覧 两个胶囊。

### カスタマイズ（四页）
- 页 1：クリアゲージ（スタンダード/ハード）；AR 表示（スタンダード/ペース/ハザード）；
 オブジェクトサイズ滑条（-3..+1，MINI..MAX）；同時押しエフェクト（スタンダード/クラシック）。
- 页 2：オブジェクトショット音（14 种音色网格 + 音量）；選曲 BGM；爆発エフェクト
 （デフォルト/マイルド）；ステージフレーム；ステージ背景 + 明るさ調整。
- 页 4：ビッグバンオブジェクト演出（画面震动开/关）；ライバル側オブジェクト表示（开/关）；
 **TOPオブジェクトアシスト（开/关）**；シンボルスタンプ音声。
- 重要事实修正：**同時押し效果**的标准样式截图显示——同时刻物件**套金环**且物件间
 **有粉色横贯光束相连**；クラシック为粉紫色放射光晕。之前只画了金环，缺连接光束。
- **TOP オブジェクトアシスト**与 TOP 物件联动，正是 lane guide 的官方名称与开关（Q-R 部分解决：
 有独立开关，默认开；具体出现时机仍未采样）。

### READY 画面
- 顶部 YOU/RIVAL 卡（角色+GRADE+CLASS）。
- 中央面板：左封面，右 MUSIC/ARTIST/DIFFICULTY + 等级宝珠，中下紫胶囊「プレーを始める」。
- 右侧竖排三个设置：**JUST COLLECTION**（ON/OFF）、**ハイスピードオプション**（− ×2.4 ＋ 步进）、
 **カラーセレクト**（粉宝珠 / RANDOM 灰宝珠 / 蓝宝珠 三圆钮）。
- 底部シンボルスタンプ（对战表情，1P 模拟器不做）。

### 游玩画面（MEDIUM 实测帧）
- 顶栏：紫胶囊曲名居中，左「ROUND 1ST」右「DIFFICULTY MEDIUM」，镶金边。
- 分数居中：大字青色 RIVAL SCORE（上）、粉色 YOUR SCORE（下）、COMBO 计数上下各一。
- **JUST REFLEC GAUGE**：上下半场各一条细横条（上蓝下粉）。
- **CLEAR GAUGE**：下半一条带 CLEAR ZONE 刻度与百分比（71.4%）。
- 判定计数一行：MISS/KEEP/GOOD/GREAT/JUST 五列数字。
- **判定环数量**：用户确认——BASIC/MEDIUM 两个，HARD/WHITE HARD 三个。
 两个时位置 x=128/640（与 MEDIUM 截图中绿色 assist 柱位置 logical≈132/635 一致）。
- MISS 判定文字出现在判定线高度附近的物件车道处，不是严格贴环（近似规格）。
- 底部玩家卡条：YOU/RIVAL 小卡 + 中央 ROUND 宝珠（1P 模式可简化掉）。

## 移动端成绩与谱面分析

对照 [KONAMI 在日区 App Store 发布的 REFLEC BEAT plus](https://apps.apple.com/jp/app/reflec-beat-plus/id472140433) 与 [Apple 元数据](https://itunes.apple.com/lookup?id=472140433&country=jp) 中的两组截图（按 screenshotUrls / ipadScreenshotUrls 各自顺序编号）。条目列出 4.5.8（2018-03-14，修复问题）；截图本身没有版本戳，不推断所有版本、点击手势或隐藏页。商店说明按曲终分数判胜，不等于 AR 评级或 CLEAR。

| 图 | iPhone（392×696） | iPad（576×768） | Android 取舍 |
|---|---|---|---|
| 1–2 | 标题单入口；教学压暗选曲网格，单页图解配页点 | 同样保留背景，图解两边留栏 | 复盘不离开当前页面；用有文字的页签代替猜测滑动方向 |
| 3 | 上部曲名、曲师、封面、BPM、BEST SCORE / AR 与 RANK，下部难度与单确认 | 曲名移到封面右侧，单人、双人并列 | 保留既有游玩模式和确认，历史与谱面画像跟随当前难度，不另建曲库 |
| 4 | 顶条放等级、曲名与难度；两方分数居中，场地直接给判定反馈 | 元数据分置侧栏，右侧两条 JR 槽，另可见 CLEAR ZONE 横条 | 沿用当前 HUD 和触区，不在物件路径叠图；不能据静帧推断槽位随屏幕变化的算法 |
| 5 | 暗场上两层卡：上层 CLEAR、胜负、分数与增量、AR、评级；下层 YOU 和 RIVAL 夹着项目名，两点页标，分享与选曲独立 | 加高的下层在对照表后再列过去成绩、最佳分／AR、差值和评级 | 结算整页垂直滚动；第一屏保留原结算卡与重试／返回，第二屏直接呈现本局报告、判定分布、时机样本、失分时间线与分段、谱面画像和同版历史；详情内分享。隐藏对手时不补零，历史最佳分和最佳 AR 分开比较，不把缺记录当零分 |

选曲卡的历史与分析不再独立占主页面；长按歌曲卡片，在同一上下文菜单打开「成绩记录」或「谱面分析」，详情面板上的两个同风格图标按钮分别复用这两个入口。成绩记录根层直接列出各难度的最佳卡片，不加难度 tab；点一个难度进入该难度全部手动历史，再点一条记录进入滚动详情页。返回逐层恢复原难度与历史列表，不在加载期间闪现旧版卡片。没有新式逐局报告的旧版成绩仍显示已有最佳值卡片。该导航方式只参考当时选曲语境，不更动/移植第三方素材或闭源界面。

RB plus 版本记录还确认播放清单、随机选曲、等级排序、搜索、时机调整，以及竖直物件、滑动物件与 SPECIAL 支持。本项目已有本地曲包、搜索/筛选、等级排序、音频偏移、直落 Mod、AutoPlay、SPECIAL 谱型和双人模式；这些是与 RB plus 功能域相近的本作实现，未声称复制对方规则。Web 与 Android 手动 Game 都把本地触摸按帧保存进单局记录，并可将触摸送回确定性模拟核心重算报告；Android 历史详情显示逐项核验结论，不属于 RB plus 的 CPU GHOST。Android 播放清单、联网榜、RB plus 完整模式规则尚未实现或验证，不能由「竖直物件」条目推断官方整谱直落。扩展部分不是 RB plus 原有功能：[osu! 判定误差](https://osu.ppy.sh/wiki/en/Gameplay/Accuracy) 的误差分布改为触屏可读的柱与数值；[IIDX Notes Radar](https://p.eagate.573.jp/game/2dx/27/howto/new/notes.html) 将谱面和个人分开；[McMai](https://mcmai.moev.cc/commands/analysis.html) 把同曲多难度放一起，库内分位不相加。这里按本作物件、谱面侧和 TOP 统计；分段按到达时间，不把总谱密度当本地玩家失分。静态图和个人曲线共用轴名但区分样本。只参考交互与信息层级，不内置第三方素材或联网服务。

## 二、实施规格

### A. 判定环数量（正确性，P0）
按难度决定环数：level ≤ 9 → 2 环（x=128/640），level ≥ 10 → 3 环（x=128/384/640）。
依据：BASIC/MEDIUM 官方上限 Lv9、HARD/WHITE HARD 从 Lv10 起，与用户给出的难度口径一致；
「level null 或未知时按难度键 b/m → 2、h/w → 3」。渲染键：难度由 session 传给 renderer
（`set_ring_xs`），web 端同步。判定几何不受影响——三环只是提示，TOP 物件判定槽位规则不变。

### B. 同時押し效果（正确性，P0）
```
 同时刻到达的物件（同一半侧内）：
 ____pink beam____
 / \
 ((orb)) ((orb)) ← 每个物件套金环（standard）
 粉色水平光束连接同组所有物件中心
```
- standard 的普通同时押使用金环，斜向同时押按谱面侧选 `eff_douji_naname_red/blue`。classic 使用加法放射光 `eff_douji_classic`。普通头与 switch 动作圆各自读取标志；classic 头部的光晕随剩余步数变化，动作圆沿用身体透明度。
- 分组键沿用 route_side（上半/下半各自成组，不跨半连接）。
- **修正（2026-12-03 用户裁定）**：カスタマイズ预览图中的"粉色横贯光束"实际不是同押效果
 的一部分——原版同押**没有**连接光束。本项目把它作为扩展显示保留：设置项「同押连线」
 开关 + 颜色选择（金/粉/蓝/白），默认金色开启。

### C. 游玩画面 HUD（P1）
```
┌────────────────────────────────────────────────────┐
│ ROUND 1ST ┃ 曲名胶囊 ┃ DIFFICULTY HARD │ ← 顶部细条(原样金色描边感,半透明)
├────────────────────────────────────────────────────┤
│ (上半区, 对手/上半场) │
│ ┈┈ JUST REFLEC ┈┈ (细条,上蓝) │
│ 558 RIVAL SCORE │
│ 0 YOUR SCORE │
│ 0 COMBO │
│ （游玩区, 中央偏上大字） │
│ ┃MISS┃ ┃MISS┃ ┃MISS┃ │ ← 判定文字在判定线附近
│ ┌──────────────────────────────────┐ │
│ │ CLEAR GAUGE ████████░░░ 71.4% │ │ ← 底部单行紧凑
│ │ MISS 12 KEEP 0 GOOD 3 GREAT 45 JUST 102 │
│ └──────────────────────────────────┘ │
│ ═══════════ 判定线(粉,全宽) ═══════════ │
└────────────────────────────────────────────────────┘
```
- 顶部：曲名胶囊 + 难度标签（去掉 ROUND——单机无意义，标「近似简化」）。
- 普通玩法的分数、COMBO 和两侧量表共用 `gmbase_00` 的容器横移：平时停在 x=384，本地击中 bigbang（横条）对象时向左右摆动一次，32 步后回到 x=384；开局不播放，设置位于进入游玩前的 READY 设置弹窗（见 D1），曲线与依据见 `anim-format.md`。YOUR 取玩家选择的颜色，RIVAL 取对侧颜色。各侧首个 MISS 发生后，对应的 COMBO 转为白色。有对手谱时显示 RIVAL，双手合并计分时仅显示本地一组；普通单人对手半场透明度由游玩设置弹窗「对手与判定」页 100/70/40/0% 控制（`PlayerSettings.opponentOpacityPercent`，默认 100%；双人模式始终显示完整两半）。外部图集提供数字与标签，Android 在缺少本地某行素材时用文字补足该行。
- JUST REFLEC GAUGE：细横条按半侧色（上蓝下粉）。普通模式保留原版两侧演出：单人时上半为 CPU、下半为本地玩家，两侧 JR 与分数都显示；只有谱面确实没有对面物件时才省略对手 JR。
- CLEAR GAUGE + 五列判定计数合并为底部两行紧凑条（替代现有零散 HUD）。
- 判定文字：保持锚定判定环（与原版近似一致），不改。
  横屏与 3D 倾斜轨道下得分判定字由 native 投影绘制、持续 `KEEP` 字幕按投影定位（见 H4），竖屏 2D 保持本节描述。
- **内置全面屏自适应舞台外框与无缝延伸（`stage_frame.rs`）**：默认皮肤（未渲染导入 `gmframe`
  图层时）仅绘制 Nocturne × Champagne Gold 顶部华盖与底部控制台底座（带玩家侧呼吸光条与
  居中菱形徽饰），不设左右厚重侧边立柱，完整保留 `BORDER_TOP..BORDER_BOTTOM` 全宽游玩区
  （`0..768`）；同时在长屏全面屏的上下留白（`y < 0` 与 `y > 1360`）绘制全屏裁剪的无缝渐隐
  延伸背景与侧光（清屏色统一为 `#0B0F1E`），消除突兀的黑边裁切。
  导入 `gmframe` 舞台外框时让位给导入框体，但仍保留上下留白的柔和延伸与接缝修饰。
  横屏（窗口宽 > 高）与 3D 倾斜轨道下改由 `push_immersive_background` 全屏铺夜幕底景，3D 使用延展跑道与香槟金外轨
  并做远端 Alpha 溶解（见 H2–H3），不再绘制上述竖屏顶檐/底台外框。
- **游玩页与结算页边缘衔接**：游玩页（`PlayScreen.kt`）顶部曲名栏使用柔和渐隐天幕，底部判定
  计数条收束为居中圆角胶囊（`RoundedCornerShape(14.dp)`）；结算页（`ResultBoard.kt`）将
  `bg_select` 铺满整屏并叠加暮色渐变蒙层，在长屏上下留白区绘制香槟金细轨与居中菱形徽饰
  （`ResultFramingTrim`），768×1360 交互板保持精确比例。
- **判定偏差摘要（延迟系统）**：开启 `showTiming`（默认开）且 Game 模式 `samples > 0` 时，
  顶部栏左下方叠加半透明一行 `play_timing_hud`（最新偏差、平均、n），由独立状态驱动，
  不触发整屏重组；关闭 `showTiming` 时隐藏 HUD 与结算 timing 面板。不新增逐条 caption 偏差
  文本（Android 原生渲染器对 Just/Great/Good/Keep/Miss 恒绘制 caption，Web 也不加画布逐条
  文本）；游玩中逐次反馈由 HUD 摘要承担。
- 结算页 overlay：`showTiming && !autoplay && samples > 0` 时在右下区（与 JUST COLLECTION 并排，
  同一尺寸与位置，复用其底框 `result_base_01`）显示延迟校准卡：标题栏「延迟校准」、状态栏、
  平均/中位两行与样本数框、早/正点/晚计数栏、底栏（Apply/Dismiss 或当前偏移）；
  `no_audio` / `mixed_offset` / `insufficient` 只显示原因、无 Apply；`ready` 优先级 `applied` →
  `dismissed` → `limited`（原始建议越界且钳制后等于当前值）→ `ok`（建议等于当前值）→
  建议 + Apply/Dismiss；`summary_only` / `dismissed` 显示对应状态。Apply 经 `pendingTarget` 打开确认
  `GameModalDialog`（标题/正文/确认/取消三语，确认后保存设置并在下一局/重试生效）。
  边界与规则见 [latency.md](latency.md)。
- **判定线/环内霓虹线颜色跟随谱面侧**（用户裁定 2026-12-03）：红侧物件所在半=粉色线、
 蓝侧=蓝色线。单人下半使用所选颜色。双人模式固定将谱面 side 0 放在上半、side 1 放在下半，因此判定线和音符均为上红下蓝。谱面颜色对应关系已按原版材质表复核。
- 主判定线中央细线在游玩时保持全亮，上下两条光带在拍首最亮，随后渐暗，随谱面变速。TOP 判定环的横线和方向标记也随拍变化，外圈高光按场地时钟每 60 步旋转一周。环的基准画布为 74×74 逻辑像素，随物件尺寸同步缩放。
- **车道提示光柱原版样式**（用户截图+时序实测）：宽绿色半透明竖柱（约 64px）从判定线
 延伸到判定点环，柱上两个亮绿色箭头**指向环的方向**（下半朝上、上半朝下）沿柱分布。
 到达前 90 步进入提示窗口，首末各 15 步淡入、淡出，到达时消失；
 柱身底部（靠判定线一端）渐出。判定文字永远显示在判定点环下方（两侧统一）。

### D. READY 设置弹窗（P1）
```
┌──────────────────────────────────────────┐
│ ┌────────┐ MUSIC 東京テディベア │
│ │ │ ARTIST Neru │
│ │ cover │ DIFFICULTY HARD ⑪ │
│ │ │ │
│ └────────┘ ┌─────────────────┐ ┌────┐ │
│ │ プレーを始める │ │JUST│ │
│ └─────────────────┘ │COL │ │
│ HI-SPEED [−] ×1.5 [＋] └────┘ │
│ カラー (粉) (灰RND) (蓝) │
└──────────────────────────────────────────┘
```
- 替代当前 READY 中央裸 PLAY 胶囊：在选曲页以全屏遮罩弹窗呈现，进入游玩前确认设置，
 曲信息 + HI-SPEED 步进 + カラーセレクト三钮 + 开始按钮。
- READY 面板不显示 JUST COLLECTION 开关；设置页「显示」页有「未达 JUST 标记」（`settings_just_collection_marker` / `justCollection`）开关，加载时向原生传入 `files/just_collection` 路径与该开关；结算解析 native 返回的 `collection` 并展示收集卡与技巧分（`ResultBoard` / `CollectionNumbers`）。
- 横屏下同一 `ReadyPanel` 切换为双栏控制台（左 `0.36` 信息/操作坞 + 右 `0.64` 固定页签栏与独立滚动区，仍在选曲页内弹出），规格见 H6。

### D1. READY 入口与 Mod 页
- 选曲详情面板的开始按钮上方并排提供两个与界面一致的纯图标按钮（游玩设置 / 详细）：两按钮总宽与「开始」按钮同宽，左右边框与「开始」按钮对齐并共享中轴；启用任一游玩 Mod 或无限 JUST REFLEC 时，游玩设置按钮右上角显示启用计数胶囊角标。「详细」复用长按曲卡的上下文菜单；主「开始」按钮和「游玩设置」按钮都在选曲页打开同一个 READY 设置弹窗，不创建游玩页面、不启动游戏时钟或游戏音频。弹窗返回只关闭它；点击开始才停止预览并进入游玩，进入游玩后自动开跑且不再显示设置框。弹窗内修改的设置立即持久化，主「开始」读取最新的跳过开关状态决定是否直接进入游玩。
- READY 设「基础设置 / 特殊玩法 / 对手与判定」三页签：启用 Mod 或无限 JR 时，页签上方显示紧凑摘要条（横向可滚 Mod 徽章、`∞ JR` 标、`不计纪录` 徽章与一键「清除全部」按钮，点徽章直达「特殊玩法」页；页签自身显示 `特殊玩法 (N)` 计数）。HI-SPEED、游玩侧、量表在基础设置；「特殊玩法」上方先展示紧凑提示/冲突替换反馈条，启用任一变速 Mod 时紧接展开速度控制台（`−`/`+` 0.05× 步进、滑块、音高模式标识与默认重置；Wind Up/Wind Down 提供初始与最终速率双行并保证严格单调），其下按五组呈现 17 个游玩 Mod 瓷砖网格（降低难度：EZ/HT；增加难度：DT/NC/HR/SD/PF/HD/IN/FL；自动化：AT/RX；变速转换：CS；趣味演出：MU/SY/WU/WD）与「演出与对手调整」组（直落下落、对手 JUST REFLEC、对手打击音、无限 JUST REFLEC）。每枚瓷砖显示双字代号与图标，互斥项标交换图标并压暗、点击自动替换互斥项并在顶部提示，长按弹窗展示完整说明、互斥列表、速率/音高信息与开关按钮。
- 游玩、暂停、加载、结算与分享全链路透出 Mod 状态：游玩顶栏显示精简 Mod 徽章（Wind Up/Wind Down 额外附独立隔离的实时速率徽章，避免整屏重组）；加载页与暂停菜单展示本局生效 Mod 与不计纪录标识；结算板 `768×1360` 顶部留白区展示 Mod 徽章与 Sudden Death / Perfect 失败标签（回放沿用 `mods_snapshot` 实际速率），第二屏详情页与导出 PNG 报告卡同步展示 Mod、速率与失败原因；启用任一 Mod 的对局一律 `unranked`，不写最佳成绩、技巧分、历史记录或 Just Collection。
- Web 预览器设置面板（`#modsSection`）同步提供同样的 17 个 Mod 五分组网格（中文界面保留英文 Mod 原名）、实时说明栏、冲突自动替换提示、全宽速率滑块与 `±0.05×` 步进按钮、WSOLA 保调 / 跟随变调音频、Nightcore 跟随 BPM 的合成电子鼓点与曲目静音（保留打击音），并在画面左上 HUD（`#hudMods`）展示激活 Mod、速率、失败原因与 `UNRANKED` 标签；Hidden 从距各自判定线约 1/3 屏处按半场独立渐隐（普通长条按住期间缓慢隐去，Switch 长条仅局部隐藏进入 1/3 区的段与标记），Flashlight 以全宽纯黑幕布从较高起始位在 100/200 连击平滑下压至半屏最终态（双人模式遮挡中段并在 100/200 连击平滑扩展至最终态，断连平滑恢复），Synesthesia 按节拍染色时同步调暗 Switch 的 OFF 段与 OFF 标记以区分 ON/OFF。
- 「对手与判定」页集中对手等级（LV 1–10）、双人模式、对手半场透明度（100/70/40/0%）与显示判定偏差。全局设置不再保留游玩页。GHOST 未添加控件：需要输入事件记录与可核验重放，不以静态开关冒充已实现。
- 全局设置以对手半场透明度 100/70/40/0% 替代显示开关；旧 show_opponent 设置迁移到对应的 100% 或 0%。双人模式固定显示完整两半。
- 无限 JUST REFLEC 不消耗 JUST REFLEC 蓄力，仍保留命中带来的分数项；该模式不写最佳成绩、技巧分、逐局历史或 Just Collection。对手等级 1–10 由确定性 CPU 判定策略驱动，10 级保留全 JUST 的原有表现。
- 对手等级 1–10 只改变确定性 CPU 对手的 Skip/Good/Great/Just 概率，等级 10 仍为全 JUST；它不改变本地可见 note、本地判定或本地成绩。对手 JUST REFLEC 只控制 CPU 是否处理对手侧的反射目标：关闭后对象仍会生成并在场景中可见，只是 CPU 不命中它们、由它们正常超时；任何谱面对象都不会因该开关消失。Android 手动游玩已记录帧级输入并可在历史详情独立重算核验；CPU GHOST 尚未作为独立游玩模式接入，不以静态开关冒充。

### E. 选曲页（P2）
```
┌──────────────────────────────────────────────┐
│ MUSIC SELECT 排序[スコア順▾] ⚙ │
│ ┌──────────────────────────────────────────┐ │
│ │ ┌────┐ BPM 200 MUSIC chaplet │ │ ← 选中曲详情面板
│ │ │cvr │ ARTIST DJ TOTTO │ │ (未选中时隐藏)
│ │ └────┘ [BASIC⑥][MEDIUM⑨][HARD⑪] │ │
│ │ ┌──────────────────┐ │ │
│ │ │ この楽曲で遊ぶ │ │ │
│ │ └──────────────────┘ │ │
│ └──────────────────────────────────────────┘ │
│ [全部][あ][か][さ][た][な][は][ま][や][ら][わ] │ ← 行首索引(仅日文曲有效,近似)
│ ┌─────────┐ ┌─────────┐ │
│ │cvr 曲名 │ │cvr 曲名 │ ← 2列网格 │
│ │ARTIST ⑥│ │ARTIST ⑥│ │
│ └─────────┘ └─────────┘ │
└──────────────────────────────────────────────┘
```
- 难度选择从「底部胶囊行」改为详情面板内彩色宝珠钮（绿/橙/红/白）。
- 行首索引：按 sortKey 首字符分行（五十音）；非日文曲归「全部」以外不加索引，标近似。
- 2 列网格面板式曲列表（封面+曲名+艺人+难度宝珠；`SongCard` 曲名/曲师均 `maxLines = 1`、`TextOverflow.Ellipsis` 省略号截断，仅 `selected` 选中卡追加 `fadingMarquee()` 保留跑马灯）。
- 横屏下选曲切换为 `LandscapeSelectConsole` 双栏控制台（42dp 单行命令栏 + 左详情舞台 + 右高度驱动多行横滚曲卡网格），规格见 H6。冷启动或筛选后 `browsePath` 不在过滤列表内时自动选中过滤列表首曲（见 H6）。

### F. 设置与自定义（カスタマイズ）
Android 客户端（`CustomizeScreen.kt` + `CustomizePreview.kt`）采用**全屏四页 Customize Studio**（基于
`SelectScreen` 树内覆层，保留 `ProvideLocalized` 与 SAF `ActivityResultRegistryOwner`）：

- **顶部实时预览窗（`PlayfieldPreviewStage`）**：竖屏在「显示」「判定」两页置顶、可折叠；横屏传 `fillHeight = true` 固定展开、隐藏折叠箭头（见 H6）；
  通过 `PlayfieldSkinCache` 加载双层 `PlayfieldSkinBundle`（优先导入 `files/skin/atlas.{png,json}`，
  逐角色回退内置 `assets/skin/atlas.{png,json}`，并叠加已导入的 `gmbg_NN` / `gmframe_NN` /
  `gmparts/judge_just_00`；未选导入外框时同步渲染缩微版默认舞台外框 `drawDefaultPreviewStageFrame`），
  按与 `rbrender` 相同的角色回退与混合模式（普通 / 加法混合）实时渲染判定线、四层副判定环、
  车道引导光柱与箭头、长条、滑条、同押金环/经典放射光、同押连线、打击火花、`hud_digits` 分数数字、
  `JUST` 判定字与 `judgeAreaPercent` 缩放角标；竖屏采用无边框色阶卡片与对称上下安全留白
  （`symmetricVerticalSafePadding`，下限 `48dp`，取 `systemBars | displayCutout` 上下最大值）；横屏改用四向
  `screenSafePadding()`，采用全高左竖排页签栏（`112.dp`）+ 右内容布局（「显示/判定」页左 `0.47` 满高预览 + 右 `0.53` 独立滚动设置，见 H6）。
- **页 1 显示（`Display`）**：音符大小 Android 手机 6 档圆点步进（`-3..+2`；0 档基准 96 px，刚好填满
  96 px 槽位间距，+1/+2 允许相邻音符小部分重叠）；Android 平板与网页端保持 5 档（`-3..+1`，
  0 档基准 72 px）；判定文字大小（`50%–200%`）与
  位置（`20%–80%`）、未达 JUST 标记；多押特效可视化双卡片、同押连线开关与四色宝石色块；
  车道提示光柱、画面震动、上下半场备用击打特效；「横屏与倾斜轨道」卡（`settings_section_landscape_track`）为「显示」页
  首卡，含屏幕方向三档、游玩界面布局（`PlayHudLayout`：侧翼清场 / 街机经典）、倾斜轨道开关、轨道斜度/挡板位置/场景缩放与
  默认值重置，见 H6；底部「舞台与语言」卡含曲绘封面开关（默认开）、背景亮度（`0.0..=1.0`，默认 `1.0`）、背景模糊
  （`0..25`，默认 `0`，关闭封面时禁用）、轨道不透明度（`0.0..=1.0`，默认 `0.5`）、舞台背景/场地外框（导入皮肤动画样式）与
  **语言分段切换器**（跟随系统 / 简体中文 / English / 日本語）。
- **页 2 音效（`Audio`）**：打击音色板（2 列网格，点按任一音色即刻试听并切换）；声音混音器
  （打击音/正解音开关、数值胶囊、滑块与试听按钮；界面音效开关）。
- **页 3 判定（`Judgement`）**：`OffsetSyncDiagram` 拍点同步示意图（`-300..+300 ms`、中央 0 ms
  脉冲轴与偏移向量）；音频偏移居中双极性滑块 `steps = 599`（601 个 1 ms 档位）与 `−10` / `−1` /
  `重置` / `+1` / `+10` 微调按钮（越界 disabled，`−1`/`+1` 带内容描述
  `settings_audio_offset_decrease`/`settings_audio_offset_increase`，`−10`/`+10` 同样带描述），
  重置置 0；触控判定范围滑块
  （`50%–150%`）与显示判定范围开关；调试模式独立卡片。
- **页 4 导入（`Library`）**：曲目 / 皮肤项 / 音效套三格统计仪表盘；2×2 资源导入瓷砖（曲包目录、
  曲包 ZIP、皮肤 ZIP、音效 ZIP）；分类依据分段控件、导入目标下拉与「整理曲库」按钮。
  「打开数据目录」通过 `ACTION_VIEW` 在系统文件管理器中打开 RecollectBeat 文档根，返回时刷新曲库与统计。
  系统文件选择器的侧栏也提供 RecollectBeat 入口，可通过 SAF 授权访问子目录。
  READY 面板、暂停与错误面板在内容超出视口时上下渐隐，避免上下留白处出现硬截断。

- Android 不提供游玩中/暂停内偏移控件（无 break 概念；预排程混音器帧难取消重排；会污染单局
  校准基线）；入口仅设置页与结算校准建议。Web 设置页带有对应的偏移输入、重置按钮与
  「判定与校准」分组（`#timingCalibrationBody`，含 `#showTiming` 与 Apply/Dismiss）。

### G. 多语言界面（i18n）
- 支持 `zh-CN` / `en` / `ja`，偏好值为 `system` 或三个 locale 值，默认回退 `zh-CN`。
- Android：Customize Studio「显示」页底部「舞台与语言」卡片内的语言分段切换器，写
  `SharedPreferences` `player_settings` 的 `app_language` 键；通过 `createConfigurationContext` +
  CompositionLocal 重组界面，不重建 Activity。`ProvideLocalized`（`AppLocale.kt`）经 `localizedResourcesRememberKey` 把语言标签与
  实时 `LocalConfiguration.current` 的 `orientation`、`screenWidthDp`、`screenHeightDp`、`smallestScreenWidthDp`、`densityDpi`、
  `fontScale`、`screenLayout`、`uiMode` 一起作为 `remember` key，旋转、改窗口尺寸、字体/深色模式切换或语言变化都会重建本地化
  `Context`/配置；对话框内容（`GameModalDialog`）内部再次包裹 `ProvideLocalized`。
- Web：`index.html` 设置面板顶部与 `anim.html` 页头各有 `#language` 下拉，写 `localStorage`
  `recollectbeat.language`；切换时更新静态 DOM、`<html lang>` 并通过 `refreshLocalizedUi()` /
  `refreshAnimUi()` 刷新动态视图，不刷新页面。
- 皮肤字形仅 `main_change_bt_00/01` 提供基础名（zh-CN）与 `_en` / `_ja` 变体。
- 完整规则、资源/字典位置、新增语言/文案步骤与验证命令见 [i18n.md](i18n.md)。

### H. 横屏模式与倾斜轨道

本节为横屏布局与 3D 倾斜轨道的当前实施规格（基线提交 `0313fbb`、`9662b22`、`6f592a8`、`800e097`、`6a8038a`、`78e6d30`、
`137ecd0` 与精修提交 `4ea9710`）。第二节 A–G 描述竖屏 2D 基线或未涉及横屏分支时的通用规格；横屏分支以下文为准。
触摸反投影、判定与计分核心规则不因视角改变：3D 只是逻辑坐标到屏幕像素的表现层单应，模拟仍为 60Hz 定步长。

#### H1. 窗口方向、横屏判定与四向挖孔安全区

- **Manifest 与主题**：`player/app/src/main/AndroidManifest.xml` 的 `MainActivity` 不再声明 `android:screenOrientation`
  （已移除 `"portrait"` 锁），保留 `android:configChanges="orientation|screenSize|screenLayout|smallestScreenSize|keyboardHidden"`
  与 `android:resizeableActivity="true"`；主题 `Theme.RecollectBeat`（`player/app/src/main/res/values/themes.xml`）设
  `android:windowLayoutInDisplayCutoutMode=shortEdges`（内容延伸到短边挖孔区，窗口底色 `#0B0F1E`）。因 `configChanges` 接管配置
  变更，旋转不重建 Activity，由 Compose 按新 `Configuration` 重组。
- **屏幕方向设置 `ScreenOrientationMode`**（`PlayerSettings.kt`，枚举存于 `SharedPreferences` `"player_settings"` 的
  `screen_orientation` 键，默认与未知值经 `fromSaved` 均回退 `Portrait`，避免意外自动旋转）：
  | 模式 | 中文文案（`values/strings.xml`） | `ActivityInfo.requestedOrientation` 常量 |
  |---|---|---|
  | `Auto`（`"auto"`） | 跟随系统 | `SCREEN_ORIENTATION_USER`（尊重系统旋转锁） |
  | `Portrait`（`"portrait"`） | 竖屏 | `SCREEN_ORIENTATION_SENSOR_PORTRAIT` |
  | `Landscape`（`"landscape"`） | 横屏 | `SCREEN_ORIENTATION_SENSOR_LANDSCAPE` |
  `MainActivity` 的 `RecollectBeatApp()` 用 `LaunchedEffect(settings.screenOrientation)` 设 `Activity.requestedOrientation =
  settings.screenOrientation.activityOrientation()` 并保存到 `PlayerSettings`；切换入口在 Customize「显示」页顶部的「横屏与倾斜轨道」卡。
  `AppLocale.kt` 的 `ProvideLocalized` 经 `localizedResourcesRememberKey` 将实时 `LocalConfiguration.current` 的 `orientation`、
  `screenWidthDp`、`screenHeightDp`、`smallestScreenWidthDp`、`densityDpi`、`fontScale`、`screenLayout`、`uiMode` 与语言标签
  一起纳入 `remember` key 并拷贝配置给局部资源，确保横竖屏/尺寸/字体/深色模式热切换后全树立即重组而不冻结启动配置。
- **横屏判定**：`GameUi.kt` 的 `isLandscapeScreen()` 优先读取 `LocalWindowInfo.current.containerSize`（宽高均 `> 0` 时返回 `width > height`），回退 `LocalConfiguration.current.screenWidthDp > screenHeightDp`（按实际容器宽高比判断，自由窗口/分屏同样适用）。
- **四向安全区 `screenSafePadding()`**（`GameUi.kt`，返回 `ScreenSafePadding(top, bottom, start, end)`）：
  读取 `WindowInsets.displayCutout.asPaddingValues()`（Compose 挖孔边距）与 `LocalView.current.rootWindowInsets?.getInsetsIgnoringVisibility(android.view.WindowInsets.Type.systemBars() or android.view.WindowInsets.Type.displayCutout())` 的物理边距逐边取 `maxOf`
  （忽略可见性，避免状态栏/导航栏隐藏时安全区跳动），经 `computeScreenSafePaddingDp` 计算并处理 RTL start/end 映射：
  - 竖屏：`top = bottom = maxOf(48.dp, topInset, bottomInset)`，`start`/`end` 取对应左/右 inset；
  - 横屏：`top`/`bottom` 分别为 `maxOf(10.dp, 对应 inset)`，`start = end = maxOf(12.dp, 左/右 inset 的较大者)`——
    一侧有挖孔时两侧水平内缩对称保护，避免横屏左右翻转后 HUD/按钮撞挖孔。
  选曲横屏、READY 横屏、Customize 横屏、结算横屏、游玩横屏 HUD/抽屉与 `GameModalDialog` 横屏均使用 `screenSafePadding()`；
  竖屏原有页面继续使用 `symmetricVerticalSafePadding()`（下限 `48.dp`）。
- **全页横屏文案三语**：Android 新增字符串全部同步写入 `values/strings.xml`、`values-en/strings.xml`、`values-ja/strings.xml`
  （如 `settings_section_landscape_track`：「横屏与倾斜轨道」/ `Landscape & Tilted Track` / `横画面と傾斜トラック`，
  `play_track_drawer_title`：「轨道与视角设置」/ `Track & View Settings` / `トラックと視点設定` 等）。

#### H2. 核心透视参数、3D 几何与三模式渲染分离（`rbviewer-core` / `rbrender`）

- **参数模型 `PlayfieldPerspective`**（`crates/rbviewer-core/src/layout.rs`）：字段 `enabled: bool`、`tilt_deg: f32`、
  `lane_cover: f32`（`0..1` 比例）、`scene_scale: f32`。`sanitized()` 统一清洗并钳制：

  | 字段 | 合法范围 | 非有限值（NaN/∞）回退 | 核心 `Default` | Android `PlayerSettings` 默认 | Web `PERSPECTIVE_DEFAULTS` |
  |---|---|---|---|---|---|
  | `enabled`（Android `tiltTrack` / `tilt_track`） | `true`/`false` | `false`（布尔无 NaN） | `false` | `true` | `false` |
  | `tilt_deg`（Android `trackTiltDeg` / `track_tilt_deg`） | `0..60°` | `45°` | `45` | `45`（Int） | `45` |
  | `lane_cover`（Android `laneCoverPercent` / `lane_cover_percent` 为 `0..70` 百分数） | 比例 `0..0.70`（`0..70%`） | `0` | `0.0` | `0` | `0` |
  | `scene_scale`（Android `sceneScale` / `scene_scale`） | `0.50..1.25×` | `1.0` | `1.0` | `1.0` | `1.0` |

  因此**核心默认关闭倾斜，但未改过设置的 Android 单人横屏默认即为 45° 3D 倾斜轨道**（Android `tiltTrack` 默认 `true`）；
  Web 预览器默认不勾「使用倾斜轨道」，滑块初值 `45°`/`0%`/`1.00`。
- **3D 生效条件与双人回退**：`PlayfieldPerspective::is_tilted(w, h)` 精确条件为 `sanitized.enabled && w > h && sanitized.tilt_deg > 0.5`
  ——即 **3D 只在横屏（surface 宽 > 高）生效**，竖屏即使开关打开也保持平面 2D（游玩抽屉与设置卡均有提示文案
  `play_track_tilt_hint_portrait`「仅在横屏时生效，竖屏保持平面 2D 轨道」）。双人模式（`dual_play` / `player_side == 2`）在
  渲染器（`renderer.rs::resolve_effective_perspective`）和 Android 会话（`session.rs` 投影求解）都把 `enabled` 强制置 `false`，
  回退平面 2D 且不修改存储设置；退出双人后按存储设置恢复。
- **3D 单应几何**：`LINE_1P = 1098`、`BORDER_TOP = 80`、`BORDER_BOTTOM = 1222`（`rbsim::geometry`）、`PLAY_W = 768`、`PLAY_H = 1360`。
  `PlayfieldProjection::from_view` 把逻辑主判定线 `(384, 1098)` 映到屏幕 `(0.5*w, 0.79*h)`，且该点齐次分母 `w_c = 1`（局部无缩放）。
  记 `θ = tilt_deg`（弧度），`CAMERA_D = 1.20`、`a = sin θ / CAMERA_D`、`base_hw = min(0.70*h, 0.44*w)`；小角度护栏 `fit_guard(tilt_deg, base_hw, h)`
  在 `tilt_deg >= GUARD_RELEASE_DEG (35°)` 时直接返回 `1.0`；否则令 `v_top = (LINE_1P - BORDER_TOP)/HALF_W`、`w_top = 1 + sin(θ)*v_top/CAMERA_D`、
  `exact = (0.75*h*w_top)/(v_top*cos(θ)*base_hw)`、`at_zero = min(0.75*h/(v_top*base_hw), 1.0)`、`t = smoothstep(0, 35, tilt_deg)`，
  返回 `min(at_zero + (1 - at_zero)*t, exact, 1.0)`。近端半宽 `hw = base_hw * guard * scene_scale`。
  齐次矩阵 `homography`（3×3 行主序）配解析逆矩阵 `inv_homography`；`far_horizon_logical_y`（屏幕顶边 `sy = 0` 对应的逻辑 y）夹在
  `-3000..=BORDER_TOP(80)`（地平线分母 `<= 1e-6` 时取 `-3000` 使网格延伸足够远）；`upright_squash_y = 1 - 0.20*(1 - cos θ)`
  （45° 时约 `0.941`）。3D 下 `scissor_rect()` 返回整块 surface `(0, 0, w, h)`。
- **2D 平面分支（自动 Letterbox 与 `sceneScale`）**：非 3D 时，若 `width > height && view.fit == Fit::WidthFirst` 则 `effective_fit`
  自动改为 `Fit::Letterbox`（`WidthFirst` 在横屏会裁掉上方判定线与轨道）；随后只要 `width > height` 就执行
  `scale *= scene_scale`，并重算 `ox = (w - 768*scale)/2`、`oy = (h - 1360*scale)/2` 绕屏幕中心缩放居中。**竖屏 2D 完全保持
  调用方 `fit`（Android 为 `WidthFirst`）并忽略 `scene_scale`**。Web 端 `fit` 为默认 `Letterbox`（横屏 2D 也乘 `scene_scale`）。
- **Uniform `Globals`（64 字节，`shader.wgsl` / `animation.wgsl`）**：`row0 = [h00, h01, h02, upright_squash_y]`、`row1 = [h10, h11, h12, horizon_top_y]`
  （3D 为 `BORDER_TOP`，2D 为 `0`）、`row2 = [h20, h21, h22, lane_cover_y]`（`lane_cover_y = cover_bottom_y()`，无挡板为 `0`）、
  `screen_info = [w/h, is_perspective (0/1), runway_fade_top_y, lane_cover_active]`（3D 时 `runway_fade_top_y = min(far_horizon_logical_y, BORDER_TOP - 240)`，
  2D 为 `0`；`lane_cover_active = 1.0` 当 `cover_bottom_y().is_some()`，否则 `0.0`）。
- **投影模式与高位标志分离**（`proj_mode = radius_transform[3]`，常量在 `renderer.rs`）：低 8 位（`PROJ_MODE_MASK = 0xff`）为投影模式；
  高位标志 `PROJ_NO_HORIZON_FADE = 1 << 8`、`PROJ_RUNWAY_FADE = 1 << 9`、`PROJ_LANE_COVER_CLIP = 1 << 10` 位于掩码外，可独立叠加
  （编译期断言各位不与 `0xff` 及其他高位重叠）：
  - `PROJ_PLANAR = 0`（平面）：四角 `logical` 经 `row0..row2` 单应矩阵投影（`pos = (row0·p, row1·p, 0, row2·p)`）。用于贴合轨道的几何：
    轨道面板、车道分隔线、香槟金外轨与底线、判定线、长按带身（`hold.rs` 测试锁定身体 Planar）与 Switch 带身（`switch.rs` 测试锁定
    身体 Planar）等，**避免平面物件与轨道脱层**。例外：`slide_hit` 滑条击打环带 `flags & 128`（内部透视四边形），在顶点着色器里按
    `w_local = 1 + perspective·corner` 逐角求齐次坐标后投影，使环贴合 3D 跑道平面弯曲/透视而非直立。
  - `PROJ_UPRIGHT = 1`（直立立牌）：当 `is_perspective` 时，只把中心 `center` 按单应做透视投影得 `c_ndc` 与深度 `cw`，
    局部偏移用未剪切轴：`sx = row0.x / cw`、`sy = -sx * aspect * row0.w`（`row0.w` 即 `upright_squash_y`），绕开平面旋转斜切。
    用于音符立牌/圆盘、长条头与端盖、Switch 头/标记/尾端圆盘等——因此**音符在 3D 下不会左右斜切**，仅随透视深度缩放。
    （非 3D 时 `UPRIGHT`/`UPRIGHT_TEXT` 回落到普通 `Planar` 正交分支。）
  - `PROJ_UPRIGHT_TEXT = 3`（直立文字）：与 `PROJ_UPRIGHT` 共用同一立牌分支，但 `squash` 固定 `1.0`（`select(row0.w, 1.0, mode == 3)`），
    不做 `upright_squash_y` 纵向压缩。用于 native 无对应 AFP 图时的回退判定字（`judgement.rs`）与 3D READY 字母（`ready.rs`）。
  - `PROJ_SCREEN_ORTHO = 2`（屏幕正交）：把归一化屏幕坐标 `logical ∈ [0..1]²` 直接映射 `ndc = (2x - 1, 1 - 2y)`，`w = 1` 且
    `logical_y = 10000`——**完全绕开单应和远端地平线溶解**。用于横屏/3D 沉浸夜空底景与左右翼氛围渐变（`stage_frame.rs::push_immersive_background`）、
    3D READY 的全屏压暗幕布（`ready.rs`）与全屏曲绘封面（`background.rs::build_cover_quad`），避免背景被拉成梯形、留下黑边或被远端渐隐吃掉。
  - 导入动画精灵（`animation.wgsl`）同样使用 `Globals` 单应行向量投影到轨道平面，与几何实例共用同一远场溶解与 `PROJ_LANE_COVER_CLIP` 裁剪规则。

#### H3. 远场真 Alpha 溶解、香槟金外轨、线型挡板与封面/暗区背景

- **3D 跑道延展与真 Alpha 溶解**（`background.rs`、`shader.wgsl fs_main`）：
  - 3D 轨道基底面板从 `top_y = min(far_horizon_logical_y, BORDER_TOP - 240)` 延伸到 `BORDER_BOTTOM + 140`（宽 `PLAY_W = 768`，
    夜色填充 `[0.055, 0.075, 0.148, 0.88]`），`decor.is_enabled()` 时另画 8 条车道分隔线（`x = 96 + 96*k, k = 0..7`，宽 `1.5`）
    与两侧香槟金外轨（`x = BORDER_X` 与 `PLAY_W - BORDER_X`，从 `top_y` 到 `BORDER_BOTTOM`，四层叠加：`28px` 柔光晕 alpha `0.06`
    与 `10px` 光晕 alpha `0.22` 为 additive 混合，`3px` `GOLD_80` `[0.910, 0.824, 0.608]` alpha `0.85` 轨条 + `1.2px` `GOLD_98`
    `[1.000, 0.984, 0.941]` alpha `0.85` 亮芯，外轨不画左右实体立柱）。
  - 上述跑道延展实例带 `far_mode = PROJ_PLANAR | PROJ_NO_HORIZON_FADE (1<<8) | PROJ_RUNWAY_FADE (1<<9)`（后两位在 `0xff` 掩码外，可叠加）。
    在 3D 透视下，片元着色器（`shader.wgsl` 与 `animation.wgsl`）对**整个 3D 场地统一使用同一条远端溶解曲线**：所有非 `PROJ_SCREEN_ORTHO` 且未豁免（`PROJ_NO_HORIZON_FADE == 0`，含全部音符/长条/滑条/开关音符/连接带/同时押环与导入动画）或带 `PROJ_RUNWAY_FADE` 的实例均执行 `fade = smoothstep(runway_fade_top_y, horizon_top_y(BORDER_TOP), logical_y)`（`fade <= 0.001` 时 `discard`，否则 `c.a *= fade`），不再单独在 `BORDER_TOP - 84` 硬裁音符，音符直接随轨道从最远端自然渐显滑下。
  - `background_cache.rs` 的背景逻辑实例缓存键 `BackgroundKey` 包含 `is_perspective`、`far_horizon_y` 与 `stage_panel_opacity`，透视或轨道不透明度变化时不会误用旧缓存几何。
- **线型挡板 `lane_cover`（`push_lane_cover`，`scene_instances.rs`）**：
  - 开启条件 `lane_cover > 0.001`（经 `cover_bottom_y()`）：逻辑下沿 `cover_bottom_y = BORDER_TOP + lane_cover * (LINE_1P - BORDER_TOP)`
    （即 `80 + lane_cover * 1018`；70% 时约 `792.6`）。**2D 与 3D 均生效**。
  - **纯线条指示 + 着色器裁切音符**：不再绘制不透明深色大遮罩块，仅在 `cover_bottom_y` 处绘制四层香槟金参考光轨（水平宽 `PLAY_W - 2*BORDER_X`，`PROJ_PLANAR | PROJ_NO_HORIZON_FADE`）：
    `20px` additive 外光晕（alpha `0.12`）、`8px` additive 光晕（alpha `0.28`）、`3.6px` `GOLD_80` 轨条（alpha `0.90`）、`1.6px` `GOLD_98` 亮芯（alpha `0.96`）。
  - 所有音符玩法实例（音符、长条、滑条、开关音符、连线、同时押光束/环、收集标记、反射轨迹与粒子）以及对手侧（`upper`）击打火花与判定字统一打上 `PROJ_LANE_COVER_CLIP = 1 << 10`；当 `lane_cover_active > 0.5` 时，`shader.wgsl`/`animation.wgsl` 对带该标记的片元执行 `smoothstep(lane_cover_y, lane_cover_y + 18.0, logical_y)`（`<= 0.001` discard），使挡板线上方完全不显示 note 与对手击打元素，而轨道护栏、车道线与封面背景保持通透完整；本地击打特效与本地判定字不受裁切。
  - 绘制顺序：在打击特效 `impacts` 之后、`flashlight` 与判定字幕之前绘制。
- **封面全屏背景与舞台暗区背景**（`frame.rs`、`background.rs`、`stage_frame.rs`、`CoverBackground.kt`）：
  - Android 支持以曲目封面作全屏底景（哨兵样式 `COVER_BACKGROUND_STYLE = u32::MAX - 1`，Kotlin 侧 `COVER_BACKGROUND_STYLE_INT = -2`，默认开启；配套 `bgBrightness` `0..1` 默认 `1.0`、`bgBlur` `0..25` 默认 `0`、`stageOpacity` `0..1` 默认 `0.5`）。封面生效（`cover_draw == true`）时，在 render pass 最底层以 `PROJ_SCREEN_ORTHO` 居中裁切铺满全屏封面并跳过 `outer_frame` 与 `gmbg`，`set_background_brightness` 缩放封面 RGB，舞台面板按 `stageOpacity` 呈黑色半透明叠加在封面上（3D 下远端仍自然渐隐融入封面）。
  - `CoverBackground.kt` 将曲绘解码到长边 ≤1024（RGBA8，alpha 置不透明），按 `bgBlur` 做两轮可分离滑动窗口 box blur（半径 `level * imageMaxDim / 512`，上限短边/8；缓存源图与至多 4 个模糊变体），RGBA 实例变化时才上传。Android 经 `nativeSetCoverBackground(pixels, width, height)`（清空传 `null, 0, 0`）、`nativeSetBackgroundBrightness(brightness)`、`nativeSetStageOpacity(opacity)` 下发，封面激活时 `nativeSetBackgroundStyle(-2)`，关闭或无封面时回退 `backgroundStyle`。控件位于 Customize「显示」页「舞台与语言」卡与游玩抽屉的 `DrawerBackgroundSection`。
  - 未启用封面背景或无封面时，当 `proj.is_perspective || surface 宽 > 高`，outer frame 仍以全屏 scissor 绘制 `push_immersive_background`（全部 `PROJ_SCREEN_ORTHO`）：
    1. `NocturneDeep` 全屏实底（`flags = 64` 无抗锯齿边缘接缝）；
    2. 纵向夜空渐变（`[0.075, 0.105, 0.225, 0.52]`）与跑道上方微弱冷色地平辉光（`OPPONENT_BLUE` alpha `0.035` additive）；
    3. 左右两侧 Liquid Glass 色洗（左对手侧色、右本地侧色，各两层半宽渐变矩形朝中心渐隐到 `0`，alpha 随 `beat_pulse` 呼吸
       `(strength + 0.03*pulse) * k`），并乘以 `background_brightness`。
  同时 3D 下不再调用竖屏 `push_default_stage_frame`（顶檐/底台外框）；横屏 2D（非 3D）仍画 `push_default_stage_frame`，普通场地实例裁在 `proj.scissor_rect()`；3D 下 Damage 特效用全屏 scissor。

#### H4. 3D 触摸反投影与判定字幕投影

- **Android 触摸反投影在 Rust 会话侧完成**（`crates/rbandroid/src/session.rs::push_touch`）：Kotlin `SurfaceView` 把原始物理像素
  `(x, y)` 与 `eventTime` 纳秒经 `nativeTouch` 交给 Rust（`AMotionEvent_fromJava`），不在 Kotlin 做逆变换。仅当 `phase == Phase::Playing`
  且非回放（`replay_events.is_none()`）时接收；投影取 `self.playfield_projection()`（基于实时 `surface` 宽高与当前 `PlayfieldPerspective`，
  双人强制 `enabled = false`，与 `Renderer::playfield_projection` 的 `resolve_effective_perspective` 规则一致；尺寸经 `nativeSetSurfaceSize`、
  `attach_session` 和每轮渲染前 `active.set_surface` 同步）。
  - `Down`：调 `pixel_to_logical(px, py)`——先用逆单应（3D 在 `f64` 下求逆并检查 `k > 1e-4`；2D 用 `(p - o)/scale` 原平面算式）求逻辑坐标，
    越出半开区间 `[0, PLAY_W=768) × [0, PLAY_H=1360)`（3D 下负零附近 `-1e-3..0` 噪声吸回 `0`）返回 `None` 并**直接丢弃本次按下**。
  - `Move` / `Up`：调 `pixel_to_logical_clamped(px, py)`——钳制到 `[0, 767] × [0, 1359]`；若 3D 点位于灭线上方（`k <= 1e-4`）返回
    回退坐标 `(px < 屏宽一半 ? 0 : 767, 0)`，保证手指滑出画面或到达灭线外仍能正常移动/抬起而不卡键。
  - 映射后的逻辑坐标以 `ClockModel::chart_time(event_time_ns)` 求谱面时间并检查 `playback.accepts_input_at(time_s)`，再生成
    `PointerEvent` 进入判定队列。判定几何、时间窗与 60Hz 定步长完全不变。
- **Kotlin `PlayfieldProjection.kt`** 是 Rust `PlayfieldProjection::from_view` 的数值镜像（同样的 `homography` 构造与 `Float`/`Double` 精度处理），
  提供正向 `logicalToPixel`、`logicalScaleAt`、`coverBottomY`、`farHorizonLogicalY` 等，供 Compose `JudgementOverlay` 和
  `CustomizePreview` 投影绘制使用，不承担触摸反投影。
- **判定字幕的 3D 投影与归属**：
  - 得分五级判定字（JUST/GREAT/GOOD/KEEP/MISS）：native `renderer/config.rs::draws_caption` 对五级恒 `true`，`render_thread` 把它作为
    `rendered` 传给 `session/state.rs`，所以 `state_json_for_field` 不为这些等级下发 `judgements`——**得分判定字全部由 native 渲染**：
    有导入 AFP `Judge*` 精灵时由 `animation.wgsl` 按单应画在轨道平面；无对应精灵时由 `judgement.rs::draw` 用 `PROJ_UPRIGHT_TEXT`
    画在判定点透视中心处（不斜切、不纵向压扁）。
  - Compose `JudgementOverlay`（`PlayScreen.kt`）：内部按 `PlayfieldProjection.fromView(width, height, ..., widthFirstInPortrait = true)`
    构造全屏投影。Android 上 HUD JSON 下发的 `flashes`（`judgements`）因五级由 native 绘制而为空，`keeps` 为活跃长条的持续 `KEEP`
    字幕（另外组件本身也支持 `flashes` 回退绘制）。每条字幕逻辑 x 取 `xLogical`（KEEP 取 `keep.x`）、逻辑 y 取
    `zoneMid = lineY + (auxY - lineY) * posFrac`（`posFrac` 由 `posPercent` 百分比换算），屏幕位置用
    `projection.logicalToPixel(xLogical, zoneMid)` 计算（`null` 则跳过），字号像素 `captionPx = 26f * projection.logicalScaleAt(zoneMid)
    * sizePercent / 100f`（`captionPx <= 1f` 的远端退化字幕跳过），再经 `with(density) { captionPx.toDp().toSp() }` 转成 `sp`
    （物理 px 先转 dp 再转 sp，不重复乘 density）；文本放在固定宽 `160.dp` 的居中 `Box` 内，用 `graphicsLayer` 平移到投影中心
    `(cx, cy)`（`translationX = cx - 80.dp` 对应像素，`translationY = cy - captionPx*1.6/2`），因此随 3D 透视收缩、`sceneScale`
    缩放同步移动。
  - 过场 READY：3D 下 `ready.rs` 用 `PROJ_SCREEN_ORTHO` 全屏压暗幕布 + `PROJ_UPRIGHT_TEXT` 字母（纵向不压扁），由 native 渲染。
  - 注：`PlayScreen` 内 `Phase.READY` 分支不渲染 Compose `ReadyPanel`；谱面与打击音就绪后 `LaunchedEffect` 自动调用 `nativePlay()`，
    Pre-Stage 的 READY 控制台在选曲页弹出（见 H6）。

#### H5. 游玩页横屏 HUD、暂停菜单与实时轨道设置抽屉（`PlayScreen.kt`）

- **顶栏（`marquee` 行）**：该 `Row` 在 `PlayScreen` 顶层显示（`Alignment.TopCenter`；横屏单人 `PlayHudLayout.CleanWings` 且处于 `PLAYING`/`PAUSED` 时整行隐藏，改由 `CleanWingsHud` 承担曲名/难度与操作钮，其余状态常显；背景纵向渐变 `Color(0x880B0F1E)` → `Color(0x280D1224)`
  → `Transparent`，间距 `8.dp`）；横屏内边距收紧为 `top = safe.top`、`bottom = 4.dp`、`start = safe.start + 10.dp`、`end = safe.end + 10.dp`
  （竖屏为 `safeV`/`8.dp`/`18.dp`）。内容依次为：
  - 曲名（`titleMedium` 衬线粗体 `GoldBright`、带 `Shadow(0xCC0B0F1E, Offset(0f, 1.5f), 4f)` 阴影、`maxLines = 1` 省略、`weight(1f)`）；
  - 难度徽章（圆角 `7.dp`、底色 `dv.core` alpha `0.78`、文字 `${dv.shortTag} ${level ?: "?"}`，`labelSmall` 粗体 `Gold98`）；
  - `marqueeMods` 非空时的 `ActiveModBadges`（含 `WIND_UP`/`WIND_DOWN` 时 `maxVisible = 2` 且 `rateLabel = null`，否则 `maxVisible = 3`
    并显示速率标签；有 Wind Up/Down 且 `hud != null` 时另画 `LiveRatePill` 实时倍率胶囊）；
  - `hud?.autoplay == true && ModId.AUTOPLAY !in marqueeMods` 时紫底 `play_autoplay_tag` 标签；`replaying` 时蓝底 `play_replay_tag` 标签；
  - **轨道设置钮**（`Surface` 圆形 `34.dp`、底色 `Color(0xC20B0F1E)`、内嵌 `Icons.Rounded.Tune` `18.dp` `GoldBright`）：仅在
    `landscape && (phase == Phase.PLAYING || phase == Phase.PAUSED)` 显示。`PLAYING` 中点击**先 `RbPlayer.nativePause()` 再置**
    `showTrackDrawer = true`；`PAUSED` 中直接置 `showTrackDrawer = true`。无障碍描述为 `play_track_drawer_open`（「轨道设置」）。
  - **暂停钮**（圆形 `34.dp`、底色 `Color(0xC20B0F1E)`、`Icons.Rounded.Pause`）：仅 `phase == Phase.PLAYING` 显示，点击 `nativePause()`。
  因此横屏 `Phase.READY` 阶段顶栏仍显示曲名/难度等信息，只是不显示 Tune 与暂停按钮；下述 `PlayHudLayout` HUD、`LandscapeCountsCard`
  与 `JudgementLayer` 仅在 `PLAYING`/`PAUSED` 组合条件成立时绘制。
- **游玩界面布局 `PlayHudLayout` 与左翼判定计数卡 `LandscapeCountsCard`**：
  - `PlayHudLayout`（`PlayerSettings.kt`，持久化键 `play_hud_layout`）提供两档：`CleanWings`（默认，「侧翼清场」）与 `Classic`（「街机经典」），可在 Customize「显示」页顶部或横屏单人游玩右侧抽屉内实时切换（双人抽屉不显示该开关）。
  - **侧翼清场模式**（横屏单人且选择 `CleanWings` 时 `useCleanWingsHud == true`）：通过 `RbPlayer.nativeSetHideFieldHud(true)` 关闭原生场内分数/连击/对手分数/量表与判定计数绘制，使轨道中央清场；外翼由 Compose 以无描边半透明暗玻璃卡片（`Color(0xA60B0F1E)`）承接全部游玩读数，确保在亮白或深色封面背景下均有高对比度：
    - **左上**（`Alignment.TopStart`）：评级徽章（由实时 `achievement` `0..1` 乘 `10000` 查 `nativeRankIndex`）+ `SCORE` 进度条（刻度对齐真实段位门槛 `55/65/80/90/95/98%`）+ `%07d` 等宽分数 + 单行曲名，下方内嵌 `TimingHud`；
    - **左翼中部**（`Alignment.CenterStart`，避让左上集群）：定宽 `112.dp` 纵向五行 `LandscapeCountsCard`；
    - **右上**（`Alignment.TopEnd`）：`LIFE`（HARD）或 `CLEAR`（标准，含 `70%` 门槛线）量表胶囊 + 难度徽章 + Mod/AT/Replay 徽章 + `34.dp` 圆形 Tune 与暂停钮；
    - **右翼中部**（`Alignment.CenterEnd`，`combo > 0 && !showTrackDrawer`）：独立暗玻璃大号 `COMBO` 卡片（连击递增带缩放脉冲）。
  - **左翼判定计数卡 `LandscapeCountsCard`（横屏两档布局通用）**：横屏 `PLAYING`/`PAUSED` 下 `!countsInField` 即显示，固定位于**左侧翼**（`Alignment.CenterStart`，`padding(start = safe.start + 12.dp, top = if (useCleanWingsHud) 56.dp else 0.dp)`），绝不放在判定线下方也不随右侧抽屉隐藏；宽固定 `112.dp`、圆角 `12.dp`、无描边暗玻璃底 `Color(0x8C0B0F1E)`，两列等宽对齐显示 `JUST`（`GoldBright`）、`GREAT`（`InkLight`）、`GOOD`（`InkMuted`）、`KEEP`（`Color(0xFFB8E36B)`）、`MISS`（`Color(0xFFFF6E7E)`）。仅竖屏保留底部 `Hud(...)` 条。
  - 街机经典模式（`Classic`）下 `nativeSetHideFieldHud(false)` 保留原生场内分数/连击/对手分数/量表/判定计数，顶栏与左翼 `TimingHud`/`ScoreBlock` 回退、`DebugOverlay` 均照旧渲染。
- **暂停菜单 `PauseMenu` 横屏**：显示条件为 `hud?.phase == Phase.PAUSED && !showTrackDrawer`（抽屉打开期间隐藏暂停菜单，关闭抽屉且仍暂停时露出）。
  外层全屏遮罩为 `Color(0xB8060812)`（点击遮罩不关闭、不穿透），按横屏 `screenSafePadding()` 四向内缩；面板宽
  `fillMaxWidth(0.58f).widthIn(max = 460.dp)`（竖屏 `0.84f`/上限 `360.dp`）配 `goldFrame(corner = 20.dp)`，内部 `Column` 可纵向滚动
  （`fadingVerticalScroll`，横屏内边距横 `18.dp` 纵 `10.dp`、子项间距 `6.dp`，竖屏横 `24.dp` 纵 `22.dp` 间距 `10.dp`）。
  内容依次为标题 `play_paused_title`、单行省略曲名、难度徽章与分数/连击胶囊（`play_hud_score`/`play_hud_combo`），有 Mod 或非排名
  时显示 Mod 徽章盒（`maxVisible` 横屏 4 / 竖屏 5）与不计成绩标签（`play_ready_unranked_tag`）。横屏底部按钮排成两行两列（两行各
  `Row(spacedBy(10.dp))`，四键均 `height = 38.dp`、`corner = 19.dp`、`weight(1f)`）：
  - 第一行：「继续」（`common_resume`，`GlassTone.Amethyst` + `PlayArrow` 图标，点击 `onResume`）与「轨道设置」（`play_track_drawer_open`，
    `GlassTone.GoldOutline` + `Tune` 图标，点击 `onTrackSettings` 置 `showTrackDrawer = true`）；
  - 第二行：「重试」（`common_retry`，`GlassTone.GoldOutline` + `Refresh` 图标，点击 `onRetry`）与「返回」（`common_back`，
    `GlassTone.Sapphire`，点击 `onExit`）。竖屏保持同顺序的四个全宽纵向大按钮。
- **右侧实时轨道设置抽屉 `PlayTrackSettingsDrawer`**：
  - 可见性与生命周期：`visible = showTrackDrawer && (phase == PAUSED || phase == PLAYING)`。`LaunchedEffect(phase)` 在 `phase`
    离开 `PLAYING`/`PAUSED` 时自动把 `showTrackDrawer` 置 `false`；抽屉打开期间 `BackHandler` 拦截返回键只关闭抽屉（不退出也不恢复播放）。
  - 尺寸与视觉：右缘对齐（`Alignment.CenterEnd`），进入/退出为 `slideInHorizontally`/`slideOutHorizontally` + `fadeIn`/`fadeOut`；
    横屏宽 `fillMaxWidth(0.42f).widthIn(min = 300.dp, max = 440.dp)`、满高（竖屏也可从暂停菜单打开抽屉，宽 `0.86f`/上限 `380.dp`）。
    面板内容行整体带 `padding(start = 16.dp)` 为左缘拉手让位，卡片左上/左下圆角 `20.dp`，底色为接近不透明的夜曲纵向渐变
    `#141B30`（alpha `0xF5`）→ `#0B0F1E`（alpha `0xFA`）（后方实时轨道轮廓隐约可透），带 `0.75.dp` `GoldDim`（alpha `0.35`）细描边、
    面板内左缘 `1.5.dp` 香槟金纵向渐变光条（静态渐变，无动画），左缘外侧居中一个 `24×68.dp` 圆角拉手（`#141B30` 近实底、金描边、
    右箭头图标，点击关闭）。全屏外部遮罩为极浅暗色 `Color(0x14060812)`，点击遮罩只关闭抽屉。
  - 顶栏（固定不滚动）：标题「轨道与视角设置」（`play_track_drawer_title`）+ 状态胶囊（横屏 `tiltTrack && !dualPlay && trackTiltDeg > 0`
    时显示 `3D · {trackTiltDeg}°`，否则 `2D`；抽屉内 `trackTiltDeg` 为整数档，与核心 `> 0.5°` 判定在整数取值下等价）+「重置」按钮
    （调 `settings.resetTrackPerspective()`，仅恢复 `tiltTrack=true`、`trackTiltDeg=45`、`laneCoverPercent=0`、`sceneScale=1.0`，不改屏幕方向）。
    下方 `OrnamentDivider` 分隔。顶栏内边距横屏收紧为 `start = 12.dp, end = 10.dp, top = safe.top + 4.dp, bottom = 4.dp`（竖屏 `end = 12.dp`、
    `top = safe.top + 8.dp`、`bottom = 6.dp`）。
  - 中部独立滚动设置区（`Modifier.weight(1f).verticalScroll(...)` 独立滚动；横屏内边距横 `12.dp` 纵 `4.dp`、纵向间距 `4.dp`，竖屏纵内边距 `8.dp`
    间距 `8.dp`；无 Hold 调整或其他项目）。横屏单人（`!dualPlay`）顶部另有「游玩界面布局」（`PlayHudLayout.entries`）`GameSegmentedControl`
    实时切换；`4ea9710` 起 `DrawerBody` 按 `landscape` 分横屏紧凑控件与竖屏原大控件两套排布，参数范围、步进与持久化键完全相同：

    | 项目 | 横屏紧凑控件（`landscape == true`） | 竖屏分支控件 | 范围/步进与 `onValueChange` | 启用条件与提示 |
    |---|---|---|---|---|
    | 使用倾斜轨道（`play_track_tilt_toggle`） | 自定义紧凑行（圆角 `12.dp`、`Color(0x4413172A)` 底、`spacedBy(8.dp)`、内边距横 `8.dp` 纵 `4.dp`）：标题 `labelMedium` SemiBold + 可选 `tiltHint`（`labelSmall` `OpponentBlueLight`）+ `GameToggleSwitch`；整行 `clickable(role = Role.Switch)` | `GameSettingToggleRow`（`hint = tiltHint`，未传 `enabled` 故开关本身不禁用） | 布尔切换 `settings.copy(tiltTrack = next)` | 横屏：整行与开关为 `enabled = !dualPlay`（单人关闭后可随时重开）；双人 `tiltHint` 为「双人模式固定使用平面 2D 轨道」。竖屏：开关可切，仅显示双人/非横屏提示 |
    | 轨道斜度（`play_track_tilt_angle`） | `DrawerCompactSliderRow`（`TrendingUp` 图标） | `GameSettingRow` + `GameSlider` | `0..60`，`steps = 59`，`raw.roundToInt()`，值胶囊 `${deg}°` | `enabled = tiltEnabled`（`tiltTrack && !dualPlay`） |
    | 挡板位置（`play_track_lane_cover`） | `DrawerCompactSliderRow`（`ClearAll` 图标） | `GameSettingRow` + `GameSlider` | `0..70`，`steps = 69`，`raw.roundToInt()`，值胶囊 `${pct}%` | 始终启用（不受 `tiltTrack` 开关影响，2D/3D 都可见） |
    | 场景缩放（`play_track_scene_scale`） | `DrawerCompactSliderRow`（`AspectRatio` 图标） | `GameSettingRow` + `GameSlider` | `0.50..1.25`，`steps = 74`，`(raw*100).roundToInt()/100f`，值胶囊 `%.2f×` | 始终启用（横屏 2D 与 3D 生效；竖屏 2D 核心忽略） |

    其中 `DrawerCompactSliderRow` 为圆角 `10.dp`（`Color(0x4413172A)` 底、内边距横 `8.dp` 纵 `2.dp`）小卡：上行 `Row(spacedBy(6.dp))` 放
    `15.dp` 图标（`GoldBright`）与标题（`labelMedium` SemiBold `InkLight`）和右侧 `GameValuePill`（`GoldBright` accent），下行
    `GameSlider(modifier = Modifier.height(26.dp))`。抽屉中部在横屏单人还包含「游玩界面布局」（`CleanWings` / `Classic`）实时分段开关（双人不显示），
    以及 `DrawerBackgroundSection`：「曲绘封面」开关（`settings_cover_background`，默认开）+ 背景亮度（`0..1`，默认 `1.0`，值胶囊百分比）、
    背景模糊（`0..25`，默认 `0`，`steps = 24`，`enabled = settings.coverBackgroundEnabled`）、轨道不透明度（`0..1`，默认 `0.5`，值胶囊百分比）
    三条 `DrawerCompactSliderRow` 实时滑条；顶部「重置」调 `resetTrackPerspective()` 仅重置 4 项轨道透视字段，不改屏幕方向、HUD 布局与封面背景设置。
  - 底部固定双键（不随中部滚动）：「暂停菜单」（`play_track_pause_menu`，`GlassTone.GoldOutline`，只调 `onClose` 关闭抽屉，
    会话保持 `PAUSED` 并露出底层 `PauseMenu`）与「继续游玩」（`play_track_resume_play`，`GlassTone.Amethyst` 带 `PlayArrow` 图标，
    调 `onResumePlay` 关闭抽屉并 `RbPlayer.nativeResume()`），两键均 `weight(1f)` 等宽，高度 `if (landscape) 34.dp else 38.dp`、
    圆角 `if (landscape) 17.dp else 19.dp`，行内边距横屏 `top = 5.dp, bottom = safe.bottom + 5.dp`（竖屏 `top = 8.dp, bottom = safe.bottom + 8.dp`）。
  - **实时变轨与背景链路**：拖动滑块/切换开关时每次 `onValueChange` 立即回调 `onSettings` → 更新 Compose 顶层 `settings` 状态并
    `settings.save(...)` 写入 `SharedPreferences` → 触发 `PlayScreen` 的 `LaunchedEffect`：轨道 4 项（`settings.tiltTrack`、`trackTiltDeg`、
    `laneCoverPercent`、`sceneScale`）调用 `RbPlayer.nativeSetPerspective(settings.tiltTrack, trackTiltDeg.toFloat(),
    laneCoverPercent.toFloat(), sceneScale)`；`settings.playHudLayout` 经 `useCleanWingsHud` 调用 `nativeSetHideFieldHud`；
    `coverBackgroundEnabled`/`entry.coverFile`/`bgBlur` 触发后台解码并经 `nativeSetCoverBackground(pixels, width, height)` 上传、随后
    `nativeSetBackgroundStyle(-2)`（关闭、无封面或失败时 `nativeSetCoverBackground(null, 0, 0)` 并恢复 `backgroundStyle`）；
    `bgBrightness`、`stageOpacity` 分别调用 `nativeSetBackgroundBrightness`、`nativeSetStageOpacity`。原生 `Command::SetPerspective`
    同步写 `VISUAL_CONFIG.perspective`、当前 `renderer` 与活跃 `session` 并置 `perspective_dirty` 立即安排出帧（无 vsync 时间戳时用
    `monotonic.now_ns()`）；`Command::SetHideFieldHud`、`SetBackgroundBrightness`、`SetStageOpacity` 同样写入 `VISUAL_CONFIG` 并实时应用到当前
    presenter；`SetCoverBackground` 更新渲染线程纹理并在 surface 重建时重传。因此**暂停中和 READY 阶段调整轨道设置与 HUD 隐藏开关也会
    立即出帧**（`perspective_dirty` / `visual_dirty` 触发唤醒重绘，无 vsync 时间戳时用 `monotonic.now_ns()`）；背景亮度/舞台不透明度/封面
    参数随下一次渲染帧生效（重绘随设备显示 vsync，不承诺固定 60fps，也不改变判定 60Hz 模拟步长）；无须 `nativeResume()`。

#### H6. 全页面横屏适配（选曲 / READY / Customize / 结算 / 宽屏弹窗）

各页分支统一以 `isLandscapeScreen()`（优先 `LocalWindowInfo.current.containerSize` 宽高均为正时 `width > height`，否则回退 `LocalConfiguration.current` 的 `screenWidthDp > screenHeightDp`）切换，竖屏原有布局与交互保持不变。

- **选曲页横屏 `LandscapeSelectConsole`**（`SelectScreen.kt`，外层 `screenSafePadding()` 四向内缩后再加横 `10.dp`、纵 `5.dp` 内边距，
  纵向 `spacedBy(6.dp)`）：
  1. **单行融合命令栏**：高固定 `42.dp`、不换行。左起品牌/曲数信息 → 中间搜索框（弹性宽度）与「全库」切换、排序、筛选控件（控件高
     `34.dp` 紧凑胶囊）→ 最右「设置」入口（调 `onOpenCustomize(CustomizeTab.Display)`，直达 Customize 的「显示」页「横屏与倾斜轨道」卡）。
  2. **主体双栏行**：`BoxWithConstraints(Modifier.fillMaxWidth().weight(1f))` 内 `Row`（`spacedBy(10.dp)`）：
     - 左侧 `LandscapeDetailStage`：宽 `leftW = (maxWidth * 0.39f).coerceIn(248.dp, 380.dp)`、`fillMaxHeight()`，金框圆角 `18.dp`
       （横向 `10.dp`、纵向 `8.dp` 内边距，纵向间距 `6.dp`）。上部 `weight(1f)` 独立纵向滚动区包含：
       - 封面与曲目信息行：封面尺寸 `maxWidth * 0.31f` 夹在 `82..112.dp`（按难度底板 `main_mj_base_b/m/wh/h` 或 `s` 难度
         `SpecialJacketPlate`，内嵌封面图，无封面回退 `mj_none`）；右侧曲名（单行跑马灯 `fadingMarquee`）、曲师（单行省略）、
         `BPM` 胶囊，以及可点击循环切换三态的统计胶囊（`statMode % 3`：`0` 最佳成绩 → `1` Rank + 达成率百分比 → `2` Skill 系数），
         点击同时切换 `skillRateMode`；
       - 五难度胶囊行：`DIFFS` 五枚 `weight(1f)` 等宽胶囊（间距 `5.dp`），与右侧顶部难度横条共用 `activeDiff` 并双向同步到持久设置
         `currentDifficulty`；当前曲目没有该难度时 `alpha = 0.34` 且禁用点击，等级用 `levelGlyph` 字形；
       - 若启用 Mod 或无限 JUST REFLEC：显示不计成绩标签（`play_ready_unranked_tag`）与 `ActiveModBadges` 横向行。
       底部固定操作坞（不随上部滚动）：一行并排「游玩设置」（`play_ready_title_short`，高 `34.dp`，带 Mod 计数角标，点击 `onPlaySettings`
       打开 READY 设置弹窗）与「详细」（`select_details_short`，高 `34.dp`，`GoldOutline` 金描边，点击 `onDetails` 打开曲目详情菜单），
       下方全宽 `42.dp` 高 DECIDE 开始条（`canPlay = song != null && diff != null` 才可点，不可点时 `alpha = 0.42`；贴图用 `main_decide_bt_base`，
       文字 `select_decide_start`「开始」；点击 `onDecide` 按 `skipReadyPanel` 决定直接开玩或弹出 READY 控制台）。
     - 右侧列（`Modifier.weight(1f).fillMaxHeight()`，纵向 `spacedBy(4.dp)`）：
       - 顶部 `30.dp` 高五难度横条（当前浏览难度高亮底色 `dv.core` alpha `0.42`，点击切换并持久化 `currentDifficulty`）；
       - 非全库模式（`!state.allLibrary`）下额外一行 `30.dp` 高文件夹导航（未在根目录时提供返回上级胶囊、分类胶囊等横向导航）；
       - 剩余 `weight(1f)` 空间为 `LazyHorizontalGrid` **横向滚动多行网格**（保留列吸附快速滑动、`QuickScrollbar` 底部凹槽式 `24.dp`
         快捷拖动条与溢出边缘渐隐 `fadingEdges`）。
  3. **高度驱动网格尺寸公式 `computeLandscapeCardGridMetrics`**（`SelectScreen.kt`，纯函数，入参为可用宽/高 `dp` 浮点值，
     `scrollbarReserve = 24f`、参考节距 `columnPitch = 328f`、`rowPitch = 154f`）：
     - 行数只看可用高度 `safeH`：`< 150dp` → **1 行**；`150..<320dp` → **2 行**（手机横屏）；`320..<490dp` → **3 行**；`≥ 490dp` → **4 行**
       （平板/大屏），不因屏幕变宽而膨胀成一行大卡；
     - 间距比 `gapRatioY = (rowPitch - 152)/152`（默认 `2/152`）、`gapRatioX = (columnPitch - 322)/322`（默认 `6/322`），`aspect = 322/152`；
       `usableH = max(safeH - scrollbarReserve, 1)`；
     - 由高度反推卡高：`cardHeightFromHeight = usableH / (rows + (rows - 1)*gapRatioY + 8/152)`，再受宽度上限约束
       `maxCardWidth = minOf(322f, safeW / (2.05f * (1 + gapRatioX)))`（保证至少约 `2.05` 列横滚可见性，卡片不会被拉宽），
       `cardHeight = min(cardHeightFromHeight, maxCardWidth / aspect).coerceAtLeast(1)`，`cardWidth = cardHeight * aspect`；
     - 因此任意行数与窗口比例下**卡片严格保持 `322:152` 宽高比**，`rowGap = cardHeight*gapRatioY`、`columnGap = cardWidth*gapRatioX`、
       `topPadding = 2*(cardHeight/152)`、`bottomPadding = 6*(cardHeight/152)` 全部按比例缩放。
     - 非有限输入经 `isFinite()` 守卫回退为 `1f`/默认节距。
  - 浏览曲默认回退与交互（`4ea9710` 起）：`LaunchedEffect(list, state.browsePath)` 在当前筛选结果列表 `list` 非空且 `state.browsePath`
    为 `null` 或不在 `list` 中时，自动把 `browsePath` 设为 `list.first()` 的路径；传给 `LandscapeSelectConsole`（以及竖屏 `DetailPanel`）的
    曲目与 `bpmText`/`onDecide`/`onPlaySettings` 计算均使用 `effectiveBrowseSong = browseSong ?: list.firstOrNull()`，避免筛选后详情舞台为空。
    曲卡交互与竖屏一致：点击未选中曲卡设为浏览选中曲（`browsePath`），点击已选中曲卡切换难度，长按打开曲目上下文菜单。
    曲卡（`SongCard`，横竖共用）标题字号为卡高 `10.6%`、曲师 `10.4%`、BPM `4.8%`，标题与曲师 `TextOverflow.Ellipsis`，**仅当选中卡**
    标题/曲师加 `fadingMarquee()` 跑马灯，未选中卡不滚动。
- **READY 横屏双栏控制台 `ReadyPanel`**（`PlayScreen.kt` 中的 Composable，在选曲页通过遮罩弹出，点击开始才停止选曲预览并进入游玩）：
  - 弹层尺寸：横屏外层修饰符精确为 `fillMaxWidth(0.94f).widthIn(max = 820.dp).heightIn(max = maxPanelH).goldFrame(corner = 20.dp)`，
    其中 `maxPanelH = (LocalConfiguration.current.screenHeightDp.dp - safe.top - safe.bottom - 16.dp).coerceAtLeast(260.dp)`，
    `safe` 取 `screenSafePadding()`；内部 `Row(Modifier.fillMaxWidth().fillMaxHeight())`，左坞底栏固定，不需要整面板滚动即可点到开始。
  - 内部 `Row` 三栏：
    - 左坞 `Modifier.weight(0.36f).fillMaxHeight()`（内边距左右 `14/12.dp`、上下 `12.dp`，纵向间距 `8.dp`）：上部 `weight(1f)`
      `fadingVerticalScroll` 独立滚动放 `heroHeader()`（封面/难度/BPM/最佳成绩英雄区）、`modSummary()`（当前 Mod 摘要）与
      `skipToggle()`（直接开始/跳过开关），底部固定 `bottomActions(true)`（紧凑版「返回」与 DECIDE「开始」双按钮，始终可见）；
    - 中间 `1.dp` 宽全高香槟金纵向渐变分隔线（两端透明、中间 `GoldDim` alpha `0.65`）；
    - 右栏 `Modifier.weight(0.64f).fillMaxHeight()`：顶部固定 `tabBar(7.dp)`（不随内容滚动；三页签「基础设置」「特殊玩法」
      「对手与判定」，特殊玩法带启用计数），下方 `weight(1f)` `fadingVerticalScroll` 独立滚动 `tabContent()`（内边距横 `14.dp`、纵 `10.dp`）。
  - 所有改动照旧经 `onSettings` 立即持久化；竖屏保持原单列卡片布局。
- **Customize Studio 横屏左栏分屏（`CustomizeScreen.kt` + `CustomizePreview.kt`）**：
  - 横屏根容器使用 `screenSafePadding()` 四向内缩，改为全高左右布局 `Row`（不再占用顶部 `44.dp` 标题/页签栏）：
    - **左侧竖向导航栏**（宽 `112.dp`、`fillMaxHeight()`、圆角 `16.dp`、无描边暗底 `Color(0xA8080C18)`）：顶部 `Tune` 图标 + `设置` 标题；中部 `CustomizeVerticalTabRail` 竖排 4 枚页签（`显示 / 音效 / 判定 / 导入`，选中项带香槟金竖条与紫晶横向渐变）；底部固定 Sapphire 风格「关闭」按钮。
    - **右侧全高内容区**（`Modifier.weight(1f).fillMaxHeight()`）：
      - 「显示」（`Display`）与「判定」（`Judgement`）页：`PlayfieldPreviewStage(fillHeight = true)`（`weight(0.47f)`）与设置滚动列（`weight(0.53f)`）并排享完整屏幕高度；
      - 「音效」（`Audio`）与「导入」（`Library`）页：居中滚动列（`widthIn(max = 760.dp)`、`fillMaxHeight()`）。切页自动 `scrollTo(0)`。
    - 预览卡 `PlayfieldPreviewStage` 是 **Compose `Canvas` + `DrawScope` 自绘预览（不走 native wgpu 渲染器）**，复用皮肤图集位图与 Kotlin `PlayfieldProjection.fromView`：在横屏 `fillHeight = true` 时强制展开并隐藏折叠箭头；当开启 3D 倾斜且预览画布偶发偏方（`sw <= sh`）时，自动以 `projH = (sw * 0.68f).coerceAtMost(sh)` 保持横屏 3D 透视比例并垂直居中绘制，保证 `3D · 45°` 始终呈现真实 3D 透视。预览挡板同样改为仅绘香槟金参考线并用 `clipRect` 裁切线上方音符；选择 `CleanWings` 布局时 3D 预览自动隐藏演示用场内分数 `012450`。
  - **Display 页「横屏与倾斜轨道」卡**（`settings_section_landscape_track`，位于 Display 页**最顶部**，图标 `Icons.Rounded.Tune`）：
    1. **屏幕方向**（`settings_orientation_label`）`GameSegmentedControl` 三档分段按钮（`跟随系统 / 竖屏 / 横屏`，默认 `竖屏`）；
    2. **游玩界面布局**（`settings_hud_layout_label`）`GameSegmentedControl` 两档分段按钮（`侧翼清场 / 街机经典`，默认 `侧翼清场`）；
    3. **使用倾斜轨道开关**（`play_track_tilt_toggle`）：`GameSettingToggleRow` 带 `enabled = !settings.dualPlay`；双人时下方显示 `play_track_tilt_hint_dual` 提示文字；
    4. **轨道斜度**：行首标签 + 当前值胶囊 `${trackTiltDeg}°` + 单项默认值小胶囊（文字为 `mod_rate_reset`：「默认」/`Reset`/`初期化`，
       紫晶底色 `AmethystCore` alpha `0.22`，点击恢复 `DEFAULT_TRACK_TILT_DEG = 45`）横排一行，下方 `GameSlider`（`valueRange = 0f..60f`，
       不传 `steps` 连续拖动，`onValueChange` 内 `raw.roundToInt().coerceIn(0, 60)`）。滑块与该行 `alpha` 由 `tiltAngleEnabled = tiltTrack && !dualPlay`
       控制（禁用时行 `alpha = 0.5`）；单项默认胶囊另有自己的启用条件 `tiltResettable = tiltAngleEnabled && trackTiltDeg != 45`
       ——已是默认值或倾斜不可用时 `enabled = false` 且胶囊 `alpha = 0.45`，可重置时 `alpha = 1f`；
    5. **挡板位置**：行首标签 + `${laneCoverPercent}%` 值胶囊 + 同款 `mod_rate_reset` 小胶囊 + `GameSlider`（`0f..70f` 连续拖动取整到
       `0..70` Int）。`GameSlider` 始终可用；默认胶囊在 `laneCoverPercent == 0`（`DEFAULT_LANE_COVER_PERCENT`）时禁用并呈 `alpha = 0.45`，否则点击恢复 `0`；
    6. **场景缩放**：行首标签 + `%.2f×` 值胶囊 + 同款 `mod_rate_reset` 小胶囊 + `GameSlider`（`0.50..1.25`，连续 `raw.coerceIn(...)`
       保留浮点，显示两位小数）。`GameSlider` 始终可用；默认胶囊在 `sceneScale == 1.0f`（`DEFAULT_SCENE_SCALE`）时禁用并呈 `alpha = 0.45`，否则点击恢复 `1.00×`（核心只在横屏乘 `sceneScale`）；
    7. 右下角对齐的「重置」按钮（`GameGlassButton`，`GlassTone.Sapphire`，高 `32.dp`）：调 `resetTrackPerspective()`，只把上述 4 个轨道字段
       恢复默认（`true / 45 / 0 / 1.0`），**保留当前 `screenOrientation`**。
- **结算页横屏（`ResultBoard.kt`）**：
  - 横屏不画竖屏 `ResultFramingTrim` 上下框饰（`if (!landscape && slackV > 16.dp)` 条件），内容区按 `screenSafePadding()` 四向内缩；
    全屏背景仍为 `bg_select` 与暮色蒙层。
  - 动态逻辑板高与缩放单位（`4ea9710` 起）：
    `val hasLowerPanel = state.collection != null || (timing != null && panel != TimingPanelState.Hidden)`；
    `val logicalBoardH = if (hasLowerPanel) 1360f else 1055f`；
    `val unitL = minOf((availW * 0.48f) / 768, availH / logicalBoardH)`（`availW`/`availH` 为扣除四向安全区后的可用宽/高，`coerceAtLeast(1.dp)`）。
    即没有下方 JUST COLLECTION 与延迟校准面板时把逻辑板底部空白裁到 `1055`（主结算板槽位底约 `1035`），让上半张结算板在横屏获得更大 `unitL`；
    有任一内部面板时保留完整 `1360` 逻辑高度。
  - 主体 `Row`（左右安全区 padding，`Arrangement.spacedBy(8.dp)`，`CenterVertically`）左右两栏：
    - 左栏 `ResultBoardCanvas`：`Modifier.weight(0.48f).fillMaxHeight()`，传 `unit = unitL`、`logicalBoardH = logicalBoardH`（参数默认
      `1360f`，竖屏不传用默认）、`showScrollHint = false`；内部外层 `Box` 以 `Alignment.Center` 居中，子容器为
      `Box(Modifier.size(unit * 768, unit * logicalBoardH).clipToBounds(), contentAlignment = Alignment.TopCenter)`，
      再内包完整的 `Box(Modifier.size(unit * 768, unit * 1360).then(buttons))`——即板内所有文字、按钮与 `ResultTimingOverlay`
      延迟校准卡（逻辑槽 `570,1145,376,248`）坐标与 `unit` 缩放仍严格遵循 `768×1360` 几何，外层按 `logicalBoardH` 顶部对齐裁剪视口。
      「Apply」建议确认弹窗仍用 `GameModalDialog`。
    - 右栏 `Column(Modifier.weight(0.52f).fillMaxHeight().fadingVerticalScroll())`：独立纵向滚动 `ResultDetailPage`，传参
      `modifier = Modifier`（`4ea9710` 起不再额外传 `6/4.dp` 外边距）与 `compact = true`（其余 `report`/`title`/`difficulty`/`history`
      与竖屏同源）。`ResultDetailPage(compact = true)` 紧凑契约：
      - 外框：`padding(horizontal = 4.dp, vertical = 2.dp)` + `goldFrame(16.dp)` + `padding(10.dp)`，子项间距 `6.dp`；标题后 `OrnamentDivider`
        仅在 `!compact` 绘制；
      - 紧凑头部：单行 `Row(spacedBy(8.dp))`，左 `Column(weight(1f))` 放 `analysis_title`（`titleMedium` `GoldBright` 单行省略）与
        `"$title · $difficulty"`（`labelSmall` `InkMuted` 单行省略），右侧 `report != null` 时并排两枚紧凑分享按钮（`analysis_share_png`、
        `analysis_share_json`，高 `30.dp`、圆角 `15.dp`、图标 `14.dp`）；非 compact 为 `titleLarge` 标题 + 下方 `38.dp` 分享按钮行。
        横屏调用未传 `chartPath`（默认 `null`）与 `onReplay`（默认 `null`），所以回放核验按钮、观看回放按钮与 `analysis_replay_unavailable`
        提示（需 `chartPath != null` 才进入分支）均不渲染；
      - 汇总与分布区（`ResultAnalysisBody` compact 分支）：外边距 `0`、间距 `6.dp`；汇总卡 `goldFrame(12.dp).padding(10.dp)`、间距 `4.dp`，
        顶部为单行 `Row`（`analysis_rank_summary` `titleMedium` + CLEAR/FAILED 状态胶囊）及 `SCORE` 行，下接横向可滚的 `ResultAnalysisModStrip`；
        `ReportCounterBars` 上方渲染 `analysis_distribution`（「判定分布」）标题（`titleSmall`，无分隔线），条形行距 `3.dp`、标签宽 `64.dp`（`labelSmall`）、条高 `12.dp`、间距 `6.dp`（非 compact 为 `5.dp`/`72.dp`/`bodyMedium`/`15.dp`/`9.dp`）；
        紧凑总评、SCORE、紧凑 Mod 徽章与「判定分布」条形图一并纳入横屏首屏可视区，超出部分由右栏 `fadingVerticalScroll()` 承接。
- **宽屏 `GameModalDialog` 与对话框适配（`GameUi.kt`、`SelectDialogs.kt`、`ChartAnalysisScreen.kt`）**：
  - 客户端弹窗统一走自定义 `GameModalDialog`（无原生 `AlertDialog(` 调用）。横屏分支：
    `DialogProperties(usePlatformDefaultWidth = false)`，外层宽 `fillMaxWidth(0.86f).widthIn(max = landscapeMaxWidth)`
    （参数 `landscapeMaxWidth` 默认 `680.dp`；谱面分析页 `ChartAnalysisScreen.kt` 传 `720.dp`），左右各加 `safe.start`/`safe.end`
    安全区 padding；最大高 `maxDialogHeight = (screenHeightDp - safe.top - safe.bottom - 16.dp).coerceAtLeast(240.dp)`
    （竖屏为 `fillMaxWidth(0.92f).widthIn(max = 440.dp)`，最大高 `screenHeightDp - 2*safeV`，同样下限 `240.dp`）。
  - 视觉与结构契约不变：圆角 `20.dp` 金框 + `20.dp` 阴影；内部固定头部（标题/副标题或 `headerExtra`）+ 中部 `weight(1f, fill = false)`
    内滚 `content`（超出最大高时正文区滚动，头尾固定）+ 底部 `actions` 行；`ProvideLocalized` 包裹保证多语言即时生效。
  - 曲目上下文弹窗 `SongContextModal`（`SelectDialogs.kt`）在横屏把底部操作区压缩为 2×2 按钮网格：上方 `OrnamentDivider`
    内边距由竖屏 `vertical = 4.dp` 收紧为 `vertical = 2.dp`，下方 `Column(spacedBy(6.dp))` 内两 `Row`（各 `spacedBy(8.dp)`），
    四枚按钮均 `height = 34.dp`、`weight(1f)` 等宽——第一行「成绩记录」（`select_view_scores`，`Sapphire`）与「谱面分析」
    （`analysis_charts`，`Amethyst`），第二行「清除成绩」（`select_clear_scores`，`Danger`）与「删除歌曲」
    （`select_delete_song`，`Danger`）。竖屏保持原两行按钮加一行全宽「删除歌曲」的大按钮布局（默认按钮高度）。

#### H7. Web 预览器同步（4 控件、三语 i18n、3D 指针反投影）

- **WASM 接口 `set_perspective`**（`crates/rbviewer-web/src/app.rs`）：签名 `set_perspective(enabled: bool, tilt_deg: f32, lane_cover_percent: f32, scene_scale: f32)`，内部将 `lane_cover_percent / 100.0` 转比例后构造 `PlayfieldPerspective` 并调 `.sanitized()`（钳制 `0..60°`、`0..0.70`、`0.50..1.25`，非有限回默认），再 `self.renderer.set_perspective(perspective)` 并**立即调用 `self.render()`**——纯表现层设置，不改 `Playback`/判定状态，暂停或尚未装载谱面时也立即重绘。JS 侧 `viewer/www/viewer.mjs` 的桥接方法 `setPerspective` 调 `raw.set_perspective(...)`（布尔转 `Boolean(enabled)`，数值转数值）。
- **4 项 DOM 控件与 `VisualSettingsView`**（`viewer/www/index.html`、`viewer/www/visual-settings-view.mjs`）：
  - 控件位于设置面板视觉区：`#tiltTrack` 复选框（初值未勾选）、`#trackTiltDeg` range（`min=0 max=60 step=1 value=45`，初值 `disabled`）、
    `#laneCoverPercent` range（`min=0 max=70 step=1 value=0`）、`#sceneScale` range（`min=0.50 max=1.25 step=0.01 value=1.00`），
    对应数值标签 `#trackTiltDegValue`（初值 `45°`）、`#laneCoverPercentValue`（`0%`）、`#sceneScaleValue`（`1.00`——Web 标签不带 `×` 后缀）。
  - `PERSPECTIVE_DEFAULTS = { enabled: false, tiltDeg: 45, laneCoverPercent: 0, sceneScale: 1 }`；`normalizePerspective` 用
    `finiteOr` + `clamp` 清洗任意输入（`0..60`、`0..70`、`0.5..1.25`，非有限回默认，`enabled` 转布尔）。
  - 绑定行为（`bindPerspective`/`applyPerspective`）：监听 4 个控件的输入事件，拖动任一滑块或切换勾选都即时读取当前值 → `normalizePerspective` →
    更新标签与 `trackTiltDeg.disabled = !values.enabled`（斜度滑块只在勾选「使用倾斜轨道」时可拖；`laneCoverPercent` 与 `sceneScale`
    在关闭倾斜时保持可用）→ 调 `viewer.setPerspective(values.enabled, values.tiltDeg, values.laneCoverPercent, values.sceneScale)`。
  - `VisualSettingsView.setPerspective(enabled, tiltDeg, laneCoverPercent, sceneScale)`（页面暴露为 `window.__rbViewer.setPerspective`）：
    先 `normalizePerspective`，若 4 个 DOM 控件齐全则同步回写控件（`scale.value = toFixed(2)`）再经 `applyPerspective()` 下发并返回清洗后对象；
    控件缺失时也调用 `viewer.setPerspective`（带可选链守卫）并返回清洗后对象。这 4 项透视设置**不写入 `localStorage`**，刷新页面回到
    `PERSPECTIVE_DEFAULTS`（区别于其他持久化视觉设置）。
- **三语 i18n**（`viewer/www/i18n.mjs`）：`zh` / `en` / `ja` 三本字典均补齐 8 个键：`settings.tilt_track`、`settings.tilt_track_note`、
  `settings.track_tilt_deg`、`settings.track_tilt_deg_note`、`settings.lane_cover`、`settings.lane_cover_note`、`settings.scene_scale`、
  `settings.scene_scale_note`（如 zh「使用倾斜轨道」「横屏下启用 3D 倾斜轨道，不影响判定」「轨道倾斜角」「0°–60°，勾选倾斜轨道后生效」等；
  ja「傾斜レーンを使用」「レーン傾斜角」等；en「Tilted Track」「Track Tilt」「Lane Cover」「Scene Scale」等）。HTML 标签用 `data-i18n`、
  滑块无障碍标签用 `data-i18n-attr="aria-label:settings.track_tilt_deg"` 等绑定，随 `#language` 切换即时刷新且不刷新页面。
- **3D 指针反投影**：
  - DOM 输入适配 `viewer/www/playfield-input.mjs`：把 `PointerEvent` 的 `clientX/clientY` 按 `canvas.getBoundingClientRect()` 与
    `canvas.width/height` 换算为 canvas 物理像素（`(clientX - rect.left) * canvas.width / rect.width`，Y 同理），并使用
    `getCoalescedEvents()` 合并采样（无该方法时回退单事件）；在 `pointerdown` 捕获指针并立即调用 `viewer.pointer(id, 'down', x, y, time)`
    驱动即时判定，滑出或 `up`/`pointercancel`/`lostpointercapture` 时用该指针最后成功采样的坐标收尾释放，避免粘键。
  - WASM 侧 `Viewer::pointer`（`app.rs`）在 `Mode::Game` 且时间有效、`playback.accepts_input_at(time_s)` 通过后，调用
    `self.renderer.playfield_projection().pixel_to_logical(px, py)` 把 canvas 物理像素经**当前有效投影**（含 3D 逆单应或 2D Letterbox、
    `sceneScale`，`fit` 为 Web 默认 `Letterbox`）逆映射到逻辑坐标，替代原先固定 2D `layout::playfield_to_logical` 的逆算；
    越出逻辑场或透视灭线外返回 `None` 时 `pointer` 返回 `false`，不改变判定或触摸状态。
  - Web 双人回退同样生效：当设置 `player_side == 2`（双人）时，`renderer` 的 `playfield_projection()` 经 `resolve_effective_perspective`
    把 `enabled` 置 `false`，指针反投影自动与渲染一致回到平面 2D。

## 三、实施状态（2026-12-03 起；H 项 2026-12-29 更新）

- **A 判定环数量：已实施**。渲染器 `set_ring_xs`；难度键 b/m → 2 环（128/640）、h/w → 3 环
 （128/384/640）。Android 在 `LoadSong` 时按难度键注入；web 端 `loadSong` 同步。MEDIUM/HARD
 两端截图验证通过。
- **B 同押光束：已实施**。`route_side` 组内按 x 排序相邻连线，粉色亮芯+软边两层，web 端
 截图验证（HARD 18.68s 同帧对，金环+横贯光束符合原版样式）。
- **C 游玩 HUD**。普通模式在副判定环与主判定线之间绘制五格 Just Reflec 槽和独立 CLEAR GAUGE。
外部图集提供五种标签及十个数字时，游玩场内显示五列判定计数。内置或旧图集缺字时，手机底栏显示同样的五种计数。两条量表分别按 60 Hz 步进，详见 `anim-format.md`。
- **D READY 设置弹窗：已实施（2026-12-24 移至进入游玩前）**。曲目封面英雄区（含难度徽章、BPM 与最佳成绩）+
  HI-SPEED 步进与进度条（点按 ±0.1、长按 ±0.5，范围 ×1.0–×3.0）+ カラーセレクト三枚琉璃宝珠钮 +
  标准/HP 量表双卡片 + 自动游玩/对手 JUST REFLEC 等圆角玻璃图标网格（长按查看详细）+ 蓝宝石返回与
  紫晶开始双按钮；改动即持久化，进入游玩时按最新设置加载。双人模式隐藏流速与颜色两行，进入游玩后自动开跑。
  横屏双栏控制台（左 0.36 坞 + 右 0.64 页签滚动区，规格见 H6）已于 2026-12-29 落地。
- **E 选曲页：已实施（2026-12-22 视觉统一）**。`bg_select` 柔焦夜幕衬底 + 鎏金标题顶栏（含曲数徽章与
  自定义按钮）+ 40dp 紧凑搜索/全库/排序/筛选指令栏 + 难度色系宝石标签条；难度宝珠与详情面板（752:270）
  及曲卡网格（322:152）保持像素级槽位契约不变；空库状态提供一键跳转「导入」的引导卡；筛选、长按菜单、
  成绩记录、新建文件夹与清除确认统一采用自定义 `GameModalDialog`（无原生 `AlertDialog`）。
  横屏切换为 `LandscapeSelectConsole` 双栏控制台（42dp 单行命令栏 + 左详情舞台 + 右高度驱动多行横滚 `322:152` 卡网格），见 H6。
  长按曲卡可选「删除歌曲」。确认框列出曲名和曲库相对路径，确认后移除该曲包的所有难度和资源，保留成绩。
  卡片列表为横向滚动网格，行数随可用高度自适应，底部带升级后的凹槽式金色快捷拖动条。
  曲卡网格、分类入口、拖动条与详情文字只在内容溢出的边缘渐隐，滚动到两端后完整显示。
- **F 设置分页：已实施（2026-12-22 升级为四页 Customize Studio）**。显示/音效/判定/导入四页全屏
  自定义面板（`CustomizeScreen.kt`），配合置顶可折叠 60 fps 实时预览窗（`PlayfieldPreviewStage`）、
  打击音色试听板与 `OffsetSyncDiagram` 偏移同步图。滚动卡片背景在边缘渐隐，溢出内容淡出视口。
  实时预览场景边缘也以渐透明和夜幕背景衔接。判定页校准分组为 ±300 ms / 1 ms 双极性离散滑块 +
  `−10`/`−1`/重置/`+1`/`+10` 微调 + `showTiming` 开关；暂停页与加载页同步采用星穹夜幕玻璃与鎏金卷草。
  横屏改为全高左竖排页签栏（`112.dp`）+ 右内容布局（「显示/判定」页左 47% 满高预览 + 右 53% 独立滚动设置；「音效/导入」页居中最大 `760.dp` 滚动列）；
  「显示」页首卡「横屏与倾斜轨道」新增游玩界面布局（`PlayHudLayout`），底部「舞台与语言」卡新增曲绘封面与背景亮度/模糊/轨道不透明度控制；
  预览由 `withFrameNanos` 随显示帧推进，规格见 H6。
- **延迟与校准：已实施（主机/Web 已验证；真机待确认）**。全局音频偏移 ±300 ms/1 ms/默认 0
  （旧 `audio_offset_ms` 兼容）；共享 Rust `timing` 核心（`deviation_steps = 1 - c0`、60 Hz
  量化、50 样本中位数、四态校准资格优先级）；Android 游玩 HUD 最新/平均摘要、结算延迟卡
（复用 JUST COLLECTION 底框 `result_base_01`）与三语确认框（不包含真机不可达的逐条 caption 偏差文本）、
  结算右列状态/重试/返回按固定等距等边距排布（重试在返回上方）、
  `state_json` 暴露 `timing`/
  `calibration`/`audio_driven`/`timing_contaminated`/`run_offset_ms`；Web `audioPending`
  启动门禁、音频资源身份/事件 reason、`TimingRunState` 防错与设置页校准面板。完整契约见
  [latency.md](latency.md)。真机/模拟器上的 Compose 叠层、768×1360 结算截屏、15 参数
  `nativeLoadSong` 装载与 `insufficient`/`ok`/`limited`/`applied`/`dismissed` 冒烟尚待人工确认。
- **G 多语言：已实施**。Android 设置页语言下拉与 `app_language` 持久化、三份 `strings.xml`、
  Web `i18n.mjs` / `i18n-view.mjs` 与两页 `#language` 下拉、`main_change_bt_00/01` 三语字形变体；
  详见 [i18n.md](i18n.md)。host JVM 与 Node 单测覆盖纯逻辑/资源/字典完整性，真机视觉与
  对话框内切换未验证。

- **H 横屏模式与倾斜轨道：已实施（2026-12-29）**。各层落地与提交对应：
  - `0313fbb`：`crates/rbviewer-core/src/layout.rs` 的 `PlayfieldPerspective`（含 `sanitized` 与 `is_tilted`/`cover_bottom_y`）、
    `PlayfieldView`、`PlayfieldProjection`（`from_view` 单应与解析逆、`scissor_rect`、`logical_to_pixel`、`pixel_to_logical`、
    `pixel_to_logical_clamped`、`logical_scale_at`）及单测。
  - `9662b22` + `6f592a8`：`crates/rbrender`（`Globals` 64B 单应与地平线 uniform、`shader.wgsl` 三模式/文字立牌与 runway alpha 溶解、
    3D 延展跑道与香槟金多层外轨 `background.rs`、全屏夜幕底景 `stage_frame.rs`、遮挡板与香槟金下沿 `scene_instances.rs`、
    `switch.rs` 带身 Planar / 头尾 Upright 分离、`slide_hit.rs` 内部透视环、`ready.rs` 3D 幕布与直立字、`judgement.rs` `PROJ_UPRIGHT_TEXT`
    回退字、`background_cache.rs` 缓存键、`frame.rs` scissor 与绘制分层、导入动画 `animation.wgsl` 单应对齐，及 wasm clippy 修复）。
  - `800e097`：`crates/rbandroid`（`shell.rs` `VisualConfig.perspective` 与 `VISUAL_CONFIG` 静态快照、`render_thread.rs`
    `SetPerspective` 命令、`perspective_dirty` 立即重绘、`install_visual_config` 在 surface 重建恢复、新会话与 `attach_session` 继承，
    `jni_bridge.rs` `Java_io_recollectbeat_player_RbPlayer_nativeSetPerspective` 桥接与 `/100` 转换，`session.rs` 按
    `PlayfieldProjection` 逆映射 `push_touch`）；Kotlin `RbPlayer.kt` 声明 `external fun nativeSetPerspective`（4 参：
    `Boolean, Float, Float, Float`）。
  - `6a8038a`：Android 横竖屏基础（`AndroidManifest.xml` 移除竖屏锁与 `configChanges`/`resizeableActivity`、`themes.xml`
    `windowLayoutInDisplayCutoutMode=shortEdges`、`PlayerSettings` `ScreenOrientationMode` 与 4 个轨道字段及持久化、`MainActivity`
    `requestedOrientation` 联动、`GameUi.kt` `isLandscapeScreen`/`screenSafePadding`/`GameModalDialog` 横屏宽度参数、`PlayScreen.kt`
    横屏 HUD/暂停菜单/`PlayTrackSettingsDrawer` 与 `JudgementOverlay` 投影、`PlayfieldProjection.kt` Kotlin 正向投影镜像、三语 `strings.xml`）
    及 `LandscapeFoundationTest`、`PlayfieldProjectionTest`。
  - `137ecd0`：全页面横屏（`SelectScreen.kt` `LandscapeSelectConsole`/`LandscapeDetailStage`/`computeLandscapeCardGridMetrics`、
    `ReadyPanel` 横屏双栏、`CustomizeScreen.kt` 横屏 44%/56% 分屏与「横屏与倾斜轨道」卡、`ResultBoard.kt` 横屏 48%/52% 双栏结算、
    `SelectDialogs.kt`/`ChartAnalysisScreen.kt`/`GameUi.kt` 宽屏弹窗适配与 `LandscapeLayoutMathTest`）。
  - `4ea9710`（横屏精修）：`PlayScreen.kt` 抽屉 `DrawerBody` 横屏紧凑分支（`DrawerCompactSliderRow`、紧凑开关行、34dp 底键）与竖屏原控件分支分离；
    `CustomizePreview.kt` 横屏 `fillHeight = true` 恒展开（`isExpanded`）且隐藏折叠箭头；`CustomizeScreen.kt` Display 卡单项重置胶囊统一为 `mod_rate_reset` 文案（「默认」）并在默认值处禁用置灰；
    `SelectScreen.kt` 增加 `browsePath` 自动回退到筛选首曲与 `effectiveBrowseSong`，`SongCard` 标题/曲师改 `TextOverflow.Ellipsis` 且仅选中卡加 `fadingMarquee()`；
    `ResultBoard.kt` 增加 `logicalBoardH`（1055/1360 按下方有无面板切换）与 `ResultDetailPage(compact = true)` / `ResultAnalysisBody(compact = true)` 紧凑详情。
  - `78e6d30`：Web 预览器（`rbviewer-web/src/app.rs` `set_perspective` 与 `pointer` 逆投影改接 `PlayfieldProjection::pixel_to_logical`、
    `viewer/www/viewer.mjs` 桥接、`visual-settings-view.mjs` 4 控件与 `normalizePerspective`/`window.__rbViewer.setPerspective`、
    `index.html` 控件 DOM、`playfield-input.mjs` 物理像素换算、`i18n.mjs` 三语 8 键）。
  - **已验证覆盖面**（含 `4ea9710`）：
    - 主机 / JVM / Node / WebGL2：`just check`（fmt、clippy、主机测试）与 `rbviewer-web` 的 `wasm32-unknown-unknown` clippy 通过。主机测试覆盖透视布局与逆投影（`rbviewer-core`）、3D 与横屏 Letterbox 触摸命中及双人 2D 回退（`rbandroid`）、透视/挡板/滑条渲染（`rbrender`）。Android JVM 单测覆盖横屏基础、投影镜像与横屏布局数学（`LandscapeFoundationTest` 8 项、`PlayfieldProjectionTest` 7 项、`LandscapeLayoutMathTest` 6 项，共 21 项、0 失败）。Web Node 测试（`viewer.mjs`、`visual-settings-view.mjs`、`i18n.mjs`、`playfield-input.mjs`）与 WebGL2 浏览器端到端（`RB_ANGLE=gl`，`viewer/tests/browser.mjs`）通过：验证 4 项透视控件默认值与 DOM 同步、开启 3D 像素变化、关闭倾斜逐像素恢复原 2D、挡板/缩放单独生效及 1600×720 截图无 `page`/`console` 错误。
    - Waydroid x86_64 Vulkan：在 `1600×720` 横屏下实测选曲、Customize 横屏分屏 3D 预览、READY 双栏、45° 3D 轨道游玩（AutoPlay）、实时轨道设置抽屉（4 项同屏显示与磨砂挡板金色下沿）与横屏结算页；logcat 确认 `presenter ready: Vulkan ... on 1600x720`，无崩溃与 `UnsatisfiedLinkError`。（该次实测对应当时 UI：44%/56% Customize 分屏与磨砂挡板；后续默认竖屏锁、左竖排设置栏、统一远场溶解/线型挡板、曲绘封面背景与 Clean Wings HUD 未在 Waydroid/真机重测。）
  - **待测项**：arm64 Android 真机（横竖屏切换、挖孔安全区、surface 旋转重建后触摸命中与 3D 手感）与双人真机并排冒烟尚未实测（双人 3D 回退目前由 Rust/JVM 单测覆盖）。`crates/rbandroid/tests/jni_contract.rs` 的显式签名表尚未列入 `nativeSetPerspective`（Kotlin 声明与 `jni_bridge.rs` 导出一致）。

### 不做清单（明确排除）
- シンボルスタンプ、在线匹配/对战房间（本地双人模式与对手半场显示已实现，见 READY 对手与判定页与设置页）。
- 选曲 BGM（皮肤动画的场地背景与场地外框已实现，见设置页显示页；此处仅指选曲画面 BGM）。
- 五十音索引（假名行首索引）。
