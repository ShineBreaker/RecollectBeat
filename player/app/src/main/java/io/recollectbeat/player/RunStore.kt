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
        if (report.unranked) return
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
        .filterNot { it.optBoolean("autoplay") || it.optBoolean("unranked") }
        .maxOfOrNull { it.optInt("achievementBasisPoints") }

    fun read(chartHash: String): RunHistory {
        val (matching, other) = rows().partition { it.optString("chartHash") == chartHash }
        val runs = parseRuns(matching)
        return RunHistory(runs.asReversed(), other.size)
    }

    /** Return every valid manual run for this song/difficulty, including older chart hashes. */
    fun readAll(): List<SavedRun> = parseRuns(rows()).sortedByDescending(SavedRun::savedAt)

    private fun parseRuns(source: List<JSONObject>): List<SavedRun> = source.mapNotNull { row ->
        if (row.optBoolean("autoplay") || row.optBoolean("unranked")) return@mapNotNull null
        val report = RunReport.parse(row.toString()) ?: return@mapNotNull null
        val savedAt = row.optLong("savedAt", -1L).takeIf { it >= 0 } ?: return@mapNotNull null
        SavedRun(
            savedAt = savedAt,
            chartHash = row.optString("chartHash"),
            score = report.score,
            achievement = report.achievement,
            rank = report.rank,
            report = report,
        )
    }

    fun clear() {
        if (file.exists()) check(file.delete())
    }
}
