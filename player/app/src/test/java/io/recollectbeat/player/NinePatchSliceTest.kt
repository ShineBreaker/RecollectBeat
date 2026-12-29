package io.recollectbeat.player

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NinePatchSliceTest {

    private fun assertCapAspectPreserved(geometry: HorizontalSliceGeometry, srcHeight: Int) {
        val expectedCapHeight = geometry.dstCapWidth * srcHeight.toFloat() / geometry.srcCapWidth
        assertTrue(
            "cap aspect drift should stay within one-pixel rounding",
            abs(geometry.dstHeight - expectedCapHeight) <= 1f,
        )
    }

    @Test
    fun wide_button_preserves_cap_aspect_and_splits_center_strip() {
        val geometry = computeHorizontalSliceGeometry(
            srcWidth = 460,
            srcHeight = 160,
            dstWidth = 620,
            dstHeight = 84,
        )
        assertNotNull(geometry)
        geometry!!
        assertEquals(113, geometry.srcCapWidth)
        assertEquals(234, geometry.srcCenterWidth)
        assertEquals(0, geometry.dstTop)
        assertEquals(84, geometry.dstHeight)
        assertEquals(59, geometry.dstCapWidth)
        assertEquals(502, geometry.dstCenterWidth)
        assertEquals(620, 2 * geometry.dstCapWidth + geometry.dstCenterWidth)
        assertTrue(geometry.dstCenterWidth > 0)
        assertCapAspectPreserved(geometry, 160)
    }

    @Test
    fun native_aspect_button_keeps_proportional_slices() {
        val geometry = computeHorizontalSliceGeometry(
            srcWidth = 460,
            srcHeight = 160,
            dstWidth = 230,
            dstHeight = 80,
        )
        assertNotNull(geometry)
        geometry!!
        assertEquals(113, geometry.srcCapWidth)
        assertEquals(234, geometry.srcCenterWidth)
        assertEquals(0, geometry.dstTop)
        assertEquals(80, geometry.dstHeight)
        assertEquals(57, geometry.dstCapWidth)
        assertEquals(116, geometry.dstCenterWidth)
        assertEquals(230, 2 * geometry.dstCapWidth + geometry.dstCenterWidth)
        assertCapAspectPreserved(geometry, 160)
    }

    @Test
    fun compact_narrow_button_fits_full_height_with_small_center_strip() {
        val geometry = computeHorizontalSliceGeometry(
            srcWidth = 448,
            srcHeight = 148,
            dstWidth = 156,
            dstHeight = 88,
        )
        assertNotNull(geometry)
        geometry!!
        assertEquals(110, geometry.srcCapWidth)
        assertEquals(228, geometry.srcCenterWidth)
        assertEquals(0, geometry.dstTop)
        assertEquals(88, geometry.dstHeight)
        assertEquals(65, geometry.dstCapWidth)
        assertEquals(26, geometry.dstCenterWidth)
        assertEquals(156, 2 * geometry.dstCapWidth + geometry.dstCenterWidth)
        assertCapAspectPreserved(geometry, 148)
    }

    @Test
    fun extra_narrow_square_button_keeps_caps_undistorted_and_centered() {
        val geometry = computeHorizontalSliceGeometry(
            srcWidth = 460,
            srcHeight = 160,
            dstWidth = 80,
            dstHeight = 80,
        )
        assertNotNull(geometry)
        geometry!!
        assertEquals(40, geometry.dstCapWidth)
        assertEquals(0, geometry.dstCenterWidth)
        assertEquals(80, 2 * geometry.dstCapWidth + geometry.dstCenterWidth)
        assertTrue(geometry.dstTop > 0)
        assertTrue(geometry.dstHeight < 80)
        assertEquals(57, geometry.dstHeight)
        assertEquals(11, geometry.dstTop)
        assertCapAspectPreserved(geometry, 160)
    }

    @Test
    fun zero_or_negative_dimensions_return_null() {
        assertNull(computeHorizontalSliceGeometry(0, 160, 100, 40))
        assertNull(computeHorizontalSliceGeometry(460, 0, 100, 40))
        assertNull(computeHorizontalSliceGeometry(460, 160, 0, 40))
        assertNull(computeHorizontalSliceGeometry(460, 160, 100, 0))
        assertNull(computeHorizontalSliceGeometry(-1, 160, 100, 40))
        assertNull(computeHorizontalSliceGeometry(460, -1, 100, 40))
        assertNull(computeHorizontalSliceGeometry(460, 160, -1, 40))
        assertNull(computeHorizontalSliceGeometry(460, 160, 100, -1))
    }
}
