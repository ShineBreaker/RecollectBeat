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
    external fun nativeVersion(): String?
    external fun nativeResolveSkin(input: String): String?
    external fun nativeCompileSkin(resolved: String, root: String, dest: String): String?
    external fun nativeSolveLayout(input: String): String?
    external fun nativeRankIndex(basisPoints: Int): Int
    external fun nativeSkillTenths(coefficient: Int, score: Int, combo: Int, units: Int, targets: Int, launches: Int): Int

    /** Installs the native logger, binds the Android context for audio, starts the render thread. */
    external fun nativeInit(context: Context)

    /** Hands a `SurfaceView`'s surface to the render thread, or `null` when it is destroyed. */
    external fun nativeSetSurface(surface: Surface?)
    /** Reports the main surface dimensions without rebuilding the renderer. */
    external fun nativeSetSurfaceSize(width: Int, height: Int)
    external fun nativeSetResultSurface(slot: Int, owner: Long, surface: Surface?)
    external fun nativeSetCardSurface(id: Long, slot: Int, playing: Boolean, origin: Long, surface: Surface?)
    external fun nativeCardComplete(directory: String, diff: String, records: String, dual: Boolean): Boolean
    external fun nativeSkipResultEntrance()

    /**
     * Installs the bundled built-in skin atlas (`assets/skin/`) as the permanent fallback base.
     */
    external fun nativeSetBuiltinSkin(atlasPng: ByteArray, manifestJson: String): String?

    /**
     * Installs the note/judgement skin override from raw PNG + manifest JSON bytes.
     * Returns `{"ok":true,"width":...,"height":...}` or `{"ok":false,"error"}`.
     */
    external fun nativeSetSkin(atlasPng: ByteArray, manifestJson: String): String?

    /** Clears any imported skin override so the built-in skin is active directly. */
    external fun nativeClearImportedSkin()
    external fun nativeLoadAnimations(directory: String): String?

    /**
     * Loads a song directory (`song.json` + chart + audio). Blocking: decode happens here, so
     * call from a background thread. Returns `{"ok":true,...}` or `{"ok":false,"error":...}`.
     */
    external fun nativeLoadSong(dir: String, difficulty: String, playerSide: Int, hiSpeed: Float, recordsDir: String, justCollection: Boolean, gaugeMode: String, opponentOpacityPercent: Int, autoplay: Boolean, judgeAreaPercent: Int, audioOffsetMs: Int, verticalFall: Boolean, infiniteJustReflec: Boolean, opponentLevel: Int, opponentJustReflec: Boolean, modsJson: String): String?

    /** Rebuild a saved run from its frame-level input trace and play it read-only. */
    external fun nativeLoadReplay(dir: String, difficulty: String, recordsDir: String, trace: String): String?

    /** Starts from the beginning (from Ready/Ended) or resumes from Paused. */
    external fun nativePlay(): Boolean

    /** User audio calibration, milliseconds (positive = notes arrive later); live-applied. */
    external fun nativeSetAudioOffset(offsetMs: Int)

    /** Decode ordered per-slot candidates off the UI thread. Returns installed keys and chosen paths. */
    external fun nativeInstallHitSfx(candidates: String): String?

    /** Registers the SoundPool hit-sound player the render thread calls back into
     *  (`playHit(key, gain)`) for low-latency one-shot judgement sounds. */
    external fun nativeSetHitSfxPlayer(player: HitSfxPlayer)

    /** Judgement sound levels in percent (0-100); zero mutes the graded hit or 正解音 layer. */
    external fun nativeSetHitSfxConfig(hitVolume: Int, correctVolume: Int)
    external fun nativeSetRivalSfx(enabled: Boolean)

    /** Renderer note scale and profile step-0 baseline (phones 4/3 + step * 0.1, tablets legacy 1.0 + step * 0.1); never affects judgement. */
    external fun nativeSetObjectScale(scale: Float, base: Float)
    external fun nativeSetCaptionLayout(scale: Float, position: Float)

    /** Selects the classic multi-press radiance instead of the flat ring. */
    external fun nativeSetMultiFxClassic(classic: Boolean)

    external fun nativeSetHitStyles(alternateLower: Boolean, alternateUpper: Boolean)

    /** Imported stage background index; -1 = plain panel. Only present styles are offered. */
    external fun nativeSetBackgroundStyle(style: Int)

    /** Uploads fullscreen cover art as RGBA8 (`width * height * 4` bytes); null or 0x0 clears it. */
    external fun nativeSetCoverBackground(pixels: ByteArray?, width: Int, height: Int)

    /**
     * Uploads one behind-notes HUD snapshot as straight RGBA8 (`width * height * 4` bytes).
     * `id` must match an entry in [nativeSetHudUnderQuads]; reusing an id replaces its texture.
     */
    external fun nativeSetHudUnderImage(id: Int, pixels: ByteArray, width: Int, height: Int)

    /**
     * Replaces the behind-notes HUD quads. JSON array entries are
     * `{"id":1,"x":0.1,"y":0.2,"w":0.3,"h":0.1,"angle":0,"alpha":1}` where `x`/`y` are the
     * top-left corner in `0..1` screen coordinates (origin top-left, y down), `w`/`h` are
     * fractions of the screen, `angle` is degrees clockwise and `alpha` is `0..1`. An empty
     * array hides the layer without dropping uploaded textures.
     */
    external fun nativeSetHudUnderQuads(json: String)

    /** Clears every behind-notes HUD texture and quad. */
    external fun nativeClearHudUnder()

    /** Background brightness multiplier (0.0..1.0) for cover art or default sky; never touches notes or HUD. */
    external fun nativeSetBackgroundBrightness(brightness: Float)

    /** Black alpha of the stage panel (0.0..1.0); notes, judge lines and HUD stay unaffected. */
    external fun nativeSetStageOpacity(opacity: Float)

    /** Imported stage frame index; -1 = no frame. Only present styles are offered. */
    external fun nativeSetFrameStyle(style: Int)

    /** Lane-guide beams announcing incoming objects per judgement slot. */
    external fun nativeSetLaneGuide(enabled: Boolean)

    /** Judgement-area overlay (taps judged corner brackets); default off. */
    external fun nativeSetJudgeAreaOverlay(enabled: Boolean)

    /** Switch of the bigbang HUD shake (the arcade's customize page 4 option). */
    external fun nativeSetBigbangShake(enabled: Boolean)

    /** Writes the current session's 64-word display frame without JSON or array allocation. */
    external fun nativePollHudFrame(words: IntArray): Boolean

    /** Clear, JR red/blue and HARD local/rival respectively. Null when the skin lacks the clip. */
    external fun nativeHudGaugeInfo(role: Int): String?

    /** Value in thousandths. Returns 22-float triangles written, or -1 on stale/invalid input. */
    external fun nativeSampleHudGauge(role: Int, generation: Long, value: Int, out: FloatArray): Int

    external fun nativeSetBeam(enabled: Boolean, r: Int, g: Int, b: Int)

    /** Tilted-track perspective settings (enable, tilt 0..60 deg, lane cover 0..70%, scene scale 0.50..1.25); live-applied. */
    external fun nativeSetPerspective(
        enabled: Boolean,
        tiltDeg: Float,
        laneCoverPercent: Float,
        sceneScale: Float,
    )

    /** 性能保护档位：0 自动、1 仅跳帧、2 始终极简（对应 `crate::pacer::set_mode`）。 */
    external fun nativeSetPerformanceMode(mode: Int)

    /** 性能统计：低 8 位为当前降级档位，高位为累计主动跳帧数（对应 `crate::pacer::stats`）。 */
    external fun nativePerformanceStats(): Long

    external fun nativePause()

    external fun nativeResume()

    /** Back to Ready; the next [nativePlay] starts over. */
    external fun nativeStop()

    /** Latest HUD snapshot; cheap enough to poll every frame. */
    external fun nativeState(): String?
    external fun nativeAnalysis(input: String, mode: Int): String
    /** Replay a recorded frame-level input trace and compare it with a saved run report. */
    external fun nativeVerifyReplay(chart: String, difficulty: String, trace: String, expected: String): String
    external fun nativeRunReport(session: Long, startedNs: Long): String?

    /** Full debug snapshot (scene + renderer diagnostics); blocks up to two seconds. */
    external fun nativeDebugJson(): String?

    /** Forwards one motion event; Rust reads action, pointer, position and `eventTimeNanos`. */
    external fun nativeTouch(event: MotionEvent)
}
