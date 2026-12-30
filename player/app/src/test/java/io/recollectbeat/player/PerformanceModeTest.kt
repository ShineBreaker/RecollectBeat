package io.recollectbeat.player

import android.content.SharedPreferences
import org.junit.Assert.assertEquals
import org.junit.Test

/** 性能保护三档的持久化键与调试统计位域解码。 */
class PerformanceModeTest {
    @Test
    fun performance_mode_defaults_to_auto_and_maps_to_native_ids() {
        assertEquals(PerformanceMode.Auto, PlayerSettings().performanceMode)
        assertEquals(0, PerformanceMode.Auto.savedValue)
        assertEquals(1, PerformanceMode.SkipFrameOnly.savedValue)
        assertEquals(2, PerformanceMode.Minimal.savedValue)

        assertEquals(PerformanceMode.Auto, PerformanceMode.fromSaved(0))
        assertEquals(PerformanceMode.SkipFrameOnly, PerformanceMode.fromSaved(1))
        assertEquals(PerformanceMode.Minimal, PerformanceMode.fromSaved(2))
        // 未知编号一律回退自动（与屏幕方向、量表规则相同）。
        for (bad in listOf(-1, 3, 255)) {
            assertEquals(PerformanceMode.Auto, PerformanceMode.fromSaved(bad))
        }
    }

    @Test
    fun performance_mode_round_trips_through_the_performance_mode_key() {
        val prefs = InMemorySharedPreferences()
        PlayerSettings().copy(performanceMode = PerformanceMode.SkipFrameOnly).saveTo(prefs)
        assertEquals(1, prefs.getInt("performance_mode", -1))
        assertEquals(
            PerformanceMode.SkipFrameOnly,
            PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }.performanceMode,
        )

        PlayerSettings().copy(performanceMode = PerformanceMode.Minimal).saveTo(prefs)
        assertEquals(2, prefs.getInt("performance_mode", -1))
        assertEquals(
            PerformanceMode.Minimal,
            PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }.performanceMode,
        )

        // 从未写过键、或存了未知编号，都回落自动。
        assertEquals(
            PerformanceMode.Auto,
            PlayerSettings.loadFrom(InMemorySharedPreferences()) { _, _ -> emptyList() }.performanceMode,
        )
        val unknown = InMemorySharedPreferences()
        unknown.edit().putInt("performance_mode", 7).apply()
        assertEquals(
            PerformanceMode.Auto,
            PlayerSettings.loadFrom(unknown) { _, _ -> emptyList() }.performanceMode,
        )
    }

    @Test
    fun native_stats_decode_low_byte_tier_and_high_bits_skipped_frames() {
        assertEquals(PerformanceStats(tier = 0, skippedFrames = 0), PerformanceStats.decode(0L))
        assertEquals(PerformanceStats(tier = 2, skippedFrames = 0), PerformanceStats.decode(2L))
        assertEquals(PerformanceStats(tier = 2, skippedFrames = 1), PerformanceStats.decode(0x102L))
        assertEquals(PerformanceStats(tier = 255, skippedFrames = 0), PerformanceStats.decode(0xFFL))
        // 0x102FF：低 8 位档位 255，高位累计跳帧 0x102 = 258。
        assertEquals(
            PerformanceStats(tier = 255, skippedFrames = 258L),
            PerformanceStats.decode(0x102FFL),
        )
    }

    private class InMemorySharedPreferences : SharedPreferences {
        private val values = HashMap<String, Any?>()

        override fun getAll(): MutableMap<String, *> = HashMap(values)

        override fun getString(key: String?, defValue: String?): String? =
            if (key != null && values.containsKey(key)) values[key] as? String else defValue

        override fun getStringSet(key: String?, defValues: MutableSet<String>?): MutableSet<String>? {
            @Suppress("UNCHECKED_CAST")
            return if (key != null && values.containsKey(key)) {
                values[key] as? MutableSet<String> ?: defValues
            } else {
                defValues
            }
        }

        override fun getInt(key: String?, defValue: Int): Int =
            if (key != null && values.containsKey(key)) values[key] as? Int ?: defValue else defValue

        override fun getLong(key: String?, defValue: Long): Long =
            if (key != null && values.containsKey(key)) values[key] as? Long ?: defValue else defValue

        override fun getFloat(key: String?, defValue: Float): Float =
            if (key != null && values.containsKey(key)) values[key] as? Float ?: defValue else defValue

        override fun getBoolean(key: String?, defValue: Boolean): Boolean =
            if (key != null && values.containsKey(key)) values[key] as? Boolean ?: defValue else defValue

        override fun contains(key: String?): Boolean = key != null && values.containsKey(key)

        override fun edit(): SharedPreferences.Editor = object : SharedPreferences.Editor {
            private val updates = HashMap<String, Any?>()
            private val removals = HashSet<String>()
            private var clearAll = false

            override fun putString(key: String?, value: String?): SharedPreferences.Editor =
                putUpdate(key, value)

            override fun putStringSet(key: String?, values: MutableSet<String>?): SharedPreferences.Editor =
                putUpdate(key, values)

            override fun putInt(key: String?, value: Int): SharedPreferences.Editor =
                putUpdate(key, value)

            override fun putLong(key: String?, value: Long): SharedPreferences.Editor =
                putUpdate(key, value)

            override fun putFloat(key: String?, value: Float): SharedPreferences.Editor =
                putUpdate(key, value)

            override fun putBoolean(key: String?, value: Boolean): SharedPreferences.Editor =
                putUpdate(key, value)

            override fun remove(key: String?): SharedPreferences.Editor {
                if (key != null) removals += key
                return this
            }

            override fun clear(): SharedPreferences.Editor {
                clearAll = true
                return this
            }

            override fun commit(): Boolean {
                apply()
                return true
            }

            override fun apply() {
                if (clearAll) values.clear()
                removals.forEach { values.remove(it) }
                values.putAll(updates)
            }

            private fun putUpdate(key: String?, value: Any?): SharedPreferences.Editor {
                if (key != null) updates[key] = value
                return this
            }
        }

        override fun registerOnSharedPreferenceChangeListener(
            listener: SharedPreferences.OnSharedPreferenceChangeListener?,
        ) = Unit

        override fun unregisterOnSharedPreferenceChangeListener(
            listener: SharedPreferences.OnSharedPreferenceChangeListener?,
        ) = Unit
    }
}
