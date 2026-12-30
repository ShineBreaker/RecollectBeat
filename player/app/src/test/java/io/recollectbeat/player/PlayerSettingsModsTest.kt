package io.recollectbeat.player

import android.content.SharedPreferences
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerSettingsModsTest {
    @Test
    fun modsJsonIsSingleSourceOfTruthAndSaveSyncsLegacyKeys() {
        val prefs = InMemorySharedPreferences()
        val enabled = ModConfig()
            .toggle(ModId.STRAIGHT_FALL).first
            .toggle(ModId.INFINITE_JUST_REFLEC).first
        PlayerSettings().withMods(enabled).saveTo(prefs)
        assertTrue(prefs.getBoolean("vertical_fall", false))
        assertTrue(prefs.getBoolean("infinite_just_reflec", false))

        val loaded = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertTrue(loaded.verticalFall)
        assertTrue(loaded.infiniteJustReflec)
        assertFalse(loaded.mods.autoplay)

        val disabled = loaded.withMods(
            loaded.mods
                .toggle(ModId.STRAIGHT_FALL).first
                .toggle(ModId.INFINITE_JUST_REFLEC).first,
        )
        disabled.saveTo(prefs)
        assertFalse(prefs.getBoolean("vertical_fall", true))
        assertFalse(prefs.getBoolean("infinite_just_reflec", true))

        // Even if stale legacy booleans come back, schema-2 mods JSON wins on reload.
        prefs.edit().putBoolean("vertical_fall", true).putBoolean("infinite_just_reflec", true).apply()
        val reopened = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertFalse(reopened.verticalFall)
        assertFalse(reopened.infiniteJustReflec)
        assertTrue(reopened.mods.enabled.isEmpty())
    }

    @Test
    fun legacyStandaloneSwitchesMigrateWhenNoModsJsonExistsAndFromOldStorage() {
        val prefs = InMemorySharedPreferences()
        prefs.edit().putBoolean("vertical_fall", true).putBoolean("infinite_just_reflec", true).apply()
        val migrated = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertEquals(setOf(ModId.STRAIGHT_FALL, ModId.INFINITE_JUST_REFLEC), migrated.mods.enabled)
        assertTrue(migrated.verticalFall)
        assertTrue(migrated.infiniteJustReflec)

        val oldPrefs = InMemorySharedPreferences()
        oldPrefs.edit()
            .putString("mods_json", """{"enabled":["easy"],"rates":{"half_time":0.75}}""")
            .putBoolean("vertical_fall", true)
            .putBoolean("infinite_just_reflec", true)
            .apply()
        val oldLoaded = PlayerSettings.loadFrom(oldPrefs) { _, _ -> emptyList() }
        assertEquals(setOf(ModId.EASY, ModId.STRAIGHT_FALL, ModId.INFINITE_JUST_REFLEC), oldLoaded.mods.enabled)

        val modernPrefs = InMemorySharedPreferences()
        modernPrefs.edit()
            .putString("mods_json", ModConfig().toggle(ModId.EASY).first.toStorageJson())
            .putBoolean("vertical_fall", true)
            .putBoolean("infinite_just_reflec", true)
            .apply()
        val modernLoaded = PlayerSettings.loadFrom(modernPrefs) { _, _ -> emptyList() }
        assertEquals(setOf(ModId.EASY), modernLoaded.mods.enabled)
    }

    @Test
    fun autoplayModKeepsLegacyAutoplayMirrorAndOnlyAutoplayIsUnranked() {
        val settings = PlayerSettings().withMods(ModConfig().toggle(ModId.DOUBLE_TIME).first)
        assertFalse(settings.autoplay)
        assertFalse(settings.mods.isUnranked)
        val autoplay = settings.withMods(settings.mods.toggle(ModId.AUTOPLAY).first)
        assertTrue(autoplay.autoplay)
        assertTrue(autoplay.mods.isUnranked)
    }

    @Test
    fun recordsModsStorageEncodesAndFiltersWireIds() {
        assertEquals("straight_fall,double_time", Records.storedModsValue(listOf(" straight_fall ", "double_time")))
        assertNull(Records.storedModsValue(emptyList()))
        assertNull(Records.storedModsValue(listOf(" ", "")))
        assertEquals(listOf("easy", "double_time"), Records.parseStoredMods(" easy, double_time ,"))
        assertEquals(emptyList<String>(), Records.parseStoredMods(null))
        assertEquals(emptyList<String>(), Records.parseStoredMods(", ,"))

        val prefs = InMemorySharedPreferences()
        prefs.edit().putString("songA:h:mods", "straight_fall,double_time").apply()
        assertEquals(listOf("straight_fall", "double_time"), Records.bestModsFrom(prefs, "songA", "h"))
        assertEquals(emptyList<String>(), Records.bestModsFrom(prefs, "songA", "m"))
        prefs.edit().remove("songA:h:mods").apply()
        assertEquals(emptyList<String>(), Records.bestModsFrom(prefs, "songA", "h"))
    }

    @Test
    fun recordsBestModConfigPreservesRateAndFallsBackToWireIds() {
        val prefs = InMemorySharedPreferences()
        val config = ModConfig()
            .toggle(ModId.DOUBLE_TIME).first
            .withDoubleTimeRate(1.25f)
        prefs.edit()
            .putString("songA:h:mods", "double_time")
            .putString("songA:h:mods_json", config.toNativeJson())
            .apply()
        val loaded = Records.bestModConfigFrom(prefs, "songA", "h")
        assertEquals(setOf(ModId.DOUBLE_TIME), loaded.enabled)
        assertEquals(1.25f, loaded.doubleTimeRate, 0f)
        assertTrue(loaded.showsScoreMultiplier())

        val fallbackPrefs = InMemorySharedPreferences()
        fallbackPrefs.edit().putString("songA:h:mods", "straight_fall,hidden").apply()
        val fallback = Records.bestModConfigFrom(fallbackPrefs, "songA", "h")
        assertEquals(setOf(ModId.STRAIGHT_FALL, ModId.HIDDEN), fallback.enabled)
        assertEquals(ModConfig().enabled, emptySet<ModId>())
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
