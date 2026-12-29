package io.recollectbeat.player

import android.app.ActivityManager
import android.app.Application
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue

private const val TAG = "RecollectBeat"

internal object MenuMovies {
    var resultLayouts by androidx.compose.runtime.mutableStateOf(emptyMap<String, ScorePanelTrack>())
    var cardMovies by androidx.compose.runtime.mutableStateOf(List(6) { false })
    var resultDifficultyLight by androidx.compose.runtime.mutableStateOf(false)
    var cardLight by androidx.compose.runtime.mutableStateOf(emptyList<CardLight>())
    var cardTouch by androidx.compose.runtime.mutableStateOf(emptyList<CardPose>())
    var cardPitch by androidx.compose.runtime.mutableStateOf(328f to 154f)
}

/** Marks when the startup skin/animation install has queued its renderer commands. */
internal object StartupAssets {
    private val ready = java.util.concurrent.CompletableFuture<Unit>()

    fun markReady() {
        ready.complete(Unit)
    }

    /** Blocks a background loader until the first skin/animation install has finished queueing. */
    fun awaitReady() {
        ready.get()
    }
}

class RbApp : Application() {
    override fun onCreate() {
        super.onCreate()
        UserDataStorage.start(this)
        RbPlayer.nativeInit(this)
        Log.i(TAG, "native ${RbPlayer.nativeVersion() ?: "unavailable"}")
        kotlin.concurrent.thread(name = "RecollectBeat-skin") {
            try {
                val location = UserDataStorage.awaitReady()
                if (!location.usesExternalStorage) {
                    Log.w(TAG, "app-specific external storage unavailable; player files remain available through SAF")
                }
                logPreviousExit(this)
                val result = runCatching { installSkin(this) }
                    .getOrElse { error ->
                        Log.e(TAG, "skin install failed", error)
                        "failed: ${error.message ?: error.javaClass.simpleName}"
                    }
                Log.i(TAG, "skin: $result")
            } finally {
                StartupAssets.markReady()
            }
        }
    }
}

/**
 * Android retains the last process exit reason even for native crashes. Republishing it on the
 * next launch gives a phone tombstone a Rust/Java/OOM/ANR category without requiring root.
 */
private fun logPreviousExit(context: Application) {
    val manager = context.getSystemService(ActivityManager::class.java) ?: return
    val info = manager.getHistoricalProcessExitReasons(context.packageName, 0, 1).firstOrNull()
        ?: return
    val trace = info.traceInputStream?.bufferedReader()?.use { reader ->
        val chars = CharArray(16 * 1024)
        val count = reader.read(chars)
        if (count > 0) String(chars, 0, count) else ""
    }.orEmpty()
    Log.w(
        TAG,
        "previous process exit: reason=${info.reason} status=${info.status} " +
            "timestamp=${info.timestamp} description=${info.description.orEmpty()}",
    )
    if (trace.isNotBlank()) Log.w(TAG, "previous exit trace:\n$trace")
}

/**
 * Note/judgement atlas. An imported skin in the user data root wins when present — the arcade
 * export stays on the device only, never committed or bundled — and the committed self-drawn
 * atlas (`assets/skin/`) is the ship-safe fallback. Returns a log line; also used to hot-reload
 * right after a skin import.
 */
@Synchronized
fun installSkin(context: android.content.Context): String = SkinStudio.start(context)

internal fun installSkin(context: android.content.Context, root: java.io.File): String {
    val directory = java.io.File(root, "anim")
    val strict = java.io.File(root, "resolved.json").isFile
    val atlas = installAtlas(context, root, strict)
    val animation = RbPlayer.nativeLoadAnimations(directory.absolutePath)
        ?: """{"ok":false,"error":"native animation reply unavailable"}"""
    val report = org.json.JSONObject(animation)
    var reportError: String? = null
    if (report.optBoolean("ok")) {
        try {
            val resultDifficultyLight = report.getBoolean("result_difficulty_light")
            val cards = report.getJSONArray("card_movies")
            val cardMovies = List(cards.length()) { cards.getBoolean(it) }
            val light = report.getJSONArray("card_light")
            val cardLight = List(light.length()) { i ->
                val pose = light.getJSONArray(i)
                CardLight(pose.getDouble(0).toFloat(), pose.getDouble(1).toFloat(), pose.getDouble(2).toFloat())
            }
            val pitch = report.getJSONArray("card_pitch")
            val cardPitch = pitch.getDouble(0).toFloat() to pitch.getDouble(1).toFloat()
            val frames = report.getJSONArray("card_touch")
            val cardTouch = List(frames.length()) { i ->
                val pose = frames.getJSONArray(i)
                CardPose(pose.getDouble(0).toFloat(), pose.getDouble(1).toFloat(), pose.getDouble(2).toFloat())
            }
            val layouts = report.getJSONObject("result_layouts")
            val resultLayouts = layouts.keys().asSequence().associateWith { ScorePanelTrack(layouts.getJSONObject(it)) }
            report.remove("card_light")
            report.remove("result_layouts")
            report.remove("card_touch")
            val publish = {
                MenuMovies.resultDifficultyLight = resultDifficultyLight
                MenuMovies.cardMovies = cardMovies
                MenuMovies.cardLight = cardLight
                MenuMovies.cardPitch = cardPitch
                MenuMovies.cardTouch = cardTouch
                MenuMovies.resultLayouts = resultLayouts
            }
            if (android.os.Looper.myLooper() == android.os.Looper.getMainLooper()) {
                publish()
            } else {
                android.os.Handler(android.os.Looper.getMainLooper()).post(publish)
            }
        } catch (error: org.json.JSONException) {
            Log.w("RecollectBeat", "animation report parse failed: ${error.message}")
            reportError = "animation report parse failed: ${error.message}"
        }
    }
    if (strict) check(report.optBoolean("ok") && reportError == null) { reportError ?: report.toString() }
    return listOfNotNull(atlas.ifEmpty { null }, report.toString(), reportError).joinToString(", ")
}

private fun installAtlas(context: android.content.Context, root: java.io.File, strict: Boolean): String {
    // 1. Always install the bundled DESIGN.md v2 atlas as the permanent fallback base so any
    // rejected or partial imported skin still resolves missing roles to the polished built-in
    // theme instead of raw geometric primitives.
    val builtinReply = try {
        val pngBytes = context.assets.open("skin/atlas.png").use { it.readBytes() }
        val jsonText = context.assets.open("skin/atlas.json").use { it.readBytes() }.decodeToString()
        RbPlayer.nativeSetBuiltinSkin(pngBytes, jsonText)
            ?: """{"ok":false,"error":"native builtin skin reply unavailable"}"""
    } catch (e: java.io.IOException) {
        android.util.Log.w("RecollectBeat", "bundled skin unreadable: ${e.message}")
        """{"ok":false,"error":"${e.message}"}"""
    }

    // 2. Layer an imported skin above the built-in base only when both files exist and native
    // validation accepts them.
    val png = java.io.File(root, "atlas.png")
    val json = java.io.File(root, "atlas.json")
    if (strict) check(png.isFile && json.isFile && org.json.JSONObject(builtinReply).optBoolean("ok")) { builtinReply }
    if (png.isFile && json.isFile) {
        val reply = try {
            RbPlayer.nativeSetSkin(png.readBytes(), json.readBytes().decodeToString())
                ?: """{"ok":false,"error":"native skin reply unavailable"}"""
        } catch (e: java.io.IOException) {
            if (strict) throw e
            android.util.Log.w("RecollectBeat", "imported skin unreadable: ${e.message}")
            RbPlayer.nativeClearImportedSkin()
            return "imported unreadable (${e.message}) -> builtin $builtinReply"
        }
        val ok = runCatching { org.json.JSONObject(reply).optBoolean("ok", false) }.getOrDefault(false)
        if (ok) {
            return "imported $reply (builtin fallback ready)"
        }
        if (strict) error(reply)
        android.util.Log.w("RecollectBeat", "imported skin rejected ($reply), falling back to builtin")
        RbPlayer.nativeClearImportedSkin()
        return "imported rejected ($reply) -> builtin $builtinReply"
    }
    RbPlayer.nativeClearImportedSkin()
    return "builtin $builtinReply"
}
