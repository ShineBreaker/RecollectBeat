package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ResultNumbersLayoutTest {
    private val anchorX = 333f
    private val leftLimit = 110f
    private val rightLimit = 376f

    @Test
    fun scoresUpTo9999KeepTheOriginalFourDigitPad() {
        val layout = scoreDigitLayout(0)
        assertEquals(4, layout.digits)
        assertEquals(36f, layout.width, 0f)
        assertEquals(50f, layout.height, 0f)
        assertEquals(36f, layout.stride, 0f)
        assertTrue(layout.pad)
        assertEquals(layout, scoreDigitLayout(9999))
    }

    @Test
    fun scoresAbove9999StayRightAlignedWithoutCoveringLabelOrClipping() {
        val scores = listOf(10000, 99999, 100000, 999999, 1000000, 9999999, 12345678, 999999999, Int.MAX_VALUE)
        for (score in scores) {
            val layout = scoreDigitLayout(score)
            val digits = score.coerceAtLeast(0).toString().length
            assertEquals(digits, layout.digits)
            assertFalse(layout.pad)
            assertEquals(layout.width, layout.stride, 0f)
            val left = anchorX - (layout.digits - 0.5f) * layout.width
            val right = anchorX + layout.width / 2f
            assertTrue("score $score left=$left must clear label", left >= leftLimit - 1e-3f)
            assertTrue("score $score right=$right must stay inside panel", right <= rightLimit + 1e-3f)
            assertTrue("score $score width must be positive", layout.width > 0f)
            assertEquals(layout.width * 50f / 36f, layout.height, 1e-4f)
            assertTrue("score $score height must not exceed the base digits", layout.height <= 50f)
        }
        assertEquals(36f, scoreDigitLayout(99999).width, 0f)
        assertEquals(36f, scoreDigitLayout(999999).width, 0f)
        assertTrue(scoreDigitLayout(9999999).width < 36f)
    }

    @Test
    fun largeScoresRollToTheirFullValue() {
        assertEquals(123456, resultCount(123456, 19))
        assertEquals(0, resultCount(123456, 0))
        assertEquals(0, resultCount(0, 19))
        assertEquals(Int.MAX_VALUE, resultCount(Int.MAX_VALUE, 19))
    }
}
