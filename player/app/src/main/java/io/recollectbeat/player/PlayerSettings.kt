package io.recollectbeat.player

import android.content.Context
import android.content.SharedPreferences
import android.media.AudioAttributes
import android.media.SoundPool
import android.util.Log
import java.io.File

private const val TAG = "RecollectBeat"

/** The existing player_side preference stores a colour choice (1 red, 0 blue, 3 random).
 *  Keep those values stable across upgrades. Resolve to the arcade chart half at song load. */
enum class PlayColor(val savedValue: Int, val label: String) {
    Red(1, "红侧"),
    Blue(0, "蓝侧"),
    Random(3, "随机");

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
enum class GaugeRule(val savedValue: Int, val label: String, val nativeName: String) {
    Standard(0, "CLEAR GAUGE", "standard"),
    Hard(1, "HARD / HP", "hard");

    companion object {
        fun fromSaved(value: Int): GaugeRule = entries.firstOrNull { it.savedValue == value } ?: Standard
    }
}

/**
 * Player-facing settings, persisted in SharedPreferences. `hiSpeed` is the arcade HI-SPEED
 * multiplier validated by the core (1.0..=3.0, 0.1 steps). Audio offset and the hit/correct sound levels are applied
 * by the play screen; note size and multi-FX style are renderer-only. `lowLatencyAudio` is
 * persisted for a future audio-layer change and is not consumed by Rust yet.
 */
data class PlayerSettings(
    val hiSpeed: Float = 1.5f,
    /** 量表规则；默认标准 CLEAR GAUGE（与难度无关）。 */
    val gaugeRule: GaugeRule = GaugeRule.Standard,
    val audioOffsetMs: Int = 0,
    val playColor: PlayColor = PlayColor.Red,
    val uiSounds: Boolean = true,
    val noteSizeSteps: Int = 0,
    val justCollection: Boolean = false,
    val multiFxClassic: Boolean = false,
    val alternateLowerHits: Boolean = false,
    val alternateUpperHits: Boolean = false,
    val backgroundStyle: Int = 0,
    val frameStyle: Int = 0,
    val hitSfxEnabled: Boolean = true,
    val hitSfxVolume: Int = 70,
    val correctSfxEnabled: Boolean = true,
    val correctSfxVolume: Int = 70,
    val lowLatencyAudio: Boolean = false,
    val laneGuide: Boolean = true,
    /** Procedural playfield decor (lane dividers, outer border, hit-zone tint, entry lines);
     *  a project-side drawing, so it can be hidden. The base panel is the background itself,
     *  not decor, and stays.
     */
    val playfieldDecor: Boolean = true,
    /** Bigbang HUD shake (the arcade's "bigbang object effect: screen shake" option): the
     *  HUD swings when the local player hits a bigbang (slide) object. Renderer-only. */
    val bigbangShake: Boolean = true,
    /** AutoPlay: the engine judges both halves perfectly. The result screen still plays, but
     *  neither the score record nor the Just Collection progress is persisted. */
    val autoplay: Boolean = false,
    val dualPlay: Boolean = false,
    /** Opponent-half presentation in single play. The arcade keeps the upper CPU half, but its
     *  alignment is unverified against real hardware footage (2026-12: no capture exists yet),
     *  so the default hides it; dual play always shows both halves regardless. */
    val showOpponent: Boolean = false,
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
) {
    /** Renderer scale for [noteSizeSteps]; viewer rule: scale = 1 + steps * 0.1. */
    val noteScale: Float
        get() = 1f + noteSizeSteps * NOTE_SIZE_STEP

    companion object {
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
        const val NOTE_SIZE_MIN = -3
        const val NOTE_SIZE_MAX = 1
        const val NOTE_SIZE_STEP = 0.1f
        const val SFX_VOLUME_MIN = 0
        const val SFX_VOLUME_MAX = 100

        fun load(context: Context): PlayerSettings {
            val prefs = prefs(context)
            return PlayerSettings(
                hiSpeed = prefs.getFloat("hi_speed", 1.5f).coerceIn(HI_SPEED_MIN, HI_SPEED_MAX),
                gaugeRule = GaugeRule.fromSaved(prefs.getInt("gauge_rule", 0)),
                audioOffsetMs = prefs.getInt("audio_offset_ms", 0),
                playColor = PlayColor.fromSaved(prefs.getInt("player_side", PlayColor.Red.savedValue)),
                uiSounds = prefs.getBoolean("ui_sounds", true),
                noteSizeSteps = prefs.getInt("note_size_steps", 0)
                    .coerceIn(NOTE_SIZE_MIN, NOTE_SIZE_MAX),
                justCollection = prefs.getBoolean("just_collection", false),
                multiFxClassic = prefs.getBoolean("multi_fx_classic", false),
                alternateLowerHits = prefs.getBoolean("alternate_lower_hits", false),
                alternateUpperHits = prefs.getBoolean("alternate_upper_hits", false),
                backgroundStyle = prefs.getInt("background_style", 0).takeIf { it in 0..2 } ?: 0,
                frameStyle = prefs.getInt("frame_style", 0).takeIf { it in 0..5 } ?: 0,
                hitSfxEnabled = prefs.getBoolean("hit_sfx_enabled", true),
                hitSfxVolume = prefs.getInt("hit_sfx_volume", 70)
                    .coerceIn(SFX_VOLUME_MIN, SFX_VOLUME_MAX),
                correctSfxEnabled = prefs.getBoolean("correct_sfx_enabled", true),
                correctSfxVolume = prefs.getInt("correct_sfx_volume", 70)
                    .coerceIn(SFX_VOLUME_MIN, SFX_VOLUME_MAX),
                lowLatencyAudio = prefs.getBoolean("low_latency_audio", false),
                laneGuide = prefs.getBoolean("lane_guide", true),
                playfieldDecor = prefs.getBoolean("playfield_decor", true),
                bigbangShake = prefs.getBoolean("bigbang_shake", true),
                autoplay = prefs.getBoolean("autoplay", false),
                dualPlay = prefs.getBoolean("dual_play", false),
                showOpponent = prefs.getBoolean("show_opponent", false),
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
            )
        }

        private fun prefs(context: Context): SharedPreferences =
            context.getSharedPreferences("player_settings", Context.MODE_PRIVATE)
    }

    fun save(context: Context) {
        prefs(context).edit()
            .putFloat("hi_speed", hiSpeed)
            .putInt("gauge_rule", gaugeRule.savedValue)
            .putInt("audio_offset_ms", audioOffsetMs)
            .putInt("player_side", playColor.savedValue)
            .putBoolean("ui_sounds", uiSounds)
            .putInt("note_size_steps", noteSizeSteps)
            .putBoolean("just_collection", justCollection)
            .putBoolean("multi_fx_classic", multiFxClassic)
            .putBoolean("alternate_lower_hits", alternateLowerHits)
            .putBoolean("alternate_upper_hits", alternateUpperHits)
            .putInt("background_style", backgroundStyle)
            .putInt("frame_style", frameStyle)
            .putBoolean("hit_sfx_enabled", hitSfxEnabled)
            .putInt("hit_sfx_volume", hitSfxVolume)
            .putBoolean("correct_sfx_enabled", correctSfxEnabled)
            .putInt("correct_sfx_volume", correctSfxVolume)
            .putBoolean("low_latency_audio", lowLatencyAudio)
            .putBoolean("lane_guide", laneGuide)
            .putBoolean("playfield_decor", playfieldDecor)
            .putBoolean("bigbang_shake", bigbangShake)
            .putBoolean("autoplay", autoplay)
            .putBoolean("dual_play", dualPlay)
            .putBoolean("show_opponent", showOpponent)
            .putBoolean("debug_mode", debugMode)
            .putBoolean("sim_beam", simBeam)
            .putInt("sim_beam_color", simBeamColor)
            .putBoolean("skip_ready_panel", skipReadyPanel)
            .putString("hit_sound", hitSound)
            .putInt("judge_text_size", judgeTextSize)
            .putInt("judge_text_pos", judgeTextPos)
            .putInt("judge_area_percent", judgeAreaPercent)
            .putString("current_difficulty", currentDifficulty)
            .apply()
    }
}

private val HIT_SFX_KEYS = listOf("hit_just", "hit_great", "hit_good", "hit_correct")
private val AUDIO_EXTS = setOf("ogg", "wav", "mp3", "flac", "m4a", "aac")

/** Directory contract root for user sounds (docs/assets.md). */
fun sfxDir(context: Context): File = File(context.filesDir, "sfx")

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
fun installHitSfx(context: Context, hitSound: String = ""): String {
    val keys = ArrayList<String>()
    val paths = ArrayList<String>()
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
        val dir = File(context.filesDir, "hit_sfx").apply { mkdirs() }
        for (key in listOf("hit_just", "hit_great", "hit_good")) {
            val asset = "sfx/game/$key.wav"
            val out = File(dir, "$key.wav")
            runCatching {
                val bytes = context.assets.open(asset).use { it.readBytes() }
                if (!out.isFile || out.length() != bytes.size.toLong()) {
                    out.outputStream().use { it.write(bytes) }
                }
                keys += key
                paths += out.absolutePath
            }.onFailure { Log.w(TAG, "hit sfx missing: $asset", it) }
        }
    }
    // hit_correct is always the synthesized accent.
    runCatching {
        val dir = File(context.filesDir, "hit_sfx").apply { mkdirs() }
        val out = File(dir, "hit_correct.wav")
        val bytes = context.assets.open("sfx/game/hit_correct.wav").use { it.readBytes() }
        if (!out.isFile || out.length() != bytes.size.toLong()) {
            out.outputStream().use { it.write(bytes) }
        }
        keys += "hit_correct"
        paths += out.absolutePath
    }
    if (keys.isEmpty()) return """{"ok":false,"error":"no hit sfx assets"}"""
    return RbPlayer.nativeInstallHitSfx(keys.toTypedArray(), paths.toTypedArray())
}

/** Maps the hit/correct enabled flags to native percent gains; zero mutes a layer. */
fun applyHitSfxConfig(settings: PlayerSettings) {
    val hit = if (settings.hitSfxEnabled) settings.hitSfxVolume else 0
    val correct = if (settings.correctSfxEnabled) settings.correctSfxVolume else 0
    RbPlayer.nativeSetHitSfxConfig(
        hit.coerceIn(PlayerSettings.SFX_VOLUME_MIN, PlayerSettings.SFX_VOLUME_MAX),
        correct.coerceIn(PlayerSettings.SFX_VOLUME_MIN, PlayerSettings.SFX_VOLUME_MAX),
    )
}

/** Best-result records per (song id, difficulty), persisted as JSON-ish flat keys. */
object Records {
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

    internal data class Skill(val chart: Int?, val total: Int, val chartUp: Boolean, val totalUp: Boolean)

    /** 0x1008c840 retains twenty Reflesia and thirty legacy chart results. AutoPlay is machine
     *  play: neither the combo nor the skill records are persisted, and the flags stay false. */
    @Synchronized
    internal fun skill(context: Context, song: SongEntry, diff: String, state: HudState): Skill {
        val skillPrefs = context.getSharedPreferences("skill_points", Context.MODE_PRIVATE)
        val current = song.version == 6
        val key = "${if (current) "current" else "legacy"}:${key(song.id, diff)}"
        val recordPrefs = prefs(context)
        val comboKey = "${key(song.id, diff)}:combo"
        val combo = maxOf(state.maxCombo, recordPrefs.getInt(comboKey, 0))
        if (!state.autoplay) recordPrefs.edit().putInt(comboKey, combo).apply()
        val before = skillPrefs.all.mapNotNull { (k, v) -> (v as? Int)?.let { k to it } }.toMap()
        fun total(values: Map<String, Int>): Int {
            val (new, old) = values.entries.partition { it.key.startsWith("current:") }
            return new.map { it.value }.sortedDescending().take(20).sum() +
                old.map { it.value }.sortedDescending().take(30).sum()
        }
        val previous = total(before)
        val coefficient = song.skillCoefficients[diff]?.takeIf { it in 1..65535 }
        val targets = state.collection?.total?.let { it.getOrNull(state.resultSide) ?: it.sum() }
        if (coefficient == null || targets == null) return Skill(null, previous, false, false)
        val value = RbPlayer.nativeSkillTenths(coefficient, maxOf(state.score, bestScore(context, song.id, diff) ?: 0),
            combo, state.judgementUnits, targets, state.reflecLimit)
        val prior = before[key] ?: 0
        val best = maxOf(prior, value)
        val sum = total(before + (key to best))
        if (best > prior && !state.autoplay) skillPrefs.edit().putInt(key, best).apply()
        val chartUp = best > prior && !state.autoplay
        val totalUp = sum > previous && !state.autoplay
        return Skill(best, sum, chartUp, totalUp)
    }

    /** Judgement area percent of the run that set the best score, or null for a record taken
     *  at the arcade area (100) or before areas were recorded. */
    fun bestJudgeArea(context: Context, songId: String, diff: String): Int? {
        val judgeKey = "${key(songId, diff)}:judge"
        val prefs = prefs(context)
        return if (prefs.contains(judgeKey)) prefs.getInt(judgeKey, 100) else null
    }

    /** 0x1015f3e0 updates the two records independently. Only the score gain
     *  drives NEW RECORD (0x100f6890). Old score-only records acquire a rate on replay.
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
    private val pool: SoundPool = SoundPool.Builder()
        .setMaxStreams(4)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_GAME)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build(),
        )
        .build()
    private val ids = HashMap<String, Int>()
    private val ready = HashMap<Int, String>()

    init {
        pool.setOnLoadCompleteListener { _, sampleId, status ->
            if (status == 0) {
                ready[sampleId]?.let { Log.d(TAG, "sfx ready: $it") }
            }
        }
        // aapt compresses .ogg assets, so openFd cannot hand out a raw descriptor; unpack each
        // sound to the cache once (content-hash not needed: assets only change with the APK).
        val unpackDir = java.io.File(context.cacheDir, "sfx").apply { mkdirs() }
        // User overrides in files/sfx/ui/<key>.<ext> win over the bundled sound
        // (docs/assets.md); any symphonia-free container SoundPool can decode works.
        val overrideDir = java.io.File(context.filesDir, "sfx/ui")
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
                ids[key] = pool.load(path, 1)
                ids[key]?.let { ready[it] = key }
            }.onFailure { Log.w(TAG, "sfx missing: $file") }
        }
    }

    fun play(key: String) {
        if (!enabled()) return
        val id = ids[key] ?: return
        pool.play(id, 1f, 1f, 1, 0, 1f)
    }

    fun release() {
        pool.release()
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
 * Plays one hit-sound sample as a picker preview (user request: tapping an option must sound
 * it immediately). Resolution mirrors `installHitSfx`: the family's `just` variant wins, the
 * bundled synthesized tap is the fallback for the empty/default option. SoundPool load is
 * asynchronous, so a first tap can be silent on a cold cache — acceptable for a preview.
 */
object HitSoundPreview {
    private var pool: SoundPool? = null
    private val cache = HashMap<String, Int>()

    private fun pool(): SoundPool = pool ?: SoundPool.Builder()
        .setMaxStreams(2)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_GAME)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build(),
        )
        .build()
        .also { pool = it }

    fun play(context: Context, hitSound: String) {
        val appContext = context.applicationContext
        val cacheKey = hitSound.ifEmpty { "\$default" }
        val loaded = cache[cacheKey]
        val soundPool = pool()
        if (loaded != null) {
            soundPool.play(loaded, 1f, 1f, 1, 0, 1f)
            return
        }
        val file = if (hitSound.isEmpty()) {
            val out = File(appContext.filesDir, "hit_sfx/hit_just.wav")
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
        val id = soundPool.load(file.absolutePath, 1)
        cache[cacheKey] = id
        soundPool.setOnLoadCompleteListener { _, sampleId, status ->
            if (status == 0 && sampleId == id) soundPool.play(sampleId, 1f, 1f, 1, 0, 1f)
        }
    }
}

