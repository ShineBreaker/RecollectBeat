package io.recollectbeat.player

import android.content.Context
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView

/**
 * Hosts the Rust-rendered playfield. Touches are forwarded raw — no gesture detection — so the
 * hardware timestamps reach the simulation untouched.
 */
class RbSurfaceView(context: Context) : SurfaceView(context), SurfaceHolder.Callback {
    /** Set by the play screen: only during play are touches forwarded (and consumed). */
    @Volatile
    var acceptTouch: Boolean = false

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

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!acceptTouch) {
            return false
        }
        RbPlayer.nativeTouch(event)
        return true
    }
}
