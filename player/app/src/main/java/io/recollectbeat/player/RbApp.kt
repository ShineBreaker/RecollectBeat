package io.recollectbeat.player

import android.app.Application
import android.util.Log

class RbApp : Application() {
    override fun onCreate() {
        super.onCreate()
        RbPlayer.nativeInit(this)
        Log.i(TAG, "native ${RbPlayer.nativeVersion()}")
        installSkin()
    }

    /**
     * Note/judgement atlas. The arcade-exported skin in the device data root wins when present —
     * it is the same local-only comparison material the web viewer uses — and the bundled
     * self-drawn atlas (`assets/skin/`) is the ship-safe fallback. Neither committed nor
     * bundled: the export stays on the device, exactly like the song packages.
     */
    private fun installSkin() {
        val externalPng = java.io.File(getExternalFilesDir(null), "skin/atlas.png")
        val externalJson = java.io.File(getExternalFilesDir(null), "skin/atlas.json")
        try {
            if (externalPng.isFile && externalJson.isFile) {
                val png = externalPng.readBytes()
                val json = externalJson.readBytes().decodeToString()
                Log.i(TAG, "skin(export): ${RbPlayer.nativeSetSkin(png, json)}")
                return
            }
        } catch (e: java.io.IOException) {
            Log.w(TAG, "external skin unreadable, falling back to bundled: ${e.message}")
        }
        try {
            val png = assets.open("skin/atlas.png").use { it.readBytes() }
            val json = assets.open("skin/atlas.json").use { it.readBytes() }.decodeToString()
            Log.i(TAG, "skin(bundled): ${RbPlayer.nativeSetSkin(png, json)}")
        } catch (e: java.io.IOException) {
            Log.w(TAG, "skin assets missing, geometric fallback: ${e.message}")
        }
    }

    private companion object {
        const val TAG = "RecollectBeat"
    }
}
