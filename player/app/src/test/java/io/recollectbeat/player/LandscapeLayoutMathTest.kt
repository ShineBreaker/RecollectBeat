package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LandscapeLayoutMathTest {

    private val cardAspect = 322f / 152f

    private fun assertCardAspect(metrics: LandscapeCardGridMetrics) {
        assertTrue(metrics.cardWidth > 0f)
        assertTrue(metrics.cardHeight > 0f)
        assertEquals(cardAspect, metrics.cardWidth / metrics.cardHeight, 1e-4f)
        assertTrue(metrics.rowGap >= 0f)
        assertTrue(metrics.columnGap >= 0f)
        assertTrue(metrics.topPadding >= 0f)
        assertTrue(metrics.bottomPadding >= 0f)
    }

    @Test
    fun phone_landscape_height_220_produces_two_rows_with_exact_card_ratio() {
        val m = computeLandscapeCardGridMetrics(availWidth = 720f, availHeight = 220f)
        assertEquals(2, m.rows)
        assertCardAspect(m)
        assertEquals((154f - 152f) / 152f, m.rowGap / m.cardHeight, 1e-4f)
        assertEquals((328f - 322f) / 322f, m.columnGap / m.cardWidth, 1e-4f)
        assertTrue(m.gridContentHeight <= 220f + 0.5f)
    }

    @Test
    fun compact_height_110_produces_one_row_with_positive_sizes_and_gaps() {
        val m = computeLandscapeCardGridMetrics(availWidth = 640f, availHeight = 110f)
        assertEquals(1, m.rows)
        assertCardAspect(m)
        assertEquals(0f, (m.rows - 1) * m.rowGap, 1e-4f)
        assertTrue(m.gridContentHeight <= 110f + 0.5f)
    }

    @Test
    fun tablet_height_600_produces_three_to_four_rows_with_exact_card_ratio() {
        val m = computeLandscapeCardGridMetrics(availWidth = 1100f, availHeight = 600f)
        assertTrue(m.rows in 3..4)
        assertCardAspect(m)
        assertTrue(m.gridContentHeight <= 600f + 0.5f)

        val m3 = computeLandscapeCardGridMetrics(availWidth = 900f, availHeight = 360f)
        assertEquals(3, m3.rows)
        assertCardAspect(m3)
    }

    @Test
    fun width_constrained_tablet_still_preserves_ratio_and_fits_height() {
        val m = computeLandscapeCardGridMetrics(availWidth = 420f, availHeight = 600f)
        assertCardAspect(m)
        assertTrue(m.cardWidth <= 322f + 1e-3f)
        assertTrue(m.gridContentHeight <= 600f + 0.5f)
    }

    @Test
    fun row_thresholds_and_degenerate_inputs_stay_safe() {
        assertEquals(1, computeLandscapeCardGridMetrics(700f, 149.9f).rows)
        assertEquals(2, computeLandscapeCardGridMetrics(700f, 150f).rows)
        assertEquals(2, computeLandscapeCardGridMetrics(700f, 319.9f).rows)
        assertEquals(3, computeLandscapeCardGridMetrics(700f, 320f).rows)

        val tiny = computeLandscapeCardGridMetrics(availWidth = 10f, availHeight = 20f, scrollbarReserve = 24f)
        assertEquals(1, tiny.rows)
        assertCardAspect(tiny)
    }

    @Test
    fun explicit_arcade_pitch_matches_default_pitch() {
        val defaults = computeLandscapeCardGridMetrics(availWidth = 760f, availHeight = 235f)
        val explicit = computeLandscapeCardGridMetrics(
            availWidth = 760f,
            availHeight = 235f,
            scrollbarReserve = 24f,
            columnPitch = MenuMovies.cardPitch.first,
            rowPitch = MenuMovies.cardPitch.second,
        )
        assertEquals(defaults.rows, explicit.rows)
        assertEquals(defaults.cardWidth, explicit.cardWidth, 1e-4f)
        assertEquals(defaults.cardHeight, explicit.cardHeight, 1e-4f)
        assertEquals(defaults.columnGap, explicit.columnGap, 1e-4f)
        assertEquals(defaults.rowGap, explicit.rowGap, 1e-4f)
    }
}
