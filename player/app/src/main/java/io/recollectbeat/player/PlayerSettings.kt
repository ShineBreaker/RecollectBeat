package io.recollectbeat.player

import android.content.Context
import android.content.SharedPreferences
import android.content.pm.ActivityInfo
import android.util.Log
import androidx.annotation.StringRes
import java.io.File
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.json.JSONObject

private const val TAG = "RecollectBeat"

/** The existing player_side preference stores a colour choice (1 red, 0 blue, 3 random).
 *  Keep those values stable across upgrades. Resolve to the arcade chart half at song load. */
enum class PlayColor(val savedValue: Int, @get:StringRes val labelRes: Int) {
    Red(1, R.string.play_color_red),
    Blue(0, R.string.play_color_blue),
    Random(3, R.string.play_color_random);

    fun chartSide(): Int = when (this) {
        Red -> 0
        Blue -> 1
        Random -> kotlin.random.Random.nextInt(2)
    }

    companion object {
        fun fromSaved(value: Int): PlayColor = entries.firstOrNull { it.savedValue == value } ?: Red
    }
}

/** 普通模式量表规则。与原版一致：0 是 CLEAR GAUGE，HARD 是 HP/DANGER；与难度无关。 */
enum class GaugeRule(val savedValue: Int, @get:StringRes val labelRes: Int, val nativeName: String) {
    Standard(0, R.string.gauge_standard, "standard"),
    Hard(1, R.string.gauge_hard, "hard");

    companion object {
        fun fromSaved(value: Int): GaugeRule = entries.firstOrNull { it.savedValue == value } ?: Standard
    }
}

enum class ScreenOrientationMode(val savedValue: String, @get:StringRes val labelRes: Int) {
    Auto("auto", R.string.settings_orientation_auto),
    Portrait("portrait", R.string.settings_orientation_portrait),
    Landscape("landscape", R.string.settings_orientation_landscape);

    fun activityOrientation(): Int = when (this) {
        Auto -> ActivityInfo.SCREEN_ORIENTATION_USER
        Portrait -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
        Landscape -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    }

    companion object {
        fun fromSaved(value: String?): ScreenOrientationMode =
            entries.firstOrNull { it.savedValue == value } ?: Portrait
    }
}

/**
 * 性能保护档位（渲染侧降级策略），持久化键 `performance_mode`。[savedValue] 同时是下发给
 * `RbPlayer.nativeSetPerformanceMode` 的编号：0 自动、1 仅跳帧、2 始终极简。
 */
enum class PerformanceMode(val savedValue: Int, @get:StringRes val labelRes: Int) {
    Auto(0, R.string.settings_performance_auto),
    SkipFrameOnly(1, R.string.settings_performance_skip_only),
    Minimal(2, R.string.settings_performance_minimal);

    companion object {
        fun fromSaved(value: Int): PerformanceMode =
            entries.firstOrNull { it.savedValue == value } ?: Auto
    }
}

/**
 * 原生 `crate::pacer::stats()` 的位域解码：低 8 位为当前降级档位，其余高位为累计主动跳帧数。
 */
internal data class PerformanceStats(val tier: Int, val skippedFrames: Long) {
    companion object {
        fun decode(raw: Long): PerformanceStats = PerformanceStats(
            tier = (raw and 0xFFL).toInt(),
            skippedFrames = raw ushr 8,
        )
    }
}

/**
 * Player-facing settings, persisted in SharedPreferences. `hiSpeed` is the arcade HI-SPEED
 * multiplier validated by the core (1.0..=3.0, 0.1 steps). Audio offset and the hit/correct sound levels are applied
 * by the play screen; note size and multi-FX style are renderer-only. The audio output always
 * runs the low-latency path (fixed small callback on Android); there is no toggle for it.
 */
data class PlayerSettings(
    val hiSpeed: Float = 1.5f,
    /** 量表规则；默认标准 CLEAR GAUGE（与难度无关）。 */
    val gaugeRule: GaugeRule = GaugeRule.Standard,
    val audioOffsetMs: Int = 0,
    /** Show judgement timing deviation in the play HUD, result summary and calibration hints. */
    val showTiming: Boolean = true,
    val playColor: PlayColor = PlayColor.Red,
    val uiSounds: Boolean = true,
    val noteSizeSteps: Int = 0,
    val justCollection: Boolean = false,
    val multiFxClassic: Boolean = false,
    val alternateLowerHits: Boolean = false,
    val alternateUpperHits: Boolean = false,
    /** Imported `gmbg` animation index; -1 = plain panel (no movie). Only styles whose
     *  file exists under `skin/anim/` are offered, like the hit-sound picker. */
    val backgroundStyle: Int = -1,
    /** Prefer the song's own cover art as a fullscreen background; falls back to [backgroundStyle] when absent or disabled. */
    val coverBackgroundEnabled: Boolean = true,
    /** Multiplier for the cover / background sky brightness only (0.0..=1.0); notes, judge lines and HUD are untouched. */
    val bgBrightness: Float = DEFAULT_BG_BRIGHTNESS,
    /** CPU blur strength for the cover background (0..=25; 0 = sharp original). */
    val bgBlur: Int = DEFAULT_BG_BLUR,
    /** Alpha of the black stage panel over the background (0.0..=1.0). */
    val stageOpacity: Float = DEFAULT_STAGE_OPACITY,
    /** Imported `gmframe` animation index; -1 = no frame overlay. Same rule as [backgroundStyle]. */
    val frameStyle: Int = -1,
    val hitSfxEnabled: Boolean = true,
    val hitSfxVolume: Int = 70,
    val correctSfxEnabled: Boolean = true,
    val correctSfxVolume: Int = 70,
    val laneGuide: Boolean = true,
    /** Judgement-area overlay: faint corner brackets where taps are judged (gold = tap,
     *  white = long, cyan = slide). Off by default; the procedural field furniture
     *  (lane dividers, border, entry lines) is always drawn and not part of this switch.
     */
    val judgeAreaOverlay: Boolean = false,
    /** Bigbang HUD shake (the arcade's "bigbang object effect: screen shake" option): the
     *  HUD swings when the local player hits a bigbang (slide) object. Renderer-only. */
    val bigbangShake: Boolean = true,
    /** AutoPlay: the engine judges both halves perfectly. The result screen still plays, but
     *  neither the score record nor the Just Collection progress is persisted. */
    val autoplay: Boolean = false,
    /** The 19 play mods (includes autoplay; kept in sync with [autoplay]). */
    val mods: ModConfig = ModConfig(),
    val dualPlay: Boolean = false,
    /** Opponent note-field opacity in single play; dual play always shows both halves. */
    val opponentOpacityPercent: Int = 100,
    /** Deterministic CPU rival performance level, 1 (weakest) through 10 (perfect). */
    val opponentLevel: Int = 6,
    /** Mutes only CPU rival hit sounds; local hit sounds remain controlled by hitSfxEnabled. */
    val rivalSfxEnabled: Boolean = true,
    /** Let the CPU rival launch chart-authored Just Reflec targets after a JUST. */
    val opponentJustReflec: Boolean = true,
    val debugMode: Boolean = false,
    /** Simultaneous-press connecting beam: a project extension the arcade does not have, so it
     *  can be hidden; the colour is a packed Int (0xRRGGBB), default gold. */
    val simBeam: Boolean = true,
    val simBeamColor: Int = 0xFFC833,
    /** Skip the per-song READY panel and start playback immediately on entry. */
    val skipReadyPanel: Boolean = false,
    /** Hit sound selection: empty = synthesized defaults; otherwise a name inside
     *  `files/sfx/hit/` (family directory or single file, docs/assets.md). */
    val hitSound: String = "",
    /** Judgement caption tuning, both percent values (user request: the captions read too
     *  big on phones and float too low). `judgeTextSize` scales the hand-authored base size;
     *  `judgeTextPos` is the fraction inside the caption zone measured from the judgement
     *  line toward the ring line: 50 = centred with equal margins. */
    val judgeTextSize: Int = 100,
    val judgeTextPos: Int = 50,
    /** Judgement rectangle scale in percent (50..=150, 100 = the arcade rectangle). One factor
     *  scales width and height together; timing windows are untouched. Product extension:
     *  applied when a song loads, and a run away from 100 is marked in the record. */
    val judgeAreaPercent: Int = 100,
    /** Browse difficulty of the song-select grid: every card shows this difficulty, so it is
     *  the one piece of browse state persisted across navigation. */
    val currentDifficulty: String = "h",
    /** UI language preference; [AppLanguage.System] follows the system locale. */
    val language: AppLanguage = AppLanguage.System,
    /** Screen orientation lock; [ScreenOrientationMode.Auto] follows the system rotation lock. */
    val screenOrientation: ScreenOrientationMode = ScreenOrientationMode.Portrait,
    /** Tilted-track presentation; only takes effect on landscape single-play surfaces. */
    val tiltTrack: Boolean = true,
    val trackTiltDeg: Int = DEFAULT_TRACK_TILT_DEG,
    val laneCoverPercent: Int = DEFAULT_LANE_COVER_PERCENT,
    val sceneScale: Float = DEFAULT_SCENE_SCALE,
    /** 性能保护档位；默认自动，由原生侧决定何时跳帧或降级画面。 */
    val performanceMode: PerformanceMode = PerformanceMode.Auto,
) {
    /** Derived from [mods]: STRAIGHT_FALL is the single source of truth. */
    val verticalFall: Boolean get() = ModId.STRAIGHT_FALL in mods.enabled

    /** Derived from [mods]: INFINITE_JUST_REFLEC is the single source of truth. */
    val infiniteJustReflec: Boolean get() = ModId.INFINITE_JUST_REFLEC in mods.enabled

    /** Renderer scale for [noteSizeSteps] under the phone or legacy tablet/web size profile. */
    fun noteScale(isPhone: Boolean): Float =
        noteSizeBase(isPhone) + noteSizeSteps.coerceIn(NOTE_SIZE_MIN, noteSizeMax(isPhone)) * NOTE_SIZE_STEP

    /** Keeps [autoplay] mirrored with [mods] so legacy readers stay in sync. */
    fun withMods(next: ModConfig): PlayerSettings = copy(mods = next, autoplay = next.autoplay)

    fun withAutoplay(enabled: Boolean): PlayerSettings = withMods(mods.withAutoplay(enabled))

    /** Reset the four track-perspective controls to their reference defaults. */
    fun resetTrackPerspective(): PlayerSettings = copy(
        tiltTrack = true,
        trackTiltDeg = DEFAULT_TRACK_TILT_DEG,
        laneCoverPercent = DEFAULT_LANE_COVER_PERCENT,
        sceneScale = DEFAULT_SCENE_SCALE,
    )

    companion object {
        internal const val KEY_APP_LANGUAGE = "app_language"
        const val HI_SPEED_MIN = 1.0f
        const val HI_SPEED_MAX = 3.0f
        const val HI_SPEED_STEP = 0.5f
        /** Fine-tune step (user request: the original adjusts in ±0.1 increments). */
        const val HI_SPEED_FINE = 0.1f
        const val JUDGE_TEXT_SIZE_MIN = 50
        const val JUDGE_TEXT_SIZE_MAX = 200
        const val JUDGE_TEXT_POS_MIN = 20
        const val JUDGE_TEXT_POS_MAX = 80
        const val JUDGE_AREA_MIN = 50
        const val JUDGE_AREA_MAX = 150
        val DIFFICULTY_KEYS = setOf("b", "m", "h", "s", "w")
        const val TRACK_TILT_MIN = 0
        const val TRACK_TILT_MAX = 60
        const val DEFAULT_TRACK_TILT_DEG = 45
        const val LANE_COVER_MIN = 0
        const val LANE_COVER_MAX = 70
        const val DEFAULT_LANE_COVER_PERCENT = 0
        const val SCENE_SCALE_MIN = 0.50f
        const val SCENE_SCALE_MAX = 1.25f
        const val DEFAULT_SCENE_SCALE = 1.0f
        const val BG_BRIGHTNESS_MIN = 0.0f
        const val BG_BRIGHTNESS_MAX = 1.0f
        const val DEFAULT_BG_BRIGHTNESS = 1.0f
        const val BG_BLUR_MIN = 0
        const val BG_BLUR_MAX = 25
        const val DEFAULT_BG_BLUR = 0
        const val STAGE_OPACITY_MIN = 0.0f
        const val STAGE_OPACITY_MAX = 1.0f
        const val DEFAULT_STAGE_OPACITY = 0.5f
        const val NOTE_SIZE_MIN = -3
        /** Tablets and the web viewer keep the original 5-step profile. */
        const val NOTE_SIZE_LEGACY_MAX = 1
        /** Android phones use the lane-pitch profile with a sixth step. */
        const val NOTE_SIZE_PHONE_MAX = 2
        const val NOTE_SIZE_STEP = 0.1f
        const val NOTE_SIZE_LEGACY_BASE = 1f
        const val NOTE_SIZE_PHONE_BASE = 4f / 3f
        const val PHONE_SMALLEST_SCREEN_WIDTH_DP = 600

        fun isPhoneDevice(smallestScreenWidthDp: Int): Boolean =
            smallestScreenWidthDp < PHONE_SMALLEST_SCREEN_WIDTH_DP

        fun noteSizeMax(isPhone: Boolean): Int =
            if (isPhone) NOTE_SIZE_PHONE_MAX else NOTE_SIZE_LEGACY_MAX

        fun noteSizeBase(isPhone: Boolean): Float =
            if (isPhone) NOTE_SIZE_PHONE_BASE else NOTE_SIZE_LEGACY_BASE
        const val SFX_VOLUME_MIN = 0
        const val SFX_VOLUME_MAX = 100
        const val AUDIO_OFFSET_MIN = -300
        const val AUDIO_OFFSET_MAX = 300
        val OPPONENT_OPACITIES = listOf(100, 70, 40, 0)

        fun load(context: Context): PlayerSettings =
            loadFrom(
                prefs(context),
                isPhone = isPhoneDevice(context.resources.configuration.smallestScreenWidthDp),
            ) { prefix, count -> scanAnimStyles(context, prefix, count) }

        internal fun loadFrom(
            prefs: SharedPreferences,
            isPhone: Boolean = false,
            animStyles: (prefix: String, count: Int) -> List<Int>,
        ): PlayerSettings {
            val legacyAutoplay = prefs.getBoolean("autoplay", false)
            val legacyVerticalFall = prefs.getBoolean("vertical_fall", false)
            val legacyInfiniteJustReflec = prefs.getBoolean("infinite_just_reflec", false)
            val mods = ModConfig.fromJson(
                prefs.getString("mods_json", null),
                legacyAutoplay = legacyAutoplay,
                legacyVerticalFall = legacyVerticalFall,
                legacyInfiniteJustReflec = legacyInfiniteJustReflec,
            )
            return PlayerSettings(
            hiSpeed = prefs.getFloat("hi_speed", 1.5f).coerceIn(HI_SPEED_MIN, HI_SPEED_MAX),
            gaugeRule = GaugeRule.fromSaved(prefs.getInt("gauge_rule", 0)),
            audioOffsetMs = prefs.getInt("audio_offset_ms", 0)
                .coerceIn(AUDIO_OFFSET_MIN, AUDIO_OFFSET_MAX),
            showTiming = prefs.getBoolean("show_timing", true),
            playColor = PlayColor.fromSaved(prefs.getInt("player_side", PlayColor.Red.savedValue)),
            uiSounds = prefs.getBoolean("ui_sounds", true),
            noteSizeSteps = prefs.getInt("note_size_steps", 0)
                .coerceIn(NOTE_SIZE_MIN, noteSizeMax(isPhone)),
            justCollection = prefs.getBoolean("just_collection", false),
            multiFxClassic = prefs.getBoolean("multi_fx_classic", false),
            alternateLowerHits = prefs.getBoolean("alternate_lower_hits", false),
            alternateUpperHits = prefs.getBoolean("alternate_upper_hits", false),
            // Styles whose animation is not on the device fall back to the plain
            // default, matching what the picker can offer (scanAnimStyles).
            backgroundStyle = prefs.getInt("background_style", -1)
                .takeIf { it in animStyles("gmbg", 3) } ?: -1,
            coverBackgroundEnabled = prefs.getBoolean("cover_background_enabled", true),
            bgBrightness = sanitizeUnitFraction(prefs.getFloat("bg_brightness", DEFAULT_BG_BRIGHTNESS), DEFAULT_BG_BRIGHTNESS),
            bgBlur = prefs.getInt("bg_blur", DEFAULT_BG_BLUR).coerceIn(BG_BLUR_MIN, BG_BLUR_MAX),
            stageOpacity = sanitizeUnitFraction(prefs.getFloat("stage_opacity", DEFAULT_STAGE_OPACITY), DEFAULT_STAGE_OPACITY),
            frameStyle = prefs.getInt("frame_style", -1)
                .takeIf { it in animStyles("gmframe", 6) } ?: -1,
            hitSfxEnabled = prefs.getBoolean("hit_sfx_enabled", true),
            hitSfxVolume = prefs.getInt("hit_sfx_volume", 70)
                .coerceIn(SFX_VOLUME_MIN, SFX_VOLUME_MAX),
            correctSfxEnabled = prefs.getBoolean("correct_sfx_enabled", true),
            correctSfxVolume = prefs.getInt("correct_sfx_volume", 70)
                .coerceIn(SFX_VOLUME_MIN, SFX_VOLUME_MAX),
            laneGuide = prefs.getBoolean("lane_guide", true),
            judgeAreaOverlay = prefs.getBoolean("judge_area_overlay", false),
            bigbangShake = prefs.getBoolean("bigbang_shake", true),
            autoplay = mods.autoplay,
            mods = mods,
            dualPlay = prefs.getBoolean("dual_play", false),
            opponentOpacityPercent = migratedOpponentOpacity(
                hasStoredPercent = prefs.contains("opponent_opacity_percent"),
                storedPercent = prefs.getInt("opponent_opacity_percent", 0),
                hasLegacySetting = prefs.contains("show_opponent"),
                legacyVisible = prefs.getBoolean("show_opponent", false),
            ),
            opponentLevel = prefs.getInt("opponent_level", 6).coerceIn(1, 10),
            rivalSfxEnabled = prefs.getBoolean("rival_sfx_enabled", true),
            opponentJustReflec = prefs.getBoolean("opponent_just_reflec", true),
            debugMode = prefs.getBoolean("debug_mode", false),
            simBeam = prefs.getBoolean("sim_beam", true),
            simBeamColor = prefs.getInt("sim_beam_color", 0xFFC833),
            skipReadyPanel = prefs.getBoolean("skip_ready_panel", false),
            hitSound = prefs.getString("hit_sound", "") ?: "",
            judgeTextSize = prefs.getInt("judge_text_size", 100)
                .coerceIn(JUDGE_TEXT_SIZE_MIN, JUDGE_TEXT_SIZE_MAX),
            judgeTextPos = prefs.getInt("judge_text_pos", 50)
                .coerceIn(JUDGE_TEXT_POS_MIN, JUDGE_TEXT_POS_MAX),
            judgeAreaPercent = prefs.getInt("judge_area_percent", 100)
                .coerceIn(JUDGE_AREA_MIN, JUDGE_AREA_MAX),
            currentDifficulty = prefs.getString("current_difficulty", "h")
                ?.takeIf { it in DIFFICULTY_KEYS } ?: "h",
            language = AppLanguage.fromSaved(
                prefs.getString(KEY_APP_LANGUAGE, AppLanguage.System.savedValue),
            ),
            screenOrientation = ScreenOrientationMode.fromSaved(
                prefs.getString("screen_orientation", ScreenOrientationMode.Portrait.savedValue),
            ),
            tiltTrack = prefs.getBoolean("tilt_track", true),
            trackTiltDeg = prefs.getInt("track_tilt_deg", DEFAULT_TRACK_TILT_DEG)
                .coerceIn(TRACK_TILT_MIN, TRACK_TILT_MAX),
            laneCoverPercent = prefs.getInt("lane_cover_percent", DEFAULT_LANE_COVER_PERCENT)
                .coerceIn(LANE_COVER_MIN, LANE_COVER_MAX),
            sceneScale = sanitizeSceneScale(prefs.getFloat("scene_scale", DEFAULT_SCENE_SCALE)),
            performanceMode = PerformanceMode.fromSaved(
                prefs.getInt("performance_mode", PerformanceMode.Auto.savedValue),
            ),
        )
        }

        private fun prefs(context: Context): SharedPreferences =
            context.getSharedPreferences("player_settings", Context.MODE_PRIVATE)
    }

    fun save(context: Context) {
        saveTo(prefs(context))
    }

    internal fun saveTo(prefs: SharedPreferences) {
        prefs.edit()
            .putFloat("hi_speed", hiSpeed)
            .putInt("gauge_rule", gaugeRule.savedValue)
            .putInt("audio_offset_ms", audioOffsetMs)
            .putBoolean("show_timing", showTiming)
            .putInt("player_side", playColor.savedValue)
            .putBoolean("ui_sounds", uiSounds)
            .putInt("note_size_steps", noteSizeSteps)
            .putBoolean("just_collection", justCollection)
            .putBoolean("multi_fx_classic", multiFxClassic)
            .putBoolean("alternate_lower_hits", alternateLowerHits)
            .putBoolean("alternate_upper_hits", alternateUpperHits)
            .putInt("background_style", backgroundStyle)
            .putBoolean("cover_background_enabled", coverBackgroundEnabled)
            .putFloat("bg_brightness", sanitizeUnitFraction(bgBrightness, DEFAULT_BG_BRIGHTNESS))
            .putInt("bg_blur", bgBlur.coerceIn(BG_BLUR_MIN, BG_BLUR_MAX))
            .putFloat("stage_opacity", sanitizeUnitFraction(stageOpacity, DEFAULT_STAGE_OPACITY))
            .putInt("frame_style", frameStyle)
            .putBoolean("hit_sfx_enabled", hitSfxEnabled)
            .putInt("hit_sfx_volume", hitSfxVolume)
            .putBoolean("correct_sfx_enabled", correctSfxEnabled)
            .putInt("correct_sfx_volume", correctSfxVolume)
            .putBoolean("lane_guide", laneGuide)
            .putBoolean("judge_area_overlay", judgeAreaOverlay)
            .putBoolean("bigbang_shake", bigbangShake)
            .putString("mods_json", mods.toStorageJson())
            .putBoolean("autoplay", mods.autoplay)
            .putBoolean("dual_play", dualPlay)
            .putInt("opponent_opacity_percent", opponentOpacityPercent.coerceIn(0, 100))
            .putInt("opponent_level", opponentLevel.coerceIn(1, 10))
            .putBoolean("rival_sfx_enabled", rivalSfxEnabled)
            .putBoolean("infinite_just_reflec", infiniteJustReflec)
            .putBoolean("opponent_just_reflec", opponentJustReflec)
            .putBoolean("vertical_fall", verticalFall)
            .putBoolean("debug_mode", debugMode)
            .putBoolean("sim_beam", simBeam)
            .putInt("sim_beam_color", simBeamColor)
            .putBoolean("skip_ready_panel", skipReadyPanel)
            .putString("hit_sound", hitSound)
            .putInt("judge_text_size", judgeTextSize)
            .putInt("judge_text_pos", judgeTextPos)
            .putInt("judge_area_percent", judgeAreaPercent)
            .putString("current_difficulty", currentDifficulty)
            .putString(KEY_APP_LANGUAGE, language.savedValue)
            .putString("screen_orientation", screenOrientation.savedValue)
            .putBoolean("tilt_track", tiltTrack)
            .putInt("track_tilt_deg", trackTiltDeg.coerceIn(TRACK_TILT_MIN, TRACK_TILT_MAX))
            .putInt("lane_cover_percent", laneCoverPercent.coerceIn(LANE_COVER_MIN, LANE_COVER_MAX))
            .putFloat("scene_scale", sanitizeSceneScale(sceneScale))
            .putInt("performance_mode", performanceMode.savedValue)
            .apply()
    }
}

private fun sanitizeSceneScale(value: Float): Float =
    if (value.isFinite()) value.coerceIn(PlayerSettings.SCENE_SCALE_MIN, PlayerSettings.SCENE_SCALE_MAX)
    else PlayerSettings.DEFAULT_SCENE_SCALE

private fun sanitizeUnitFraction(value: Float, default: Float): Float =
    if (value.isFinite()) value.coerceIn(0f, 1f) else default

internal fun migratedOpponentOpacity(
    hasStoredPercent: Boolean,
    storedPercent: Int,
    hasLegacySetting: Boolean,
    legacyVisible: Boolean,
): Int = when {
    hasStoredPercent -> storedPercent.coerceIn(0, 100)
    hasLegacySetting -> if (legacyVisible) 100 else 0
    else -> 100
}

/** Directory contract root for user sounds (docs/assets.md). */
fun sfxDir(context: Context): File = File(UserDataStorage.directory(context), "sfx")

/**
 * Hit sound choices in `files/sfx/hit/`: every entry — family directory or single audio
 * file — shows by name without extension (docs/assets.md). Sorted, case-insensitive.
 */
fun scanHitSounds(context: Context): List<String> {
    val root = File(sfxDir(context), "hit")
    if (!root.isDirectory) return emptyList()
    return root.listFiles()
        ?.filter { entry ->
            when {
                entry.isDirectory -> entry.listFiles()?.any {
                    it.extension.lowercase() in AUDIO_EXTS
                } == true
                else -> entry.extension.lowercase() in AUDIO_EXTS
            }
        }
        ?.map { it.nameWithoutExtension }
        ?.distinct()
        ?.sortedWith(String.CASE_INSENSITIVE_ORDER)
        ?: emptyList()
}

/**
 * Stage-animation style indices actually present in `files/skin/anim/`:
 * `<prefix>_00.anim.json` .. `<prefix>_<count-1>.anim.json` (docs/assets.md). The
 * background/frame pickers offer only these, plus the plain default, exactly like
 * [scanHitSounds] offers only the hit families on the device.
 */
fun scanAnimStyles(context: Context, prefix: String, count: Int): List<Int> {
    val dir = File(skinDir(context), "anim")
    return (0 until count).filter { index ->
        File(dir, "%s_%02d.anim.json".format(prefix, index)).isFile
    }
}

private fun skinAudio(context: Context) = SkinAudio(SkinStudio.active(context).optJSONObject("audio")) {
    SkinStudio.asset(context, it)
}

/**
 * Install on the song IO dispatcher before play.
 *
 * The in-mix bank (native mixer, low-latency AAudio) is the primary hit-sound path; SoundPool is
 * only the fallback for devices whose output route is deep-buffer. A SoundPool load failure
 * therefore never retries or replaces the primary bank and never blocks playback start.
 */
internal fun installHitSfx(context: Context, hitSound: String, voices: Boolean): HitSfxInstallResult {
    val defaultDir = File(UserDataStorage.directory(context), "hit_sfx").apply { mkdirs() }
    val defaults = mutableMapOf<String, File>()
    for (key in REQUIRED_HIT_SFX + "countdown") {
        if (key == "countdown" && !voices) continue
        runCatching {
            val out = File(defaultDir, "$key.wav")
            val bytes = context.assets.open("sfx/game/$key.wav").use { it.readBytes() }
            if (!out.isFile || out.length() != bytes.size.toLong()) out.writeBytes(bytes)
            defaults[key] = out
        }.onFailure { Log.w(TAG, "hit sfx missing: sfx/game/$key.wav", it) }
    }
    val slots = skinAudio(context).game(sfxDir(context), hitSound, voices, defaults)
    RbPlayer.nativeSetHitSfxPlayer(HitSfxPlayer)
    val reply = RbPlayer.nativeInstallHitSfx(slots.nativeCandidates())
        ?: error("native hit sfx reply unavailable")
    val result = JSONObject(reply)
    check(result.optBoolean("ok")) { result.optString("error") }
    val chosen = result.getJSONObject("paths")
    val mixerReady = chosen.keys().asSequence().toSet()
    val keys = slots.keys.filter { it !in MIXER_ONLY && chosen.has(it) }
    val loaded = HitSfxPlayer.loadSounds(keys.associateWith { chosen.getString(it) })
    val fallbackMissing = REQUIRED_HIT_SFX - loaded.ready
    if (fallbackMissing.isNotEmpty()) {
        // 备用音库缺失只影响深缓冲路由的时延，不阻断内混（主通路）启动。
        Log.w(TAG, "hit sfx SoundPool fallback missing: ${fallbackMissing.sorted()}")
    }
    result.remove("paths") // The play screen logs the summary, not private file paths.
    return HitSfxInstallResult(result.toString(), mixerReady + loaded.ready)
}

internal data class HitSfxInstallResult(
    val reply: String,
    /** Keys playable from the primary in-mix bank or the SoundPool fallback (in-mix wins). */
    val soundPoolReady: Set<String>,
)

/** Maps the hit/correct enabled flags to native percent gains; zero mutes a layer. */
fun applyHitSfxConfig(settings: PlayerSettings) {
    val hit = if (settings.hitSfxEnabled) settings.hitSfxVolume else 0
    val correct = if (settings.correctSfxEnabled) settings.correctSfxVolume else 0
    RbPlayer.nativeSetHitSfxConfig(
        hit.coerceIn(PlayerSettings.SFX_VOLUME_MIN, PlayerSettings.SFX_VOLUME_MAX),
        correct.coerceIn(PlayerSettings.SFX_VOLUME_MIN, PlayerSettings.SFX_VOLUME_MAX),
    )
    RbPlayer.nativeSetRivalSfx(settings.rivalSfxEnabled)
}

/** Best-result records per (song id, difficulty), persisted as JSON-ish flat keys. */
object Records {
    @Volatile
    internal var revision = 0
        private set

    /** Unified tag naming the Reflesia generation (the skill bucket's "current"). */
    private const val CURRENT_GENERATION_TAG = "悠久のリフレシア"

    private fun prefs(context: Context): SharedPreferences =
        context.getSharedPreferences("records", Context.MODE_PRIVATE)

    private fun key(songId: String, diff: String) = "$songId:$diff"

    fun bestScore(context: Context, songId: String, diff: String): Int? =
        prefs(context).let { prefs ->
            val key = key(songId, diff)
            if (prefs.contains(key)) prefs.getInt(key, 0) else null
        }

    fun bestRate(context: Context, songId: String, diff: String): Int? =
        prefs(context).getInt("${key(songId, diff)}:rate", -1).takeIf { it in 0..10_000 }

    fun bestCombo(context: Context, songId: String, diff: String): Int? {
        val comboKey = "${key(songId, diff)}:combo"
        val recordPrefs = prefs(context)
        return if (recordPrefs.contains(comboKey)) recordPrefs.getInt(comboKey, 0) else null
    }

    /** Drops every record of [songId] at all difficulties: best score/rate/combo and the
     *  matching skill-points entries. Ids are fixed four characters, so the `"<id>:"`
     *  prefix cannot match another song. */
    @Synchronized
    fun clearSong(context: Context, songId: String) {
        val recordPrefs = prefs(context)
        val recordKeys = recordPrefs.all.keys.filter { it.startsWith("$songId:") }
        if (recordKeys.isNotEmpty()) {
            recordPrefs.edit().apply { recordKeys.forEach { remove(it) } }.apply()
            revision++
        }
        val skillPrefs = context.getSharedPreferences("skill_points", Context.MODE_PRIVATE)
        val skillKeys = skillPrefs.all.keys.filter {
            it.startsWith("current:$songId:") || it.startsWith("legacy:$songId:")
        }
        if (skillKeys.isNotEmpty()) {
            skillPrefs.edit().apply { skillKeys.forEach { remove(it) } }.apply()
        }
    }

    private fun total(values: Map<String, Int>): Int {
        val (new, old) = values.entries.partition { it.key.startsWith("current:") }
        return new.map { it.value }.sortedDescending().take(20).sum() +
            old.map { it.value }.sortedDescending().take(30).sum()
    }

    fun skillTotal(context: Context): Int = total(context.getSharedPreferences("skill_points", Context.MODE_PRIVATE)
        .all.mapNotNull { (key, value) -> (value as? Int)?.let { key to it } }.toMap())

    internal data class Skill(val chart: Int?, val total: Int, val chartUp: Boolean, val totalUp: Boolean)

    /** retains twenty Reflesia and thirty legacy chart results. AutoPlay is machine
     *  play: neither the combo nor the skill records are persisted, and the flags stay false. */
    @Synchronized
    internal fun skill(context: Context, song: SongEntry, diff: String, state: HudState): Skill {
        val skillPrefs = context.getSharedPreferences("skill_points", Context.MODE_PRIVATE)
        // Reflesia-era bucket: the numeric generation when the package carries it,
        // else the unified generation tag (new-format packages dropped the number).
        val current = song.version == 6 || CURRENT_GENERATION_TAG in song.tags
        val key = "${if (current) "current" else "legacy"}:${key(song.id, diff)}"
        val recordPrefs = prefs(context)
        val comboKey = "${key(song.id, diff)}:combo"
        val combo = maxOf(state.maxCombo, recordPrefs.getInt(comboKey, 0))
        if (!state.unranked) recordPrefs.edit().putInt(comboKey, combo).apply()
        val before = skillPrefs.all.mapNotNull { (k, v) -> (v as? Int)?.let { k to it } }.toMap()
        val previous = total(before)
        val coefficient = song.skillCoefficients[diff]?.takeIf { it in 1..65535 }
        val targets = state.collection?.total?.let { it.getOrNull(state.resultSide) ?: it.sum() }
        if (coefficient == null || targets == null) return Skill(null, previous, false, false)
        val value = RbPlayer.nativeSkillTenths(coefficient, maxOf(state.score, bestScore(context, song.id, diff) ?: 0),
            combo, state.judgementUnits, targets, state.reflecLimit)
        val prior = before[key] ?: 0
        val best = maxOf(prior, value)
        val sum = total(before + (key to best))
        if (best > prior && !state.unranked) skillPrefs.edit().putInt(key, best).apply()
        val chartUp = best > prior && !state.unranked
        val totalUp = sum > previous && !state.unranked
        return Skill(best, sum, chartUp, totalUp)
    }

    /** Judgement area percent of the run that set the best score, or null for a record taken
     *  at the arcade area (100) or before areas were recorded. */
    fun bestJudgeArea(context: Context, songId: String, diff: String): Int? {
        val judgeKey = "${key(songId, diff)}:judge"
        val prefs = prefs(context)
        return if (prefs.contains(judgeKey)) prefs.getInt(judgeKey, 100) else null
    }

    /** Wire ids of the mods used by the best-score run, comma-joined; empty when unmodded. */
    fun bestMods(context: Context, songId: String, diff: String): List<String> =
        bestModsFrom(prefs(context), songId, diff)

    internal fun bestModsFrom(prefs: SharedPreferences, songId: String, diff: String): List<String> =
        parseStoredMods(prefs.getString("${key(songId, diff)}:mods", null))

    /** Full mod config (including rate parameters) for the best-score run, if stored. */
    fun bestModConfig(context: Context, songId: String, diff: String): ModConfig =
        bestModConfigFrom(prefs(context), songId, diff)

    internal fun bestModConfigFrom(prefs: SharedPreferences, songId: String, diff: String): ModConfig {
        val stored = prefs.getString("${key(songId, diff)}:mods_json", null)
        if (!stored.isNullOrBlank()) {
            val config = ModConfig.fromJson(stored)
            if (config.anyEnabled) return config
        }
        val ids = bestModsFrom(prefs, songId, diff).mapNotNull(ModId::fromWireId).toSet()
        return ModConfig(enabled = ids)
    }

    /** updates the two records independently. Only the score gain
 * drives NEW RECORD. Old score-only records acquire a rate on replay.
     *  The custom-area mark and mod list follow the best score: they are rewritten only when
     *  this run sets it, cleared when the new best was unmodded or played at the arcade area. */
    @Synchronized
    fun submit(
        context: Context,
        songId: String,
        diff: String,
        score: Int,
        rate: Int,
        judgeAreaPercent: Int = 100,
        mods: List<String> = emptyList(),
        modsJson: String? = null,
    ): Boolean {
        val key = key(songId, diff)
        val prefs = prefs(context)
        val oldScore = prefs.getInt(key, -1)
        val oldRate = prefs.getInt("$key:rate", -1)
        if (score > oldScore || rate > oldRate) {
            val edit = prefs.edit()
                .putInt(key, maxOf(score, oldScore))
                .putInt("$key:rate", maxOf(rate, oldRate))
            if (score > oldScore) {
                val judgeKey = "$key:judge"
                if (judgeAreaPercent == 100) edit.remove(judgeKey)
                else edit.putInt(judgeKey, judgeAreaPercent)
                val modsKey = "$key:mods"
                val modsJsonKey = "$key:mods_json"
                val storedMods = storedModsValue(mods)
                if (storedMods == null) {
                    edit.remove(modsKey)
                    edit.remove(modsJsonKey)
                } else {
                    edit.putString(modsKey, storedMods)
                    val storedJson = modsJson?.takeIf { it.isNotBlank() }
                    if (storedJson == null) edit.remove(modsJsonKey)
                    else edit.putString(modsJsonKey, storedJson)
                }
            }
            edit.apply()
            revision++
        }
        return score > maxOf(0, oldScore)
    }

    internal fun parseStoredMods(raw: String?): List<String> =
        raw.orEmpty().split(',').map { it.trim() }.filter { it.isNotBlank() }

    internal fun storedModsValue(mods: List<String>): String? =
        mods.map { it.trim() }.filter { it.isNotBlank() }.takeIf { it.isNotEmpty() }?.joinToString(",")
}

/**
 * UI sound effects: Kenney CC0 OGGs bundled in `assets/sfx/ui/`. SoundPool decodes them once;
 * playback is fire-and-forget for sub-100ms UI feedback. Missing assets stay silent.
 */
class SfxPlayer(context: Context, private val enabled: () -> Boolean) {
    private data class Voice(val id: CompletableFuture<Int>, val gain: Float)
    private val slots = HashMap<String, List<Voice>>()

    init {
        val skin = skinAudio(context)
        val unpackDir = File(context.cacheDir, "sfx").apply { mkdirs() }
        val overrideDir = File(sfxDir(context), "ui")
        for ((key, file) in SFX_FILES) {
            val candidates = buildList {
                skin.ui(key)?.let { add(it) }
                audioFile(overrideDir, key)?.let { add(AudioCandidate(it)) }
                runCatching {
                    val out = File(unpackDir, file.substringAfterLast('/'))
                    if (!out.isFile || out.length() == 0L) {
                        context.assets.open(file).use { input ->
                            out.outputStream().use { output -> input.copyTo(output) }
                        }
                    }
                    add(AudioCandidate(out))
                }.onFailure { Log.w(TAG, "sfx missing: $file", it) }
            }
            slots[key] = candidates.map { Voice(SharedSoundPool.load(it.file.absolutePath), it.gain) }
        }
    }

    fun play(key: String) {
        if (!enabled()) return
        for (voice in slots[key].orEmpty()) {
            if (voice.gain == 0f) return
            if (!voice.id.isDone) continue
            val id = runCatching { voice.id.get() }.getOrNull() ?: continue
            if (!SharedSoundPool.isReady(id)) continue
            SharedSoundPool.play(id, voice.gain.coerceAtMost(1f), 1)
            return
        }
    }

    companion object {
        // Logical key → asset path; chosen per assets/sfx/ui/MANIFEST.json `used_in` mapping.
        private val SFX_FILES = mapOf(
            "select" to "sfx/ui/select_select_001.ogg",
            "cycle" to "sfx/ui/switch_switch_001.ogg",
            "confirm" to "sfx/ui/confirm_confirmation_001.ogg",
            "back" to "sfx/ui/back_back_001.ogg",
            "error" to "sfx/ui/error_error_001.ogg",
            "open" to "sfx/ui/open_open_001.ogg",
            "close" to "sfx/ui/close_close_001.ogg",
            // Synthesized game-time cues (assets/sfx/game/, synth.py); WAVs unpack fine.
            "decide" to "sfx/game/decide.wav",
            "result_in" to "sfx/game/result_in.wav",
        )
    }
}

/**
 * SoundPool fallback bank for one-shot hit sounds.
 *
 * Low-latency in-mix playback through the native AAudio mixer is the primary path (it also
 * handles gains above 1). The native session only queues taps here when the measured output
 * route is deep-buffer or the device denied low latency; it calls [playHit] (JNI upcall) from
 * its hit-sound thread and falls back to the mixer bank when this returns false (not loaded
 * yet, or muted by gain). Keyed long-note loops stay in the mixer: their attack (`long_on`) is
 * a one-shot here, the loop tail's start latency is inaudible.
 */
object HitSfxPlayer {
    @Volatile
    private var ids: Map<String, Int> = emptyMap()
    private val installLock = Any()
    private val firstHitLogged = java.util.concurrent.atomic.AtomicBoolean(false)
    private const val INSTALL_TIMEOUT_MS = SharedSoundPool.LOAD_TIMEOUT_MS + 800L

    /** Load exactly the samples chosen by the mixer, sharing unchanged files across runs. */
    internal fun loadSounds(paths: Map<String, String>): SoundPoolLoadResult {
        synchronized(installLock) {
            val nextIds = HashMap<String, Int>(paths.size)
            val deadlineNanos = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(INSTALL_TIMEOUT_MS)
            for ((key, path) in paths) {
                awaitSample(path, deadlineNanos)?.let { nextIds[key] = it }
            }
            ids = nextIds
            // Warm up the output track before the first judged hit.
            nextIds.values.forEach { SharedSoundPool.play(it, 0f, 1) }
            return SoundPoolLoadResult(nextIds.keys.toSet(), paths.keys - nextIds.keys)
        }
    }

    private fun awaitSample(path: String, deadlineNanos: Long): Int? {
        val remainingMs = TimeUnit.NANOSECONDS.toMillis(deadlineNanos - System.nanoTime())
        if (remainingMs <= 0L) return null
        val id = runCatching {
            SharedSoundPool.load(path).get(remainingMs, TimeUnit.MILLISECONDS)
        }.getOrNull() ?: return null
        return id.takeIf { SharedSoundPool.isReady(it) }
    }

    /** JNI entry from the Rust hit-sound thread. Returns true when the tap sounded. */
    fun playHit(key: String, gain: Float): Boolean {
        // SoundPool 的音量上限是 1，高增益由内混通路应用；这里只钳制备路音量。
        val g = gain.coerceIn(0f, 1f)
        if (g <= 0f) return false
        val id = ids[key] ?: return false
        if (firstHitLogged.compareAndSet(false, true)) {
            Log.i(TAG, "first SoundPool hit: key=$key gain=$g id=$id")
        }
        val priority = if (key == "rival") 0 else 1
        return SharedSoundPool.play(id, g, priority) != 0
    }
}

internal data class SoundPoolLoadResult(
    val ready: Set<String>,
    val failed: Set<String>,
)

/**
 * Plays one hit-sound sample as a picker preview (user request: tapping an option must sound
 * it immediately). Resolution mirrors `installHitSfx`: the family's `just` variant wins, the
 * bundled synthesized tap is the fallback for the empty/default option. SoundPool load is
 * asynchronous, so a first tap can be silent on a cold cache — acceptable for a preview.
 */
object HitSoundPreview {
    private val cache = HashMap<String, CompletableFuture<Int>>()

    fun play(context: Context, hitSound: String) {
        val appContext = context.applicationContext
        val cacheKey = hitSound.ifEmpty { "\$default" }
        var created: CompletableFuture<Int>? = null
        val future = synchronized(cache) {
            cache[cacheKey] ?: run {
                val file = if (hitSound.isEmpty()) {
                    val out = File(UserDataStorage.directory(appContext), "hit_sfx/hit_just.wav")
                    if (!out.isFile) {
                        runCatching {
                            out.parentFile?.mkdirs()
                            appContext.assets.open("sfx/game/hit_just.wav").use { input ->
                                out.outputStream().use { input.copyTo(it) }
                            }
                        }.onFailure { Log.w(TAG, "preview unpack failed", it) }
                    }
                    out
                } else {
                    hitVariant(File(sfxDir(appContext), "hit"), hitSound, "just")
                } ?: return
                SharedSoundPool.load(file.absolutePath).also {
                    cache[cacheKey] = it
                    created = it
                }
            }
        }
        if (future.isDone) {
            val id = runCatching { future.get() }.getOrNull() ?: return
            SharedSoundPool.play(id, 1f, 1)
        } else if (created != null) {
            future.thenAccept { id -> SharedSoundPool.play(id, 1f, 1) }
        }
    }
}

