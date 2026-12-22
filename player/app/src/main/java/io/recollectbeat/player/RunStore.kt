package io.recollectbeat.player

import java.util.UUID
import org.json.JSONObject
import java.io.File

internal data class SavedRun(val savedAt: Long, val chartHash: String, val score: Int, val achievement: Int, val rank: String, val report: RunReport)
internal data class RunHistory(val matching: List<SavedRun>, val changedChartRuns: Int)

internal class RunStore(root: File, songKey: String, difficulty: String) {
    private val folder = File(root, "runs/" + UUID.nameUUIDFromBytes(songKey.toByteArray()))
    private val file = File(folder, UUID.nameUUIDFromBytes(difficulty.toByteArray()).toString() + ".jsonl")

    private fun rows(): List<JSONObject> = if (!file.isFile) emptyList() else file.useLines { lines ->
        lines.mapNotNull { line ->
            runCatching { JSONObject(line) }.getOrNull()?.takeIf {
                it.has("runId") && it.has("savedAt") && it.has("chartHash") && it.has("score") && it.has("achievementBasisPoints")
            }
        }.toList()
    }

    fun append(runId: Long, report: RunReport) {
        if (report.autoplay) return
        val (matching, other) = rows().partition { it.optString("chartHash") == report.chartHash }
        if (matching.any { it.optLong("runId") == runId }) return
        val updated = matching + JSONObject(report.payload).apply {
            put("runId", runId)
            put("savedAt", System.currentTimeMillis())
        }
        val retained = updated.takeLast(200).toMutableSet()
        retained.add(updated.maxBy { it.optInt("score") })
        retained.add(updated.maxBy { it.optInt("achievementBasisPoints") })
        folder.mkdirs()
        val temp = File(folder, file.name + ".tmp")
        temp.bufferedWriter().use { writer ->
            (other + updated.filter { it in retained }).forEach { writer.appendLine(it.toString()) }
        }
        check(temp.renameTo(file)) { "cannot replace run history" }
    }

    fun best(chartHash: String): Int? = rows().asSequence().filter { it.optString("chartHash") == chartHash }
        .maxOfOrNull { it.optInt("achievementBasisPoints") }

    fun read(chartHash: String): RunHistory {
        val (matching, other) = rows().partition { it.optString("chartHash") == chartHash }
        val runs = matching.mapNotNull { row ->
            val report = RunReport.parse(row.toString()) ?: return@mapNotNull null
            SavedRun(row.getLong("savedAt"), chartHash, report.score, report.achievement, report.rank, report)
        }
        return RunHistory(runs.asReversed(), other.size)
    }

    fun clear() {
        if (file.exists()) check(file.delete())
    }
}
