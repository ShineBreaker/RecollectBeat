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
        store.append(2, report.copy(unranked = true))
        store.append(3, report)
        val changedChart = report.copy(
            chartHash = "fnv1a:34",
            payload = report.payload.replace("fnv1a:12", "fnv1a:34"),
        )
        store.append(4, changedChart)
        val duplicateIdPackage = RunStore(directory.root, "folder/other/same-id", "h")
        duplicateIdPackage.append(1, report)
        assertEquals(1, duplicateIdPackage.read(report.chartHash).matching.size)
        directory.root.walk().first { it.extension == "jsonl" }.appendText("broken\n")
        val reopened = RunStore(directory.root, "song", "h")
        assertEquals(2, reopened.read(report.chartHash).matching.size)
        assertEquals(3, reopened.read("different").changedChartRuns)
        assertEquals(0, reopened.read("different").matching.size)
        assertEquals(3, reopened.readAll().size)
        assertEquals(setOf(report.chartHash, changedChart.chartHash), reopened.readAll().map(SavedRun::chartHash).toSet())
        reopened.clear()
        assertEquals(0, store.read(report.chartHash).matching.size)
    }

    @Test
    fun historyKeepsRecentRunsAndTheTwoIndependentPersonalBests() {
        val chart = RunReport.parse("""{"schemaVersion":2,"chartAnalysis":{"axes":{"volume":1},"tags":[]},"score":921,"achievementBasisPoints":8765,"rank":"AA","playerSide":0,"clear":true,"chartHash":"same","difficulty":"h","autoplay":false,"counters":{"just":0,"great":0,"good":0,"keep":0,"miss":0},"timingBuckets":[0,0,0,0,0,0,0,0],"byNoteKind":[],"bySide":[],"byPosition":[],"sections":[],"lossBySection":[],"losses":[],"timing":{"samples":0,"mean_ms":0,"median_ms":0,"early":0,"on_time":0,"late":0}}""")!!
        val store = RunStore(directory.root, "song", "h")
        repeat(205) { index ->
            val score = if (index == 0) 9999 else index
            val achievement = if (index == 1) 10000 else 8000 + index
            val payload = chart.payload.replace("\"score\":921", "\"score\":" + score)
                .replace("\"achievementBasisPoints\":8765", "\"achievementBasisPoints\":" + achievement)
            store.append(index.toLong(), chart.copy(score = score, achievement = achievement, payload = payload))
        }
        val runs = store.read("same").matching
        assertEquals(202, runs.size)
        assertEquals(9999, runs.maxOf(SavedRun::score))
        assertEquals(10000, runs.maxOf(SavedRun::achievement))
    }

    @Test
    fun parsesScoreMultiplierAndDefaultsMissingFieldToOne() {
        val base = """{"schemaVersion":2,"chartAnalysis":{"axes":{"volume":1},"tags":[]},"score":921,"achievementBasisPoints":8765,"rank":"AA","playerSide":0,"clear":true,"chartHash":"same","difficulty":"h","autoplay":false,"counters":{"just":0,"great":0,"good":0,"keep":0,"miss":0},"timingBuckets":[0,0,0,0,0,0,0,0],"byNoteKind":[],"bySide":[],"byPosition":[],"sections":[],"lossBySection":[],"losses":[],"timing":{"samples":0,"mean_ms":0,"median_ms":0,"early":0,"on_time":0,"late":0}}"""
        val legacy = RunReport.parse(base)
        assertNotNull(legacy)
        assertEquals(1.0, legacy!!.scoreMultiplier, 0.0)
        assertEquals("×1.00", legacy.scoreMultiplierLabel)

        val weighted = RunReport.parse(
            base.replaceFirst("{", """{"scoreMultiplier":1.23,"mods":{"enabled":["easy","double_time"],"rate":{"kind":"double_time","rate":1.5,"initial":1.5,"final_rate":1.5,"pitch":"preserve"}},"""),
        )
        assertNotNull(weighted)
        assertEquals(1.23, weighted!!.scoreMultiplier, 1e-12)
        assertEquals(listOf("easy", "double_time"), weighted.mods)
        assertEquals("×1.23", weighted.scoreMultiplierLabel)
        assertEquals("1.50×", weighted.modsRateLabel)
    }

    @Test
    fun malformedOrErrorPayloadDoesNotBecomeAReport() {
        assertNull(RunReport.parse("""{"error":"session changed"}"""))
        assertNull(RunReport.parse("not-json"))
    }

    @Test
    fun autoplayRowsDoNotBecomeBestOrHistory() {
        val base = """{"schemaVersion":2,"chartAnalysis":{"axes":{"volume":1},"tags":[]},"score":921,"achievementBasisPoints":8765,"rank":"AA","playerSide":0,"clear":true,"chartHash":"same","difficulty":"h","autoplay":false,"counters":{"just":0,"great":0,"good":0,"keep":0,"miss":0},"timingBuckets":[0,0,0,0,0,0,0,0],"byNoteKind":[],"bySide":[],"byPosition":[],"sections":[],"lossBySection":[],"losses":[],"timing":{"samples":0,"mean_ms":0,"median_ms":0,"early":0,"on_time":0,"late":0}}"""
        val report = RunReport.parse(base)!!
        val store = RunStore(directory.root, "song", "h")
        val fakeAutoplay = report.copy(
            autoplay = true,
            unranked = false,
            achievement = 10000,
            payload = report.payload.replace("\"autoplay\":false", "\"autoplay\":true")
                .replace("\"achievementBasisPoints\":8765", "\"achievementBasisPoints\":10000"),
        )
        store.append(1L, fakeAutoplay)
        val manual = report.copy(
            achievement = 8000,
            payload = report.payload.replace("\"achievementBasisPoints\":8765", "\"achievementBasisPoints\":8000"),
        )
        store.append(2L, manual)
        assertEquals(8000, store.best(report.chartHash))
        assertEquals(1, store.readAll().size)
        assertEquals(1, store.read(report.chartHash).matching.size)
    }
}
