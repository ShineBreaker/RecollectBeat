package io.recollectbeat.player

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

internal data class ChartAnalysisProgress(val done: Int, val total: Int, val running: Boolean)

internal data class CachedChartCorpus(val samples: List<ChartSample>, val invalid: Int, val total: Int)

private data class ChartCandidate(val song: SongEntry, val diff: String, val path: String, val file: File)

private data class CachedRow(
    val hash: String,
    val axes: JSONObject,
    val tags: JSONArray,
    val achievement: Int?,
    val valid: Boolean,
)

private class ChartAnalysisDatabase(context: Context) :
    SQLiteOpenHelper(context.applicationContext, "chart_analysis.db", null, 1) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE chart_feature_cache (
                path TEXT PRIMARY KEY,
                song_dir TEXT NOT NULL,
                difficulty TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                file_mtime INTEGER NOT NULL,
                algorithm_version TEXT NOT NULL,
                chart_hash TEXT NOT NULL,
                axes_json TEXT NOT NULL,
                tags_json TEXT NOT NULL,
                features_json TEXT NOT NULL,
                achievement INTEGER,
                valid INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            )
            """.trimIndent(),
        )
        db.execSQL("CREATE INDEX chart_feature_cache_song ON chart_feature_cache(song_dir)")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        db.execSQL("DROP TABLE IF EXISTS chart_feature_cache")
        onCreate(db)
    }
}

/**
 * Persistent library feature cache. Expensive per-chart JSON parsing and chart analysis happen
 * once per file signature and algorithm version; chart analysis screens only read the resulting
 * rows and assemble their in-memory percentile/profile view.
 */
internal object ChartAnalysisCache {
    private const val ALGORITHM_VERSION = "chart-analysis-2"
    private val mutex = Mutex()
    private val _progress = MutableStateFlow(ChartAnalysisProgress(0, 0, false))
    val progress: StateFlow<ChartAnalysisProgress> = _progress.asStateFlow()

    private fun database(context: Context): SQLiteDatabase =
        ChartAnalysisDatabase(context).writableDatabase

    private fun candidates(songs: List<SongEntry>): List<ChartCandidate> {
        val result = mutableListOf<ChartCandidate>()
        songs.forEach { entry ->
            entry.charts.forEach { (diff, relative) ->
                val file = File(entry.dir, relative)
                result.add(ChartCandidate(entry, diff, file.absolutePath, file))
            }
        }
        return result
    }

    private fun putRow(
        values: ContentValues,
        candidate: ChartCandidate,
        valid: Boolean,
        hash: String = "",
        axes: JSONObject = JSONObject(),
        tags: JSONArray = JSONArray(),
        features: JSONObject = JSONObject(),
        achievement: Int? = null,
    ) {
        val exists = candidate.file.isFile
        values.put("path", candidate.path)
        values.put("song_dir", candidate.song.dir.absolutePath)
        values.put("difficulty", candidate.diff)
        values.put("file_size", if (exists) candidate.file.length() else -1L)
        values.put("file_mtime", if (exists) candidate.file.lastModified() else -1L)
        values.put("algorithm_version", ALGORITHM_VERSION)
        values.put("chart_hash", hash)
        values.put("axes_json", axes.toString())
        values.put("tags_json", tags.toString())
        values.put("features_json", features.toString())
        if (achievement == null) values.putNull("achievement") else values.put("achievement", achievement)
        values.put("valid", if (valid) 1 else 0)
        values.put("updated_at", System.currentTimeMillis())
    }

    /**
     * Analyze missing or changed chart files and save them in SQLite. Concurrent callers are
     * serialized; a second caller sees the first caller's rows and only processes real changes.
     */
    suspend fun prewarm(context: Context, songs: List<SongEntry>) {
        val appContext = context.applicationContext
        mutex.withLock {
            withContext(Dispatchers.IO) {
                val all = candidates(songs)
                if (all.isEmpty()) {
                    _progress.value = ChartAnalysisProgress(0, 0, false)
                    return@withContext
                }
                val db = database(appContext)
                try {
                    val existing = mutableMapOf<String, Triple<Long, Long, String>>()
                    db.query(
                        "chart_feature_cache",
                        arrayOf("path", "file_size", "file_mtime", "algorithm_version"),
                        null,
                        null,
                        null,
                        null,
                        null,
                    ).use { cursor ->
                        while (cursor.moveToNext()) {
                            existing[cursor.getString(0)] = Triple(cursor.getLong(1), cursor.getLong(2), cursor.getString(3))
                        }
                    }
                    val stale = all.filter { candidate ->
                        val file = candidate.file
                        val signature = if (file.isFile) file.length() to file.lastModified() else -1L to -1L
                        val row = existing[candidate.path]
                        row == null || row.first != signature.first || row.second != signature.second || row.third != ALGORITHM_VERSION
                    }
                    var done = all.size - stale.size
                    _progress.value = ChartAnalysisProgress(done, all.size, stale.isNotEmpty())
                    stale.chunked(24).forEach { batch ->
                        ensureActive()
                        val readable = mutableListOf<Pair<Int, Pair<ChartCandidate, String>>>()
                        batch.forEachIndexed { index, candidate ->
                            val text = runCatching { candidate.file.takeIf(File::isFile)?.readText() }.getOrNull()
                            if (text != null) readable.add(index to (candidate to text))
                        }
                        val validPaths = mutableSetOf<String>()
                        if (readable.isNotEmpty()) {
                            val parsed = runCatching {
                                val raw = RbPlayer.nativeAnalysis(
                                    JSONArray(readable.map { it.second.second }).toString(),
                                    2,
                                )
                                val result = JSONObject(raw)
                                if (result.has("error")) error(result.optString("error"))
                                result
                            }.getOrNull()
                            val rows = parsed?.optJSONArray("charts") ?: JSONArray()
                            db.beginTransaction()
                            try {
                                for (index in 0 until rows.length()) {
                                    val row = rows.optJSONObject(index) ?: continue
                                    val inputIndex = row.optInt("index", -1)
                                    val source = readable.getOrNull(inputIndex)?.second ?: continue
                                    val features = row.optJSONObject("features") ?: continue
                                    val axes = features.optJSONObject("axes") ?: JSONObject()
                                    val tags = features.optJSONArray("tags") ?: JSONArray()
                                    val hash = row.optString("chartHash")
                                    if (source.first.diff.isEmpty() || hash.isBlank()) continue
                                    val achievement = RunStore(
                                        appContext.filesDir,
                                        source.first.song.dir.absolutePath,
                                        source.first.diff,
                                    ).best(hash)
                                    val values = ContentValues()
                                    putRow(values, source.first, true, hash, axes, tags, features, achievement)
                                    db.insertWithOnConflict("chart_feature_cache", null, values, SQLiteDatabase.CONFLICT_REPLACE)
                                    validPaths.add(source.first.path)
                                }
                                batch.forEach { candidate ->
                                    if (candidate.path !in validPaths) {
                                        val values = ContentValues()
                                        putRow(values, candidate, false)
                                        db.insertWithOnConflict("chart_feature_cache", null, values, SQLiteDatabase.CONFLICT_REPLACE)
                                    }
                                }
                                db.setTransactionSuccessful()
                            } finally {
                                db.endTransaction()
                            }
                        } else {
                            val values = mutableListOf<ContentValues>()
                            batch.forEach { candidate ->
                                val row = ContentValues()
                                putRow(row, candidate, false)
                                values.add(row)
                            }
                            db.beginTransaction()
                            try {
                                values.forEach {
                                    db.insertWithOnConflict("chart_feature_cache", null, it, SQLiteDatabase.CONFLICT_REPLACE)
                                }
                                db.setTransactionSuccessful()
                            } finally {
                                db.endTransaction()
                            }
                        }
                        done += batch.size
                        _progress.value = ChartAnalysisProgress(done, all.size, true)
                    }
                    _progress.value = ChartAnalysisProgress(all.size, all.size, false)
                } finally {
                    _progress.value = _progress.value.copy(running = false)
                    db.close()
                }
            }
        }
    }

    private fun queryRows(db: SQLiteDatabase, paths: List<String>): Map<String, CachedRow> {
        val result = mutableMapOf<String, CachedRow>()
        val columns = arrayOf(
            "path",
            "chart_hash",
            "axes_json",
            "tags_json",
            "achievement",
            "valid",
            "algorithm_version",
        )
        paths.chunked(800).forEach { chunk ->
            val placeholders = chunk.joinToString(",") { "?" }
            db.query(
                "chart_feature_cache",
                columns,
                "path IN ($placeholders)",
                chunk.toTypedArray(),
                null,
                null,
                null,
            ).use { cursor ->
                while (cursor.moveToNext()) {
                    if (cursor.getString(6) != ALGORITHM_VERSION) continue
                    val valid = cursor.getInt(5) != 0
                    val hash = cursor.getString(1)
                    val axes = if (valid) JSONObject(cursor.getString(2)) else JSONObject()
                    val tags = if (valid) JSONArray(cursor.getString(3)) else JSONArray()
                    val achievement = if (cursor.isNull(4)) null else cursor.getInt(4)
                    result[cursor.getString(0)] = CachedRow(hash, axes, tags, achievement, valid)
                }
            }
        }
        return result
    }

    suspend fun readChart(context: Context, song: SongEntry, difficulty: String): ChartSample? =
        withContext(Dispatchers.IO) {
            if (_progress.value.running) return@withContext null
            val file = File(song.dir, song.charts[difficulty] ?: return@withContext null)
            val db = database(context)
            try {
                db.query(
                    "chart_feature_cache",
                    arrayOf("chart_hash", "axes_json", "tags_json", "features_json", "achievement", "valid", "algorithm_version"),
                    "path = ?",
                    arrayOf(file.absolutePath),
                    null,
                    null,
                    null,
                ).use { cursor ->
                    if (!cursor.moveToFirst() || cursor.getInt(5) == 0 || cursor.getString(6) != ALGORITHM_VERSION) {
                        return@withContext null
                    }
                    val axes = JSONObject(cursor.getString(1))
                    val tags = JSONArray(cursor.getString(2))
                    val features = JSONObject(cursor.getString(3))
                    return@withContext ChartSample(
                        song,
                        difficulty,
                        cursor.getString(0),
                        axes.keys().asSequence().associateWith { axes.getDouble(it) },
                        (0 until tags.length()).map(tags::getString),
                        features,
                        if (cursor.isNull(4)) null else cursor.getInt(4),
                    )
                }
            } finally {
                db.close()
            }
        }

    /**
     * Return the cached library or null when any chart is missing/stale. The caller then invokes
     * [prewarm] and re-reads; opening the screen never performs a synchronous file scan itself.
     */
    suspend fun readCorpus(
        context: Context,
        songs: List<SongEntry>,
        currentSongDir: String,
    ): CachedChartCorpus? = withContext(Dispatchers.IO) {
        if (_progress.value.running) return@withContext null
        val all = candidates(songs)
        if (all.isEmpty()) return@withContext CachedChartCorpus(emptyList(), 0, 0)
        val db = database(context)
        val rows = queryRows(db, all.map { it.path })
        if (rows.size != all.size) {
            db.close()
            return@withContext null
        }
        val selectedPaths = all.filter { it.song.dir.absolutePath == currentSongDir }.map { it.path }
        val featuresByPath = mutableMapOf<String, JSONObject>()
        selectedPaths.chunked(400).forEach { chunk ->
            val placeholders = chunk.joinToString(",") { "?" }
            db.query(
                "chart_feature_cache",
                arrayOf("path", "features_json"),
                "path IN ($placeholders)",
                chunk.toTypedArray(),
                null,
                null,
                null,
            ).use { cursor ->
                while (cursor.moveToNext()) {
                    runCatching { featuresByPath[cursor.getString(0)] = JSONObject(cursor.getString(1)) }
                }
            }
        }
        db.close()
        var invalid = 0
        val samples = all.mapNotNull { candidate ->
            val row = rows[candidate.path] ?: return@mapNotNull null
            if (!row.valid) {
                invalid++
                return@mapNotNull null
            }
            val features = featuresByPath[candidate.path] ?: JSONObject()
            ChartSample(
                candidate.song,
                candidate.diff,
                row.hash,
                row.axes.keys().asSequence().associateWith { row.axes.getDouble(it) },
                (0 until row.tags.length()).map(row.tags::getString),
                features,
                row.achievement,
            )
        }
        CachedChartCorpus(samples, invalid, all.size)
    }

    fun updateBest(context: Context, songDir: String, difficulty: String, chartHash: String, achievement: Int) {
        val db = database(context)
        try {
            val values = ContentValues().apply { put("achievement", achievement) }
            db.update(
                "chart_feature_cache",
                values,
                "song_dir = ? AND difficulty = ? AND chart_hash = ?",
                arrayOf(songDir, difficulty, chartHash),
            )
        } finally {
            db.close()
        }
    }

    fun clearSongAchievements(context: Context, songDir: String) {
        val db = database(context)
        try {
            val values = ContentValues().apply { putNull("achievement") }
            db.update("chart_feature_cache", values, "song_dir = ?", arrayOf(songDir))
        } finally {
            db.close()
        }
    }

    fun removeSong(context: Context, songDir: String) {
        val db = database(context)
        try {
            db.delete("chart_feature_cache", "song_dir = ?", arrayOf(songDir))
        } finally {
            db.close()
        }
    }
}
