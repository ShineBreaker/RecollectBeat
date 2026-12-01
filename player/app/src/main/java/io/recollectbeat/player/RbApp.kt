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

    /** Self-drawn atlas bundled from `assets/skin/`; absence keeps the geometric fallback. */
    private fun installSkin() {
        try {
            val png = assets.open("skin/atlas.png").use { it.readBytes() }
            val json = assets.open("skin/atlas.json").use { it.readBytes() }.decodeToString()
            Log.i(TAG, "skin: ${RbPlayer.nativeSetSkin(png, json)}")
        } catch (e: java.io.IOException) {
            Log.w(TAG, "skin assets missing, geometric fallback: ${e.message}")
        }
    }

    private companion object {
        const val TAG = "RecollectBeat"
    }
}
