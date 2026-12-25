package io.recollectbeat.player

import android.content.SharedPreferences
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files
import javax.xml.parsers.DocumentBuilderFactory
import org.w3c.dom.Element

class LocalizationTest {

    @Test
    fun app_language_saved_values_round_trip_and_unknown_falls_back_to_system() {
        assertEquals("system", AppLanguage.System.savedValue)
        assertEquals("zh-CN", AppLanguage.ZhCn.savedValue)
        assertEquals("en", AppLanguage.En.savedValue)
        assertEquals("ja", AppLanguage.Ja.savedValue)

        assertEquals(AppLanguage.System, AppLanguage.fromSaved("system"))
        assertEquals(AppLanguage.ZhCn, AppLanguage.fromSaved("zh-CN"))
        assertEquals(AppLanguage.En, AppLanguage.fromSaved("en"))
        assertEquals(AppLanguage.Ja, AppLanguage.fromSaved("ja"))

        for (bad in listOf(null, "", "zh-cn", "EN", "fr", " zh-CN ")) {
            assertEquals(AppLanguage.System, AppLanguage.fromSaved(bad))
        }
        assertEquals(AppLanguage.System, PlayerSettings().language)
        assertEquals("app_language", PlayerSettings.KEY_APP_LANGUAGE)
    }

    @Test
    fun resolve_language_prefers_explicit_choice_and_follows_system_tags() {
        assertEquals("en", resolveLanguageTag(AppLanguage.En, "ja-JP"))
        assertEquals("ja", resolveLanguageTag(AppLanguage.Ja, "zh-CN"))
        assertEquals("zh-CN", resolveLanguageTag(AppLanguage.ZhCn, "en-US"))

        assertEquals("ja", resolveLanguageTag(AppLanguage.System, "ja_JP"))
        assertEquals("en", resolveLanguageTag(AppLanguage.System, "en_US"))
        assertEquals("zh-CN", resolveLanguageTag(AppLanguage.System, "zh_Hans_CN"))
        assertEquals("zh-CN", resolveLanguageTag(AppLanguage.System, "zh_TW"))
        assertEquals("zh-CN", resolveLanguageTag(AppLanguage.System, "fr_FR"))
        assertEquals("zh-CN", resolveLanguageTag(AppLanguage.System, null))
        assertEquals("zh-CN", resolveLanguageTag(AppLanguage.System, ""))
    }

    @Test
    fun localized_asset_names_and_candidates_fall_back_to_the_base_asset() {
        assertEquals("", localeAssetSuffix("zh-CN"))
        assertEquals("_en", localeAssetSuffix("en"))
        assertEquals("_ja", localeAssetSuffix("ja"))
        assertEquals("", localeAssetSuffix("fr"))

        assertEquals("main_change_bt_00", localizedAssetName("main_change_bt_00", "zh-CN"))
        assertEquals("main_change_bt_00_en", localizedAssetName("main_change_bt_00", "en"))
        assertEquals("main_change_bt_01_ja", localizedAssetName("main_change_bt_01", "ja"))
        assertEquals("main_change_bt_00", localizedAssetName("main_change_bt_00", "unknown"))

        assertEquals(
            listOf("main_change_bt_00_en", "main_change_bt_00"),
            localizedAssetCandidates("main_change_bt_00", "en"),
        )
        assertEquals(
            listOf("main_change_bt_00_ja", "main_change_bt_00"),
            localizedAssetCandidates("main_change_bt_00", "ja"),
        )
        assertEquals(
            listOf("main_change_bt_00"),
            localizedAssetCandidates("main_change_bt_00", "zh-CN"),
        )
    }

    @Test
    fun ui_text_resolves_raw_res_and_plural_through_resource_adapter() {
        val calls = mutableListOf<String>()
        val resources = object : UiTextResources {
            override fun getString(id: Int, args: List<Any>): String {
                val text = "s$id(" + args.joinToString("|") + ")"
                calls += text
                return text
            }

            override fun getQuantityString(id: Int, count: Int, args: List<Any>): String {
                val text = "q$id:$count(" + args.joinToString("|") + ")"
                calls += text
                return text
            }
        }

        val inner = UiText.Res(2, listOf(UiText.Raw("inner")))
        val res = UiText.Res(1, listOf(UiText.Raw("path/x"), 3, inner))
        assertEquals("s1(path/x|3|s2(inner))", res.resolve(resources))

        val plural = UiText.Plural(10, 1, listOf(1, UiText.Raw("tag")))
        assertEquals("q10:1(1|tag)", plural.resolve(resources))
        assertEquals("raw", UiText.Raw("raw").resolve(resources))
        assertEquals(
            listOf("s2(inner)", "s1(path/x|3|s2(inner))", "q10:1(1|tag)"),
            calls,
        )
    }

    @Test
    fun player_settings_load_save_round_trip_language_and_invalid_fallback() {
        val prefs = InMemorySharedPreferences()
        PlayerSettings().copy(
            language = AppLanguage.Ja,
            gaugeRule = GaugeRule.Hard,
            hiSpeed = 2.0f,
            backgroundStyle = 1,
        ).saveTo(prefs)
        assertEquals("ja", prefs.getString(PlayerSettings.KEY_APP_LANGUAGE, null))

        val loaded = PlayerSettings.loadFrom(prefs) { prefix, _ ->
            if (prefix == "gmbg") listOf(1) else emptyList()
        }
        assertEquals(AppLanguage.Ja, loaded.language)
        assertEquals(GaugeRule.Hard, loaded.gaugeRule)
        assertEquals(2.0f, loaded.hiSpeed, 0.0f)
        assertEquals(1, loaded.backgroundStyle)

        prefs.edit().putString(PlayerSettings.KEY_APP_LANGUAGE, "fr").apply()
        assertEquals(
            AppLanguage.System,
            PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }.language,
        )

        prefs.edit().remove(PlayerSettings.KEY_APP_LANGUAGE).apply()
        assertEquals(
            AppLanguage.System,
            PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }.language,
        )
    }

    @Test
    fun player_settings_audio_offset_and_show_timing_round_trip_and_clamp() {
        val prefs = InMemorySharedPreferences()
        PlayerSettings().copy(audioOffsetMs = 123, showTiming = false).saveTo(prefs)
        assertEquals(123, prefs.getInt("audio_offset_ms", 0))
        assertEquals(false, prefs.getBoolean("show_timing", true))
        val loaded = PlayerSettings.loadFrom(prefs) { _, _ -> emptyList() }
        assertEquals(123, loaded.audioOffsetMs)
        assertEquals(false, loaded.showTiming)

        assertEquals(-300, PlayerSettings.AUDIO_OFFSET_MIN)
        assertEquals(300, PlayerSettings.AUDIO_OFFSET_MAX)
        for ((stored, clamped) in listOf(9999 to 300, -9999 to -300, 300 to 300, -300 to -300)) {
            val clampedPrefs = InMemorySharedPreferences()
            clampedPrefs.edit().putInt("audio_offset_ms", stored).apply()
            val settings = PlayerSettings.loadFrom(clampedPrefs) { _, _ -> emptyList() }
            assertEquals(clamped, settings.audioOffsetMs)
            assertTrue(settings.showTiming)
        }

        val defaults = PlayerSettings.loadFrom(InMemorySharedPreferences()) { _, _ -> emptyList() }
        assertEquals(0, defaults.audioOffsetMs)
        assertTrue(defaults.showTiming)
    }

    @Test
    fun note_size_load_clamps_to_the_legacy_profile_only_on_tablets() {
        val prefs = InMemorySharedPreferences()
        prefs.edit().putInt("note_size_steps", 2).apply()
        fun loadedSteps(isPhone: Boolean): Int =
            PlayerSettings.loadFrom(prefs, isPhone = isPhone) { _, _ -> emptyList() }.noteSizeSteps
        assertEquals(2, loadedSteps(true))
        assertEquals(1, loadedSteps(false))
    }

    @Test
    fun ui_bitmap_lookup_prefers_archive_then_skin_ui_then_bundled_with_fallbacks() {
        val root = Files.createTempDirectory("rb-ui-bitmap-test").toFile()
        try {
            val skin = File(root, "skin")
            val archiveFile = File(skin, "anim/textures/music/main_change_bt_00_en.png")
            val uiFile = File(skin, "ui/main_change_bt_00_en.png")
            archiveFile.parentFile?.mkdirs()
            uiFile.parentFile?.mkdirs()
            archiveFile.writeText("archive")
            uiFile.writeText("ui")
            val baseSkin = File(skin, "ui/main_change_bt_00.png").apply { writeText("base") }

            val candidates = uiBitmapCandidates(
                "main_change_bt_00_en",
                listOf("main_change_bt_00", "main_change_bt_00_en"),
            )
            assertEquals(listOf("main_change_bt_00_en", "main_change_bt_00"), candidates)
            val uiJpgFile = File(skin, "ui/main_change_bt_00_en.jpg")
            val uiJpegFile = File(skin, "ui/main_change_bt_00_en.jpeg")
            val uiWebpFile = File(skin, "ui/main_change_bt_00_en.webp")
            assertEquals(
                listOf(archiveFile, uiFile, uiJpgFile, uiJpegFile, uiWebpFile),
                uiBitmapSkinFiles(skin, "main_change_bt_00_en", "music"),
            )
            assertEquals(
                listOf(uiFile, uiJpgFile, uiJpegFile, uiWebpFile),
                uiBitmapSkinFiles(skin, "main_change_bt_00_en", null),
            )

            val decoded = mutableListOf<String>()
            val decodeExisting = { file: File ->
                decoded += file.path
                file.readText()
            }
            assertEquals(
                "archive",
                firstUiBitmap(candidates, skin, "music", decodeExisting) { "bundled:$it" },
            )
            assertEquals(listOf(archiveFile.path), decoded)

            archiveFile.delete()
            decoded.clear()
            assertEquals(
                "ui",
                firstUiBitmap(candidates, skin, "music", decodeExisting) { "bundled:$it" },
            )
            assertEquals(listOf(uiFile.path), decoded)

            uiFile.delete()
            decoded.clear()
            assertEquals(
                "bundled:main_change_bt_00_en",
                firstUiBitmap(candidates, skin, "music", decodeExisting) { "bundled:$it" },
            )
            assertTrue(decoded.isEmpty())

            decoded.clear()
            val bundledOnlyBase = { name: String ->
                if (name == "main_change_bt_00") "bundled:$name" else null
            }
            assertEquals(
                "base",
                firstUiBitmap(candidates, skin, "music", decodeExisting, bundledOnlyBase),
            )
            assertEquals(listOf(baseSkin.path), decoded)

            baseSkin.delete()
            decoded.clear()
            assertEquals(
                "bundled:main_change_bt_00",
                firstUiBitmap(candidates, skin, "music", decodeExisting, bundledOnlyBase),
            )
            assertTrue(decoded.isEmpty())
            assertNull(firstUiBitmap(candidates, skin, "music", decodeExisting) { null })
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun localized_skin_glyph_assets_exist_for_all_supported_locales() {
        val assets = uiAssetsDir()
        val names = listOf(
            "main_change_bt_00.png",
            "main_change_bt_00_en.png",
            "main_change_bt_00_ja.png",
            "main_change_bt_01.png",
            "main_change_bt_01_en.png",
            "main_change_bt_01_ja.png",
        )
        for (name in names) {
            assertTrue("missing asset $name in ${assets.path}", File(assets, name).isFile)
        }
    }

    @Test
    fun string_resources_are_complete_and_consistent_across_locales() {
        val res = resourceDir()
        val locales = listOf("values", "values-en", "values-ja")
        val parsed = locales.map { locale ->
            val file = File(res, "$locale/strings.xml")
            assertTrue("missing ${file.path}", file.isFile)
            parseResources(file)
        }

        val stringKeySets = parsed.map { it.strings.keys }
        val pluralKeySets = parsed.map { it.plurals.keys }
        for (index in 1 until parsed.size) {
            assertEquals(
                "string keys differ between ${locales[0]} and ${locales[index]}",
                stringKeySets[0],
                stringKeySets[index],
            )
            assertEquals(
                "plural names differ between ${locales[0]} and ${locales[index]}",
                pluralKeySets[0],
                pluralKeySets[index],
            )
        }
        assertTrue(
            "raw percent allowlist refers to missing keys",
            stringKeySets[0].containsAll(RAW_PERCENT_STRINGS),
        )
        assertTrue(
            "audio offset / timing settings keys missing",
            stringKeySets[0].containsAll(
                setOf(
                    "settings_audio_offset_hint",
                    "settings_audio_offset_reset",
                    "settings_audio_offset_decrease",
                    "settings_audio_offset_increase",
                    "settings_show_timing",
                    "settings_show_timing_hint",
                ),
            ),
        )

        for (name in stringKeySets[0]) {
            val texts = parsed.map { it.strings.getValue(name) }
            val tokenSets = texts.map { parseAndValidatePlaceholders(name, it) }
            for (index in 1 until tokenSets.size) {
                assertEquals(
                    "placeholder set differs for string '$name'",
                    tokenSets[0],
                    tokenSets[index],
                )
            }
        }

        for (name in pluralKeySets[0]) {
            val itemTokenSets = parsed.map { resource ->
                val items = resource.plurals.getValue(name)
                assertTrue("plural '$name' must define other in all locales", "other" in items)
                items.values.map { parseAndValidatePlaceholders(name, it) }.toSet()
            }
            for (index in 1 until itemTokenSets.size) {
                assertEquals(
                    "plural placeholder set differs for '$name'",
                    itemTokenSets[0],
                    itemTokenSets[index],
                )
            }
            val firstTokens = itemTokenSets.first().firstOrNull().orEmpty()
            itemTokenSets.forEach { sets ->
                assertTrue("plural '$name' items must use one placeholder set", sets.size == 1)
                assertEquals("plural '$name' items must use one placeholder set", firstTokens, sets.first())
            }
        }

        for ((locale, resource) in locales.zip(parsed)) {
            assertEquals("RecollectBeat", resource.strings["app_name"] ?: "missing in $locale")
            if (locale != "values-en") {
                val texts = resource.strings.values + resource.plurals.values.flatMap { it.values }
                for (text in texts) {
                    assertTrue(
                        "$locale text uses half-width parentheses: '$text'",
                        !HALF_WIDTH_PAREN.containsMatchIn(text),
                    )
                }
            }
        }

        val jaTexts = parsed[2].strings.values + parsed[2].plurals.values.flatMap { it.values }
        for (text in jaTexts) {
            assertTrue(
                "ja text has a space after Japanese: '$text'",
                !JA_SPACE_AFTER_JAPANESE.containsMatchIn(text),
            )
            assertTrue(
                "ja text has a space before Japanese: '$text'",
                !JA_SPACE_BEFORE_JAPANESE.containsMatchIn(text),
            )
        }
    }

    private data class ParsedResources(
        val strings: Map<String, String>,
        val plurals: Map<String, Map<String, String>>,
    )

    private fun resourceDir(): File {
        val cwd = File(System.getProperty("user.dir") ?: ".").absoluteFile
        val candidates = listOf("src/main/res", "app/src/main/res", "player/app/src/main/res")
        return candidates.map { File(cwd, it) }.firstOrNull { it.isDirectory }
            ?: throw AssertionError("res directory not found (cwd=${cwd.path})")
    }

    private fun uiAssetsDir(): File {
        val cwd = File(System.getProperty("user.dir") ?: ".").absoluteFile
        val candidates = listOf(
            "src/main/assets/ui",
            "app/src/main/assets/ui",
            "player/app/src/main/assets/ui",
        )
        return candidates.map { File(cwd, it) }.firstOrNull { it.isDirectory }
            ?: throw AssertionError("ui assets directory not found (cwd=${cwd.path})")
    }

    private fun parseResources(file: File): ParsedResources {
        val document = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
        val strings = LinkedHashMap<String, String>()
        val plurals = LinkedHashMap<String, Map<String, String>>()

        val stringNodes = document.getElementsByTagName("string")
        for (index in 0 until stringNodes.length) {
            val element = stringNodes.item(index) as Element
            val name = element.getAttribute("name")
            assertTrue("duplicate string '$name' in ${file.path}", name !in strings)
            strings[name] = element.textContent
        }

        val pluralNodes = document.getElementsByTagName("plurals")
        for (index in 0 until pluralNodes.length) {
            val element = pluralNodes.item(index) as Element
            val name = element.getAttribute("name")
            assertTrue("duplicate plurals '$name' in ${file.path}", name !in plurals)
            val items = LinkedHashMap<String, String>()
            val itemNodes = element.getElementsByTagName("item")
            for (itemIndex in 0 until itemNodes.length) {
                val item = itemNodes.item(itemIndex) as Element
                val quantity = item.getAttribute("quantity")
                assertTrue("duplicate quantity '$quantity' in '${name}'", quantity !in items)
                items[quantity] = item.textContent
            }
            plurals[name] = items
        }
        return ParsedResources(strings, plurals)
    }

    private fun parseAndValidatePlaceholders(name: String, text: String): Set<String> {
        val tokens = linkedSetOf<String>()
        val positionTypes = mutableMapOf<Int, Char>()
        var index = 0
        while (index < text.length) {
            if (text[index] != '%') {
                index += 1
                continue
            }
            if (index + 1 < text.length && text[index + 1] == '%') {
                tokens += "%%"
                index += 2
                continue
            }
            val match = POSITIONAL_PLACEHOLDER.matchAt(text, index)
            if (match != null) {
                tokens += match.value
                val position = match.groupValues[1].toInt()
                val type = match.groupValues[2][0]
                val previous = positionTypes[position]
                if (previous == null) {
                    positionTypes[position] = type
                } else {
                    assertTrue(
                        "conflicting placeholder type at position $position in '$name'",
                        previous == type,
                    )
                }
                index = match.range.last + 1
                continue
            }
            assertTrue(
                "invalid or non-positional format token in '$name' near " +
                    "'${text.substring(index, minOf(text.length, index + 8))}'",
                name in RAW_PERCENT_STRINGS,
            )
            index += 1
        }
        if (positionTypes.isNotEmpty()) {
            assertEquals(
                "placeholder positions in '$name' must be contiguous from 1",
                (1..positionTypes.keys.max()).toSet(),
                positionTypes.keys,
            )
        }
        return tokens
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

    private companion object {
        val POSITIONAL_PLACEHOLDER = Regex("""%(\d+)\${'$'}([sd])""")
        val RAW_PERCENT_STRINGS = setOf(
            "settings_judge_text_pos_hint",
            "settings_judge_area_hint",
            "play_ready_gauge_hard_hint",
        )
        val JA_SPACE_AFTER_JAPANESE = Regex("""[\u3040-\u30ff\u4e00-\u9fff] +[A-Za-z0-9%{±×≥]""")
        val JA_SPACE_BEFORE_JAPANESE = Regex("""[A-Za-z0-9}%±×≥] +[\u3040-\u30ff\u4e00-\u9fff]""")
        val HALF_WIDTH_PAREN = Regex("""[()]""")
    }
}
