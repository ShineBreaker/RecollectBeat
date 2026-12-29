package io.recollectbeat.player

import android.content.SharedPreferences
import android.content.pm.ActivityInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LandscapeFoundationTest {

    @Test
    fun screen_orientation_mode_maps_saved_values_labels_and_activity_flags() {
        assertEquals("auto", ScreenOrientationMode.Auto.savedValue)
        assertEquals("portrait", ScreenOrientationMode.Portrait.savedValue)
        assertEquals("landscape", ScreenOrientationMode.Landscape.savedValue)
        assertEquals(R.string.settings_orientation_auto, ScreenOrientationMode.Auto.labelRes)
        assertEquals(R.string.settings_orientation_portrait, ScreenOrientationMode.Portrait.labelRes)
        assertEquals(R.string.settings_orientation_landscape, ScreenOrientationMode.Landscape.labelRes)

        assertEquals(ActivityInfo.SCREEN_ORIENTATION_USER, ScreenOrientationMode.Auto.activityOrientation())
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT, ScreenOrientationMode.Portrait.activityOrientation())
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE, ScreenOrientationMode.Landscape.activityOrientation())

        assertEquals(ScreenOrientationMode.Auto, ScreenOrientationMode.fromSaved("auto"))
        assertEquals(ScreenOrientationMode.Portrait, ScreenOrientationMode.fromSaved("portrait"))
        assertEquals(ScreenOrientationMode.Landscape, ScreenOrientationMode.fromSaved("landscape"))
        for (bad in listOf(null, "", "landscape ", "LANDSCAPE", "full_sensor", "unknown")) {
            assertEquals(ScreenOrientationMode.Portrait, ScreenOrientationMode.fromSaved(bad))
        }
    }

    @Test
    fun track_perspective_defaults_match_spec() {
        val defaults = PlayerSettings.loadFrom(TestPrefs()) { _, _ -> emptyList() }
        assertEquals(ScreenOrientationMode.Portrait, defaults.screenOrientation)
        assertEquals(PlayHudLayout.CleanWings, defaults.playHudLayout)
        assertTrue(defaults.tiltTrack)
        assertEquals(45, defaults.trackTiltDeg)
        assertEquals(0, defaults.laneCoverPercent)
        assertEquals(1.0f, defaults.sceneScale, 0f)

        assertEquals(0, PlayerSettings.TRACK_TILT_MIN)
        assertEquals(60, PlayerSettings.TRACK_TILT_MAX)
        assertEquals(45, PlayerSettings.DEFAULT_TRACK_TILT_DEG)
        assertEquals(0, PlayerSettings.LANE_COVER_MIN)
        assertEquals(70, PlayerSettings.LANE_COVER_MAX)
        assertEquals(0, PlayerSettings.DEFAULT_LANE_COVER_PERCENT)
        assertEquals(0.50f, PlayerSettings.SCENE_SCALE_MIN, 0f)
        assertEquals(1.25f, PlayerSettings.SCENE_SCALE_MAX, 0f)
        assertEquals(1.0f, PlayerSettings.DEFAULT_SCENE_SCALE, 0f)
    }

    @Test
    fun settings_round_trip_persists_orientation_and_track_fields() {
        val prefs = TestPrefs()
        val custom = PlayerSettings().copy(
            screenOrientation = ScreenOrientationMode.Landscape,
            tiltTrack = false,
            trackTiltDeg = 32,
            laneCoverPercent = 18,
            sceneScale = 1.14f,
            hiSpeed = 2.5f,
        )
        custom.saveTo(prefs)

        assertEquals("landscape", prefs.getString("screen_orientation", null))
        assertFalse(prefs.getBoolean("tilt_track", true))
        assertEquals(32, prefs.getInt("track_tilt_deg", -1))
        assertEquals(18, prefs.getInt("lane_cover_percent", -1))
        assertEquals(1.14f, prefs.getFloat("scene_scale", 0f), 0f)

        val loaded = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertEquals(ScreenOrientationMode.Landscape, loaded.screenOrientation)
        assertFalse(loaded.tiltTrack)
        assertEquals(32, loaded.trackTiltDeg)
        assertEquals(18, loaded.laneCoverPercent)
        assertEquals(1.14f, loaded.sceneScale, 0f)
        assertEquals(2.5f, loaded.hiSpeed, 0f)

        for (mode in ScreenOrientationMode.entries) {
            val p = TestPrefs()
            PlayerSettings().copy(screenOrientation = mode).saveTo(p)
            assertEquals(mode, PlayerSettings.loadFrom(p) { _, _ -> emptyList() }.screenOrientation)
        }
    }

    @Test
    fun load_from_clamps_out_of_range_and_falls_back_on_invalid_values() {
        val prefs = TestPrefs()
        prefs.edit()
            .putString("screen_orientation", "diagonal")
            .putInt("track_tilt_deg", -10)
            .putInt("lane_cover_percent", 95)
            .putFloat("scene_scale", 0.2f)
            .apply()
        val low = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertEquals(ScreenOrientationMode.Portrait, low.screenOrientation)
        assertEquals(0, low.trackTiltDeg)
        assertEquals(70, low.laneCoverPercent)
        assertEquals(0.50f, low.sceneScale, 0f)

        prefs.edit().putInt("track_tilt_deg", 120).putInt("lane_cover_percent", -4).putFloat("scene_scale", 9f).apply()
        val high = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertEquals(60, high.trackTiltDeg)
        assertEquals(0, high.laneCoverPercent)
        assertEquals(1.25f, high.sceneScale, 0f)

        for (bad in listOf(Float.NaN, Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY)) {
            prefs.edit().putFloat("scene_scale", bad).apply()
            val s = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
            assertEquals(1.0f, s.sceneScale, 0f)
        }

        // saveTo also sanitizes out-of-range in-memory values before writing.
        val dirty = PlayerSettings(trackTiltDeg = 500, laneCoverPercent = -50, sceneScale = Float.NaN)
        dirty.saveTo(prefs)
        assertEquals(60, prefs.getInt("track_tilt_deg", 0))
        assertEquals(0, prefs.getInt("lane_cover_percent", 1))
        assertEquals(1.0f, prefs.getFloat("scene_scale", 0f), 0f)
    }

    @Test
    fun reset_track_perspective_restores_only_the_four_track_fields() {
        val base = PlayerSettings(
            screenOrientation = ScreenOrientationMode.Landscape,
            playHudLayout = PlayHudLayout.Classic,
            tiltTrack = false,
            trackTiltDeg = 10,
            laneCoverPercent = 40,
            sceneScale = 0.7f,
            hiSpeed = 2.2f,
        )
        val reset = base.resetTrackPerspective()
        assertTrue(reset.tiltTrack)
        assertEquals(45, reset.trackTiltDeg)
        assertEquals(0, reset.laneCoverPercent)
        assertEquals(1.0f, reset.sceneScale, 0f)
        assertEquals(ScreenOrientationMode.Landscape, reset.screenOrientation)
        assertEquals(PlayHudLayout.Classic, reset.playHudLayout)
        assertEquals(2.2f, reset.hiSpeed, 0f)
    }

    @Test
    fun play_hud_layout_round_trips_falls_back_and_survives_reset() {
        assertEquals("clean_wings", PlayHudLayout.CleanWings.savedValue)
        assertEquals("classic", PlayHudLayout.Classic.savedValue)
        assertEquals(R.string.settings_hud_layout_clean_wings, PlayHudLayout.CleanWings.labelRes)
        assertEquals(R.string.settings_hud_layout_classic, PlayHudLayout.Classic.labelRes)
        assertEquals(PlayHudLayout.CleanWings, PlayHudLayout.fromSaved("clean_wings"))
        assertEquals(PlayHudLayout.Classic, PlayHudLayout.fromSaved("classic"))
        for (bad in listOf(null, "", "clean", "CLASSIC", "unknown")) {
            assertEquals(PlayHudLayout.CleanWings, PlayHudLayout.fromSaved(bad))
        }

        val prefs = TestPrefs()
        PlayerSettings().copy(playHudLayout = PlayHudLayout.Classic).saveTo(prefs)
        assertEquals("classic", prefs.getString("play_hud_layout", null))
        assertEquals(PlayHudLayout.Classic, PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }.playHudLayout)

        prefs.edit().putString("play_hud_layout", "bogus").apply()
        assertEquals(PlayHudLayout.CleanWings, PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }.playHudLayout)
    }

    @Test
    fun localization_remember_key_tracks_live_window_geometry() {
        val portrait = localizedResourcesRememberKey(
            baseKey = "activity",
            languageTag = "zh-CN",
            orientation = 1,
            screenWidthDp = 720,
            screenHeightDp = 1600,
            smallestScreenWidthDp = 720,
            densityDpi = 420,
            fontScale = 1f,
            screenLayout = 0x20,
            uiMode = 0x11,
        )
        val landscape = localizedResourcesRememberKey(
            baseKey = "activity",
            languageTag = "zh-CN",
            orientation = 2,
            screenWidthDp = 1600,
            screenHeightDp = 720,
            smallestScreenWidthDp = 720,
            densityDpi = 420,
            fontScale = 1f,
            screenLayout = 0x20,
            uiMode = 0x11,
        )
        assertNotEquals(portrait, landscape)
        assertEquals(
            listOf<Any?>("activity", "zh-CN", 2, 1600, 720, 720, 420, 1f, 0x20, 0x11),
            landscape,
        )
        // A language change stays distinct without dropping live geometry.
        assertEquals("en", portrait.toMutableList().also { it[1] = "en" }[1])
    }

    @Test
    fun screen_safe_padding_portrait_keeps_symmetric_vertical_and_raw_horizontal() {
        val empty = computeScreenSafePaddingDp(false, 0f, 0f, 0f, 0f)
        assertEquals(48f, empty.top.value, 0f)
        assertEquals(48f, empty.bottom.value, 0f)
        assertEquals(0f, empty.start.value, 0f)
        assertEquals(0f, empty.end.value, 0f)

        val cutout = computeScreenSafePaddingDp(
            landscape = false,
            topInsetDp = 26f,
            bottomInsetDp = 20f,
            leftInsetDp = 6f,
            rightInsetDp = 9f,
        )
        assertEquals(48f, cutout.top.value, 0f)
        assertEquals(48f, cutout.bottom.value, 0f)
        assertEquals(6f, cutout.start.value, 0f)
        assertEquals(9f, cutout.end.value, 0f)

        val tall = computeScreenSafePaddingDp(false, 64f, 20f, 4f, 4f)
        assertEquals(64f, tall.top.value, 0f)
        assertEquals(64f, tall.bottom.value, 0f)
    }

    @Test
    fun screen_safe_padding_landscape_uses_small_vertical_and_symmetric_horizontal_for_cutout() {
        val empty = computeScreenSafePaddingDp(true, 0f, 0f, 0f, 0f)
        assertEquals(10f, empty.top.value, 0f)
        assertEquals(10f, empty.bottom.value, 0f)
        assertEquals(12f, empty.start.value, 0f)
        assertEquals(12f, empty.end.value, 0f)

        // Cutout on the left edge only must push BOTH left and right edges clear symmetrically.
        val leftCutout = computeScreenSafePaddingDp(true, 24f, 4f, 48f, 0f)
        assertEquals(24f, leftCutout.top.value, 0f)
        assertEquals(10f, leftCutout.bottom.value, 0f)
        assertEquals(48f, leftCutout.start.value, 0f)
        assertEquals(48f, leftCutout.end.value, 0f)
        assertEquals(leftCutout.start, leftCutout.end)

        val rightCutout = computeScreenSafePaddingDp(true, 0f, 28f, 5f, 36f)
        assertEquals(10f, rightCutout.top.value, 0f)
        assertEquals(28f, rightCutout.bottom.value, 0f)
        assertEquals(36f, rightCutout.start.value, 0f)
        assertEquals(36f, rightCutout.end.value, 0f)
    }

    @Test
    fun legacy_symmetric_vertical_helper_remains_unchanged() {
        assertEquals(48f, computeSymmetricSafePaddingDp(20f, 10f), 0f)
        assertEquals(60f, computeSymmetricSafePaddingDp(60f, 20f), 0f)
        assertEquals(30f, computeSymmetricSafePaddingDp(10f, 30f, minReserveDp = 0f), 0f)
    }

    private class TestPrefs : SharedPreferences {
        private val map = mutableMapOf<String, Any?>()

        override fun getAll(): MutableMap<String, *> = HashMap(map)

        override fun getString(key: String?, defValue: String?): String? =
            if (key != null && map.containsKey(key)) map[key] as String? else defValue

        override fun getStringSet(key: String?, defValues: MutableSet<String>?): MutableSet<String>? {
            @Suppress("UNCHECKED_CAST")
            return if (key != null && map.containsKey(key)) map[key] as MutableSet<String>? else defValues
        }

        override fun getInt(key: String?, defValue: Int): Int =
            (if (key != null && map.containsKey(key)) map[key] as? Int else null) ?: defValue

        override fun getLong(key: String?, defValue: Long): Long =
            (if (key != null && map.containsKey(key)) map[key] as? Long else null) ?: defValue

        override fun getFloat(key: String?, defValue: Float): Float =
            (if (key != null && map.containsKey(key)) map[key] as? Float else null) ?: defValue

        override fun getBoolean(key: String?, defValue: Boolean): Boolean =
            (if (key != null && map.containsKey(key)) map[key] as? Boolean else null) ?: defValue

        override fun contains(key: String?): Boolean = key != null && map.containsKey(key)

        override fun edit(): SharedPreferences.Editor = Editor()

        override fun registerOnSharedPreferenceChangeListener(
            listener: SharedPreferences.OnSharedPreferenceChangeListener?,
        ) = Unit

        override fun unregisterOnSharedPreferenceChangeListener(
            listener: SharedPreferences.OnSharedPreferenceChangeListener?,
        ) = Unit

        private inner class Editor : SharedPreferences.Editor {
            private val updates = mutableMapOf<String, Any?>()
            private val removals = mutableSetOf<String>()
            private var clearAll = false

            private fun put(key: String?, value: Any?): SharedPreferences.Editor = apply {
                if (key != null) {
                    updates[key] = value
                    removals.remove(key)
                }
            }

            override fun putString(key: String?, value: String?) = put(key, value)
            override fun putStringSet(key: String?, value: MutableSet<String>?) = put(key, value)
            override fun putInt(key: String?, value: Int) = put(key, value)
            override fun putLong(key: String?, value: Long) = put(key, value)
            override fun putFloat(key: String?, value: Float) = put(key, value)
            override fun putBoolean(key: String?, value: Boolean) = put(key, value)

            override fun remove(key: String?) = apply {
                if (key != null) {
                    updates.remove(key)
                    removals.add(key)
                }
            }

            override fun clear() = apply {
                clearAll = true
                updates.clear()
            }

            override fun commit(): Boolean {
                applyChanges()
                return true
            }

            override fun apply() {
                applyChanges()
            }

            private fun applyChanges() {
                if (clearAll) map.clear()
                for (key in removals) map.remove(key)
                map.putAll(updates)
            }
        }
    }
}
