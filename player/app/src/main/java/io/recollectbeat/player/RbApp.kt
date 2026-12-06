package io.recollectbeat.player

import android.app.Application
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue

internal object MenuMovies {
    var resultLayouts by androidx.compose.runtime.mutableStateOf(emptyMap<String, ScorePanelTrack>())
    var cardMovies by androidx.compose.runtime.mutableStateOf(List(6) { false })
    var resultDifficultyLight by androidx.compose.runtime.mutableStateOf(false)
    var cardLight by androidx.compose.runtime.mutableStateOf(emptyList<CardLight>())
    var cardTouch by androidx.compose.runtime.mutableStateOf(emptyList<CardPose>())
    var cardPitch by androidx.compose.runtime.mutableStateOf(328f to 154f)
}

class RbApp : Application() {
    override fun onCreate() {
        super.onCreate()
        RbPlayer.nativeInit(this)
        Log.i(TAG, "native ${RbPlayer.nativeVersion()}")
        kotlin.concurrent.thread(name = "RecollectBeat-skin") {
            Log.i(TAG, "skin: ${installSkin(this)}")
        }
    }

    private companion object {
        const val TAG = "RecollectBeat"
    }
}

/**
 * Note/judgement atlas. An imported skin in private storage wins when present — the arcade
 * export stays on the device only, never committed or bundled — and the committed self-drawn
 * atlas (`assets/skin/`) is the ship-safe fallback. Returns a log line; also used to hot-reload
 * right after a skin import.
 */
@Synchronized
fun installSkin(context: android.content.Context): String {
    val directory = java.io.File(skinDir(context), "anim")
    val atlas = installAtlas(context)
    val animation = RbPlayer.nativeLoadAnimations(directory.absolutePath)
    val report = org.json.JSONObject(animation)
    if (report.optBoolean("ok")) {
        MenuMovies.resultDifficultyLight = report.getBoolean("result_difficulty_light")
        val cards = report.getJSONArray("card_movies")
        MenuMovies.cardMovies = List(cards.length()) { cards.getBoolean(it) }
        val light = report.getJSONArray("card_light")
        MenuMovies.cardLight = List(light.length()) { i ->
            val pose = light.getJSONArray(i)
            CardLight(pose.getDouble(0).toFloat(), pose.getDouble(1).toFloat(), pose.getDouble(2).toFloat())
        }
        report.remove("card_light")
        val pitch = report.getJSONArray("card_pitch")
        MenuMovies.cardPitch = pitch.getDouble(0).toFloat() to pitch.getDouble(1).toFloat()
        val frames = report.getJSONArray("card_touch")
        MenuMovies.cardTouch = List(frames.length()) { i ->
            val pose = frames.getJSONArray(i)
            CardPose(pose.getDouble(0).toFloat(), pose.getDouble(1).toFloat(), pose.getDouble(2).toFloat())
        }
        val layouts = report.getJSONObject("result_layouts")
        MenuMovies.resultLayouts = layouts.keys().asSequence().associateWith { ScorePanelTrack(layouts.getJSONObject(it)) }
        report.remove("result_layouts")
        report.remove("card_touch")
    }
    return listOf(atlas, report.toString()).filter { it.isNotEmpty() }.joinToString(", ")
}

private fun installAtlas(context: android.content.Context): String {
    val png = java.io.File(skinDir(context), "atlas.png")
    val json = java.io.File(skinDir(context), "atlas.json")
    try {
        if (png.isFile && json.isFile) {
            return "imported ${RbPlayer.nativeSetSkin(png.readBytes(), json.readBytes().decodeToString())}"
        }
    } catch (e: java.io.IOException) {
        android.util.Log.w("RecollectBeat", "imported skin unreadable: ${e.message}")
    }
    try {
        val pngBytes = context.assets.open("skin/atlas.png").use { it.readBytes() }
        val jsonText = context.assets.open("skin/atlas.json").use { it.readBytes() }.decodeToString()
        return "bundled ${RbPlayer.nativeSetSkin(pngBytes, jsonText)}"
    } catch (e: java.io.IOException) {
        return "geometric fallback (${e.message})"
    }
}
