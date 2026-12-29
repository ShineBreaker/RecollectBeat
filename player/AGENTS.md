# AGENTS.md — player/（Android 客户端）

## 定位

RecollectBeat 的 Android 游玩客户端：Kotlin + Jetpack Compose（Material 3 Expressive）做应用壳，
Rust（`crates/rbandroid` → `rbrender` → `rbviewer-core` / `rbsim`）做游玩区渲染与后续的游玩逻辑。
仓库根的 `AGENTS.md` 与 `viewer/docs/reuse.md` 规定复用边界：壳只负责生命周期、Surface、输入时间戳、
音频设备与界面，不写业务逻辑。

用户决定（2026-12-01）：Compose 壳；工程放在仓库内 `player/`；minSdk **31**；开发期在 Waydroid
持续验证，真机（Android 16 / 120 Hz）是后置验证覆盖面，不作为暂停或开工门禁；手机端界面贴图复用
Material 3 Expressive 的设计风格与可用素材，选歌界面布局参考 web 端（`viewer/www/`，SVG 可直接用）；
音效优先无版权来源。

## 工具链（本机 Guix，与 `~/Projects/apps/android/dakala` 同一配方）

| 项 | 版本 / 位置 |
|---|---|
| JDK | 25（`JAVA_HOME` 指向 guix `openjdk:jdk` 的 store 路径，含 javac） |
| Gradle / AGP | 9.3.1（wrapper）/ 9.1.1 |
| Kotlin / Compose | 2.3.10 / BOM 2025.12.01，material3 **1.5.0**（M3E 正式组件只在 1.5.x 线） |
| compileSdk / targetSdk / minSdk | 37.2 / 36 / 31 |
| Android SDK / NDK | 通过 `ANDROID_HOME` / `ANDROID_SDK_ROOT` 环境变量指向你自己的 SDK（示例：`ANDROID_HOME=/path/to/Android/SDK`），NDK 27+ |
| Rust | 系统 rustup stable，装 `aarch64-linux-android` 与 `x86_64-linux-android` 两个 target（Guix 的 `rust` 包只带主机 target）；`build-rust.sh` 经 `scripts/rustup-cargo.sh` 按路径调用 rustup 的 cargo，仅在本机存在时顺带 source 仓库内被忽略的隔离工具链环境，缺失不影响构建 |
| GRADLE_USER_HOME | Gradle 默认用户目录即可，无需特殊设置 |

网络受限时（直连仓库 TLS 不通）可用镜像：`settings.gradle.kts` 已把镜像排在
`google`/`mavenCentral` 之前（`CI=true` 时不加）；cargo 可用镜像源替换
`$CARGO_HOME/config.toml`，rustup 可设 `RUSTUP_DIST_SERVER` 指向镜像。以上均为可选，
CI 环境无需。

`tools/aapt2/aapt2`：Guix/Nix 非 FHS 布局下 AGP 自带的 aapt2 起不来，`gradlew` 通过
`android.aapt2FromMavenOverride` 指到这个 wrapper。

## 构建

```sh
cd player./gradlew :app:assembleDebug # 先跑 scripts/build-rust.sh（两个 ABI），再打包./gradlew :app:assembleDebug -PskipRust=true # 复用上次的.so
adb install -r app/build/outputs/apk/debug/app-debug.apk # 真机
```

`buildRust` 任务把 `Cargo.toml`、`Cargo.lock`、`crates/` 声明为输入，Rust 源码一改就会重编；
产物在 `app/build/generated/jniLibs/{arm64-v8a,x86_64}/librecollectbeat_player.so`，不入库。
Release 用 `CARGO_PROFILE_RELEASE_PANIC=abort`（脚本内设置）：panic 不得跨 JNI 展开。

### Release 签名

签名密钥不入库。Gradle 对每一项先读环境变量 `RB_KEYSTORE_PATH` / `RB_KEYSTORE_PASSWORD` /
`RB_KEY_ALIAS` / `RB_KEY_PASSWORD`，缺失时回退 `$RB_KEYSTORE_PROPS`
（默认 `~/.config/recollectbeat/keystore.properties`）里的 `storeFile` / `storePassword` /
`keyAlias` / `keyPassword`。
有密钥时产出 `app/build/outputs/apk/release/app-release.apk`，没有时退回
`app-release-unsigned.apk`，本地开发不受影响；CI 在 `RB_KEYSTORE_BASE64` 等 secrets
缺失时直接失败，不允许发布未签名包。
minSdk 31 下 AGP 只打 v2 签名（没有 v1、v3、v4），`jarsigner` 看到的“未签名”是误判，验签用 `apksigner`。
本地打可安装 signed release 包：`just build-apk`（→ `player/scripts/build-apk.sh`）；正式密钥文件
在本机缺失时脚本会生成本机身份（`~/.local/share/recollectbeat/keys/recollectbeat-local.jks`，
凭据在 `~/.config/recollectbeat/keystore-local.properties`），那只是本机测试签名、装不了 CI
release 的升级覆盖，要先卸载旧版。

## JNI 契约（`RbPlayer.kt` ↔ `crates/rbandroid/src/jni_bridge.rs`）

下表只列装载、会话与几个显示开关相关的方法，不是全部；完整清单以 `RbPlayer.kt` 的 `external fun` 为准。

| Kotlin | 说明 |
|---|---|
| `nativeVersion: String` | 构建标识 |
| `nativeInit(context)` | 装 `android_logger`、初始化 ndk-context（cpal 需要）、启动渲染线程；`RbApp.onCreate` 调一次 |
| `nativeSetSurface(Surface?)` | `SurfaceView` 创建/销毁时传窗口或 `null` |
| `nativeSetSurfaceSize(width, height)` | `surfaceChanged` 上报主 Surface 尺寸，渲染线程调整视口并同步 `Session::set_surface`（`attach_session` 与每轮 present 前也会同步一次），保证旋转或窗口尺寸变化后画面投影与触摸反投影一致 |
| `nativeLoadSong(dir, difficulty, playerSide, hiSpeed, recordsDir, justCollection, gaugeMode, opponentOpacityPercent, autoplay, judgeAreaPercent, audioOffsetMs, verticalFall, infiniteJustReflec, opponentLevel, opponentJustReflec, modsJson): String` | 读 `song.json` 与谱面、解码音频（调用线程，放 `Dispatchers.IO`）；`gaugeMode` 是 `standard`/`hard`，默认 `standard`；`opponentOpacityPercent` 是单人游玩的对手半场透明度 100/70/40/0（双人忽略，强制显示完整两半）；`autoplay` 装载成 AutoPlay 模式：机器全 JUST、忽略输入、不写成绩与 Just Collection 记录，对手半场仍由 `opponentOpacityPercent` 控制；`infiniteJustReflec` 移除 JUST REFLEC 蓄力消耗并标记练习不计成绩；`opponentLevel`(1–10) 只控制 CPU 自动判定的 Skip/Good/Great/Just 概率（10 级全 JUST），不影响本地谱面 note 与成绩；`opponentJustReflec` 控制 CPU 是否命中对手侧反射目标，对象仍照常生成，关闭后由超时判定处理；`judgeAreaPercent` 是判定矩形倍率（50–150，100 为原版，产品扩展），越界由原生钳制；`audioOffsetMs` 是初始用户音频偏移（钳制 ±300，经 `SessionSetup` 在首 play 前生效，后续由 `nativeSetAudioOffset` 实时更新）；`verticalFall` 仅改变场景中的 note 显示轨迹；`modsJson` 为 `rbsim::ModsSnapshot` JSON（空串表示无 Mod），携带 17 个游玩 Mod（判定/速率/音高/视觉/静音/失败条件）并在原生侧校验冲突，启用任一 Mod 均标记 `unranked` 且不写最佳成绩、技巧分、历史或 Just Collection；返回 `{"ok":true,session,min_bpm,max_bpm,title,artist,difficulty,level,notes,duration_s}` 或 `{"ok":false,error}`；`session` 是这次装载的流水号。JNI 契约由 `crates/rbandroid/tests/jni_contract.rs` 显式签名表校验（arity 与顺序；不按 snake/camel 归一逐名比较） |
| `nativeLoadReplay(dir, difficulty, recordsDir, trace): String?` | 以历史输入轨迹装载只读回放：不重新弹出 READY、忽略新的真实触摸、不写成绩与 Just Collection；用于从历史详情查看此前游玩。失败返回 `{"ok":false,error}` |
| `nativeVerifyReplay(chart, difficulty, trace, expected): String` | 按记录重放手动单局：校验谱面 hash、轨迹完整性、难度与设置，以 60Hz 重算报告并比较确定性字段；忽略音频时序遥测。返回 `verified`/`mismatch` 与差异字段，或 `{"error":...}`；不写历史 |
| `nativePlay: Boolean` / `nativePause` / `nativeResume` / `nativeStop` | 传输控制；`Play` 从 Ready/Ended 从头开始、从 Paused 继续 |
| `nativeState: String` | 最近一帧的 HUD 快照，JSON。常用字段：`session,phase,playing,ended,autoplay,unranked,mods,mods_snapshot,failure_reason,rate,fall_mode,judge_area_percent,t,frame,score,combo,max_combo,gauge,gauge_max,just,great,good,keep,miss,objects,total,timing,calibration,audio_driven,timing_contaminated,run_offset_ms,achievement,life,life_max,gauge_mode`（不含 `dev_ms`/逐条偏差字段；五个 timing 键在 `json!` 字面量之后赋值；`achievement` 为 0..1 达成率，`life`/`life_max` 为 HARD 生命值，`gauge_mode` 为 `standard`/`hard`）；这只是其中一部分，结算、对手、入场演出等其余键见 `Session::state_json_for_field`（`session/state.rs`）与 Kotlin 的 `HudState`（`autoplay`/`unranked` 供结算豁免与界面标记，`mods`/`mods_snapshot` 为本局生效 Mod 列表与速率快照，`failure_reason` 在 Sudden Death / Perfect 触发失败时为 `sudden_death`/`perfect`，`rate` 为当前实时速率，`judge_area_percent` 是本局生效的判定倍率，`fall_mode` 为 `arcade`/`vertical` 当前场景下落投影；`timing` 为共享 Rust `TimingSummary`，`calibration` 为 `ready/insufficient/no_audio/mixed_offset`，`run_offset_ms` 为本局原生基线或 null）。渲染线程采用新装载之前它仍报上一局，只有 `session` 等于 `nativeLoadSong` 返回的流水号的快照才代表当前这一局 |
| `nativeTouch(event: MotionEvent)` | 整个事件传入；Rust 用 `AMotionEvent_fromJava` 读 action/指针/坐标/`eventTimeNanos` |
| `nativeSetSkin(atlasPng: ByteArray, manifestJson: String): String` | 装皮肤 atlas；PNG 必须 8bit RGBA（否则拒绝，保留几何回退）。应用到当前与未来所有 presenter（surface 重建不丢）。返回 `{"ok":true,width,height}` 或错误 |
| `nativeSetHitSfxPlayer(player)` | 注册 Kotlin `HitSfxPlayer` 单例（同时拉起 rb-hit-sfx 线程）：实时本地输入的 one-shot 判定音只入队、由该线程回调 `playHit(key, gain)` 走 SoundPool 通道（JNI 附着与 SoundPool.play 都不在渲染线程同步做）；预计算的 AutoPlay 与 CPU 对手音效按输出采样帧排入混音器；`hit_just/great/good/correct` 四个必需槽位在 SoundPool 与原生音库都解码成功后才允许开始游玩，主文件解码失败的单槽先用内置 WAV 重试；本地音效播放失败时回落混音器，长音循环仍在混音器 |
| `nativeSetJudgeAreaOverlay(enabled)` | 判定区域显示开关（默认关）：本地半场每条车道在判定线上、TOP 音符在每个判定环上（BASIC/MEDIUM 两个外环，其余难度三环）各以金色小角标、长条（每条车道、每个判定环）以白色小角标、滑动横条（装载器重映射出的五种形态）以青色小角标画出判定矩形（`Scene::judge_zones`/`judge_outlines`，同一判定函数），按判定倍率缩放。程序化场地线条（车道分隔线、外框、入场线）恒在，不归这个开关 |
| `nativeSetBigbangShake(enabled)` | 画面震动开关（原版自定义页 4 的「ビッグバンオブジェクト演出」）：本地击中 bigbang（slide）对象时 HUD 横向摆动一次；只改渲染，重载谱面与 surface 重建后保留 |
| `nativeSetPerspective(enabled, tiltDeg, laneCoverPercent, sceneScale)` | 设置倾斜轨道开关、斜度、挡板百分比与场景缩放（只改渲染与触摸反投影，不改判定几何、时间窗或 60Hz 定步长）。`laneCoverPercent` 单位为百分比（`0..70`），JNI 除以 `100` 转比例后与三项一起经 `PlayfieldPerspective::sanitized()` 清洗：斜度钳制 `0..60°`（非有限回退 `45°`）、挡板 `0..70%`（非有限回退 `0%`）、缩放 `0.50..1.25×`（非有限回退 `1.0×`）。3D 仅在 `enabled && 宽 > 高 && tiltDeg > 0.5` 且非双人（`player_side == 2`）时成立；双人强制回退平面 2D（不改存储值）。同时写入进程内静态 `VISUAL_CONFIG.perspective`、当前 `Renderer` 与活跃 `Session`：surface 旋转/重建创建新 `Presenter` 时由 `install_visual_config` 恢复，新 `Session` 装载与 `attach_session` 也同步恢复；并置 `perspective_dirty`，暂停或 READY（无 vsync 时间戳）在本次唤醒用 `monotonic.now_ns()` 立即重绘，不抢占尚未完成的 `AChoreographer` 回调（`posted` 语义不变） |
| `nativeSetHideFieldHud(hide: Boolean)` | 隐藏/恢复 native 游玩场内分数、连击、量表与判定计数 HUD（横屏 Clean Wings 布局传 `true`）；经 `VISUAL_CONFIG.hide_field_hud` 在当前与后续 presenter 生效，`config.rs::visible_score_rows`/`visible_judge_counts` 相应使 `state_json` 的 `score_in_field`/`combo_in_field`/`counts_in_field` 为 false |
| `nativeSetCoverBackground(pixels: ByteArray?, width, height)` | 上传全屏曲绘背景（RGBA8，`width*height*4` 字节）；`null` 或非正尺寸清空回退默认夜空与 `backgroundStyle`，像素长度不符或超出设备纹理上限时在渲染线程记错，当前渲染器保留原背景；surface 重建后按缓存的 RGBA 数据重新上传 |
| `nativeSetBackgroundBrightness(brightness: Float)` | 背景亮度乘子（钳制 `0.0..=1.0`，默认 `1.0`）：乘到全屏曲绘或暗区背景 RGB，不影响音符、判定线与 HUD；写入 `VISUAL_CONFIG.background_brightness` 并即时应用到当前 presenter |
| `nativeSetStageOpacity(opacity: Float)` | 舞台面板半透明黑 alpha（钳制 `0.0..=1.0`，非有限回退 `0.5`）；只重染舞台面板，经 `BackgroundKey.stage_panel_opacity` 失效缓存，写入 `VISUAL_CONFIG.stage_opacity` 并在新 presenter 恢复 |

改名必须两侧同步。渲染线程自带 `ALooper`，`AChoreographer_postFrameCallback64` 节拍；命令走 mpsc，
唤醒走管道。所有进入 Rust 的时间戳统一为 `CLOCK_MONOTONIC` 纳秒。游玩 `SurfaceView` 在 surface 创建时
请求面板支持的最高刷新率，渲染 surface 只排队一帧；`AChoreographer` 仍按实际显示节拍驱动，模拟核心
不读刷新率。游玩会话（`session.rs`）在渲染线程上：
`rbaudio` 的 DAC 锚点经 `rbtime::ClockModel` 映射为谱面时间（谱面时间从 `-lead` 起，即开场前有一段
静音前导：入场 74 帧 + READY 131 帧 + 谱面预留 150 帧，默认约 5.9 s；导入 READY 动画或谱面起点更早时
`lead` 随之变化）。cpal 的 `playback` 时间戳描述本次回调首帧到达 DAC 的时刻，`StreamAnchor::song_frames`
因此在 `render` 前读取；`StreamAnchor` 同时携带渲染该块的 transport generation，`Sink` 只接受
当前播放/恢复代次的回调锚点。开始播放时先 `prepare` 安装曲目并排入全部预计算音效，再 `start`
启动输出流并取名义锚点；开始/恢复时名义锚点补偿已测输出延迟，第一个真实回调锚点直接重置平滑模型，
避免恢复瞬间把写头排队时间当成谱面时间。触摸按
"首个开始时刻 ≥ 事件时刻的逻辑步"注入 `rbviewer_core::PointerTracker`；`ACTION_DOWN`/`POINTER_DOWN`
请求 `requestUnbufferedDispatch`，`ACTION_MOVE` 按时间顺序回放 NDK historical samples，避免触摸批处理
把判定推迟一个 vsync。触摸→步的滞后每 64 个事件以 `rbtelemetry` tag 汇总一次，供 A3 校准。

延迟与校准（详见 `docs/latency.md`）：`AudioSink::drives_clock()` 上报音频流是否真正驱动时钟
（真实 `Sink` 为 true，`SilentSink`/记录型 sink 默认 false）。`SessionSetup`/`Session::with_setup`
在首 play 前钳制并设置 `audio_offset_ms`（Ready 的 `chart_time` 起点为 `-lead_s - offset`；
预排程 SFX、动态对手反射 SFX 的流帧以及 `SilentSink` 暂停恢复的 `chart_frames` 都包含
`user_offset_s`）。`play()` 从 Ready/Ended 开新局时记录 `run_offset_ms = Some(user_offset_ms)`
并清 `timing_contaminated`；`stop()` 清两者；`set_user_offset_ms` 仅在已开局且 Playing/Paused
且偏离基线时置污染；Ended/Ready 改偏移不污染，下一局捕获新基线。偏差统计只接受 Game 模式
`player == 0` 的 `Hit` 事件，`deviation_steps = 1 - c0`（正晚负早，60 Hz 一步 16.67 ms），
`TimingTracker` 增量维护并在引擎 reset 时清零；`calibration` 优先级
`no_audio → mixed_offset → insufficient(<50) → ready(median 四舍五入 1 ms)`。

皮肤：`assets/skin/` 入库（`sprites/` 下手写 SVG + `pack.py` 确定性打包出 `atlas.png`/`atlas.json`，sprite 与 role 清单以 `pack.py` 为准）；
Gradle 把仓库根 `assets/` 整体打进 APK assets（aapt ignore 掉皮肤构建源），`RbApp.onCreate` 在
`nativeInit` 后装皮肤。web 端自带内置图集 `viewer/www/ui/atlas.svg`，本机有原版纹理导出（仓库外）时
可在两者间切换，仅作 A/B 对照；它和 `assets/skin/` 的图集不共用文件。

主机侧测试：`cargo test -p rbandroid`（`tests/session.rs`，用合成谱面与 `SilentSink`）。`crates/rbaudio`
在 Linux 主机链接 ALSA：`alsa-lib` 与 `pkg-config` 由入库的 `manifest.scm` 提供（经 direnv 或
`guix shell`）。

屏幕方向不再强制竖屏：`AndroidManifest.xml` 的 `MainActivity` 已移除 `android:screenOrientation="portrait"`，
改配 `android:configChanges="orientation|screenSize|screenLayout|smallestScreenSize|keyboardHidden"` 与
`android:resizeableActivity="true"`；`res/values/themes.xml` 的 `Theme.RecollectBeat` 设
`android:windowLayoutInDisplayCutoutMode=shortEdges`（边到边延伸至短边挖孔区，窗口底色 `#0B0F1E`）。
- `ScreenOrientationMode`（`PlayerSettings.kt`，持久化键 `screen_orientation` 于 `SharedPreferences` `"player_settings"`，
  默认 `Portrait`，未知值回退 `Portrait`）三档：`Auto`（跟随系统旋转锁）→ `SCREEN_ORIENTATION_USER`、`Portrait`（竖屏）→
  `SCREEN_ORIENTATION_SENSOR_PORTRAIT`、`Landscape`（横屏）→ `SCREEN_ORIENTATION_SENSOR_LANDSCAPE`。
  `RecollectBeatApp`（`MainActivity.kt`）用 `LaunchedEffect(settings.screenOrientation)` 改 `Activity.requestedOrientation`
  并保存；因 `configChanges` 不重建 Activity，横竖屏切换由 Compose 按新配置重组完成。`ProvideLocalized`（`AppLocale.kt`）
  的 `remember` 键包含语言标签与 `LocalConfiguration.current` 的实时 `orientation`、`screenWidthDp`、`screenHeightDp`、
  `smallestScreenWidthDp`、`densityDpi`、`fontScale`、`screenLayout`、`uiMode`，旋转、改窗口尺寸或字体/深色模式切换都会
  重建本地化 `Context`/`Configuration`，不会冻结启动配置。
- 横屏判定用 `isLandscapeScreen()`（`GameUi.kt`：优先 `LocalWindowInfo.current.containerSize` 宽高均为正时 `width > height`，
  否则回退 `LocalConfiguration.current` 的 `screenWidthDp > screenHeightDp`，按窗口宽高比判断，自由窗口/分屏同样适用）。
  四向安全区用 `screenSafePadding()`（返回 `ScreenSafePadding(top, bottom, start, end)`）：读 `displayCutout` 与
  `rootWindowInsets.getInsetsIgnoringVisibility(systemBars | displayCutout)` 逐边取最大值并处理 RTL start/end 映射；
  竖屏 `top = bottom = max(48.dp, topInset, bottomInset)`、`start/end` 取左右 inset；横屏 `top/bottom` 下限 `10.dp`、
  `start/end` 对称取 `max(12.dp, 左右 inset 较大者)`，让单侧挖孔对称保护两侧 UI。选曲横屏、READY 横屏、Customize 横屏、
  结算横屏、游玩 HUD/抽屉与 `GameModalDialog` 横屏均消费它；竖屏原布局仍用 `symmetricVerticalSafePadding()`。

视觉语言统一为鎏金衬线（`GameUi.kt`：`GameTheme` 色板、`goldFrame` 面板、`OrnamentDivider`、`GameSkinButton` 用
`main_decide_bt_base` 皮肤）；选歌/设置/结算/HUD 同一语言，游玩区保持暗场保证 note 可读性。

## 屏幕结构（A2）

`MainActivity` 用密封类 Screen 状态机（Select ↔ Play），不用 Navigation 库。`SelectScreen`：
扫描应用数据根的 `songs/`（Android 默认位于 `Android/data/<pkg>/files/songs`）曲包（`song.json` 目录，格式见
docs/chart-format.md §2.6）。曲库、皮肤、打击音和调试导出都使用同一数据根。首次使用外部根时把旧的
`context.filesDir` 内容复制到该根并保留内部副本；外部根初始化后以外部根为准，外部不可用时回退内部目录，
不删除旧数据。设置页和 SAF 文档根提供直接管理入口。
曲库布局是固定一层文件夹：`songs/<分类>/<曲包>`；根目录下的曲包是「未分类」视图（没有
物理文件夹），含 `song.json` 的目录优先算曲包而不是文件夹。扫描在根目录只看两层，损坏曲包
跳过；`SongEntry` 带 `tags/bpm`（BPM 缺失时扫描从谱面头 4KB 惰性读出）。浏览元数据只有
统一的 `tags`（世代名、种类名与自由标签同列），不再解析旧的 `version_name`/`genre`/`genre_id`。
选歌默认显示全库曲目（卡片带文件夹角标），卡片网格底部的横向拖动条可快速拖到任意列；关闭
「全库」开关回到文件夹浏览：根视图先列文件夹卡片，进入后再看曲卡，路径栏可回上一级。浏览状态
（文件夹、选中曲路径、搜索、全库开关、排序、软筛选）由 `RecollectBeatApp` 持有，
选歌→游玩→选歌不丢；浏览难度是持久设置 `currentDifficulty`，所有卡片显示同一难度，
顶部难度行或点已选中卡片/详情面板宝珠切换，没有该难度的卡片置灰。软分类（不依赖文件夹）
在「筛选」面板：等级区间、BPM 区间（填一个数即该值）、成绩（未游玩/已游玩/评价≥档位）、
标签（曲库实际出现的 tags）、曲师包含；排序为标题/曲师/等级/成绩评价/BPM。搜索框旁的「全库」
开关同时切换全库/当前文件夹视图与搜索、筛选的作用范围（全库结果带文件夹角标）。
Import 走 SAF：目录导入在所选树下 3 层内找曲包，zip 按 `song.json` 定位曲包根；两者都按
导入页的目标归类——自动分类依据可选标签（首个 tag）/曲师/不分类，或指定已有文件夹、
新建文件夹、未分类（根）。「整理曲库」把根目录曲包按同一依据移进分类文件夹（已分类的不动，
不覆盖同名目标）；详情面板下可把当前曲包移动到任一文件夹或新建。卡片网格 322:152、详情面板
752:270，槽位百分比布局不变；等级数字字形 `main_difas_*_NN` 以 0 起算，Lv.1 取 `_00`，Lv.13 取 `_12`。曲卡和详情面板共用 `levelGlyph`。
横屏选曲改用 `LandscapeSelectConsole`（单行命令栏 + 左详情舞台 + 右高度驱动多行横滚卡网格），卡片仍严格 `322:152`
比例；冷启动或过滤后 `browsePath` 不在列表内时自动选中过滤列表首曲，`SongCard` 曲名/曲师默认 `TextOverflow.Ellipsis`、仅选中卡加 `fadingMarquee()`；
游玩中暂停/READY/结算/设置的横屏双栏与抽屉契约见 `docs/ui-design.md` 二节 H。横屏结算改用宽屏原生 `LandscapeResultScreen`（曲目模糊封面底 + 无边框双栏玻璃：左列曲绘/段位/分数进度/9-patch 重试与返回，右列「总览 / 时序分析 / 谱面与历史」三页签），竖屏与 `SavedRunResultScreen` 保持 `ResultBoardCanvas` / `ResultDetailPage`。
`PlayScreen` 按 `SongEntry` 与 `difficulty` 参数化；Back 键在游玩中打开暂停菜单，暂停中继续，其余状态停止播放并返回选歌。`PlayScreen` 只接受 `session` 与当前
装载一致的 HUD 快照，并在收到第一份之前用不透明遮罩盖住 `SurfaceView`：渲染线程采用新会话之前，表面
上仍是上一局的最后一帧（场地、暂停或结算）。

进入曲库的唯一通道是设置 → 导入（SAF 选目录或 zip），设置页的「打开数据目录」可在 SAF 文档根中直接浏览；`adb push` 无法写入应用专属目录，调试构建（应用 ID
`io.recollectbeat.player.debug`）可用 `adb shell run-as io.recollectbeat.player.debug` 读写，但 Waydroid 上
`run-as` 的 `setegid` 被拒，只能走 SAF。

## 已落地的功能面（截至 A3-A5）

- **设置**（`PlayerSettings.kt`）：hi-speed 1.0–3.0 步进 0.1（原版档位，核心校验范围），UI 音效开关，
 AUTOPLAY（机器全 JUST、不写成绩与 Just Collection，全局设置与 READY 面板同改一项），
 判定区域显示（默认关：金色角标为普通音符，白色为长条，青色为滑动；车道分隔线/外框/入场线恒在）；判定区域倍率（50–150%，设置「判定」页滑块，只改空间范围不改时间窗，进曲生效，画面上的判定区域随同一矩形缩放，非 100% 的最好分在记录里带 `:judge` 标记）；画面震动（原版自定义页 4 的
 「ビッグバンオブジェクト演出」，READY 面板上切换，只改渲染、不重载谱面）；
 SharedPreferences 持久化。音频偏移 ±300 ms / 1 ms 已接入 `ClockModel.user_offset_s`
 （正值 = 音符更晚到达；设置页第 3 页离散滑块 `steps=599` + `−1`/重置/`+1` 微调，旧
 `audio_offset_ms` 兼容钳制），进游玩即应用、改动实时生效；设备延迟本身仍靠锚点，校准语义
 靠用户手感。`showTiming`（默认开，`show_timing` 键）统一控制游玩 HUD 最新/平均摘要与结算
 timing 面板；游玩中不提供偏移调节（无 break；预排程混音器帧难取消重排；会污染单局校准基线），
  入口仅设置页与结算建议。结算 `ResultBoard` 叠加 `ResultTimingOverlay`（逻辑槽位 `570,1145,376,248`，在 JUST COLLECTION
  右侧），Apply 经 `pendingTarget` 弹 `GameModalDialog`（非原生 `AlertDialog`）三语确认后保存设置并在下一局/重试生效
  （取消/忽略不改值）；不包含真机不可达的逐条 caption 偏差文本（renderer `draws_caption` 对五级恒 true）。
- **横屏与轨道视角设置入口**：Customize「显示」页首卡「横屏与倾斜轨道」含屏幕方向三档（默认 `Portrait`，未知回退 `Portrait`；`Auto` →
  `SCREEN_ORIENTATION_USER`）、`PlayHudLayout`（侧翼清场/街机经典）、`tiltTrack`、`trackTiltDeg`、`laneCoverPercent`、`sceneScale` 与单项默认/整体重置；
  单项重置胶囊文案统一 `mod_rate_reset`「默认」，已在默认值或斜度不可调时置灰禁用。横屏 Studio 改为宽 `112.dp` 左竖排页签栏
  （`CustomizeVerticalTabRail`）+ 右内容区：显示/判定页为左 `0.47` 满高预览 + 右 `0.53` 独立滚动设置，音效/导入页居中 `max 760.dp` 滚动列；
  预览 `fillHeight = true` 恒展开并隐藏折叠箭头，窄高预览（`sw <= sh`）开启 3D 时按 `projH = (sw * 0.68f).coerceAtMost(sh)` 保持横屏 3D 比例，
  `CleanWings` 下 3D 预览隐藏演示分数 `012450`。底部「舞台与语言」卡含曲绘封面（默认开）、背景亮度（`0..1`，默认 `1.0`）、背景模糊
  （`0..25`，默认 `0`，封面关闭时禁用）、轨道不透明度（`0..1`，默认 `0.5`）及场地背景/语言切换。游玩中横屏（含 Clean Wings 外置顶栏或常规顶栏）
  Tune 按钮（`PLAYING` 下先暂停）或暂停菜单「轨道设置」打开右侧 `PlayTrackSettingsDrawer`：横屏单人顶部可切 HUD 布局，随后 4 项轨道参数
  （横屏 `tiltTrack` 开关 `enabled = !dualPlay`，竖屏保持可切）与 `DrawerBackgroundSection`（曲绘封面开关 + 背景亮度/模糊/轨道不透明度），
  不包含 Hold 调整，详见下文契约。
- **音效**（`SfxPlayer`）：SoundPool 播 Kenney UI 音（`assets/sfx/ui/`）与合成提示音
 （`assets/sfx/game/`，`synth.py` 确定性合成：hit_just/great/good、long_hold、countdown、
 result_in、decide）。aapt 会压缩 ogg，SoundPool 不能 openFd 直读——首次解压到 cacheDir 再 load。
 UI 音效、判定音与试听共用进程级 `SharedSoundPool`：加载在后台单线程逐个串行执行，已加载样本
 按文件路径、大小与修改时间缓存且永不卸载，避免并发解码/卸载触发系统 NDK MediaCodec 竞态。
 **判定打击音**：实时本地输入的 one-shot（分级音、`hit_correct`、`long_on`、`long_end`）经
 `HitSfxPlayer` 走 SoundPool 通道，渲染线程只投递非阻塞消息；`installHitSfx` 先解包内置 WAV，
 每个主文件加载失败时用同 key 的内置样本重试，只有解码成功的 ID 才进入播放表，原生音库同步换用
 成功路径。四个必需槽位未全部就绪时 `PlayScreen` 显示错误并允许重试，不把触摸音降级到深缓冲混音器。
 预计算的 AutoPlay 和 CPU 对手音效
 （含 `rival` 与 AutoPlay JUST 的 `hit_correct`）按判定帧对应的输出采样帧预排程到 Rust 混音器，
 避免等待显示帧回调再触发；`long_loop` 仍走 Rust 混音器。本地 SoundPool 未加载或播放失败时回落
 混音器（`installHitSfx` → `nativeInstallHitSfx` 装音库 + `HitSfxPlayer.loadSounds` 装 SoundPool，
 `nativeSetHitSfxConfig` 设音量，`Session::sound_new_judgements` 触发）：本地命中按等级 one-shot，JUST 再叠 `hit_correct`，长条头
 开 `long_on`/keyed `long_loop`、尾释放并放 `long_end`。对手半场（`player == 1`）的命中同样发声，由
`rivalSfxEnabled` 控制（与单人对手半场透明度无关，双人忽略透明度）：取音色家族的 `rival`，没有则回退同等级音，音量为本地的 0.6 倍（沿用 viewer）；
手动游玩时，名义到达落在本地物件（含开关点）±13 逻辑帧（约 ±217ms）内的对手命中不发声，不按槽位区分：
随机槽位会为 1P/2P 各自独立抽取，同拍对象可能落在不同槽位；只按帧配对才能稳定避免玩家略早/略晚的
触摸与完美定时的对手音形成双起音（本地 SoundPool 与对手混音器在 Waydroid 实测相差约 74ms）。该窗口
来自真实谱面审计：60 张谱面中比 ±2 多静音 404 / 46,700 个对手事件（0.86%），仍保留 3,271 个独立对手音。
超出窗口的对手命中仍发声，AutoPlay 没有本地触摸冲突，两半都照常发声；本地漏打时同拍对手音也静音。
同一逻辑帧内的同音色 one-shot 只发一次（和弦、长条头与同帧开关点共享一个起音），预排程也按
`(frame, voice)` 去重，避免重复叠音。手动模式下，对手源物件（含 switch-long 的开关点）仍静态预排程；
因源物件判定后才生成的对手反射目标不进静态排程，改由实时判定日志按实际命中帧动态补发并做同帧去重，
避免本地漏打/晚打时与模拟时间线错位。
 不叠正解音、不开长条音。混音器声部表（64）满时淘汰最老的一次性声部，新触发的打击音不会被丢弃。
 每 64 次本地命中以 `rbtelemetry` 汇总一次发声数，用于在设备上区分「没判成命中」和「音库缺音色」。
 默认开启（音量 70）。
- **结算**：判定分布条、NEW RECORD；`Records` 按 (曲ID,难度) 存最好分。

## 双人模式与调试链（2026-12-02 起）

- **双人模式契约**（自制实现，非原版事实）：`player_side = 2` 时对象按谱面半侧分屏——side 0 飞
 上半（与原版单人视角中对手侧的几何一致：底部入场、向 y=204 判定线上飞），side 1 飞下半；
 两线都可触打。上半对象的触摸判定窗是下半测量窗过屏幕中线的垂直镜像（自制近似，原版从不触摸
 判定上半对象）。HI-SPEED 锁定 1x。分数与量表合并进 player 0。
- **调试模式**：设置里开「调试模式」后，游玩屏右上显示 `t/f/phase`、暂停键与 DUMP 键。DUMP 把
 会话场景快照（逐物件 index/位置/entry/target/final_slot/route_side、配置回声、渲染器诊断）写到
 数据根 `debug-dumps/`。快照可从设置页打开的 SAF 数据根读取。调试构建仍可用 `run-as`，但
 Waydroid 上该命令可能因 `setegid` 被拒，优先使用 SAF。
- **宿主对比**：`rbviewer-scenediff <dump.json> --chart <谱面.json>`（`cargo build -p rbviewer-core
 --bin rbviewer-scenediff`）按快照里的 seed/player_side/hi_speed/mode 在宿主重放到同一谱面时间，
 逐物件比对位置与路由。核心定步长确定：同输入必然同场景，`scene-match` 表示双端一致、剩余差异
 只在渲染层；`scene-diverged` 表示设备没按报告的配置运行。

## 在 Waydroid 上验证

```sh
waydroid session start # 前台进程，放后台跑
waydroid show-full-ui # 必须开：没有窗口时容器会被 FROZEN，adbd 跟着冻住
adb connect 192.168.240.112:5555 # 首次需授权：把 ~/.android/adbkey.pub 写进
 # ~/.local/share/waydroid/data/misc/adb/adb_keys（属主 1000:2000，0640）后重启会话
adb push app-debug.apk /data/local/tmp/rb.apk && adb shell pm install -r -g /data/local/tmp/rb.apk
adb logcat -s RecollectBeat # 看到 "presenter ready: Vulkan / … on WxH" 即渲染线程就绪
```

- 不要用流式 `adb install`：在 Waydroid 上会把 adbd 的 sync 服务堵死，之后 push/shell 全挂，只能重启会话。
- 设备上装的是 release 签名包时，debug 包覆盖安装会报 `INSTALL_FAILED_UPDATE_INCOMPATIBLE`；本机有
 `~/.config/recollectbeat/keystore.properties` 时改用 `./gradlew :app:assembleRelease` 产出的同名签名包。
- 固定用一个 adb（本机 Guix 的 36 与 SDK platform-tools 的 41 会互相杀 server）。`env.sh` 把 SDK
 platform-tools 加进了 PATH：含 adb 的命令行里**不要 source env.sh**（Gradle 内部用它编 Rust 无影响）。
- Waydroid 桌面模式的任务栏会盖住窗口底部，不是应用的 insets 问题。
- 进游玩截图的验证局是真实游玩：挂到结算会按成绩提交，给该谱面记下 0 分（2026-12-12 在 HARD 上
 留过一条 C，应用私有目录走 adb 改不了）。先开 AUTOPLAY，或在曲终前 `am force-stop`；截图脚本
 点 PLAY 后要有保底强停，不要把应用留在游玩中。
- `waydroid shell` / `logcat` 需要 root，不用；走 adb。

### Waydroid 延迟与校准冒烟清单（人工逐项记录）

真实交付路径为 `player/gradlew -p player :app:assembleDebug`（不带 `-PskipRust=true`，由
`buildRust` 产出并打包 `.so`）→ 按上文安装与 `adb logcat -s RecollectBeat`。`just build-kotlin`
与 `just clippy-android` 只是单侧编译，不能替代 APK 打包与设备冒烟。

- a) 新 16 参数 `nativeLoadSong`（含 `modsJson`）装载无 `UnsatisfiedLinkError`/崩溃，日志见 loading / song loaded。
- b) 设置页第 3 页偏移 ±1、滑条（601 档，−300..+300/1 ms）在
  zh/en/ja 下持久化（杀进程/重建后保持；预置超界旧值读出 ±300）。
- c) READY 启动与跳过 READY 自动开始时初始偏移生效（含 AutoPlay/预排程音效对齐）。
- d) 暂停/恢复无时间跳变（含非零偏移与 SilentSink）。
- e) 无音频曲目（不含 `audio` 的测试曲包，SilentSink）结算显示无音频原因且无 Apply。
- f) 有音频手动游玩 ≥50 命中后结算显示统计/建议，zh/en/ja 下确认框标题/正文/按钮均为对应
  语言；在 768×1360 截屏检查结算叠层在 `ResultEntrance` 播放中/跳过后层级正确、长文案不溢出、
  不遮挡分数面板/返回/重试按钮；应用后偏移保存并下一局生效，取消无变化。
- g) 覆盖 `insufficient` / `ok` / `limited` / `applied` / `dismissed`（通过命中数、边界偏移、
  忽略/应用），并确认游玩中只显示 HUD 最新/平均（无 caption 逐条偏差文本）。
  `mixed_offset` 在 Android 设备上 N/A（无单局内改偏移 UI；由 `crates/rbandroid` 主机测试与
  Web e2e 覆盖）。
- 测试曲经 SAF 导入（设置 → 导入 → 曲包目录/压缩包）。无法执行时如实报告未验证/受阻，不得以
  `build-kotlin` / `clippy-android` 替代。

## Waydroid 上的测试曲

游玩屏从数据根 `songs/<曲包>` 读取（默认对应 `getExternalFilesDir(null)/songs`）。
部署测试曲：设置 → 导入 → 曲包（目录）或曲包（压缩包），任选 SAF 来源；`adb push` 不能直接写入应用专属目录。

## 目录

```
player/
 app/src/main/java/io/recollectbeat/player/
 RbPlayer.kt JNI 契约
 RbSurfaceView.kt 承载 Rust 渲染的 SurfaceView（不处理手势）
 RbApp.kt Application：nativeInit
 MainActivity.kt Screen 状态机宿主（Select ↔ Play），RecollectBeatApp 在这里
 ui/Theme.kt M3E 主题占位（羊皮纸/金色，MotionScheme.expressive）
 scripts/build-rust.sh Rust 交叉编译 → jniLibs
 tools/aapt2/aapt2 Guix/Nix aapt2 wrapper
```

## 约定

- Kotlin 侧只做壳：不写判定、计分、时间换算；这些在 Rust。
- 输入走 `SurfaceView.onTouchEvent` → JNI 直通（带硬件时间戳），不经 Compose 手势层。
- 不把原版素材、系统音效放进 `res/`；素材许可记在根 `docs/assets.md`。
- 提交前：`./gradlew :app:assembleDebug` 通过，且根目录 `cargo fmt --check` / `clippy` / `test` 绿。

## 游玩画面布局与视觉契约（2026-12-03，台账 ）

- **渲染填充与平面/3D 回退**：Android `Presenter` 以 `Fit::WidthFirst` 初始化，渲染侧（`Renderer::playfield_projection`）
  与触摸侧（`Session::playfield_projection`）都经 `PlayfieldProjection::from_view` 统一解析，不各写一套变换。竖屏
  （`宽 <= 高`）保持调用方 `fit`（Android 为 `WidthFirst`：宽度铺满、富余居中、不足底对齐裁顶部死区）且**忽略 `scene_scale`**；
  横屏（`宽 > 高`）2D 若 `fit == WidthFirst` 自动转 `Fit::Letterbox`，并按 `scale = min(w/768, h/1360) * scene_scale`
  绕屏幕中心缩放居中（避免 `WidthFirst` 在横屏裁掉上方轨道与判定线）。3D 仅在 `enabled && 宽 > 高 && tilt_deg > 0.5°` 且
  非双人时启用（此时 `scissor_rect()` 返回整块 surface，不再裁到竖屏面板矩形）；双人（`dual_play` / `player_side == 2`）在
  renderer（`resolve_effective_perspective`）与 session 入口都把 `perspective.enabled` 强制视为 `false` 回退平面 2D。
  Web `fit` 默认 `Fit::Letterbox`，同样横屏乘 `scene_scale`、竖屏忽略。
- **透视默认值与持久化分层**：`PlayfieldPerspective::default()` 与 `VISUAL_CONFIG` 默认 `enabled = false`（核心默认平面 2D），
  但 Android `PlayerSettings` 默认 `tiltTrack = true`、`trackTiltDeg = 45`、`laneCoverPercent = 0`、`sceneScale = 1.0`——
  因此**未改过设置的单人 Android 横屏默认就是 45° 3D 倾斜轨道**（竖屏仍保持平面 2D，Web 预览器默认 `enabled = false`）。
  持久化分两层：`PlayerSettings` 把 `tilt_track` / `track_tilt_deg` / `lane_cover_percent` / `scene_scale` 存进
  `SharedPreferences` `"player_settings"`（跨进程持久化）；`VisualConfig.perspective` 是原生 `static Mutex<VISUAL_CONFIG>`
  进程内内存快照（用于 surface/renderer 重建与新会话继承，不直接落盘）。`PlayScreen` 在 `LaunchedEffect(songReady, tiltTrack,
  trackTiltDeg, laneCoverPercent, sceneScale)` 中调 `nativeSetPerspective(...)` 把 Kotlin 设置下发给原生层。
- **3D 几何与投影模式**：`PlayfieldProjection` 把主判定线逻辑点 `(384, LINE_1P = 1098)` 映到屏幕 `(0.5*w, 0.79*h)` 且该点
  齐次深度 `w_c = 1`（`CAMERA_D = 1.20`、`a = sin θ / CAMERA_D`），近端半宽 `base_hw = min(0.70*h, 0.44*w)` 乘小角度护栏
  `fit_guard`（`θ >= 35°` 时为 `1.0`，否则取 `min(exact, at_zero + (1 - at_zero)*smoothstep(0, 35°, θ), 1)` 限制远端宽度包络）
  与 `scene_scale`；`far_horizon_logical_y`（屏幕顶边对应的逻辑 y）
  夹在 `-3000..BORDER_TOP(80)`。`rbrender` 实例经 `proj_mode`（`radius_transform[3]`）分离绘制（`shader.wgsl`）：低 8 位为投影模式，
  高位标志 `PROJ_NO_HORIZON_FADE = 1<<8`、`PROJ_RUNWAY_FADE = 1<<9`、`PROJ_LANE_COVER_CLIP = 1<<10`（位于 `0xff` 模式掩码外，
  可与低 8 位及其他高位叠加；`renderer.rs` 编译期断言各位不重叠）：`PROJ_PLANAR(0)` 四角走单应（轨道面、车道线、外轨、判定线、长按/Switch 带身等贴轨道几何；`slide_hit` 滑条击打环另用
  `flags & 128` 的内部透视四边形按顶点 `w_local` 变形贴合轨道平面）；`PROJ_UPRIGHT(1)` 仅透视投中心、局部轴不斜切
  （`sx = h00/cw`、`sy = -sx*aspect*upright_squash_y`，`upright_squash_y = 1 - 0.20*(1 - cos θ)`），用于音符立牌/圆盘、
  长条头与端盖、Switch 头/尾标记等，消除左右斜切；`PROJ_UPRIGHT_TEXT(3)` 同走立牌分支但 `squash = 1.0`（native 回退判定字与
  3D READY 字用，字形不纵向压扁）；`PROJ_SCREEN_ORTHO(2)` 用归一化 `[0..1]²` 屏幕坐标直接转 NDC 并令 `logical_y = 10000`
  （横屏/3D 沉浸夜空底景与左右翼色洗、3D READY 全屏压暗幕布、全屏曲绘封面用，不吃单应也不吃远端溶解，避免黑边与竖屏外框）。
- **统一远场溶解与线型挡板**：3D（`is_perspective`）下，跑道基底与车道分隔线（从 `min(far_horizon_logical_y, BORDER_TOP - 240)` 延伸）、
  香槟金多层外轨，以及所有非豁免且非 `PROJ_SCREEN_ORTHO` 的几何（音符、长条/带身、导入 AFP 动画同样经 `animation.wgsl`）
  统一在片元阶段按 `smoothstep(runway_fade_top_y, BORDER_TOP, logical_y)` 做远场真 Alpha 溶解
  （`runway_fade_top_y = min(far_horizon_logical_y, BORDER_TOP - 240)`，`fade <= 0.001` discard，否则 `c.a *= fade`）；
  旧的 `84.0` px `horizon_fade_span` 截断已删除。跑道/外轨标 `PROJ_RUNWAY_FADE | PROJ_NO_HORIZON_FADE`，其余未豁免几何不带高位标志；
  `PROJ_SCREEN_ORTHO` 与单独 `PROJ_NO_HORIZON_FADE` 不参与溶解。
  **`Globals`（64 字节）**：`row2 = [h20, h21, h22, lane_cover_y]`（`lane_cover_y = cover_bottom_y()`，无挡板为 `0`）、
  `screen_info = [w/h, is_perspective (0/1), runway_fade_top_y, lane_cover_active]`（`lane_cover_active = 1.0` 当 `cover_bottom_y().is_some()`，否则 `0.0`）。
  上方挡板只要 `lane_cover > 0.001` 即生效（`cover_bottom_y = BORDER_TOP + lane_cover * (LINE_1P - BORDER_TOP)`，**2D 与 3D 均生效**）：
  `push_lane_cover` 只画位于 `cover_y` 的四层香槟金水平线（宽 `PLAY_W - 2*BORDER_X`，`PROJ_PLANAR | PROJ_NO_HORIZON_FADE`：
  `20px` additive 外晕 alpha `0.12`、`8px` additive 柔光晕 alpha `0.28`、`3.6px` `GOLD_80` 轨条 alpha `0.90`、`1.6px` `GOLD_98`
  亮芯 alpha `0.96`），没有暗色 `NOCTURNE_MASK` 幕布或 `24px` 渐变过渡；绘制仍在 `impacts` 之后、`flashlight` 与判定字幕之前。
  遮挡由着色器裁剪实现：玩法实例（音符、长条、滑条、Switch、chains、beams、douji rings、collection marks、reflec flights/particles）
  与对手（`upper`）的 impacts/captions 标 `PROJ_LANE_COVER_CLIP`；`shader.wgsl`/`animation.wgsl` 在 `lane_cover_active` 时按
  `smoothstep(cover_y, cover_y + 18.0, logical_y)` 淡出/丢弃（`<= 0.001` discard），舞台、外轨与背景保持可见。
  Compose `CustomizePreview` 用 `clipRect(top = coverClipTop)` 裁剪音符/长条/光束并只画线型 cover 线；其 3D 分支在
  `PlayHudLayout.CleanWings` 时隐藏演示分数 `012450`。
  3D 与横屏 2D 用 `push_immersive_background` 全屏铺底（替代竖屏的 `push_default_stage_frame` 与 `push_outer_extension`），
  普通 quads 仍裁在 `proj.scissor_rect()`（3D 下 Damage 特效与 outer frame 用全屏 scissor）。竖屏 2D 内置边框
  `push_default_stage_frame` 不绘制不透明顶盖/底板实色块，仅保留香槟金边线、棱钻与呼吸光条；`build_background_2d` 基底面板
  收紧至 `BORDER_TOP..BORDER_BOTTOM`（导入 `gmbg` 影片时由 `background_cache` 恢复整场黑底与中心定位），使上下边框区
  （`0..BORDER_TOP` 与 `BORDER_BOTTOM..PLAY_H`）完全透明直透曲绘背景或夜空。
- **全屏曲绘封面与舞台面板**：`Renderer::background_style == COVER_BACKGROUND_STYLE`（`crates/rbrender/src/lib.rs`，`u32::MAX - 1`；
  Android `COVER_BACKGROUND_STYLE_INT = -2`）且封面纹理已上传时，`frame.rs::cover_draw` 在渲染 pass 最底层以 `PROJ_SCREEN_ORTHO`
  画全屏 cover-fit 四边形（对称 UV 裁切、不拉伸，颜色乘 `background_brightness`），跳过 `outer_frame` 暗区背景与 `gmbg`
  背景影片选择；有封面时舞台基底面板为半透明黑（`set_stage_opacity`）。`set_background_brightness` 钳制 `0.0..=1.0`，
  无封面时乘到暗区外框 RGB，不影响音符/判定线/HUD；`set_stage_opacity` 通过 `BackgroundKey.stage_panel_opacity` 重新生成
  背景实例。Android `PlayScreen` 在 `coverBackgroundEnabled`（默认 `true`）且曲目有 `entry.coverFile` 时经 `CoverArtCache`
  解码（长边 ≤1024、RGBA8、alpha 置不透明），按 `bgBlur`（`0..25`，默认 `0`）做两轮可分离滑动窗口 box blur
  （半径 `level * imageMaxDim / 512`，上限短边/8，缓存源图与至多 4 个模糊变体）；RGBA 实例变化才调
  `nativeSetCoverBackground(pixels, width, height)`，随后 `nativeSetBackgroundStyle(COVER_BACKGROUND_STYLE_INT)`；关闭、无封面或
  解码失败时清空封面（`null, 0, 0`）并回退 `settings.backgroundStyle`。`bgBrightness`（`0.0..=1.0`，默认 `1.0`）与
  `stageOpacity`（`0.0..=1.0`，默认 `0.5`）分别推送 `nativeSetBackgroundBrightness` 与 `nativeSetStageOpacity`；
  离开游玩时清空封面、恢复背景样式与 `nativeSetHideFieldHud(false)`。控件在 Customize「显示」页「舞台与语言」卡与
  `PlayTrackSettingsDrawer` 的 `DrawerBackgroundSection`。
- **3D 触摸反投影（Android）**：Kotlin `RbSurfaceView` 只把原始像素坐标与事件纳秒时间戳传给 JNI；`Session::push_touch`
  （`crates/rbandroid/src/session.rs`）仅在 `Phase::Playing` 且非回放时接收，用 `self.playfield_projection()`（同一有效
  `PlayfieldPerspective` 与实时 `surface` 尺寸）做逆变换：`Down` 调 `pixel_to_logical`（逻辑半开区间 `[0,768)×[0,1360)`
  外或齐次 `k <= 1e-4` 返回 `None`，该次按下直接忽略）；`Move`/`Up` 调 `pixel_to_logical_clamped`（钳制到 `[0,767]×[0,1359]`；
  3D 灭线外回退 `(px < 半屏宽 ? 0 : 767, 0)`，保证滑出画面或远端抬起不卡键）。反投影后再按 `event_time_ns` 经 `ClockModel`
  求谱面时间并过 `playback.accepts_input_at` 过滤。非 3D 平面分支保持旧平面逆算算式逐位一致。Kotlin 的 `PlayfieldProjection.kt`
  是 Rust `from_view` 的数值镜像（提供 `logicalToPixel` / `logicalScaleAt` 等正向计算），供 Compose 绘制投影与 Studio
  预览使用，**不负责触摸反投影**。
- **判定字幕归属**：`draws_caption` 对五级判定恒 `true`，所以得分判定字由 native 画（有 AFP `Judge*` 走 `animation.wgsl`
  平面单应精灵，无对应精灵时 `judgement::draw` 走 `PROJ_UPRIGHT_TEXT`），`state_json_for_field` 只为未由 native 绘制的字幕
  下发 `judgements`；Compose `JudgementOverlay` 在 Android 承担持续 `KEEP` 字幕（及未渲染等级回退），用 Kotlin
  `PlayfieldProjection` 的 `logicalToPixel` 与 `logicalScaleAt` 定位与缩放，随 3D 透视与 `sceneScale` 同步移动。
- **横屏游玩 HUD（`PlayHudLayout` 与 Clean Wings）与轨道设置抽屉（`PlayScreen.kt`）**：`PlayerSettings.playHudLayout` 持久化键
  `play_hud_layout`，默认 `CleanWings`（侧翼清场），另一档 `Classic`（街机经典）。`useCleanWingsHud = landscape &&
  playHudLayout == CleanWings && !dualPlay`；`LaunchedEffect(songReady, useCleanWingsHud)` 调 `nativeSetHideFieldHud(useCleanWingsHud)`，
  使 native 在 Clean Wings 下隐藏场内分数/连击/量表/判定计数（`Renderer::set_hide_field_hud`、
  `config.rs::visible_score_rows`/`visible_judge_counts`；`state_json` 的 `score_in_field`/`combo_in_field`/`counts_in_field` 相应为 false）。
  - **常规顶栏与暗区回退**（竖屏、`Classic` 或双人）：顶栏 `Row` 在游玩页常显（Clean Wings 单人 `PLAYING`/`PAUSED` 时隐藏），
    横屏内边距 `top = safe.top`、下 `4.dp`、左右 `safe.start/end + 10.dp`，含曲名、难度徽章、Mod/速率、AutoPlay/Replay 标签与
    Tune/Pause 圆钮（Tune 仅横屏 `PLAYING`/`PAUSED` 显示，`PLAYING` 下先 `nativePause()` 再开抽屉；Pause 仅 `PLAYING` 显示）。
    左翼在 `PLAYING`/`PAUSED` 放 `TimingHud`（`showTiming` 开时，`start = safe.start + 12.dp, top = safe.top + 42.dp`）与左对齐紧凑
    `ScoreBlock`（`!scoreInField || !comboInField` 时只画未在场内绘制的分数/连击行，`start = safe.start + 14.dp`、
    `top = safe.top + (showTiming ? 72 : 44).dp`）。
  - **Clean Wings 外置 HUD**（横屏单人 `PLAYING`/`PAUSED`）：四角无边框暗玻璃卡：Top-Left 为 Rank 徽章（按
    `achievementBasisPoints()` 调 `nativeRankIndex`、26sp 斜体）+ `SCORE` 标题与 `140×7dp` 进度条（按 `achievement` 填充，刻度线
    55/65/80/90/95/98%，对应 `ResultRate::THRESHOLDS`）+ `%07d` 当前分数 + 曲名单行（宽上限 `220dp`）+ 可选 `TimingHud`；
    Left-Wing 为 `LandscapeCountsCard`（`top = 56.dp`）；Top-Right 为 `CleanWingsGaugeBar`（宽 `132dp`：
    `gaugeMode == "hard"` 或 `gaugeRule == Hard` 显示 `LIFE` 与 `life/lifeMax` 比例，否则显示 `CLEAR`、`gauge/gaugeMax` 百分比与
    70% 刻度线；HARD 分段色 >40% 绿、≥20% 黄、否则红，标准 ≥70% 或 `normalClear` 为 `GoldBright`，否则 `LocalPinkLight`）+
    难度徽章 + Mod/速率 + AutoPlay/Replay 标签 + Tune/Pause 按钮；Right-Wing 为 `COMBO` 卡（`Alignment.CenterEnd`、
    `padding(end = safe.end + 28.dp)`，`combo > 0 && !showTrackDrawer` 时显示，46sp 数字，combo 变化触发放大回落脉冲）。
  - **左翼判定计数卡 `LandscapeCountsCard`**：显示条件 `!it.countsInField` 且处于 `PLAYING`/`PAUSED`；横屏固定 `Alignment.CenterStart`
    （`padding(start = safe.start + 12.dp, top = if (useCleanWingsHud) 56.dp else 0.dp)`），不放在判定线下方，也不会被右侧抽屉隐藏或遮挡。
    宽 `112.dp`、圆角 `12.dp`、半透明夜曲底 `Color(0x8C0B0F1E)`、内边距横 `10.dp` 纵 `7.dp`、纵向间距 `3.dp`；五行两列对齐
    （固定英文前缀 `JUST/GREAT/GOOD/KEEP/MISS` 在左、数字在右，`tnum`）。竖屏仍在底部画 `Hud`。
  - **暂停菜单**：显示条件 `hud?.phase == PAUSED && !showTrackDrawer`（抽屉打开时隐藏，关闭抽屉且仍暂停时露出）；横屏全屏遮罩
    `Color(0xB8060812)` 按 `screenSafePadding()` 四向内缩，面板宽 `fillMaxWidth(0.58f).widthIn(max = 460.dp)`、`goldFrame(corner = 20.dp)`、
    `fadingVerticalScroll`，底部 2×2 按钮（继续/轨道设置、重试/返回）；竖屏保持四键纵排。
  - **右侧实时轨道设置抽屉 `PlayTrackSettingsDrawer`**：可见条件 `showTrackDrawer && (phase == PAUSED || phase == PLAYING)`
    （离开两态自动收起，`BackHandler` 只关抽屉不恢复游玩）；横屏右缘对齐 `Alignment.CenterEnd`、宽 `fillMaxWidth(0.42f).widthIn(min = 300.dp,
    max = 440.dp)`、满高（竖屏宽 `0.86f`/上限 `380.dp`）；顶栏标题 + `3D · {deg}°`/`2D` 胶囊 + 「重置」
    （`resetTrackPerspective()` 只恢复 `tiltTrack=true, trackTiltDeg=45, laneCoverPercent=0, sceneScale=1.0`，不改屏幕方向）。
    中部独立滚动区：横屏单人（`!dualPlay`）顶部先放「游玩界面布局」`GameSegmentedControl`（`PlayHudLayout.entries`，实时切换），
    其下为 4 项轨道设置（横屏紧凑行 `DrawerCompactSliderRow` / 紧凑开关行，竖屏保留原大控件分支）：`tiltTrack` 开关在横屏
    `enabled = !settings.dualPlay`（不再因 `tiltTrack=false` 禁用），轨道斜度滑块 `enabled = tiltTrack && !dualPlay`，
    `laneCoverPercent`（`0..70%`，`steps = 69`）与 `sceneScale`（`0.50..1.25×`，`steps = 74`，步进 `0.01`）始终可调；随后
    `DrawerBackgroundSection`（「曲绘封面」开关、背景亮度 `0.0..=1.0` 默认 `1.0`、背景模糊 `0..25` 默认 `0` 且
    `enabled = coverBackgroundEnabled`、轨道不透明度 `0.0..=1.0` 默认 `0.5`，均为 `DrawerCompactSliderRow`）；不包含 Hold 调整。
    底部固定双键「暂停菜单」（只关抽屉保持暂停）/「继续游玩」（关抽屉并 `nativeResume()`），高 `if (landscape) 34.dp else 38.dp`、
    圆角 `if (landscape) 17.dp else 19.dp`。滑块与开关 `onValueChange` 立即 `onSettings` 保存 `SharedPreferences`，经
    `LaunchedEffect` 推送 `nativeSetPerspective` / `nativeSetCoverBackground` / `nativeSetBackgroundStyle` /
    `nativeSetBackgroundBrightness` / `nativeSetStageOpacity` / `nativeSetHideFieldHud`；轨道 `SetPerspective` 与 `SetHideFieldHud` 置 `visual_dirty`，暂停/READY 无 vsync 时也立即唤醒重绘；
    背景/封面参数随下一次渲染帧生效（不承诺固定 60Hz 重绘，也不改变判定 60Hz 步长）。详细 UI 尺寸、配色与 Web 对应控件见 `docs/ui-design.md` 二节 H。
- **note 颜色**：按原版头部材质表选择谱面侧配色（side 0 为红/粉，side 1 为蓝，），渲染键
 `SceneNote.red`。role 名 `local`=红侧外观、`opponent`=蓝侧外观是历史命名，语义已重映射。
- **游玩侧（カラーセレクト）**：`PlayColor` 按玩家选定的颜色读写历史偏好，载入歌曲时转换为谱面侧。随机在每次载入时抽取。双人使用独立的请求值 2。
- **判定环**用共享渲染器绘制。调整节拍、旋转、外部图集或旧皮肤回退时，按 `docs/sub-judge-line-spec.md` 核对四层的顺序、混合和时钟。副判定线只有环内横线。
- **Compose 布局**：竖屏为全屏 Box 加顶部半透明 marquee 与底栏计数回退；横屏顶栏内边距收紧（Clean Wings 单人游玩中隐藏顶栏改用四角外置 HUD），判定计数卡固定左翼暗区（`!countsInField` 即显示，不会被右侧抽屉隐藏），分数/连击/Timing 回退放左右暗区（见上条，使用 `screenSafePadding()`）。使用完整判定数字图集时，Rust 在游玩场内画五列计数。默认屏幕方向为 `Portrait`。
