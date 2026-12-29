package io.recollectbeat.player

import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.snapshots.SnapshotStateObserver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class GameplayFrameTest {
    @Test
    fun transportAcceptsBothSessionWordsAndNeverRetainsTheJniBuffer() {
        val frame = GameplayFrame(0x1234_5678_fedc_ba98L)
        val buffer = IntArray(64) { it }
        buffer[0] = 0xfedc_ba98.toInt()
        buffer[1] = 0x12345678
        buffer[21] = 0b110101
        buffer[23] = -2500
        buffer[25] = 1250
        buffer[27] = -67
        buffer[29] = 16
        buffer[47] = -2750
        buffer[48] = 1250
        assertTrue(frame.publish(buffer))
        buffer[1]++
        buffer[3] = 9000
        assertFalse(frame.publish(buffer))
        buffer[1]--
        buffer[0]++
        assertFalse(frame.publish(buffer))
        assertFalse(frame.publish(buffer.copyOf(63)))
        assertEquals(2, frame.frame)
        assertEquals(3, frame.score)
        assertEquals(4, frame.combo)
        assertEquals(5, frame.rivalScore)
        assertEquals(6, frame.rivalCombo)
        assertEquals(7, frame.achievementBp)
        assertEquals(8, frame.rankIndex)
        assertEquals(9, frame.clear)
        assertEquals(10, frame.charge(false))
        assertEquals(11, frame.charge(true))
        assertEquals(12, frame.life(false))
        assertEquals(13, frame.lifeMax(false))
        assertEquals(14, frame.life(true))
        assertEquals(15, frame.lifeMax(true))
        assertEquals((16..20).toList(), List(5, frame::count))
        assertTrue(frame.hard && frame.unbroken(false) && frame.showRival && frame.danger)
        assertFalse(frame.unbroken(true) || frame.normalClear)
        assertEquals(-2500, frame.timeMs)
        assertEquals(24, frame.durationMs)
        assertEquals(1.25, frame.rate, 0.0)
        assertEquals(26, frame.samples)
        assertEquals(-67, frame.meanX10)
        assertEquals(28, frame.urX10)
        assertEquals((30..45).toList(), List(frame.errorCount, frame::errorX10))
        assertEquals(46, frame.tick)
        assertEquals(-2.75f, frame.hudShake, 0f)
        assertEquals(1.25f, frame.barShake, 0f)
    }

    @Test
    fun advancingClockAndChangingRivalFlagsDoNotInvalidateLocalScoreOrGauge() {
        val frame = GameplayFrame(1)
        val buffer = IntArray(64).apply { this[0] = 1 }
        val invalidated = mutableSetOf<String>()
        val observer = SnapshotStateObserver { it() }
        val changed: (String) -> Unit = { invalidated.add(it) }
        observer.start()
        try {
            observer.observeReads("score", changed) { frame.score }
            observer.observeReads("gauge", changed) { frame.hard; frame.clear }
            observer.observeReads("progress", changed) { frame.timeMs }
            observer.observeReads("rival", changed) { frame.showRival }
            repeat(60) {
                buffer[2]++
                buffer[23] += 16
                buffer[21] = 16
                assertTrue(frame.publish(buffer))
                Snapshot.sendApplyNotifications()
            }
            assertEquals(setOf("rival", "progress"), invalidated)
            invalidated.clear()
            buffer[3] = 10
            frame.publish(buffer)
            Snapshot.sendApplyNotifications()
            assertEquals(setOf("score"), invalidated)
        } finally {
            observer.stop()
        }
    }

    @Test
    fun liveJsonCannotRecomposeGameplayButSessionPhaseAndResultStillInvalidate() {
        val playing = requireNotNull(HudState.parse("""{"session":7,"phase":"playing"}"""))
        val changed = playing.copy(displayScore = 900, combo = 11, just = 11, life = 55, gauge = 700, achievement = .85)
        assertTrue(playing.samePlaySurface(changed))
        assertFalse(playing.samePlaySurface(changed.copy(session = 8)))
        assertFalse(playing.samePlaySurface(changed.copy(phase = Phase.PAUSED)))
        assertFalse(playing.copy(phase = Phase.ENDED).samePlaySurface(changed.copy(phase = Phase.ENDED)))
    }

    @Test
    fun fiveChargesAndLifeUseIndependentNormalizedAfpFrames() {
        assertEquals(listOf(1000, 1000, 420, 0, 0), List(5) { jrPermille(242, it) })
        assertEquals(0, jrPermille(-1, 0))
        assertEquals(1000, jrPermille(600, 4))
        assertEquals(0, lifePermille(99, 0))
        assertEquals(333, lifePermille(1, 3))
        assertEquals(1000, lifePermille(Int.MAX_VALUE, Int.MAX_VALUE))
        assertEquals((0..4).toList(), GaugeRole.entries.map { it.wire })
        val root = File("compiled").canonicalFile
        for (dir in listOf("anim/textures/gmparts", "anim/demo/textures/gmparts")) {
            assertEquals(root.resolve(dir), gaugeTextureDir(root, dir))
        }
        assertTrue(runCatching { gaugeTextureDir(root, "anim/../../another") }.isFailure)
    }

    @Test
    fun afpVerticesUseIndependentDestinationAndTextureDimensions() {
        val triangles = FloatArray(44)
        floatArrayOf(
            -.25f, 0f, .5f, .25f,
            1.25f, .5f, 1f, 0f,
            .5f, 1f, 0f, 1f,
        ).copyInto(triangles, 32)
        val xy = FloatArray(6)
        val uv = FloatArray(6)
        projectGaugeTriangle(triangles, TRIANGLE_WORDS, 200f, 16f, 512, 64, xy, uv)
        assertEquals(listOf(-50f, 0f, 250f, 8f, 100f, 16f), xy.toList())
        assertEquals(listOf(256f, 16f, 512f, 0f, 0f, 64f), uv.toList())
    }

    @Test
    fun explicitStyleOverridesLegacyGaugeAndPresetDefaults() {
        val legacy = org.json.JSONObject().put("legacy_archive", "gmparts")
        assertEquals("modern_glass", gameplayStyle(null, false))
        assertEquals("arcade_bitmap", gameplayStyle(null, true))
        assertEquals("arcade_afp", gameplayStyle(legacy, false))
        assertEquals("minimal", gameplayStyle(legacy.put("style", "minimal"), true))
    }

    @Test
    fun measuredRefreshRateIsNotTheSimulationTickRate() {
        val frame = GameplayFrame(1)
        for (i in 0..120) frame.onVsync(i * 1_000_000_000L / 120)
        assertEquals(120, frame.refreshHz)
        for (i in 1..60) frame.onVsync(1_000_000_000L + i * 1_000_000_000L / 60)
        assertEquals(60, frame.refreshHz)
    }

    @Test
    fun persistentFallbackKeepsSurviveRepeatedPollsWithoutInvalidatingTheScreen() {
        val json = """{"session":7,"phase":"playing","keeps":[{"note":4,"x":384,"line_y":1098,"aux_y":870}]}"""
        val playing = requireNotNull(HudState.parse(json))
        val next = requireNotNull(HudState.parse(json))
        assertEquals(4, playing.keeps.single().note)
        assertEquals(playing.keeps, next.keeps)
        assertTrue(playing.samePlaySurface(next.copy(keeps = emptyList())))
        assertTrue(playing.screenSnapshot().keeps.isEmpty())
    }

    @Test
    fun earlyLateAndProgressClampIncludingNegativeLeadIn() {
        assertEquals(0f, errorFraction(-1250, 100), 0f)
        assertEquals(.5f, errorFraction(0, 100), 0f)
        assertEquals(.75f, errorFraction(500, 100), 0f)
        assertEquals(1f, errorFraction(1024, 100), 0f)
        assertEquals(0f, progressFraction(-500, 12000), 0f)
        assertEquals(0f, progressFraction(500, 0), 0f)
        assertEquals(.5f, progressFraction(500, 1000), 0f)
        assertEquals(1f, progressFraction(1250, 1000), 0f)
    }
}
