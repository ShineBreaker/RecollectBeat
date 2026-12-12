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
| Android SDK / NDK | `ANDROID_HOME=/home/brokenshine/Programs/Android/SDK`，NDK 28.2.13676358 |
| Rust | 仓库内隔离工具链：`source .agents/workfile/toolchain/env.sh`（rustc 1.100，含两个 Android target） |
| GRADLE_USER_HOME | 默认 `~/.local/share/gradle`（已缓存发行版与 AGP/Kotlin/Compose 制品） |

网络：本机到 dl.google.com、repo.maven.apache.org、services.gradle.org、github.com、crates.io 的 TLS
会被重置。`settings.gradle.kts` 已把阿里云镜像排在 `google()`/`mavenCentral()` 之前（`CI=true` 时不加）；
`~/.local/share/gradle/init.d/aliyun-google-maven.gradle` 兜底；cargo 用 rsproxy 源替换
（`.agents/workfile/toolchain/cargo/config.toml`）；rustup 组件走 `RUSTUP_DIST_SERVER=https://rsproxy.cn`。

`tools/aapt2/aapt2`：Guix/Nix 非 FHS 布局下 AGP 自带的 aapt2 起不来，`gradlew` 通过
`android.aapt2FromMavenOverride` 指到这个 wrapper。

## 构建

```sh
cd player
./gradlew :app:assembleDebug          # 先跑 scripts/build-rust.sh（两个 ABI），再打包
./gradlew :app:assembleDebug -PskipRust=true   # 复用上次的 .so
adb install -r app/build/outputs/apk/debug/app-debug.apk      # 真机
```

`buildRust` 任务把 `Cargo.toml`、`Cargo.lock`、`crates/` 声明为输入，Rust 源码一改就会重编；
产物在 `app/build/generated/jniLibs/{arm64-v8a,x86_64}/librecollectbeat_player.so`，不入库。
Release 用 `CARGO_PROFILE_RELEASE_PANIC=abort`（脚本内设置）：panic 不得跨 JNI 展开。
Release 用 `CARGO_PROFILE_RELEASE_PANIC=abort`（脚本内设置）：panic 不得跨 JNI 展开。

### Release 签名

签名密钥不入库。Gradle 按顺序读 `RB_KEYSTORE_PATH` / `RB_KEYSTORE_PASSWORD` /
`RB_KEY_ALIAS` / `RB_KEY_PASSWORD` 环境变量，缺失时回退同名键的
`$RB_KEYSTORE_PROPS`（默认 `~/.config/recollectbeat/keystore.properties`）。
有密钥时产出 `app/build/outputs/apk/release/app-release.apk`，没有时退回
`app-release-unsigned.apk`，本地开发不受影响；CI 在 `RB_KEYSTORE_BASE64` 等 secrets
缺失时直接失败，不允许发布未签名包。
minSdk 31 下 AGP 只打 v2/v3 签名，`jarsigner` 看到的“未签名”是误判，验签用 `apksigner`。

## JNI 契约（`RbPlayer.kt` ↔ `crates/rbandroid/src/jni_bridge.rs`）

| Kotlin | 说明 |
|---|---|
| `nativeVersion(): String` | 构建标识 |
| `nativeInit(context)` | 装 `android_logger`、初始化 ndk-context（cpal 需要）、启动渲染线程；`RbApp.onCreate` 调一次 |
| `nativeSetSurface(Surface?)` | `SurfaceView` 创建/销毁时传窗口或 `null` |
| `nativeLoadSong(dir, difficulty, playerSide, hiSpeed, recordsDir, justCollection, gaugeMode, showOpponent, autoplay, judgeAreaPercent): String` | 读 `song.json` 与谱面、解码音频（调用线程，放 `Dispatchers.IO`）；`gaugeMode` 是 `standard`/`hard`，默认 `standard`；`showOpponent` 是单人游玩的对手半场显示开关（双人忽略，强制显示）；`autoplay` 装载成 AutoPlay 模式：机器全 JUST、忽略输入、不写成绩与 Just Collection 记录，对手半场强制显示；`judgeAreaPercent` 是判定矩形倍率（50–150，100 为原版，产品扩展），越界由原生钳制；返回 `{"ok":true,session,title,artist,difficulty,level,notes,duration_s}` 或 `{"ok":false,error}`；`session` 是这次装载的流水号
| `nativePlay(): Boolean` / `nativePause()` / `nativeResume()` / `nativeStop()` | 传输控制；`Play` 从 Ready/Ended 从头开始、从 Paused 继续 |
| `nativeState(): String` | 最近一帧的 HUD 快照：`session,phase,playing,ended,autoplay,judge_area_percent,t,frame,score,combo,max_combo,gauge,gauge_max,just,great,good,keep,miss,objects,total`（`autoplay` 供结算豁免与界面标记，`judge_area_percent` 是本局生效的判定倍率）。渲染线程采用新装载之前它仍报上一局，只有 `session` 等于 `nativeLoadSong` 返回的流水号的快照才代表当前这一局
| `nativeTouch(event: MotionEvent)` | 整个事件传入；Rust 用 `AMotionEvent_fromJava` 读 action/指针/坐标/`eventTimeNanos` |
| `nativeSetSkin(atlasPng: ByteArray, manifestJson: String): String` | 装皮肤 atlas；PNG 必须 8bit RGBA（否则拒绝，保留几何回退）。应用到当前与未来所有 presenter（surface 重建不丢）。返回 `{"ok":true,width,height}` 或错误 |
| `nativeSetPlayfieldDecor(enabled)` | 程序化场地装饰开关（车道分隔线、外框、入场线）；纯色底板不是装饰，恒在。本客户端同一时刻还打开判定区域显示（`Scene::judge_zones`）：本地半场每条车道在判定线上、TOP 音符在每个判定环上（BASIC/MEDIUM 两个外环，其余难度三环）各一块，取普通音符到达判定点时的判定矩形，按判定倍率缩放。同一开关还用细虚线画出长条（每条车道、每个判定环）与滑动横条（装载器重映射出的五种形态）的判定矩形（`Scene::judge_outlines`，同一判定函数） |
| `nativeSetBigbangShake(enabled)` | 画面震动开关（原版自定义页 4 的「ビッグバンオブジェクト演出」）：本地击中 bigbang（slide）对象时 HUD 横向摆动一次；只改渲染，重载谱面与 surface 重建后保留 |

改名必须两侧同步。渲染线程自带 `ALooper`，`AChoreographer_postFrameCallback64` 节拍；命令走 mpsc，
唤醒走管道。所有进入 Rust 的时间戳统一为 `CLOCK_MONOTONIC` 纳秒。游玩会话（`session.rs`）在渲染线程上：
`rbaudio` 的 DAC 锚点经 `rbtime::ClockModel` 映射为谱面时间（前导静音 2 s，谱面时间从 -2 起），触摸按
"首个开始时刻 ≥ 事件时刻的逻辑步"注入 `rbviewer_core::PointerTracker`。触摸→步的滞后每 64 个事件以
`rbtelemetry` tag 汇总一次，供 A3 校准。

皮肤：`assets/skin/` 入库（32 张手写 SVG + `pack.py` 确定性打包出 `atlas.png`/`atlas.json`，38 个 role）；
Gradle 把仓库根 `assets/` 整体打进 APK assets（aapt ignore 掉皮肤构建源），`RbApp.onCreate` 在
`nativeInit` 后装皮肤。web 端用的是原版纹理导出（仓库外，仅 A/B 对照），两者互不共用文件。

主机侧测试：`cargo test -p rbandroid`（`tests/session.rs`，用合成谱面与 `SilentSink`）。`crates/rbaudio`
在 Linux 主机链接 ALSA：本机 alsa-lib 不在 Guix profile 里，`.agents/workfile/toolchain/env.sh` 把
pkg-config 指到 store 里的 x86-64 副本；治本是把它加进 home profile。

强制竖屏：`AndroidManifest` 已 `screenOrientation="portrait"`。视觉语言统一为鎏金衬线
（`GameUi.kt`：`GameTheme` 色板、`goldFrame` 面板、`OrnamentDivider`、`GameSkinButton` 用
`main_decide_bt_base` 皮肤）；选歌/设置/结算/HUD 同一语言，游玩区保持暗场保证 note 可读性。

## 屏幕结构（A2）

`MainActivity` 用密封类 Screen 状态机（Select ↔ Play），不用 Navigation 库。`SelectScreen`：
扫描应用私有目录 `files/songs/`（`context.filesDir/songs`）的曲包（`song.json` 目录，格式见
docs/chart-format.md §2.6）。曲库、皮肤、打击音都用私有目录：HyperOS 3 对应用自己的
`Android/data/<pkg>` 外部目录返回 EACCES，`getExternalFilesDir()` 不可用（见 `SongLibrary.kt` 的
`songsDir`）。
曲库布局是固定一层文件夹：`files/songs/<分类>/<曲包>`；根目录下的曲包是「未分类」视图（没有
物理文件夹），含 `song.json` 的目录优先算曲包而不是文件夹。扫描在根目录只看两层，损坏曲包
跳过；`SongEntry` 带 `genre_id/genre/bpm`（BPM 缺失时扫描从谱面头 4KB 惰性读出）。
选歌是两级浏览（根视图先列文件夹卡片，进入后再看曲卡，路径栏可回上一级）；浏览状态
（文件夹、选中曲路径、搜索、全库开关、排序、软筛选）由 `RecollectBeatApp` 持有，
选歌→游玩→选歌不丢；浏览难度是持久设置 `currentDifficulty`，所有卡片显示同一难度，
顶部难度行或点已选中卡片/详情面板宝珠切换，没有该难度的卡片置灰。软分类（不依赖文件夹）
在「筛选」面板：等级区间、BPM 区间（填一个数即该值）、成绩（未游玩/已游玩/评价≥档位）、
世代、种类、曲师包含；排序为标题/曲师/等级/成绩评价/BPM。搜索框旁的「全库」开关决定
搜索与筛选的作用范围（当前文件夹或全部文件夹，结果带文件夹角标）。
Import 走 SAF：目录导入在所选树下 3 层内找曲包，zip 按 `song.json` 定位曲包根；两者都按
导入页的目标归类——自动分类依据可选作品世代/乐曲种类/曲师/不分类，或指定已有文件夹、
新建文件夹、未分类（根）。「整理曲库」把根目录曲包按同一依据移进分类文件夹（已分类的不动，
不覆盖同名目标）；详情面板下可把当前曲包移动到任一文件夹或新建。文件夹名与世代/种类名称
的单一来源是 `assets/taxonomy.json`（与导出器共用）。卡片网格 322:152、详情面板
752:270，槽位百分比布局不变；等级数字字形 `main_difas_*_NN` 以 0 起算，Lv.1 取 `_00`，Lv.13 取 `_12`。曲卡和详情面板共用 `levelGlyph`（K187）。
`PlayScreen(songDir, difficulty)` 参数化；Back 键停止播放并返回。`PlayScreen` 只接受 `session` 与当前
装载一致的 HUD 快照，并在收到第一份之前用不透明遮罩盖住 `SurfaceView`：渲染线程采用新会话之前，表面
上仍是上一局的最后一帧（场地、暂停或结算）。

进入曲库的唯一通道是设置 → 导入（SAF 选目录或 zip）；`adb push` 无法写入私有目录，调试构建可用
`adb shell run-as io.recollectbeat.player` 读写，但 Waydroid 上 `run-as` 的 `setegid` 被拒，只能走 SAF。

## 已落地的功能面（截至 A3-A5）

- **设置**（`PlayerSettings.kt`）：hi-speed 1.0–3.0 步进 0.1（原版档位，核心校验范围），UI 音效开关，
  AUTOPLAY（机器全 JUST、不写成绩与 Just Collection，全局设置与 READY 面板同改一项），
  游玩场地装饰（车道分隔线/外框/入场线与判定区域，底板保留）；判定区域倍率（50–150%，设置「判定」页滑块，只改空间范围不改时间窗，进曲生效，画面上的判定区域随同一矩形缩放（金色实线为普通音符，白色细虚线为长条，青色细虚线为滑动横条），非 100% 的最好分在记录里带 `:judge` 标记）；画面震动（原版自定义页 4 的
  「ビッグバンオブジェクト演出」，READY 面板上切换，只改渲染、不重载谱面）；
  SharedPreferences 持久化。音频偏移 ±100ms 已接入 `ClockModel.user_offset_s`
  （正值 = 音符更晚到达），进游玩即应用、改动实时生效；设备延迟本身仍靠锚点，校准语义靠用户手感。
- **音效**（`SfxPlayer`）：SoundPool 播 Kenney UI 音（`assets/sfx/ui/`）与合成提示音
  （`assets/sfx/game/`，`synth.py` 确定性合成：hit_just/great/good、long_hold、countdown、
  result_in、decide）。aapt 会压缩 ogg，SoundPool 不能 openFd 直读——首次解压到 cacheDir 再 load。
  **判定打击音**走 Rust 混音器（`installHitSfx` → `nativeInstallHitSfx` 装音库，`nativeSetHitSfxConfig`
  设音量，`Session::sound_new_judgements` 触发）：本地命中按等级 one-shot，JUST 再叠 `hit_correct`，长条头
  开 `long_on`/keyed `long_loop`、尾释放并放 `long_end`。对手半场（`player == 1`）的命中同样发声，且不受
  「显示对手半场」影响：取音色家族的 `rival`，没有则回退同等级音，音量为本地的 0.6 倍（沿用 viewer，K84），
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
  外部存储应用目录 `debug-dumps/`。拉取：`adb shell "cat /storage/emulated/0/Android/data/
  io.recollectbeat.player/files/debug-dumps/dump-*.json"`。**run-as 在 Waydroid 上不可用**
  （`setegid` 拒绝），应用私有目录对 shell 用户不可读，所以快照必须写外部应用目录。
- **宿主对比**：`rbviewer-scenediff <dump.json> --chart <谱面.json>`（`cargo build -p rbviewer-core
  --bin rbviewer-scenediff`）按快照里的 seed/player_side/hi_speed/mode 在宿主重放到同一谱面时间，
  逐物件比对位置与路由。核心定步长确定：同输入必然同场景，`scene-match` 表示双端一致、剩余差异
  只在渲染层；`scene-diverged` 表示设备没按报告的配置运行。

## 在 Waydroid 上验证

```sh
waydroid session start            # 前台进程，放后台跑
waydroid show-full-ui             # 必须开：没有窗口时容器会被 FROZEN，adbd 跟着冻住
adb connect 192.168.240.112:5555  # 首次需授权：把 ~/.android/adbkey.pub 写进
                                  # ~/.local/share/waydroid/data/misc/adb/adb_keys（属主 1000:2000，0640）后重启会话
adb push app-debug.apk /data/local/tmp/rb.apk && adb shell pm install -r -g /data/local/tmp/rb.apk
adb logcat -s RecollectBeat       # 看到 "presenter ready: Vulkan / … on WxH" 即渲染线程就绪
```

- 不要用流式 `adb install`：在 Waydroid 上会把 adbd 的 sync 服务堵死，之后 push/shell 全挂，只能重启会话。
- 设备上装的是 release 签名包时，debug 包覆盖安装会报 `INSTALL_FAILED_UPDATE_INCOMPATIBLE`；本机有
  `~/.config/recollectbeat/keystore.properties` 时改用 `./gradlew :app:assembleRelease` 产出的同名签名包。
- 固定用一个 adb（本机 Guix 的 36 与 SDK platform-tools 的 41 会互相杀 server）。`env.sh` 把 SDK
  platform-tools 加进了 PATH：含 adb 的命令行里**不要 source env.sh**（Gradle 内部用它编 Rust 无影响）。
- Waydroid 桌面模式的任务栏会盖住窗口底部，不是应用的 insets 问题。
- `waydroid shell` / `logcat` 需要 root，不用；走 adb。

## Waydroid 上的测试曲

游玩屏从私有目录 `files/songs/<曲包>` 读取（A1/A2 之前用过 `getExternalFilesDir(null)/test/`，已移除）。
部署测试曲：设置 → 导入 → 曲包（目录）或曲包（压缩包），任选 SAF 来源；`adb push` 写不进私有目录。

## 目录

```
player/
  app/src/main/java/io/recollectbeat/player/
    RbPlayer.kt        JNI 契约
    RbSurfaceView.kt   承载 Rust 渲染的 SurfaceView（不处理手势）
    RbApp.kt           Application：nativeInit
    MainActivity.kt    A0 占位屏（A2 换成选歌）
    ui/Theme.kt        M3E 主题占位（羊皮纸/金色，MotionScheme.expressive()）
  scripts/build-rust.sh  Rust 交叉编译 → jniLibs
  tools/aapt2/aapt2      Guix/Nix aapt2 wrapper
```

## 约定

- Kotlin 侧只做壳：不写判定、计分、时间换算；这些在 Rust。
- 输入走 `SurfaceView.onTouchEvent` → JNI 直通（带硬件时间戳），不经 Compose 手势层。
- 不把原版素材、系统音效放进 `res/`；素材许可记在根 `docs/assets.md`。
- 提交前：`./gradlew :app:assembleDebug` 通过，且根目录 `cargo fmt --check` / `clippy` / `test` 绿。

## 游玩画面布局与视觉契约（2026-12-03，台账 K88）

- **渲染填充**：Android 用 `Fit::WidthFirst`（宽度精确铺满、逻辑底行与屏幕底对齐），宽屏只裁顶部
  死区；web 保持 `Fit::Letterbox` 默认。触摸映射（session.rs）与渲染（shell.rs）必须保持同一 fit，
  改动时两侧同步。
- **note 颜色**：按原版头部材质表选择谱面侧配色（side 0 为红/粉，side 1 为蓝，K104），渲染键
  `SceneNote.red`。role 名 `local`=红侧外观、`opponent`=蓝侧外观是历史命名，语义已重映射。
- **游玩侧（カラーセレクト）**：`PlayColor` 按玩家选定的颜色读写历史偏好，载入歌曲时转换为谱面侧。随机在每次载入时抽取。双人使用独立的请求值 2。
- **判定环**用共享渲染器绘制。调整节拍、旋转、外部图集或旧皮肤回退时，按 `docs/sub-judge-line-spec.md` 核对四层的顺序、混合和时钟。副判定线只有环内横线。
- **Compose 布局**：全屏 Box 加顶部半透明 marquee。使用完整判定数字图集时，Rust 在游玩场内画五列计数；旧图集与内置皮肤使用 Compose 底栏。
