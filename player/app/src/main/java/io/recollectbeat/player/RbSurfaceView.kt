package io.recollectbeat.player

import android.content.Context
import android.view.SurfaceHolder
import android.view.SurfaceView

/**
 * Hosts the Rust-rendered playfield. It deliberately handles no gestures: once play input
 * exists it will be forwarded with hardware timestamps, not through the Compose pointer stack.
 */
class RbSurfaceView(context: Context) : SurfaceView(context), SurfaceHolder.Callback {
    init {
        holder.addCallback(this)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        RbPlayer.nativeSetSurface(holder.surface)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        // The native side polls the window size every frame, so no message is needed here.
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        RbPlayer.nativeSetSurface(null)
    }
}
