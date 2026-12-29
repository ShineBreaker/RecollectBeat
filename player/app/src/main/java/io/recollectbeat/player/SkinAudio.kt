package io.recollectbeat.player

import java.io.File
import org.json.JSONArray
import org.json.JSONObject

/** A candidate carries its own settings: a failed override must not mute the fallback. */
internal data class AudioCandidate(
    val file: File,
    val gain: Float = 1f,
    val align: String = "immediate",
    val offsetMs: Int = 0,
) {
    fun json(): JSONObject = JSONObject()
        .put("path", file.absolutePath)
        .put("gain", gain.toDouble())
        .put("align", align)
        .put("offset_ms", offsetMs)
}

/** The start gate requires both SoundPool and the mixer to have these slots. */
internal val REQUIRED_HIT_SFX = setOf("hit_just", "hit_great", "hit_good", "hit_correct")
internal val AUDIO_EXTS = setOf("ogg", "wav", "mp3", "flac", "m4a", "aac")
private val TAP_GRADES = setOf("just", "great", "good")

internal fun audioFile(dir: File, stem: String): File? = AUDIO_EXTS.asSequence()
    .map { File(dir, "$stem.$it") }
    .firstOrNull { it.isFile && it.length() > 0 }

/** Only graded taps can borrow a flat family file or its JUST variant. */
internal fun hitVariant(root: File, name: String, grade: String): File? {
    val dir = File(root, name)
    if (!dir.isDirectory) return if (grade in TAP_GRADES) audioFile(root, name) else null
    audioFile(dir, grade)?.let { return it }
    if (grade !in TAP_GRADES) return null
    return audioFile(dir, "just") ?: dir.listFiles()?.singleOrNull {
        it.isFile && it.extension.lowercase() in AUDIO_EXTS &&
            it.nameWithoutExtension != "rival" && it.nameWithoutExtension !in SPECIAL_KEYS
    }
}

private val SPECIAL_KEYS = setOf("long_on", "long_loop", "long_end", "hit_correct", "bigbang", "bigbang_rival", "damage")
private val VOICE_KEYS = setOf("countdown", "fc", "exc")
private fun defaultAlignment(key: String) = if (key == "countdown") "end_at_song_start" else "immediate"
internal val MIXER_ONLY = setOf("long_loop") + VOICE_KEYS

/** Resolve only the selected audio descriptors. SkinStudio owns pack and path validation. */
internal class SkinAudio(
    private val audio: JSONObject?,
    private val asset: (String) -> File?,
) {
    fun slot(key: String): AudioCandidate? {
        val spec = audio?.optJSONObject(key) ?: return null
        val pack = spec.optString("pack").takeIf { it.isNotBlank() } ?: return null
        val src = spec.optString("src").takeIf { it.isNotBlank() } ?: return null
        val file = asset("$pack#$src")?.takeIf { it.isFile && it.length() > 0 } ?: return null
        val gain = spec.optDouble("gain", 1.0).toFloat().takeIf { it.isFinite() } ?: 1f
        return AudioCandidate(
            file, gain.coerceIn(0f, 4f), spec.optString("align", defaultAlignment(key)), spec.optInt("offset_ms"),
        )
    }

    fun ui(key: String): AudioCandidate? {
        val alias = when (key) {
            "select" -> "click"
            "cycle" -> "switch"
            else -> key
        }
        return slot(key) ?: slot("ui_$key") ?: slot(alias) ?: slot("ui_$alias")
    }

    fun game(
        root: File,
        family: String,
        voices: Boolean,
        defaults: Map<String, File>,
    ): Map<String, List<AudioCandidate>> {
        val keys = REQUIRED_HIT_SFX + "rival" + SPECIAL_KEYS + if (voices) VOICE_KEYS else emptySet()
        val hit = File(root, "hit")
        return keys.associateWith { key ->
            buildList {
                slot(key)?.let { add(it) }
                if (key in SPECIAL_KEYS) {
                    audioFile(File(root, "special"), key)?.let { add(AudioCandidate(it)) }
                }
                if (family.isNotEmpty() && key !in VOICE_KEYS) {
                    val grade = if (key == "hit_correct") key else key.removePrefix("hit_")
                    hitVariant(hit, family, grade)?.let { add(AudioCandidate(it)) }
                    if (key.startsWith("long_")) {
                        hitVariant(hit, "default1", key)?.let { add(AudioCandidate(it)) }
                    }
                }
                if (key in VOICE_KEYS) {
                    audioFile(File(root, "ui"), key)?.let { add(AudioCandidate(it, align = defaultAlignment(key))) }
                }
                defaults[key]?.let { add(AudioCandidate(it, align = defaultAlignment(key))) }
            }.distinctBy { it.file }
        }.filterValues { it.isNotEmpty() }
    }
}

internal fun Map<String, List<AudioCandidate>>.nativeCandidates(): String = JSONObject().also { out ->
    for ((key, choices) in this) out.put(key, JSONArray(choices.map { it.json() }))
}.toString()
