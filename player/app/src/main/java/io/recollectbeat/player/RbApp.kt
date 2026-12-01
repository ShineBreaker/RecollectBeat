package io.recollectbeat.player

import android.app.Application
import android.util.Log

class RbApp : Application() {
    override fun onCreate() {
        super.onCreate()
        RbPlayer.nativeInit(this)
        Log.i(TAG, "native ${RbPlayer.nativeVersion()}")
    }

    private companion object {
        const val TAG = "RecollectBeat"
    }
}
