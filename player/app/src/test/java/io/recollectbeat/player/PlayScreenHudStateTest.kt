package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayScreenHudStateTest {
    private fun playingHud(): HudState = requireNotNull(
        HudState.parse(
            """
            {
              "session": 7,
              "phase": "playing",
              "frame": 120,
              "t": 2.345,
              "score": 10,
              "combo": 2,
              "max_combo": 2,
              "display_score": 10,
              "just": 2,
              "great": 1,
              "good": 0,
              "keep": 0,
              "miss": 0,
              "objects": 3,
              "total": 16,
              "judgements": [
                {"frame": 120, "note": 3, "grade": "JUST", "x": 128, "y": 1098}
              ]
            }
            """.trimIndent(),
        ),
    )

    @Test
    fun screen_snapshot_ignores_transient_clock_and_caption_changes() {
        val base = playingHud()
        val later = base.copy(
            frame = 180,
            t = 3.5,
            judgements = listOf(JudgementFlash(180, 4, "GREAT", 384, 1098, 1098, 1098)),
            keeps = listOf(KeepCaption(5, 128, 1098, 1098, 1098)),
        )

        assertTrue(base.hasSameScreenState(later))
        val snapshot = base.screenSnapshot()
        assertEquals(0, snapshot.frame)
        assertEquals(0.0, snapshot.t, 0.0)
        assertTrue(snapshot.judgements.isEmpty())
        assertTrue(snapshot.keeps.isEmpty())
        assertTrue(base.hasSameScreenState(snapshot))
    }

    @Test
    fun rate_changes_do_not_invalidate_screen_state_and_are_cleared_in_snapshot() {
        val base = playingHud()
        val faster = base.copy(rate = 1.75)
        val slower = base.copy(rate = 0.75)

        assertTrue(base.hasSameScreenState(faster))
        assertTrue(base.hasSameScreenState(slower))
        assertTrue(base.hasSameScreenState(faster.screenSnapshot()))
        assertEquals(1.0, faster.screenSnapshot().rate, 0.0)
        assertEquals(1.0, slower.screenSnapshot().rate, 0.0)
    }

    @Test
    fun huds_state_parse_reads_mods_failure_reason_and_rate() {
        val json = """
            {
              "session": 7,
              "phase": "playing",
              "mods": ["double_time", "easy"],
              "mods_snapshot": {
                "enabled": ["easy", "double_time"],
                "rate": { "kind": "double_time", "rate": 1.5, "initial": 1.5, "final_rate": 1.5, "pitch": "preserve" }
              },
              "failure_reason": "sudden_death",
              "rate": 1.45
            }
        """.trimIndent()
        val hud = requireNotNull(HudState.parse(json))
        assertEquals(listOf("double_time", "easy"), hud.mods)
        assertEquals("1.50×", hud.modsRateLabel)
        assertEquals("sudden_death", hud.failureReason)
        assertEquals(1.45, hud.rate, 1e-6)

        val cleared = requireNotNull(HudState.parse(json.replace("\"failure_reason\": \"sudden_death\"", "\"failure_reason\": null")))
        assertEquals(null, cleared.failureReason)
        assertEquals(listOf("double_time", "easy"), cleared.mods)
        val missing = requireNotNull(HudState.parse("""{"phase":"playing"}"""))
        assertTrue(missing.mods.isEmpty())
        assertEquals(null, missing.failureReason)
        assertEquals(1.0, missing.rate, 0.0)
    }

    @Test
    fun huds_state_parse_reads_score_multiplier_and_range() {
        val json = """
            {
              "session": 7,
              "phase": "playing",
              "unranked": false,
              "mods": ["easy"],
              "score_multiplier": 0.56,
              "score_multiplier_range": [0.55, 1.23]
            }
        """.trimIndent()
        val hud = requireNotNull(HudState.parse(json))
        assertEquals(0.56, hud.scoreMultiplier, 1e-9)
        assertEquals(0.55, hud.scoreMultiplierRange.first, 1e-9)
        assertEquals(1.23, hud.scoreMultiplierRange.second, 1e-9)
        assertEquals("×0.55→1.23", hud.scoreMultiplierLabel)
        assertFalse(hud.unranked)

        val defaulted = requireNotNull(HudState.parse("""{"phase":"playing"}"""))
        assertEquals(1.0, defaulted.scoreMultiplier, 0.0)
        assertEquals(1.0 to 1.0, defaulted.scoreMultiplierRange)
        assertEquals("×1.00", defaulted.scoreMultiplierLabel)

        val single = requireNotNull(HudState.parse("""{"phase":"ended","score_multiplier":1.25,"score_multiplier_range":[1.25,1.25]}"""))
        assertEquals("×1.25", single.scoreMultiplierLabel)

        val malformed = requireNotNull(
            HudState.parse("""{"phase":"playing","score_multiplier":1.25,"score_multiplier_range":[1.25]}"""),
        )
        assertEquals(1.25 to 1.25, malformed.scoreMultiplierRange)
    }

    @Test
    fun ended_unranked_ignores_ranked_mods_without_autoplay() {
        val ranked = requireNotNull(
            HudState.parse("""{"phase":"ended","unranked":false,"mods":["easy","double_time"]}"""),
        )
        assertFalse(ranked.unranked)

        val autoplay = requireNotNull(
            HudState.parse("""{"phase":"ended","autoplay":true,"unranked":true,"mods":["autoplay"]}"""),
        )
        assertTrue(autoplay.unranked)
    }

    @Test
    fun screen_state_detects_every_visible_field_change() {
        val base = playingHud()
        val variants = listOf(
            base.copy(session = 8),
            base.copy(phase = Phase.PAUSED),
            base.copy(autoplay = true),
            base.copy(unranked = true),
            base.copy(mods = listOf("easy")),
            base.copy(modsRateLabel = "1.50×"),
            base.copy(scoreMultiplier = 1.25),
            base.copy(scoreMultiplierRange = 1.0 to 1.23),
            base.copy(failureReason = "sudden_death"),
            base.copy(score = 11),
            base.copy(combo = 3),
            base.copy(maxCombo = 3),
            base.copy(judgementUnits = 1),
            base.copy(reflecLaunches = 1),
            base.copy(reflecLimit = 2),
            base.copy(resultRate = 9800),
            base.copy(resultRank = "S"),
            base.copy(resultRankArt = true),
            base.copy(resultSide = 1),
            base.copy(collection = ResultCollection(listOf(1, 0), listOf(2, 0), 1, true)),
            base.copy(rival = ResultValues(1, listOf(0, 0, 0, 0, 0), 1, 0, 0, 0, 0, "C", false)),
            base.copy(resultRecordArt = true),
            base.copy(resultTitleArt = true),
            base.copy(resultStartNs = 1L),
            base.copy(entranceFrames = 10),
            base.copy(entranceLead = 10),
            base.copy(entranceSkipped = true),
            base.copy(normalClear = true),
            base.copy(displayScore = 11),
            base.copy(just = 3),
            base.copy(great = 2),
            base.copy(good = 1),
            base.copy(keep = 1),
            base.copy(miss = 1),
            base.copy(objects = 4),
            base.copy(total = 17),
            base.copy(judgeAreaPercent = 90),
            base.copy(gauge = 1),
            base.copy(life = 1),
            base.copy(lifeMax = 2),
            base.copy(achievement = 1.0),
            base.copy(gaugeMode = "hard"),
            base.copy(gaugeMax = 2),
        )

        variants.forEachIndexed { index, variant ->
            assertFalse("variant $index must invalidate the screen snapshot", base.hasSameScreenState(variant))
        }
    }

    @Test
    fun gauge_life_and_achievement_quantize_screen_state_updates() {
        val base = playingHud().copy(gauge = 5000, gaugeMax = 10000, achievement = 0.5, life = 300, lifeMax = 1000)
        val subQuantum = base.copy(gauge = 5004, achievement = 0.50004)
        val gaugeStep = base.copy(gauge = 5006)
        val achievementStep = base.copy(achievement = 0.5001)
        val lifeStep = base.copy(life = 299)
        val hardMode = base.copy(gaugeMode = "hard")

        assertEquals(500, base.gaugePermille())
        assertEquals(5000, base.achievementBasisPoints())
        assertTrue(base.hasSameScreenState(subQuantum))
        assertFalse(base.hasSameScreenState(gaugeStep))
        assertFalse(base.hasSameScreenState(achievementStep))
        assertFalse(base.hasSameScreenState(lifeStep))
        assertFalse(base.hasSameScreenState(hardMode))
        assertEquals(501, gaugeStep.gaugePermille())
        assertEquals(5001, achievementStep.achievementBasisPoints())
        assertEquals(10000, base.copy(achievement = 1.5).achievementBasisPoints())
        assertEquals(0, base.copy(achievement = -0.2).achievementBasisPoints())
    }

    @Test
    fun huds_state_parse_reads_gauge_life_and_achievement_defaults() {
        val json = """
            {
              "session": 7,
              "phase": "playing",
              "gauge": 8125,
              "gauge_max": 10000,
              "achievement": 0.9876,
              "life": 640,
              "life_max": 1000,
              "gauge_mode": "hard"
            }
        """.trimIndent()
        val hud = requireNotNull(HudState.parse(json))
        assertEquals(8125, hud.gauge)
        assertEquals(10000, hud.gaugeMax)
        assertEquals(0.9876, hud.achievement, 1e-9)
        assertEquals(640, hud.life)
        assertEquals(1000, hud.lifeMax)
        assertEquals("hard", hud.gaugeMode)
        assertEquals(9876, hud.achievementBasisPoints())

        val defaults = requireNotNull(HudState.parse("""{"phase":"playing","gauge_max":0}"""))
        assertEquals(0, defaults.gauge)
        assertEquals(1, defaults.gaugeMax)
        assertEquals(0.0, defaults.achievement, 0.0)
        assertEquals(0, defaults.life)
        assertEquals(0, defaults.lifeMax)
        assertEquals("standard", defaults.gaugeMode)
        assertEquals(0, defaults.gaugePermille())
    }


    @Test
    fun debug_clock_formats_milliseconds_without_string_format() {
        assertEquals("0.000", formatHudTime(0L))
        assertEquals("1.000", formatHudTime(1000L))
        assertEquals("-0.001", formatHudTime(-1L))
        assertEquals("5.917", formatHudTime(5917L))
        assertEquals("-5.917", formatHudTime(-5917L))
        assertEquals("60.000", formatHudTime(60000L))

        val clock = HudClock.from(150, -5.9176)
        assertEquals(150, clock.frame)
        assertEquals(-5918L, clock.timeMillis)
        assertEquals("-5.918", formatHudTime(clock.timeMillis))
        assertEquals(0L, HudClock.from(1, Double.NaN).timeMillis)
    }

    @Test
    fun timing_and_calibration_fields_parse_separately_without_dev_ms_judgements() {
        val json = """
            {
              "session": 7,
              "phase": "playing",
              "frame": 120,
              "t": 2.345,
              "score": 10,
              "combo": 2,
              "max_combo": 2,
              "display_score": 10,
              "just": 2,
              "great": 1,
              "good": 0,
              "keep": 0,
              "miss": 0,
              "objects": 3,
              "total": 16,
              "judgements": [
                {"frame": 120, "note": 3, "grade": "JUST", "x": 128, "y": 1098}
              ],
              "timing": {
                "samples": 3,
                "min_samples": 50,
                "last_ms": 16.6667,
                "mean_ms": 0.0,
                "median_ms": 0.0,
                "early": 0,
                "on_time": 3,
                "late": 0
              },
              "calibration": {"status": "insufficient"},
              "audio_driven": true,
              "timing_contaminated": false,
              "run_offset_ms": 20
            }
        """.trimIndent()

        val hud = requireNotNull(HudState.parse(json))
        assertEquals(1, hud.judgements.size)
        assertEquals("JUST", hud.judgements.single().grade)
        assertTrue(hud.hasSameScreenState(hud.screenSnapshot()))
        assertTrue(hud.screenSnapshot().judgements.isEmpty())
        assertTrue(hud.hasSameScreenState(hud.copy(judgements = emptyList())))

        val timing = requireNotNull(TimingState.parse(json))
        assertEquals(3, timing.samples)
        assertEquals(CalibrationState.Insufficient, timing.calibration)
        assertEquals(20, timing.runOffsetMs)

        val withoutTiming = requireNotNull(HudState.parse(json.replace("\"timing\": {", "\"ignored\": {")))
        assertEquals(hud.hasSameScreenState(withoutTiming), true)
        assertFalse(json.contains("dev_ms"))
        assertFalse(hud.judgements.any { it.key.contains("dev_ms") })
    }
}
