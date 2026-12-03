package io.recollectbeat.player

import android.content.Context
import android.view.MotionEvent
import android.view.Surface

/**
 * JNI contract with `crates/rbandroid` (librecollectbeat_player.so). Names and signatures are
 * mirrored by the `Java_io_recollectbeat_player_RbPlayer_*` exports there; change both together.
 * JSON shapes are documented in player/AGENTS.md.
 */
object RbPlayer {
    init {
        System.loadLibrary("recollectbeat_player")
    }

    /** Build identity of the native library, shown on the placeholder screen and in logs. */
    external fun nativeVersion(): String

    /** Installs the native logger, binds the Android context for audio, starts the render thread. */
    external fun nativeInit(context: Context)

    /** Hands a `SurfaceView`'s surface to the render thread, or `null` when it is destroyed. */
    external fun nativeSetSurface(surface: Surface?)

    /**
     * Installs the note/judgement skin from raw PNG + manifest JSON bytes (the renderer decodes
     * nothing itself). Returns `{"ok":true,"width":...,"height":...}` or `{"ok":false,"error"}`.
     */
    external fun nativeSetSkin(atlasPng: ByteArray, manifestJson: String): String

    /**
     * Loads a song directory (`song.json` + chart + audio). Blocking: decode happens here, so
     * call from a background thread. Returns `{"ok":true,...}` or `{"ok":false,"error":...}`.
     */
    external fun nativeLoadSong(dir: String, difficulty: String, playerSide: Int, hiSpeed: Float): String

    /** Starts from the beginning (from Ready/Ended) or resumes from Paused. */
    external fun nativePlay(): Boolean

    /** User audio calibration, milliseconds (positive = notes arrive later); live-applied. */
    external fun nativeSetAudioOffset(offsetMs: Int)

    /**
     * Installs decoded judgement sounds. [keys] and [paths] are parallel arrays; each path is a
     * readable device file decoded on the calling thread. Returns `{"ok":true,"installed":[...]}`.
     */
    external fun nativeInstallHitSfx(keys: Array<String>, paths: Array<String>): String

    /** Judgement sound levels in percent (0-100); zero mutes the graded hit or 正解音 layer. */
    external fun nativeSetHitSfxConfig(hitVolume: Int, correctVolume: Int)

    /** Renderer note scale (`1 + steps * 0.1`, MINI -3 .. MAX +1); never affects judgement. */
    external fun nativeSetObjectScale(scale: Float)

    /** Selects the classic multi-press radiance instead of the flat ring. */
    external fun nativeSetMultiFxClassic(classic: Boolean)

    /** Lane-guide beams announcing incoming objects per judgement slot. */
    external fun nativeSetLaneGuide(enabled: Boolean)
    external fun nativeSetBeam(enabled: Boolean, r: Int, g: Int, b: Int)

    // PlayerSettings.lowLatencyAudio is persisted on the Kotlin side only; the Rust audio layer
    // does not consume it yet, so there is intentionally no JNI method for it.

    external fun nativePause()

    external fun nativeResume()

    /** Back to Ready; the next [nativePlay] starts over. */
    external fun nativeStop()

    /** Latest HUD snapshot; cheap enough to poll every frame. */
    external fun nativeState(): String

    /** Full debug snapshot (scene + renderer diagnostics); blocks up to two seconds. */
    external fun nativeDebugJson(): String

    /** Forwards one motion event; Rust reads action, pointer, position and `eventTimeNanos`. */
    external fun nativeTouch(event: MotionEvent)
}
