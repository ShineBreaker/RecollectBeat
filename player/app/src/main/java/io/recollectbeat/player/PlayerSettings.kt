package io.recollectbeat.player

import android.content.Context
import android.content.SharedPreferences
import android.media.AudioAttributes
import android.media.SoundPool
import android.util.Log

private const val TAG = "RecollectBeat"

/**
 * Player-facing settings, persisted in SharedPreferences. `hiSpeed` is the runway speed factor
 * validated by the core (1.0..=4.0); audio offset is reserved for A3 calibration and currently
 * informational only — it is NOT wired into the clock yet.
 */
data class PlayerSettings(
    val hiSpeed: Float = 1.5f,
    val audioOffsetMs: Int = 0,
    val playerSide: Int = 1,
    val uiSounds: Boolean = true,
) {
    companion object {
        const val HI_SPEED_MIN = 1.0f
        const val HI_SPEED_MAX = 4.0f
        const val HI_SPEED_STEP = 0.5f

        fun load(context: Context): PlayerSettings {
            val prefs = prefs(context)
            return PlayerSettings(
                hiSpeed = prefs.getFloat("hi_speed", 1.5f).coerceIn(HI_SPEED_MIN, HI_SPEED_MAX),
                audioOffsetMs = prefs.getInt("audio_offset_ms", 0),
                playerSide = prefs.getInt("player_side", 1),
                uiSounds = prefs.getBoolean("ui_sounds", true),
            )
        }

        private fun prefs(context: Context): SharedPreferences =
            context.getSharedPreferences("player_settings", Context.MODE_PRIVATE)
    }

    fun save(context: Context) {
        prefs(context).edit()
            .putFloat("hi_speed", hiSpeed)
            .putInt("audio_offset_ms", audioOffsetMs)
            .putInt("player_side", playerSide)
            .putBoolean("ui_sounds", uiSounds)
            .apply()
    }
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

    /** Stores the score when it beats the record; returns true when it is a new record. */
    fun submit(context: Context, songId: String, diff: String, score: Int): Boolean {
        val current = bestScore(context, songId, diff)
        if (current != null && score <= current) return false
        prefs(context).edit().putInt(key(songId, diff), score).apply()
        return true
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
        for ((key, file) in SFX_FILES) {
            runCatching {
                val out = java.io.File(unpackDir, file.substringAfterLast('/'))
                if (!out.isFile || out.length() == 0L) {
                    context.assets.open(file).use { input ->
                        out.outputStream().use { output -> input.copyTo(output) }
                    }
                }
                ids[key] = pool.load(out.absolutePath, 1)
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
