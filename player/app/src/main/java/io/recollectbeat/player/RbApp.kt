package io.recollectbeat.player

import android.app.Application
import android.util.Log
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
    return listOf(atlas, animation).joinToString(", ")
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
