package io.recollectbeat.player

import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

/**
 * Logical playfield -> surface pixel projection, numerically mirroring
 * `crates/rbviewer-core/src/layout.rs` (`PlayfieldProjection::from_view`).
 *
 * [homography] is a 3x3 row-major matrix mapping `(lx, ly, 1)` to clip `(cx, cy, cw)`.
 * All intermediate matrix math runs in Float (matching Rust `f32`); pixel projection divides
 * in Double so foreshortening near the far edge does not amplify Float rounding.
 */
class PlayfieldProjection private constructor(
    val width: Float,
    val height: Float,
    val isPerspective: Boolean,
    val tiltDeg: Float,
    val homography: Array<FloatArray>,
    val uprightSquashY: Float,
    val farHorizonLogicalY: Float,
    val coverBottomY: Float?,
    private val orthoScale: Float,
    private val perspectiveA: Float,
    private val perspectiveHw: Float,
) {
    /** Alias matching the tilted-track terminology used by settings UI. */
    val isTilted: Boolean get() = isPerspective

    /** Project a logical playfield point to physical surface pixels, or `null` behind the camera. */
    fun logicalToPixel(lx: Float, ly: Float): Pair<Float, Float>? {
        val m = homography
        val x = lx.toDouble()
        val y = ly.toDouble()
        val cx = m[0][0].toDouble() * x + m[0][1].toDouble() * y + m[0][2].toDouble()
        val cy = m[1][0].toDouble() * x + m[1][1].toDouble() * y + m[1][2].toDouble()
        val cw = m[2][0].toDouble() * x + m[2][1].toDouble() * y + m[2][2].toDouble()
        if (cw <= 1e-4) return null
        val w = width.coerceAtLeast(1f).toDouble()
        val h = height.coerceAtLeast(1f).toDouble()
        return Pair(((cx / cw + 1.0) * 0.5 * w).toFloat(), ((1.0 - cy / cw) * 0.5 * h).toFloat())
    }

    /** Physical pixels per logical pixel at logical row [ly] (horizontal scale in the tilted pose). */
    fun logicalScaleAt(ly: Float): Float {
        if (!isPerspective) return orthoScale
        val v = (LINE_1P - ly) / HALF_W
        val w = 1.0f + perspectiveA * v
        return if (w <= 1e-4f) 0.0f else perspectiveHw / (HALF_W * w)
    }

    companion object {
        const val PLAY_W = 768f
        const val PLAY_H = 1360f
        const val BORDER_TOP = 80f
        const val BORDER_BOTTOM = 1222f
        const val BORDER_X = 14f
        const val LINE_1P = 1098f
        const val CAMERA_D = 1.20f
        const val HALF_W = 384f
        const val GUARD_RELEASE_DEG = 35f

        private const val DEFAULT_TILT_DEG = 45f
        private const val MIN_TILT_DEG = 0f
        private const val MAX_TILT_DEG = 60f
        private const val DEFAULT_SCENE_SCALE = 1.0f
        private const val MIN_SCENE_SCALE = 0.50f
        private const val MAX_SCENE_SCALE = 1.25f
        private const val LANE_COVER_SCALE = 100f
        private const val MAX_LANE_COVER_RATIO = 0.70f

        /** Mirrors `PlayfieldProjection::from_view` in `crates/rbviewer-core/src/layout.rs`. */
        fun fromView(
            width: Float,
            height: Float,
            tiltEnabled: Boolean,
            tiltDeg: Float,
            laneCoverPercent: Float,
            sceneScale: Float,
            dualPlay: Boolean = false,
            widthFirstInPortrait: Boolean = true,
        ): PlayfieldProjection {
            val w = width.coerceAtLeast(1f)
            val h = height.coerceAtLeast(1f)
            val cleanTilt = if (tiltDeg.isFinite()) {
                tiltDeg.coerceIn(MIN_TILT_DEG, MAX_TILT_DEG)
            } else {
                DEFAULT_TILT_DEG
            }
            val cleanCoverRatio = if (laneCoverPercent.isFinite()) {
                (laneCoverPercent / LANE_COVER_SCALE).coerceIn(0f, MAX_LANE_COVER_RATIO)
            } else {
                0f
            }
            val cleanScale = if (sceneScale.isFinite()) {
                sceneScale.coerceIn(MIN_SCENE_SCALE, MAX_SCENE_SCALE)
            } else {
                DEFAULT_SCENE_SCALE
            }
            val coverBottomY = if (cleanCoverRatio > 0.001f) {
                BORDER_TOP + cleanCoverRatio * (LINE_1P - BORDER_TOP)
            } else {
                null
            }

            val tilted = !dualPlay && tiltEnabled && width > height && cleanTilt > 0.5f
            if (tilted) {
                val theta = cleanTilt.toRadiansF()
                val sinT = sin(theta)
                val cosT = cos(theta)
                val baseHw = min(0.70f * h, 0.44f * w)
                val guard = fitGuard(cleanTilt, baseHw, h)
                val hw = baseHw * guard * cleanScale
                val yJudge = 0.79f * h
                val a = sinT / CAMERA_D
                val cyNorm = LINE_1P / HALF_W
                val w0 = 1.0f + a * cyNorm
                val w1 = -a / HALF_W
                val ax = 2.0f * hw / w
                val ky = 1.0f - 2.0f * yJudge / h
                val by = 2.0f * hw * cosT / h
                val homography = arrayOf(
                    floatArrayOf(ax / HALF_W, 0.0f, -ax),
                    floatArrayOf(0.0f, ky * w1 - by / HALF_W, ky * w0 + by * cyNorm),
                    floatArrayOf(0.0f, w1, w0),
                )
                val horizonDenominator = hw * cosT - yJudge * a
                val farHorizonLogicalY = if (horizonDenominator > 1e-6f) {
                    val vTop = yJudge / horizonDenominator
                    (LINE_1P - HALF_W * vTop).coerceIn(-3000.0f, BORDER_TOP)
                } else {
                    -3000.0f
                }
                return PlayfieldProjection(
                    width = width,
                    height = height,
                    isPerspective = true,
                    tiltDeg = cleanTilt,
                    homography = homography,
                    uprightSquashY = 1.0f - 0.20f * (1.0f - cosT),
                    farHorizonLogicalY = farHorizonLogicalY,
                    coverBottomY = coverBottomY,
                    orthoScale = 0.0f,
                    perspectiveA = a,
                    perspectiveHw = hw,
                )
            }

            // Flat 2D pose: portrait keeps WidthFirst (or Letterbox when requested) and ignores
            // sceneScale; landscape always centres a Letterbox scaled by sceneScale.
            val widthFirst = width <= height && widthFirstInPortrait
            val scaleBase = if (widthFirst) w / PLAY_W else min(w / PLAY_W, h / PLAY_H)
            val panelW = PLAY_W * scaleBase
            val panelH = PLAY_H * scaleBase
            var scale = scaleBase
            var ox = (w - panelW) * 0.5f
            var oy = when {
                !widthFirst -> (h - panelH) * 0.5f
                panelH <= h -> (h - panelH) * 0.5f
                else -> h - panelH
            }
            if (width > height) {
                scale *= cleanScale
                ox = (w - PLAY_W * scale) * 0.5f
                oy = (h - PLAY_H * scale) * 0.5f
            }
            val scaleX = 2.0f * scale / w
            val scaleY = -2.0f * scale / h
            val offX = 2.0f * ox / w - 1.0f
            val offY = 1.0f - 2.0f * oy / h
            return PlayfieldProjection(
                width = width,
                height = height,
                isPerspective = false,
                tiltDeg = 0.0f,
                homography = arrayOf(
                    floatArrayOf(scaleX, 0.0f, offX),
                    floatArrayOf(0.0f, scaleY, offY),
                    floatArrayOf(0.0f, 0.0f, 1.0f),
                ),
                uprightSquashY = 1.0f,
                farHorizonLogicalY = BORDER_TOP,
                coverBottomY = coverBottomY,
                orthoScale = scale,
                perspectiveA = 0.0f,
                perspectiveHw = 0.0f,
            )
        }

        /** Small-tilt guard from `layout.rs`; continuous and non-decreasing on 0..35, then 1.0. */
        internal fun fitGuard(tiltDeg: Float, baseHw: Float, height: Float): Float {
            if (tiltDeg >= GUARD_RELEASE_DEG) return 1.0f
            val theta = tiltDeg.toRadiansF()
            val vTop = (LINE_1P - BORDER_TOP) / HALF_W
            val wTop = 1.0f + sin(theta) * vTop / CAMERA_D
            val cosT = cos(theta)
            val exact = (0.75f * height * wTop) / (vTop * cosT * baseHw)
            val atZero = min(0.75f * height / (vTop * baseHw), 1.0f)
            val t = smoothstep(0f, GUARD_RELEASE_DEG, tiltDeg)
            val eased = atZero + (1.0f - atZero) * t
            return min(eased, min(exact, 1.0f))
        }

        private fun Float.toRadiansF(): Float = this * (Math.PI.toFloat() / 180.0f)

        private fun smoothstep(edge0: Float, edge1: Float, x: Float): Float {
            val t = ((x - edge0) / (edge1 - edge0)).coerceIn(0.0f, 1.0f)
            return t * t * (3.0f - 2.0f * t)
        }
    }
}
