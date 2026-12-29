package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayfieldProjectionTest {

    @Test
    fun tilted_45_judge_line_maps_to_reference_pixel() {
        val proj = PlayfieldProjection.fromView(
            width = 1600f,
            height = 720f,
            tiltEnabled = true,
            tiltDeg = 45f,
            laneCoverPercent = 0f,
            sceneScale = 1.0f,
        )
        assertTrue(proj.isPerspective)
        assertTrue(proj.isTilted)
        assertEquals(45f, proj.tiltDeg, 0f)

        val judge = proj.logicalToPixel(384f, 1098f)
        assertNotNull(judge)
        assertEquals(800.0, judge!!.first.toDouble(), 0.01)
        assertEquals(568.8, judge.second.toDouble(), 0.01)

        // Outer track rails (logical x = 0 and x = 768) converge at camera slope 1 / CAMERA_D.
        val topLeft = proj.logicalToPixel(0f, PlayfieldProjection.BORDER_TOP)!!
        val botLeft = proj.logicalToPixel(0f, PlayfieldProjection.LINE_1P)!!
        val slopeLeft = kotlin.math.abs(botLeft.first - topLeft.first) /
            kotlin.math.abs(botLeft.second - topLeft.second)
        assertEquals(0.8333f, slopeLeft, 1e-3f)

        val topRight = proj.logicalToPixel(768f, PlayfieldProjection.BORDER_TOP)!!
        val botRight = proj.logicalToPixel(768f, PlayfieldProjection.LINE_1P)!!
        val slopeRight = kotlin.math.abs(botRight.first - topRight.first) /
            kotlin.math.abs(botRight.second - topRight.second)
        assertEquals(0.8333f, slopeRight, 1e-3f)

        // Far track edge (BORDER_TOP = 80) stays inside the screen.
        val far = proj.logicalToPixel(384f, PlayfieldProjection.BORDER_TOP)!!
        assertTrue("far edge y=${far.second} must be on screen", far.second > 0f && far.second < 720f)
        assertTrue(far.second < judge.second)

        // Foreshortening: nearer rows have larger horizontal scale than distant rows.
        assertTrue(proj.logicalScaleAt(PlayfieldProjection.LINE_1P) > proj.logicalScaleAt(PlayfieldProjection.BORDER_TOP))
        assertEquals(504.0 / 384.0, proj.logicalScaleAt(PlayfieldProjection.LINE_1P).toDouble(), 1e-4)
        assertEquals(-3000.0f, proj.farHorizonLogicalY, 0f)
        assertTrue(proj.uprightSquashY > 0.9f && proj.uprightSquashY < 1.0f)
    }

    @Test
    fun fit_guard_matches_rust_reference_and_is_monotonic() {
        val baseHw = 504f // min(0.70 * 720, 0.44 * 1600)
        assertEquals(0.4041538f, PlayfieldProjection.fitGuard(0f, baseHw, 720f), 1e-5f)
        assertEquals(0.6386705f, PlayfieldProjection.fitGuard(15f, baseHw, 720f), 1e-5f)
        assertEquals(1.0f, PlayfieldProjection.fitGuard(35f, baseHw, 720f), 0f)
        assertEquals(1.0f, PlayfieldProjection.fitGuard(45f, baseHw, 720f), 0f)
        assertEquals(1.0f, PlayfieldProjection.fitGuard(60f, baseHw, 720f), 0f)

        var prevGuard = 0f
        var prevJudgeWidth = 0f
        var maxWidthStep = 0f
        for (i in 0..600) {
            val tilt = i * 0.1f
            val guard = PlayfieldProjection.fitGuard(tilt.coerceIn(0f, 35f), baseHw, 720f)
            assertTrue("fitGuard non-monotonic at $tilt: $guard < $prevGuard", guard >= prevGuard - 1e-6f)
            prevGuard = guard

            val proj = PlayfieldProjection.fromView(1600f, 720f, true, tilt, 0f, 1f)
            val left = proj.logicalToPixel(0f, PlayfieldProjection.LINE_1P)!!
            val right = proj.logicalToPixel(PlayfieldProjection.PLAY_W, PlayfieldProjection.LINE_1P)!!
            val judgeWidth = right.first - left.first
            if (i > 0) {
                assertTrue("judge width decreased at $tilt: $judgeWidth < $prevJudgeWidth", judgeWidth + 1e-2f >= prevJudgeWidth)
                maxWidthStep = maxOf(maxWidthStep, judgeWidth - prevJudgeWidth)
            }
            prevJudgeWidth = judgeWidth
            if (proj.isPerspective) {
                val judgeY = proj.logicalToPixel(384f, PlayfieldProjection.LINE_1P)!!.second
                assertEquals(0.79f * 720f, judgeY, 0.1f)
                val topY = proj.logicalToPixel(384f, PlayfieldProjection.BORDER_TOP)!!.second
                assertTrue("BORDER_TOP left screen at $tilt: $topY", topY >= 0.04f * 720f - 0.5f)
            }
        }
        assertTrue("judge width jumped by $maxWidthStep px", maxWidthStep < 10f)
    }

    @Test
    fun landscape_flat_pose_uses_letterbox_times_scene_scale_centered() {
        val proj = PlayfieldProjection.fromView(1600f, 720f, false, 45f, 0f, 1.2f)
        assertFalse(proj.isPerspective)
        assertFalse(proj.isTilted)
        assertEquals(0f, proj.tiltDeg, 0f)
        assertEquals(PlayfieldProjection.BORDER_TOP, proj.farHorizonLogicalY, 0f)

        val expectedScale = minOf(1600f / 768f, 720f / 1360f) * 1.2f
        assertEquals(expectedScale, proj.logicalScaleAt(680f), 1e-5f)
        val left = proj.logicalToPixel(0f, 680f)!!
        val right = proj.logicalToPixel(768f, 680f)!!
        assertEquals(1600f, left.first + right.first, 1e-2f)
        assertEquals(768f * expectedScale, right.first - left.first, 1e-2f)
        val center = proj.logicalToPixel(384f, 680f)!!
        assertEquals(800f, center.first, 1e-2f)
        assertEquals(360f, center.second, 1e-2f)
    }

    @Test
    fun portrait_width_first_ignores_scene_scale_and_never_tilts() {
        val a = PlayfieldProjection.fromView(1080f, 2340f, true, 45f, 0f, 1.25f)
        val b = PlayfieldProjection.fromView(1080f, 2340f, true, 45f, 0f, 0.5f, widthFirstInPortrait = true)
        assertFalse(a.isPerspective)
        assertFalse(b.isPerspective)
        val scale = 1080f / 768f
        assertEquals(scale, a.logicalScaleAt(600f), 1e-5f)
        assertEquals(a.logicalToPixel(300f, 700f)!!.first, b.logicalToPixel(300f, 700f)!!.first, 1e-4f)
        assertEquals(a.logicalToPixel(300f, 700f)!!.second, b.logicalToPixel(300f, 700f)!!.second, 1e-4f)
        assertEquals(0f, a.logicalToPixel(0f, 0f)!!.first, 1e-3f)
        assertEquals(1080f, a.logicalToPixel(768f, 0f)!!.first, 1e-2f)

        // Portrait WidthFirst=false (Letterbox) also works via the projection matrix.
        val letter = PlayfieldProjection.fromView(1080f, 2340f, false, 45f, 0f, 1f, widthFirstInPortrait = false)
        val l = letter.logicalToPixel(0f, 680f)!!
        val r = letter.logicalToPixel(768f, 680f)!!
        val expectedLetterScale = minOf(1080f / 768f, 2340f / 1360f)
        assertEquals(768f * expectedLetterScale, r.first - l.first, 1e-2f)
        assertEquals(1170f, letter.logicalToPixel(384f, 680f)!!.second, 1e-2f)
    }

    @Test
    fun dual_play_forces_flat_2d_even_in_landscape_with_tilt_enabled() {
        val dual = PlayfieldProjection.fromView(1600f, 720f, true, 45f, 20f, 1.0f, dualPlay = true)
        assertFalse(dual.isPerspective)
        assertFalse(dual.isTilted)

        val zeroTilt = PlayfieldProjection.fromView(1600f, 720f, true, 0f, 0f, 1f)
        assertFalse(zeroTilt.isPerspective)
        val tinyTilt = PlayfieldProjection.fromView(1600f, 720f, true, 0.5f, 0f, 1f)
        assertFalse(tinyTilt.isPerspective)
    }

    @Test
    fun lane_cover_bottom_y_matches_rust_threshold_and_clamping() {
        assertNull(PlayfieldProjection.fromView(1600f, 720f, true, 45f, 0f, 1f).coverBottomY)
        assertNull(PlayfieldProjection.fromView(1600f, 720f, true, 45f, -5f, 1f).coverBottomY)
        assertNull(PlayfieldProjection.fromView(1600f, 720f, true, 45f, Float.NaN, 1f).coverBottomY)
        assertNull(PlayfieldProjection.fromView(1600f, 720f, true, 45f, 0.1f, 1f).coverBottomY)

        assertNotNull(PlayfieldProjection.fromView(1600f, 720f, true, 45f, 0.2f, 1f).coverBottomY)
        val half = PlayfieldProjection.fromView(1600f, 720f, true, 45f, 50f, 1f).coverBottomY!!
        assertEquals(PlayfieldProjection.BORDER_TOP + 0.5f * (PlayfieldProjection.LINE_1P - PlayfieldProjection.BORDER_TOP), half, 1e-3f)

        val clamped = PlayfieldProjection.fromView(1600f, 720f, true, 45f, 120f, 1f).coverBottomY!!
        val expectedMax = PlayfieldProjection.BORDER_TOP + 0.70f * (PlayfieldProjection.LINE_1P - PlayfieldProjection.BORDER_TOP)
        assertEquals(expectedMax, clamped, 1e-3f)
        assertTrue(PlayfieldProjection.fromView(1600f, 720f, true, 45f, 999f, 1f).isPerspective)
    }

    @Test
    fun non_finite_and_out_of_range_inputs_fall_back_to_sanitized_pose() {
        val nanTilt = PlayfieldProjection.fromView(1600f, 720f, true, Float.NaN, 0f, 1f)
        assertTrue(nanTilt.isPerspective)
        assertEquals(45f, nanTilt.tiltDeg, 0f)

        val infScale = PlayfieldProjection.fromView(1600f, 720f, false, 45f, 0f, Float.POSITIVE_INFINITY)
        val defaultScale = PlayfieldProjection.fromView(1600f, 720f, false, 45f, 0f, 1.0f)
        assertEquals(
            defaultScale.logicalToPixel(384f, 680f)!!.first,
            infScale.logicalToPixel(384f, 680f)!!.first,
            1e-3f,
        )

        val minScale = PlayfieldProjection.fromView(1600f, 720f, false, 45f, 0f, 0.01f)
        val maxScale = PlayfieldProjection.fromView(1600f, 720f, false, 45f, 0f, 99f)
        assertEquals(0.5f, minScale.logicalScaleAt(680f) / minOf(1600f / 768f, 720f / 1360f), 1e-5f)
        assertEquals(1.25f, maxScale.logicalScaleAt(680f) / minOf(1600f / 768f, 720f / 1360f), 1e-5f)
    }
}
