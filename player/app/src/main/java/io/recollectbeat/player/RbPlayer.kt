package io.recollectbeat.player

import android.content.Context
import android.view.Surface

/**
 * JNI contract with `crates/rbandroid` (librecollectbeat_player.so). Names and signatures are
 * mirrored by the `Java_io_recollectbeat_player_RbPlayer_*` exports there; change both together.
 */
object RbPlayer {
    init {
        System.loadLibrary("recollectbeat_player")
    }

    /** Build identity of the native library, shown on the placeholder screen and in logs. */
    external fun nativeVersion(): String

    /** Installs the native logger, binds the Android context (audio) and starts the render thread. */
    external fun nativeInit(context: Context)

    /**
     * Hands a `SurfaceView`'s surface to the render thread, or `null` when it is destroyed.
     * The native side acquires its own `ANativeWindow` reference for the call's duration.
     */
    external fun nativeSetSurface(surface: Surface?)
}
