package io.recollectbeat.player

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ModConfigTest {
    @Test
    fun all_19_mod_ids_wire_ids_and_codes_are_unique_and_non_blank() {
        assertEquals(19, ModId.entries.size)
        assertEquals(5, ModCategory.entries.size)
        val expectedWireIds = listOf(
            "easy", "half_time", "straight_fall", "double_time", "nightcore", "hard_rock",
            "sudden_death", "perfect", "hidden", "invisible", "flashlight",
            "autoplay", "relax", "custom_speed", "infinite_just_reflec", "muted", "synesthesia",
            "wind_up", "wind_down",
        )
        assertEquals(expectedWireIds, ModId.entries.map { it.wireId })
        assertEquals(19, ModId.entries.map { it.wireId }.toSet().size)
        assertEquals(19, ModId.entries.map { it.code }.toSet().size)
        assertEquals(ModCategory.DifficultyReduction, ModId.STRAIGHT_FALL.category)
        assertEquals(ModCategory.Custom, ModId.CUSTOM_SPEED.category)
        assertEquals(ModCategory.Custom, ModId.INFINITE_JUST_REFLEC.category)
        ModId.entries.forEach { mod ->
            assertTrue(mod.wireId.isNotBlank())
            assertTrue(mod.code.isNotBlank())
            assertEquals(mod, ModId.fromWireId(mod.wireId))
        }
        assertNull(ModId.fromWireId("unknown"))
    }

    @Test
    fun toggle_disables_an_enabled_mod_without_removing_others() {
        val enabled = ModConfig().toggle(ModId.EASY).let { (next, removed) ->
            assertEquals(emptySet<ModId>(), removed)
            next
        }
        assertEquals(setOf(ModId.EASY), enabled.enabled)
        assertTrue(enabled.anyEnabled)
        assertFalse(enabled.isUnranked)

        val (cleared, removed) = enabled.toggle(ModId.EASY)
        assertEquals(emptySet<ModId>(), cleared.enabled)
        assertEquals(emptySet<ModId>(), removed)
        assertFalse(cleared.anyEnabled)
    }

    @Test
    fun conflicting_mod_pairs_auto_swap_cleanly_on_toggle() {
        val pairs = listOf(
            ModId.EASY to ModId.HARD_ROCK,
            ModId.SUDDEN_DEATH to ModId.PERFECT,
            ModId.AUTOPLAY to ModId.RELAX,
            ModId.INVISIBLE to ModId.HIDDEN,
            ModId.INVISIBLE to ModId.FLASHLIGHT,
        )
        for ((first, second) in pairs) {
            for ((a, b) in listOf(first to second, second to first)) {
                val config = ModConfig().toggle(a).first
                assertTrue(a in config.enabled)
                assertEquals(setOf(a), config.conflictsFor(b))
                val (next, removed) = config.toggle(b)
                assertEquals(setOf(b), next.enabled)
                assertEquals(setOf(a), removed)
                assertTrue(a in b.conflictsWith())
                assertTrue(b in a.conflictsWith())
            }
        }
    }

    @Test
    fun invisible_removes_both_hidden_and_flashlight_when_both_are_active() {
        val config = ModConfig()
            .toggle(ModId.HIDDEN).first
            .toggle(ModId.FLASHLIGHT).first
        assertEquals(setOf(ModId.HIDDEN, ModId.FLASHLIGHT), config.enabled)
        val (next, removed) = config.toggle(ModId.INVISIBLE)
        assertEquals(setOf(ModId.INVISIBLE), next.enabled)
        assertEquals(setOf(ModId.HIDDEN, ModId.FLASHLIGHT), removed)
    }

    @Test
    fun all_six_rate_mods_are_mutually_exclusive() {
        val rateMods = ModId.entries.filter { it.isRate }
        assertEquals(6, rateMods.size)
        assertEquals(
            setOf(
                ModId.HALF_TIME, ModId.DOUBLE_TIME, ModId.NIGHTCORE,
                ModId.CUSTOM_SPEED, ModId.WIND_UP, ModId.WIND_DOWN,
            ),
            rateMods.toSet(),
        )
        for (a in rateMods) {
            for (b in rateMods) {
                if (a == b) continue
                val config = ModConfig().toggle(a).first
                val (next, removed) = config.toggle(b)
                assertEquals(setOf(b), next.enabled)
                assertEquals(setOf(a), removed)
                assertEquals(b, next.activeRateMod)
            }
        }
    }

    @Test
    fun rate_bounds_clamp_and_ramp_invariants_hold() {
        assertEquals(0.75f, ModConfig().halfTimeRate, 0.0f)
        assertEquals(1.50f, ModConfig().doubleTimeRate, 0.0f)
        assertEquals(1.50f, ModConfig().nightcoreRate, 0.0f)
        assertEquals(1.00f, ModConfig().customSpeedRate, 0.0f)
        assertEquals(1.00f, ModConfig().windUpInitial, 0.0f)
        assertEquals(1.50f, ModConfig().windUpFinal, 0.0f)
        assertEquals(1.00f, ModConfig().windDownInitial, 0.0f)
        assertEquals(0.75f, ModConfig().windDownFinal, 0.0f)

        val config = ModConfig()
        assertEquals(0.50f, config.withHalfTimeRate(0.10f).halfTimeRate, 0.0f)
        assertEquals(0.99f, config.withHalfTimeRate(5.0f).halfTimeRate, 0.0f)
        assertEquals(1.01f, config.withDoubleTimeRate(0.10f).doubleTimeRate, 0.0f)
        assertEquals(2.00f, config.withDoubleTimeRate(5.0f).doubleTimeRate, 0.0f)
        assertEquals(1.01f, config.withNightcoreRate(-1.0f).nightcoreRate, 0.0f)
        assertEquals(2.00f, config.withNightcoreRate(9.0f).nightcoreRate, 0.0f)
        assertEquals(0.50f, config.withCustomSpeedRate(0.01f).customSpeedRate, 0.0f)
        assertEquals(2.00f, config.withCustomSpeedRate(9.0f).customSpeedRate, 0.0f)
        assertEquals(1.23f, config.withDoubleTimeRate(1.234f).doubleTimeRate, 0.0f)

        val crossingUp = config.withWindUp(1.80f, 1.20f)
        assertTrue(crossingUp.windUpInitial < crossingUp.windUpFinal)
        assertTrue(crossingUp.windUpInitial in 0.50f..2.00f)
        assertTrue(crossingUp.windUpFinal in 0.50f..2.00f)

        val clampedUp = config.withWindUp(-5f, 10f)
        assertEquals(2.00f, clampedUp.windUpFinal, 0.0f)
        assertTrue(clampedUp.windUpInitial < clampedUp.windUpFinal)
        assertTrue(clampedUp.windUpInitial >= 0.50f)

        val crossingDown = config.withWindDown(0.80f, 1.20f)
        assertTrue(crossingDown.windDownInitial > crossingDown.windDownFinal)
        assertTrue(crossingDown.windDownInitial in 0.50f..2.00f)
        assertTrue(crossingDown.windDownFinal in 0.50f..2.00f)

        val clampedDown = config.withWindDown(10f, -5f)
        assertTrue(clampedDown.windDownInitial > clampedDown.windDownFinal)
        assertTrue(clampedDown.windDownFinal >= 0.50f)
        assertTrue(clampedDown.windDownInitial <= 2.00f)

        assertEquals(0.75f, config.withHalfTimeRate(0.85f).resetRateDefaults(ModId.HALF_TIME).halfTimeRate, 0.0f)
        assertEquals(1.50f, config.withDoubleTimeRate(1.75f).resetRateDefaults(ModId.DOUBLE_TIME).doubleTimeRate, 0.0f)
        assertEquals(1.50f, config.withNightcoreRate(1.25f).resetRateDefaults(ModId.NIGHTCORE).nightcoreRate, 0.0f)
        assertEquals(1.00f, config.withCustomSpeedRate(1.25f).resetRateDefaults(ModId.CUSTOM_SPEED).customSpeedRate, 0.0f)
        val resetUp = config.withWindUp(0.80f, 1.60f).resetRateDefaults(ModId.WIND_UP)
        assertEquals(1.00f, resetUp.windUpInitial, 0.0f)
        assertEquals(1.50f, resetUp.windUpFinal, 0.0f)
        val resetDown = config.withWindDown(1.60f, 0.80f).resetRateDefaults(ModId.WIND_DOWN)
        assertEquals(1.00f, resetDown.windDownInitial, 0.0f)
        assertEquals(0.75f, resetDown.windDownFinal, 0.0f)
    }

    @Test
    fun autoplay_clear_all_and_ordering_helpers() {
        val config = ModConfig()
            .withAutoplay(true)
            .toggle(ModId.SUDDEN_DEATH).first
        assertTrue(config.autoplay)
        assertTrue(ModId.AUTOPLAY in config.enabled)
        val relaxed = config.withAutoplay(false).toggle(ModId.RELAX).first
        assertFalse(relaxed.autoplay)
        assertEquals(setOf(ModId.RELAX, ModId.SUDDEN_DEATH), relaxed.enabled)
        val autoplay = relaxed.withAutoplay(true)
        assertTrue(autoplay.autoplay)
        assertTrue(ModId.RELAX !in autoplay.enabled)
        assertEquals(listOf(ModId.SUDDEN_DEATH, ModId.AUTOPLAY), autoplay.orderedEnabled())

        val remembered = ModConfig()
            .withCustomSpeedRate(1.25f)
            .withHalfTimeRate(0.85f)
            .withDoubleTimeRate(1.75f)
            .withNightcoreRate(1.25f)
            .withWindUp(0.80f, 1.60f)
            .withWindDown(1.60f, 0.80f)
            .toggle(ModId.CUSTOM_SPEED).first
        val cleared = remembered.clearAll()
        assertEquals(emptySet<ModId>(), cleared.enabled)
        assertEquals(remembered.customSpeedRate, cleared.customSpeedRate, 0.0f)
        assertEquals(remembered.halfTimeRate, cleared.halfTimeRate, 0.0f)
        assertEquals(remembered.windUpInitial, cleared.windUpInitial, 0.0f)
    }

    @Test
    fun rate_summaries_badges_and_pitch_modes_match_the_spec() {
        val config = ModConfig()
        assertNull(config.rateSummary())
        assertEquals("EZ", config.badgeLabel(ModId.EASY))
        assertEquals("DT", config.badgeLabel(ModId.DOUBLE_TIME))

        val doubleTime = config.withDoubleTimeRate(1.25f).toggle(ModId.DOUBLE_TIME).first
        assertEquals(ModId.DOUBLE_TIME, doubleTime.activeRateMod)
        assertEquals("1.25×", doubleTime.rateSummary())
        assertEquals("DT 1.25×", doubleTime.badgeLabel(ModId.DOUBLE_TIME))
        assertTrue(doubleTime.isPitchPreserved(ModId.DOUBLE_TIME))

        val halfTime = config.toggle(ModId.HALF_TIME).first
        assertEquals("0.75×", halfTime.rateSummary())
        assertEquals("HT 0.75×", halfTime.badgeLabel(ModId.HALF_TIME))
        assertTrue(halfTime.isPitchPreserved(ModId.HALF_TIME))

        val customSpeed = config.withCustomSpeedRate(1.00f).toggle(ModId.CUSTOM_SPEED).first
        assertEquals("1.00×", customSpeed.rateSummary())
        assertEquals("CS 1.00×", customSpeed.badgeLabel(ModId.CUSTOM_SPEED))
        assertTrue(customSpeed.isPitchPreserved(ModId.CUSTOM_SPEED))

        val nightcore = config.toggle(ModId.NIGHTCORE).first
        assertEquals("1.50×", nightcore.rateSummary())
        assertEquals("NC 1.50×", nightcore.badgeLabel(ModId.NIGHTCORE))
        assertFalse(nightcore.isPitchPreserved(ModId.NIGHTCORE))

        val windUp = config.toggle(ModId.WIND_UP).first
        assertEquals("1.00→1.50×", windUp.rateSummary())
        assertEquals("WU 1.0→1.5×", windUp.badgeLabel(ModId.WIND_UP))
        assertEquals("1.0→1.5×", windUp.compactRateSummary())
        assertFalse(windUp.isPitchPreserved(ModId.WIND_UP))

        val windDown = config.toggle(ModId.WIND_DOWN).first
        assertEquals("1.00→0.75×", windDown.rateSummary())
        assertEquals("WD 1.0→0.75×", windDown.badgeLabel(ModId.WIND_DOWN))
        assertFalse(windDown.isPitchPreserved(ModId.WIND_DOWN))
    }

    @Test
    fun native_and_storage_json_round_trip_and_legacy_autoplay_migration() {
        assertEquals("", ModConfig().toNativeJson())

        val active = ModConfig()
            .toggle(ModId.EASY).first
            .withDoubleTimeRate(1.25f)
            .toggle(ModId.DOUBLE_TIME).first
        val native = active.toNativeJson()
        val root = JSONObject(native)
        assertEquals("double_time", root.getJSONObject("rate").getString("kind"))
        assertEquals(1.25, root.getJSONObject("rate").getDouble("rate"), 1e-6)
        assertEquals("preserve", root.getJSONObject("rate").getString("pitch"))
        assertEquals(active, ModConfig.fromJson(native))

        val winding = ModConfig()
            .withWindUp(0.80f, 1.60f)
            .toggle(ModId.WIND_UP).first
        val windRoot = JSONObject(winding.toNativeJson())
        assertEquals("wind_up", windRoot.getJSONObject("rate").getString("kind"))
        assertEquals("follow_rate", windRoot.getJSONObject("rate").getString("pitch"))
        assertEquals(0.80, windRoot.getJSONObject("rate").getDouble("initial"), 1e-6)
        assertEquals(1.60, windRoot.getJSONObject("rate").getDouble("final_rate"), 1e-6)
        assertEquals(winding, ModConfig.fromJson(winding.toNativeJson()))

        val remembered = ModConfig()
            .withHalfTimeRate(0.85f)
            .withDoubleTimeRate(1.75f)
            .withNightcoreRate(1.25f)
            .withCustomSpeedRate(1.35f)
            .withWindUp(0.90f, 1.80f)
            .withWindDown(1.90f, 0.70f)
            .toggle(ModId.CUSTOM_SPEED).first
            .toggle(ModId.CUSTOM_SPEED).first
        assertEquals(remembered, ModConfig.fromJson(remembered.toStorageJson()))
        val storage = JSONObject(remembered.toStorageJson())
        assertEquals(1.35, storage.getJSONObject("rates").getDouble("custom_speed"), 1e-6)
        assertTrue(storage.getJSONArray("enabled").length() == 0)
        assertEquals(2, storage.getInt("schema"))

        val legacy = ModConfig.fromJson(null, legacyAutoplay = true)
        assertEquals(setOf(ModId.AUTOPLAY), legacy.enabled)
        assertTrue(legacy.autoplay)
        assertEquals(setOf(ModId.AUTOPLAY), ModConfig.fromJson("", legacyAutoplay = true).enabled)
        assertEquals(setOf(ModId.AUTOPLAY), ModConfig.fromJson("   ", legacyAutoplay = true).enabled)
        assertEquals(emptySet<ModId>(), ModConfig.fromJson(null, legacyAutoplay = false).enabled)
        assertEquals(emptySet<ModId>(), ModConfig.fromJson("""{"enabled":[]}""", legacyAutoplay = true).enabled)
        assertFalse(ModConfig.fromJson(active.toNativeJson(), legacyAutoplay = true).autoplay)
    }

    @Test
    fun from_json_resolves_conflicts_clamps_rates_and_accepts_rate_only_snapshots() {
        val conflicting = ModConfig.fromJson(
            """{"enabled":["hard_rock","easy","double_time","half_time","perfect","sudden_death"]}""",
        )
        assertEquals(
            setOf(ModId.EASY, ModId.HALF_TIME, ModId.SUDDEN_DEATH),
            conflicting.enabled,
        )
        assertFalse(conflicting.enabled.any { mod ->
            conflicting.enabled.any { other -> other != mod && other in mod.conflictsWith() }
        })

        val clamped = ModConfig.fromJson(
            """{"enabled":["double_time"],"rate":{"kind":"double_time","rate":99.0}}""",
        )
        assertEquals(2.00f, clamped.doubleTimeRate, 0.0f)

        val clampedLow = ModConfig.fromJson(
            """{"enabled":["half_time"],"rate":{"kind":"half_time","rate":0.01}}""",
        )
        assertEquals(0.50f, clampedLow.halfTimeRate, 0.0f)

        val rateOnly = ModConfig.fromJson(
            """{"enabled":[],"rate":{"kind":"custom_speed","rate":0.8}}""",
        )
        assertEquals(setOf(ModId.CUSTOM_SPEED), rateOnly.enabled)
        assertEquals(0.80f, rateOnly.customSpeedRate, 0.0f)

        val invalidRamp = ModConfig.fromJson(
            """{"enabled":["wind_up"],"rate":{"kind":"wind_up","initial":1.5,"final_rate":1.0}}""",
        )
        assertTrue(invalidRamp.windUpInitial < invalidRamp.windUpFinal)

        assertEquals(ModConfig(), ModConfig.fromJson("not-json"))
    }

    @Test
    fun only_autoplay_is_unranked() {
        for (mod in ModId.entries) {
            val config = ModConfig().toggle(mod).first
            assertEquals(mod == ModId.AUTOPLAY, config.isUnranked)
        }
    }

    @Test
    fun rate_multiplier_matches_rust_anchor_points_and_clamps() {
        assertEquals(0.20, ModConfig.rateMultiplier(0.50), 1e-12)
        assertEquals(0.55, ModConfig.rateMultiplier(0.75), 1e-12)
        assertEquals(1.00, ModConfig.rateMultiplier(1.00), 1e-12)
        assertEquals(1.23, ModConfig.rateMultiplier(1.50), 1e-12)
        assertEquals(1.46, ModConfig.rateMultiplier(2.00), 1e-12)
        assertEquals(0.20, ModConfig.rateMultiplier(0.20), 1e-12)
        assertEquals(1.46, ModConfig.rateMultiplier(2.50), 1e-12)
        assertEquals(1.00, ModConfig.rateMultiplier(Double.NaN), 1e-12)
        assertEquals(1.00, ModConfig.rateMultiplier(Double.POSITIVE_INFINITY), 1e-12)
        var previous = ModConfig.rateMultiplier(0.50)
        for (step in 51..200) {
            val next = ModConfig.rateMultiplier(step / 100.0)
            assertTrue(next >= previous)
            previous = next
        }
    }

    @Test
    fun score_multipliers_match_rust_static_and_rate_factors() {
        val config = ModConfig()
        assertEquals(1.0, config.staticScoreMultiplier(), 1e-12)
        assertEquals(1.0, config.scoreMultiplier(), 1e-12)
        assertEquals(1.0 to 1.0, config.scoreMultiplierRange())

        fun staticOf(mod: ModId) = ModConfig().toggle(mod).first.staticScoreMultiplier()
        assertEquals(0.80, staticOf(ModId.EASY), 1e-12)
        assertEquals(0.85, staticOf(ModId.STRAIGHT_FALL), 1e-12)
        assertEquals(1.09, staticOf(ModId.HARD_ROCK), 1e-12)
        assertEquals(1.00, staticOf(ModId.SUDDEN_DEATH), 1e-12)
        assertEquals(1.00, staticOf(ModId.PERFECT), 1e-12)
        assertEquals(1.04, staticOf(ModId.HIDDEN), 1e-12)
        assertEquals(1.25, staticOf(ModId.INVISIBLE), 1e-12)
        assertEquals(1.20, staticOf(ModId.FLASHLIGHT), 1e-12)
        assertEquals(1.00, staticOf(ModId.AUTOPLAY), 1e-12)
        assertEquals(0.10, staticOf(ModId.RELAX), 1e-12)
        assertEquals(0.85, staticOf(ModId.INFINITE_JUST_REFLEC), 1e-12)
        assertEquals(1.00, staticOf(ModId.MUTED), 1e-12)
        assertEquals(0.80, staticOf(ModId.SYNESTHESIA), 1e-12)

        val stacked = config.toggle(ModId.HIDDEN).first.toggle(ModId.HARD_ROCK).first
        assertEquals(1.04 * 1.09, stacked.staticScoreMultiplier(), 1e-12)

        val floored = config
            .toggle(ModId.EASY).first
            .toggle(ModId.STRAIGHT_FALL).first
            .toggle(ModId.RELAX).first
            .toggle(ModId.INFINITE_JUST_REFLEC).first
            .toggle(ModId.SYNESTHESIA).first
        val flooredStatic = 0.8 * 0.85 * 0.1 * 0.85 * 0.8
        assertEquals(flooredStatic, floored.staticScoreMultiplier(), 1e-12)
        assertEquals(0.01, floored.scoreMultiplierAtRate(0.50), 1e-12)
        assertEquals(flooredStatic, floored.scoreMultiplier(), 1e-12)
        val flooredWithSlow = floored.withCustomSpeedRate(0.50f).toggle(ModId.CUSTOM_SPEED).first
        assertEquals(0.01, flooredWithSlow.scoreMultiplier(), 1e-12)
        assertEquals(0.01 to 0.01, flooredWithSlow.scoreMultiplierRange())
    }

    @Test
    fun rate_mods_multiplier_and_ramp_range_match_rust() {
        val halfTime = ModConfig().toggle(ModId.HALF_TIME).first
        assertEquals(0.55, halfTime.scoreMultiplier(), 1e-12)
        assertEquals(0.55, halfTime.scoreMultiplierRange().first, 1e-12)
        assertEquals(0.55, halfTime.scoreMultiplierRange().second, 1e-12)

        val doubleTime = ModConfig().toggle(ModId.DOUBLE_TIME).first
        assertEquals(1.23, doubleTime.scoreMultiplier(), 1e-12)
        assertEquals(1.23, doubleTime.scoreMultiplierRange().first, 1e-12)
        assertEquals(1.23, doubleTime.scoreMultiplierRange().second, 1e-12)

        val nightcore = ModConfig().toggle(ModId.NIGHTCORE).first
        assertEquals(1.23, nightcore.scoreMultiplier(), 1e-12)

        val custom = ModConfig().toggle(ModId.CUSTOM_SPEED).first
        assertEquals(1.00, custom.scoreMultiplier(), 1e-12)
        assertEquals(1.46, custom.withCustomSpeedRate(2.00f).scoreMultiplier(), 1e-12)

        val windUp = ModConfig().toggle(ModId.WIND_UP).first
        assertEquals(1.0, windUp.scoreMultiplierRange().first, 1e-12)
        assertEquals(1.23, windUp.scoreMultiplierRange().second, 1e-12)
        assertEquals(1.115, windUp.scoreMultiplier(), 1e-12)

        val windDown = ModConfig().toggle(ModId.WIND_DOWN).first
        assertEquals(1.0, windDown.scoreMultiplierRange().first, 1e-12)
        assertEquals(0.55, windDown.scoreMultiplierRange().second, 1e-12)
        assertEquals(0.775, windDown.scoreMultiplier(), 1e-12)

        val stacked = ModConfig().toggle(ModId.EASY).first.toggle(ModId.DOUBLE_TIME).first
        assertEquals(0.80 * 1.23, stacked.scoreMultiplier(), 1e-12)
    }

    @Test
    fun single_mod_and_total_multiplier_labels_use_two_decimals_and_ramp_arrows() {
        val config = ModConfig()
        assertEquals("×0.80", config.singleModMultiplierLabel(ModId.EASY))
        assertEquals("×1.09", config.singleModMultiplierLabel(ModId.HARD_ROCK))
        assertEquals("×0.85", config.singleModMultiplierLabel(ModId.STRAIGHT_FALL))
        assertEquals("×1.23", config.singleModMultiplierLabel(ModId.DOUBLE_TIME))
        assertEquals("×1.00→1.23", config.singleModMultiplierLabel(ModId.WIND_UP))
        assertEquals("×1.00", config.singleModMultiplierLabel(ModId.CUSTOM_SPEED))
        assertEquals("×1.00", config.singleModMultiplierLabel(ModId.AUTOPLAY))
        assertEquals("×1.00", config.scoreMultiplierLabel())
        assertEquals("×1.23", config.toggle(ModId.DOUBLE_TIME).first.scoreMultiplierLabel())
        assertEquals("×1.00→1.23", config.toggle(ModId.WIND_UP).first.scoreMultiplierLabel())
        assertEquals("×1.00→0.55", config.toggle(ModId.WIND_DOWN).first.scoreMultiplierLabel())
        assertEquals("×0.55→1.00", ModConfig().toggle(ModId.WIND_UP).first.withWindUp(0.75f, 1.0f).scoreMultiplierLabel())
    }

    @Test
    fun legacy_vertical_fall_and_infinite_jr_migrate_once_and_stay_off_after_schema_two() {
        val legacyBlank = ModConfig.fromJson(
            null,
            legacyAutoplay = true,
            legacyVerticalFall = true,
            legacyInfiniteJustReflec = true,
        )
        assertEquals(
            setOf(ModId.AUTOPLAY, ModId.STRAIGHT_FALL, ModId.INFINITE_JUST_REFLEC),
            legacyBlank.enabled,
        )

        val oldStorage = """{"enabled":["easy"],"rates":{"half_time":0.75}}"""
        val migrated = ModConfig.fromJson(
            oldStorage,
            legacyVerticalFall = true,
            legacyInfiniteJustReflec = true,
        )
        assertEquals(
            setOf(ModId.EASY, ModId.STRAIGHT_FALL, ModId.INFINITE_JUST_REFLEC),
            migrated.enabled,
        )

        // A schema-2 save where the user explicitly turned both switches off must trust `mods`
        // even if the legacy boolean preferences were somehow still true.
        val savedAfterDisabling = ModConfig()
            .toggle(ModId.STRAIGHT_FALL).first
            .toggle(ModId.INFINITE_JUST_REFLEC).first
            .toggle(ModId.STRAIGHT_FALL).first
            .toggle(ModId.INFINITE_JUST_REFLEC).first
            .toggle(ModId.EASY).first
            .toStorageJson()
        assertEquals(2, JSONObject(savedAfterDisabling).getInt("schema"))
        val reopened = ModConfig.fromJson(
            savedAfterDisabling,
            legacyVerticalFall = true,
            legacyInfiniteJustReflec = true,
        )
        assertEquals(setOf(ModId.EASY), reopened.enabled)
    }

    @Test
    fun canonical_rate_avoids_float_drift_in_multiplier_and_label() {
        val cases = listOf(0.52f, 0.60f, 0.78f, 0.90f, 1.60f)
        for (rate in cases) {
            val config = ModConfig()
                .toggle(ModId.CUSTOM_SPEED).first
                .withCustomSpeedRate(rate)
                .toggle(ModId.INVISIBLE).first
            val canonical = (rate.toDouble() * 100.0).let { kotlin.math.round(it) } / 100.0
            val expected = ModConfig.rateMultiplier(canonical) * 1.25
            assertEquals("rate $rate raw", expected, config.scoreMultiplier(), 1e-12)
        }
        val config = ModConfig()
            .toggle(ModId.HALF_TIME).first
            .withHalfTimeRate(0.90f)
            .toggle(ModId.INVISIBLE).first
        assertEquals(1.025, config.scoreMultiplier(), 1e-12)
        assertEquals("×1.03", config.scoreMultiplierLabel())
        assertTrue(config.showsScoreMultiplier())
        assertFalse(ModConfig().toggle(ModId.MUTED).first.showsScoreMultiplier())
        assertFalse(ModConfig().toggle(ModId.AUTOPLAY).first.toggle(ModId.DOUBLE_TIME).first.showsScoreMultiplier())
    }

    @Test
    fun wind_rate_normalization_matches_the_js_contract() {
        val up = ModConfig().toggle(ModId.WIND_UP).first
        val upFinal = up.withWindUpFinal(0.90f)
        assertEquals(1.00f, upFinal.windUpInitial, 0f)
        assertEquals(1.01f, upFinal.windUpFinal, 0f)

        val upInitial = up.withWindUpInitial(1.80f)
        assertEquals(1.49f, upInitial.windUpInitial, 0f)
        assertEquals(1.50f, upInitial.windUpFinal, 0f)

        val upCombined = up.withWindUp(1.80f, 1.20f)
        assertEquals(1.80f, upCombined.windUpInitial, 0f)
        assertEquals(1.81f, upCombined.windUpFinal, 0f)

        val down = ModConfig().toggle(ModId.WIND_DOWN).first
        val downInitial = down.withWindDownInitial(0.70f)
        assertEquals(0.76f, downInitial.windDownInitial, 0f)
        assertEquals(0.75f, downInitial.windDownFinal, 0f)

        val downFinal = down.withWindDownFinal(1.20f)
        assertEquals(1.00f, downFinal.windDownInitial, 0f)
        assertEquals(0.99f, downFinal.windDownFinal, 0f)

        val downCombined = down.withWindDown(0.80f, 1.20f)
        assertEquals(0.80f, downCombined.windDownInitial, 0f)
        assertEquals(0.79f, downCombined.windDownFinal, 0f)
    }
}
