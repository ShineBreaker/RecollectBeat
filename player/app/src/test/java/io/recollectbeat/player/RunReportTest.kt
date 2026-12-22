package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class RunReportTest {
    @get:org.junit.Rule
    val directory = org.junit.rules.TemporaryFolder()
    @Test
    fun parsesTheRustReportSchema() {
        val json = """{"schemaVersion":2,"score":921,"achievementBasisPoints":8765,"rank":"AA","playerSide":1,"clear":true,"chartHash":"fnv1a:12","difficulty":"h","autoplay":false,"counters":{"just":2,"great":1,"good":0,"keep":0,"miss":1},"timingBuckets":[1,2,3,4,5,6,7,8],"byNoteKind":[{"just":0,"great":0,"good":0,"keep":0,"miss":0},{"just":0,"great":0,"good":0,"keep":0,"miss":0},{"just":0,"great":0,"good":0,"keep":0,"miss":0},{"just":0,"great":0,"good":0,"keep":0,"miss":0}],"bySide":[{"just":1,"great":0,"good":0,"keep":0,"miss":0},{"just":1,"great":1,"good":0,"keep":0,"miss":1}],"byPosition":[{"just":1,"great":1,"good":0,"keep":0,"miss":0},{"just":1,"great":0,"good":0,"keep":0,"miss":1}],"sections":[{"startMs":0,"endMs":8000,"lostWeight":6,"accuracy":0.75}],"lossBySection":[0],"losses":[{"arrivalMs":3000,"grade":"MISS"}],"rankGap":{"nextRank":"AAA","weightNeeded":12},"timing":{"samples":4,"mean_ms":-2,"median_ms":-3,"early":2,"on_time":1,"late":1}}"""
        val report = RunReport.parse(json.replaceFirst("{", """{"chartAnalysis":{"axes":{"volume":4.5},"tags":["dense_chords"]},"""))
        assertNotNull(report)
        assertEquals(-2.0, report!!.timingMeanMs, 0.001)
        assertEquals(-3.0, report.timingMedianMs, 0.001)
        assertEquals(1, report.timingOnTime)
        assertEquals("h", report?.difficulty)
        assertEquals(8765, report?.achievement)
        assertEquals(4, report?.counters?.total)
        assertEquals(4, report?.bySide?.sumOf { it.total })
        assertEquals(4.5, report?.chartAxes?.get("volume") ?: 0.0, 0.01)
        assertEquals("dense_chords", report?.chartTags?.single())
        assertEquals(3000, report.losses.single().arrivalMs)
        val store = RunStore(directory.root, "song", "h")
        store.append(1, report)
        store.append(1, report)
        store.append(2, report.copy(autoplay = true))
        store.append(3, report)
        directory.root.walk().first { it.extension == "jsonl" }.appendText("broken\n")
        val reopened = RunStore(directory.root, "song", "h")
        assertEquals(2, reopened.read(report.chartHash).matching.size)
        assertEquals(2, reopened.read("different").changedChartRuns)
        assertEquals(0, reopened.read("different").matching.size)
        reopened.clear()
        assertEquals(0, store.read(report.chartHash).matching.size)
    }

    @Test
    fun malformedOrErrorPayloadDoesNotBecomeAReport() {
        assertNull(RunReport.parse("""{"error":"session changed"}"""))
        assertNull(RunReport.parse("not-json"))
    }
}
