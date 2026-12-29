package io.recollectbeat.player

import android.content.Context
import android.content.SharedPreferences
import android.content.pm.ActivityInfo
import android.util.Log
import androidx.annotation.StringRes
import java.io.File
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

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

enum class PlayHudLayout(val savedValue: String, @get:StringRes val labelRes: Int) {
    CleanWings("clean_wings", R.string.settings_hud_layout_clean_wings),
    Classic("classic", R.string.settings_hud_layout_classic);

    companion object {
        fun fromSaved(value: String?): PlayHudLayout =
            entries.firstOrNull { it.savedValue == value } ?: CleanWings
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
    /** The 17 play mods (includes autoplay; kept in sync with [autoplay]). */
    val mods: ModConfig = ModConfig(),
    val dualPlay: Boolean = false,
    /** Opponent note-field opacity in single play; dual play always shows both halves. */
    val opponentOpacityPercent: Int = 100,
    /** Deterministic CPU rival performance level, 1 (weakest) through 10 (perfect). */
    val opponentLevel: Int = 6,
    /** Mutes only CPU rival hit sounds; local hit sounds remain controlled by hitSfxEnabled. */
    val rivalSfxEnabled: Boolean = true,
    /** Removes the local Just Reflec charge cost and marks the run as practice-only. */
    val infiniteJustReflec: Boolean = false,
    /** Let the CPU rival launch chart-authored Just Reflec targets after a JUST. */
    val opponentJustReflec: Boolean = true,
    val verticalFall: Boolean = false,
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
    /** Gameplay HUD layout; [PlayHudLayout.CleanWings] hides the side field HUD. */
    val playHudLayout: PlayHudLayout = PlayHudLayout.CleanWings,
    /** Tilted-track presentation; only takes effect on landscape single-play surfaces. */
    val tiltTrack: Boolean = true,
    val trackTiltDeg: Int = DEFAULT_TRACK_TILT_DEG,
    val laneCoverPercent: Int = DEFAULT_LANE_COVER_PERCENT,
    val sceneScale: Float = DEFAULT_SCENE_SCALE,
) {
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
            val mods = ModConfig.fromJson(prefs.getString("mods_json", null), legacyAutoplay = legacyAutoplay)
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
            infiniteJustReflec = prefs.getBoolean("infinite_just_reflec", false),
            opponentJustReflec = prefs.getBoolean("opponent_just_reflec", true),
            verticalFall = prefs.getBoolean("vertical_fall", false),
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
            playHudLayout = PlayHudLayout.fromSaved(
                prefs.getString("play_hud_layout", PlayHudLayout.CleanWings.savedValue),
            ),
            tiltTrack = prefs.getBoolean("tilt_track", true),
            trackTiltDeg = prefs.getInt("track_tilt_deg", DEFAULT_TRACK_TILT_DEG)
                .coerceIn(TRACK_TILT_MIN, TRACK_TILT_MAX),
            laneCoverPercent = prefs.getInt("lane_cover_percent", DEFAULT_LANE_COVER_PERCENT)
                .coerceIn(LANE_COVER_MIN, LANE_COVER_MAX),
            sceneScale = sanitizeSceneScale(prefs.getFloat("scene_scale", DEFAULT_SCENE_SCALE)),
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
            .putString("play_hud_layout", playHudLayout.savedValue)
            .putBoolean("tilt_track", tiltTrack)
            .putInt("track_tilt_deg", trackTiltDeg.coerceIn(TRACK_TILT_MIN, TRACK_TILT_MAX))
            .putInt("lane_cover_percent", laneCoverPercent.coerceIn(LANE_COVER_MIN, LANE_COVER_MAX))
            .putFloat("scene_scale", sanitizeSceneScale(sceneScale))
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

private val HIT_SFX_KEYS = listOf("hit_just", "hit_great", "hit_good", "hit_correct")
private val AUDIO_EXTS = setOf("ogg", "wav", "mp3", "flac", "m4a", "aac")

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

/** Resolves the grade variant inside a family entry: exact stem first, `just` fallback,
 *  the family's single file last. A lone file entry answers every grade itself. */
private fun hitVariant(root: File, name: String, grade: String): File? {
    val dir = File(root, name)
    if (dir.isDirectory) {
        // Grade variants fall back to `just`; long-note slots never do — a missing long_loop
        // must stay silent instead of firing the tap sound in a loop.
        val stems = if (grade.startsWith("long_")) listOf(grade) else listOf(grade, "just")
        for (stem in stems) {
            for (ext in AUDIO_EXTS) {
                val candidate = File(dir, "$stem.$ext")
                if (candidate.isFile) return candidate
            }
        }
        if (grade.startsWith("long_")) return null
        return dir.listFiles()?.firstOrNull { it.extension.lowercase() in AUDIO_EXTS }
    }
    for (ext in AUDIO_EXTS) {
        val candidate = File(root, "$name.$ext")
        if (candidate.isFile) return candidate
    }
    return null
}

/**
 * Installs judgement sounds in the native mixer: the selected family from `files/sfx/hit/`
 * when set and present, otherwise the bundled synthesized WAVs. `hit_correct` always comes
 * from the synth bank (the arcade families have no such layer, docs/assets.md). A family also
 * brings its `rival` voice for the opponent half. Native decoding happens on the calling
 * thread, so call this from an IO dispatcher.
 */
internal fun installHitSfx(context: Context, hitSound: String = ""): HitSfxInstallResult {
    val keys = ArrayList<String>()
    val paths = ArrayList<String>()
    val fallbackPaths = HashMap<String, String>()
    val defaultDir = File(UserDataStorage.directory(context), "hit_sfx").apply { mkdirs() }

    fun unpackDefault(key: String): String? {
        val out = File(defaultDir, "$key.wav")
        return runCatching {
            val bytes = context.assets.open("sfx/game/$key.wav").use { it.readBytes() }
            if (!out.isFile || out.length() != bytes.size.toLong()) {
                out.outputStream().use { it.write(bytes) }
            }
            fallbackPaths[key] = out.absolutePath
            out.absolutePath
        }.onFailure { Log.w(TAG, "hit sfx missing: sfx/game/$key.wav", it) }.getOrNull()
    }

    for (key in listOf("hit_just", "hit_great", "hit_good", "hit_correct")) {
        unpackDefault(key)
    }
    val hitRoot = File(sfxDir(context), "hit")
    val family = hitSound.takeIf { it.isNotEmpty() }?.takeIf { hitVariant(hitRoot, it, "just") != null }
    if (family != null) {
        for ((key, grade) in listOf("hit_just" to "just", "hit_great" to "great", "hit_good" to "good")) {
            hitVariant(hitRoot, family, grade)?.let {
                keys += key
                paths += it.absolutePath
            }
        }
        // Long-note voices: the original ships them globally (one longon/loop/end set, not per
        // family); the export mirrors that by storing them only under default1/. Families use
        // their own copies when present and fall back to default1's — missing slots stay absent
        // and the mixer simply skips them.
        for (grade in listOf("long_on", "long_loop", "long_end")) {
            val variant = hitVariant(hitRoot, family, grade)
                ?: hitVariant(hitRoot, "default1", grade)
            variant?.let {
                keys += grade
                paths += it.absolutePath
            }
        }
        // The rival half's own voice; without one the session falls back to the graded tap.
        hitVariant(hitRoot, family, "rival")?.let {
            keys += "rival"
            paths += it.absolutePath
        }
    }
    if (keys.size < 3) {
        keys.clear()
        paths.clear()
        for (key in listOf("hit_just", "hit_great", "hit_good")) {
            fallbackPaths[key]?.let {
                keys += key
                paths += it
            }
        }
    }
    // hit_correct is always the synthesized accent.
    fallbackPaths["hit_correct"]?.let {
        keys += "hit_correct"
        paths += it
    }
    if (keys.isEmpty()) {
        return HitSfxInstallResult(
            reply = """{"ok":false,"error":"no hit sfx assets"}""",
            soundPoolReady = emptySet(),
        )
    }
    // One-shot hit sounds play through SoundPool (see HitSfxPlayer); the native bank
    // still receives the same files for the long-note loops. If a custom family slot fails
    // to decode, substitute the bundled synth sample for that key before native install so
    // both the SoundPool path and the mixer fallback stay usable.
    val loaded = HitSfxPlayer.loadSounds(
        keys.toTypedArray(),
        paths.toTypedArray(),
        fallbackPaths,
    )
    loaded.failed.forEach { key ->
        val index = keys.indexOf(key)
        fallbackPaths[key]?.let { fallback ->
            if (index >= 0) paths[index] = fallback
        }
    }
    Log.i(
        TAG,
        "SoundPool hit sfx ready ${loaded.ready.size}/${keys.size}, failed=${loaded.failed}",
    )
    RbPlayer.nativeSetHitSfxPlayer(HitSfxPlayer)
    return HitSfxInstallResult(
        reply = RbPlayer.nativeInstallHitSfx(keys.toTypedArray(), paths.toTypedArray())
            ?: """{"ok":false,"error":"native hit sfx reply unavailable"}""",
        soundPoolReady = loaded.ready,
    )
}

/** One-shot slots the start gate waits for; they must be live in SoundPool, not the mixer. */
internal val REQUIRED_HIT_SFX = setOf("hit_just", "hit_great", "hit_good", "hit_correct")

internal data class HitSfxInstallResult(
    val reply: String,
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

    /** updates the two records independently. Only the score gain
 * drives NEW RECORD. Old score-only records acquire a rate on replay.
     *  The custom-area mark follows the best score: it is rewritten only when this run sets
     *  it, and cleared when the new best was played at the arcade area. */
    @Synchronized
    fun submit(
        context: Context,
        songId: String,
        diff: String,
        score: Int,
        rate: Int,
        judgeAreaPercent: Int = 100,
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
            }
            edit.apply()
        }
        return score > maxOf(0, oldScore)
    }
}

/**
 * UI sound effects: Kenney CC0 OGGs bundled in `assets/sfx/ui/`. SoundPool decodes them once;
 * playback is fire-and-forget for sub-100ms UI feedback. Missing assets stay silent.
 */
class SfxPlayer(context: Context, private val enabled: () -> Boolean) {
    private val ids = HashMap<String, CompletableFuture<Int>>()

    init {
        // aapt compresses .ogg assets, so openFd cannot hand out a raw descriptor; unpack each
        // sound to the cache once (content-hash not needed: assets only change with the APK).
        val unpackDir = java.io.File(context.cacheDir, "sfx").apply { mkdirs() }
        // User overrides in the external data root sfx/ui/<key>.<ext> win over the bundled sound
        // (docs/assets.md); any symphonia-free container SoundPool can decode works.
        val overrideDir = java.io.File(UserDataStorage.directory(context), "sfx/ui")
        val overrideExts = listOf("ogg", "wav", "mp3", "m4a", "aac", "flac")
        for ((key, file) in SFX_FILES) {
            runCatching {
                val override = overrideExts
                    .map { java.io.File(overrideDir, "$key.$it") }
                    .firstOrNull { it.isFile && it.length() > 0 }
                val path = if (override != null) {
                    override.absolutePath
                } else {
                    val out = java.io.File(unpackDir, file.substringAfterLast('/'))
                    if (!out.isFile || out.length() == 0L) {
                        context.assets.open(file).use { input ->
                            out.outputStream().use { output -> input.copyTo(output) }
                        }
                    }
                    out.absolutePath
                }
                ids[key] = SharedSoundPool.load(path)
            }.onFailure { Log.w(TAG, "sfx missing: $file") }
        }
    }

    fun play(key: String) {
        if (!enabled()) return
        val result = ids[key] ?: return
        if (!result.isDone) return
        val id = runCatching { result.get() }.getOrNull() ?: return
        SharedSoundPool.play(id, 1f, 1)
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
            "countdown" to "sfx/game/countdown.wav",
            "result_in" to "sfx/game/result_in.wav",
        )
    }
}

/**
 * One-shot hit sounds through SoundPool, the low-latency short-sound path.
 *
 * Mixer voices are queued at the song stream's write head and wait out its whole output
 * buffer — on devices stuck on AAudio's legacy path that queue alone is a tenth of a
 * second or more, which reads as the tap sound lagging the finger. SoundPool streams are
 * tuned for exactly these sub-second samples, so the judgement sound lands with the tap.
 * The native session queues taps to its hit-sound thread, which calls [playHit] (JNI upcall) and falls back
 * to the mixer bank when this returns false (not loaded yet, or muted by gain). Keyed
 * long-note loops stay in the mixer: their attack (`long_on`) is a one-shot here, the
 * loop tail's start latency is inaudible.
 */
object HitSfxPlayer {
    @Volatile
    private var ids: Map<String, Int> = emptyMap()
    private val installLock = Any()
    private val firstHitLogged = java.util.concurrent.atomic.AtomicBoolean(false)
    private const val INSTALL_TIMEOUT_MS = SharedSoundPool.LOAD_TIMEOUT_MS + 800L

    /**
     * Decodes (or replaces) the given slots; SoundPool loads asynchronously, so call this
     * while the song is still loading. Keys whose primary file fails to load are retried
     * with `fallbacks` when one is supplied. Only fully loaded IDs enter the playable map.
     * A ready sample whose file path, size and modification time are unchanged is reused
     * from the shared pool instead of being decoded again.
     */
    internal fun loadSounds(
        keys: Array<String>,
        paths: Array<String>,
        fallbacks: Map<String, String> = emptyMap(),
    ): SoundPoolLoadResult {
        require(keys.size == paths.size) { "hit sound keys and paths differ in length" }
        synchronized(installLock) {
            val nextIds = HashMap<String, Int>(keys.size)
            val deadlineNanos = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(INSTALL_TIMEOUT_MS)
            keys.indices.forEach { index ->
                val key = keys[index]
                val loaded = awaitSample(paths[index], deadlineNanos)
                    ?: fallbacks[key]?.let { awaitSample(it, deadlineNanos) }
                if (loaded != null) nextIds[key] = loaded
            }

            ids = nextIds
            // SoundPool starts its output track on the first play; a silent warm-up shot keeps
            // that setup cost away from the first judged hit.
            nextIds.values.forEach { SharedSoundPool.play(it, 0f, 1) }
            return SoundPoolLoadResult(
                ready = nextIds.keys.toSet(),
                failed = keys.filter { it !in nextIds }.toSet(),
            )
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

