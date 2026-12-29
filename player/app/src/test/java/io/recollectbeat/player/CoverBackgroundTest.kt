package io.recollectbeat.player

import android.content.SharedPreferences
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class CoverBackgroundTest {

    @Test
    fun cover_settings_defaults_persist_and_clamp() {
        val defaults = PlayerSettings.loadFrom(Prefs()) { _, _ -> emptyList() }
        assertTrue(defaults.coverBackgroundEnabled)
        assertEquals(1.0f, defaults.bgBrightness, 0f)
        assertEquals(0, defaults.bgBlur)
        assertEquals(0.5f, defaults.stageOpacity, 0f)
        assertEquals(-1, defaults.backgroundStyle)
        assertEquals(-2, COVER_BACKGROUND_STYLE_INT)

        val prefs = Prefs()
        val custom = PlayerSettings().copy(
            coverBackgroundEnabled = false,
            bgBrightness = 0.72f,
            bgBlur = 14,
            stageOpacity = 0.35f,
            backgroundStyle = -1,
        )
        custom.saveTo(prefs)
        assertEquals(false, prefs.getBoolean("cover_background_enabled", true))
        assertEquals(0.72f, prefs.getFloat("bg_brightness", 0f), 0f)
        assertEquals(14, prefs.getInt("bg_blur", -1))
        assertEquals(0.35f, prefs.getFloat("stage_opacity", 0f), 0f)

        val loaded = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertFalse(loaded.coverBackgroundEnabled)
        assertEquals(0.72f, loaded.bgBrightness, 0f)
        assertEquals(14, loaded.bgBlur)
        assertEquals(0.35f, loaded.stageOpacity, 0f)

        prefs.edit()
            .putFloat("bg_brightness", 3.5f)
            .putInt("bg_blur", 99)
            .putFloat("stage_opacity", -1f)
            .apply()
        val high = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertEquals(1.0f, high.bgBrightness, 0f)
        assertEquals(25, high.bgBlur)
        assertEquals(0.0f, high.stageOpacity, 0f)

        for (bad in listOf(Float.NaN, Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY)) {
            prefs.edit().putFloat("bg_brightness", bad).putFloat("stage_opacity", bad).apply()
            val s = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
            assertEquals(1.0f, s.bgBrightness, 0f)
            assertEquals(0.5f, s.stageOpacity, 0f)
        }

        PlayerSettings(bgBrightness = -2f, bgBlur = -9, stageOpacity = 5f).saveTo(prefs)
        assertEquals(0.0f, prefs.getFloat("bg_brightness", 1f), 0f)
        assertEquals(0, prefs.getInt("bg_blur", -1))
        assertEquals(1.0f, prefs.getFloat("stage_opacity", 0f), 0f)
    }

    @Test
    fun blur_radius_is_zero_at_level_zero_and_scales_safely() {
        assertEquals(0, coverBlurPixelRadius(0, 1024))
        assertEquals(0, coverBlurPixelRadius(-5, 1024))
        assertEquals(0, coverBlurPixelRadius(10, 0))
        val r1 = coverBlurPixelRadius(1, 1024)
        val r10 = coverBlurPixelRadius(10, 1024)
        val r25 = coverBlurPixelRadius(25, 1024)
        assertTrue(r1 in 1..10)
        assertTrue(r1 < r10 && r10 < r25)
        assertEquals(50, r25)
        assertTrue(coverBlurPixelRadius(25, 32) <= 4)
    }

    @Test
    fun box_blur_preserves_flat_colour_leaves_input_and_spreads_impulse() {
        val flat = ByteArray(8 * 8 * 4)
        for (i in flat.indices step 4) {
            flat[i] = 100
            flat[i + 1] = 150.toByte()
            flat[i + 2] = 200.toByte()
            flat[i + 3] = 255.toByte()
        }
        val before = flat.copyOf()
        val flatOut = blurCoverRgba(flat, 8, 8, radius = 6)
        assertArrayEquals(flat, flatOut)
        assertArrayEquals(before, flat)

        // Level 0 / zero radius skips the copy entirely.
        assertSame(flat, blurCoverRgba(flat, 8, 8, radius = 0))

        // A single bright pixel spreads outward and dims the peak.
        val impulse = ByteArray(13 * 13 * 4)
        val centre = (6 * 13 + 6) * 4
        impulse[centre] = 255.toByte()
        impulse[centre + 1] = 255.toByte()
        impulse[centre + 2] = 255.toByte()
        impulse[centre + 3] = 255.toByte()
        val spread = blurCoverRgba(impulse, 13, 13, radius = 2)
        val peakAfter = spread[centre].toInt() and 0xFF
        assertTrue("peak should dim after blur, was $peakAfter", peakAfter in 1 until 255)
        val adjacent = spread[((6 * 13) + 7) * 4].toInt() and 0xFF
        assertTrue("neighbour should gain energy, was $adjacent", adjacent > 0)
        // Two box-blur rounds with radius 2 support a 4px radius box; (0,0) is 6px away and stays 0.
        assertEquals(0, spread[0].toInt() and 0xFF)
    }

    @Test
    fun blur_checks_cancellation_callback_between_passes() {
        val pixels = ByteArray(32 * 32 * 4)
        var calls = 0
        val thrown = try {
            blurCoverRgba(pixels, 32, 32, radius = 4) {
                calls++
                throw IllegalStateException("cancelled")
            }
            false
        } catch (expected: IllegalStateException) {
            true
        }
        assertTrue(thrown)
        assertEquals(1, calls)
    }

    private class Prefs : SharedPreferences {
        private val map = mutableMapOf<String, Any?>()

        override fun getAll(): MutableMap<String, *> = map.toMutableMap()
        override fun getString(key: String?, defValue: String?): String? =
            (map[key] as? String) ?: defValue
        override fun getStringSet(key: String?, defValues: MutableSet<String>?): MutableSet<String>? =
            defValues
        override fun getInt(key: String?, defValue: Int): Int = (map[key] as? Int) ?: defValue
        override fun getLong(key: String?, defValue: Long): Long = (map[key] as? Long) ?: defValue
        override fun getFloat(key: String?, defValue: Float): Float = (map[key] as? Float) ?: defValue
        override fun getBoolean(key: String?, defValue: Boolean): Boolean =
            (map[key] as? Boolean) ?: defValue
        override fun contains(key: String?): Boolean = map.containsKey(key)
        override fun edit(): SharedPreferences.Editor = Editor()
        override fun registerOnSharedPreferenceChangeListener(
            listener: SharedPreferences.OnSharedPreferenceChangeListener?,
        ) = Unit
        override fun unregisterOnSharedPreferenceChangeListener(
            listener: SharedPreferences.OnSharedPreferenceChangeListener?,
        ) = Unit

        private inner class Editor : SharedPreferences.Editor {
            private val updates = mutableMapOf<String, Any?>()
            override fun putString(key: String?, value: String?): SharedPreferences.Editor =
                apply { updates[key!!] = value }
            override fun putStringSet(
                key: String?,
                values: MutableSet<String>?,
            ): SharedPreferences.Editor = apply { updates[key!!] = values }
            override fun putInt(key: String?, value: Int): SharedPreferences.Editor =
                apply { updates[key!!] = value }
            override fun putLong(key: String?, value: Long): SharedPreferences.Editor =
                apply { updates[key!!] = value }
            override fun putFloat(key: String?, value: Float): SharedPreferences.Editor =
                apply { updates[key!!] = value }
            override fun putBoolean(key: String?, value: Boolean): SharedPreferences.Editor =
                apply { updates[key!!] = value }
            override fun remove(key: String?): SharedPreferences.Editor =
                apply { updates[key!!] = null }
            override fun clear(): SharedPreferences.Editor = apply { updates.clear() }
            override fun commit(): Boolean {
                apply()
                return true
            }
            override fun apply() {
                for ((k, v) in updates) {
                    if (v == null) map.remove(k) else map[k] = v
                }
            }
        }
    }
}
