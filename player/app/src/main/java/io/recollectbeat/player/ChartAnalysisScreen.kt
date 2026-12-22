package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

private data class ChartSample(val song: SongEntry, val diff: String, val hash: String, val axes: Map<String, Double>, val tags: List<String>, val features: JSONObject)

@Composable
internal fun LibraryAnalysis(songs: List<SongEntry>, song: SongEntry, difficulty: String, tab: Int, onDismiss: () -> Unit, onPractice: (SongEntry, String) -> Unit) {
    val context = LocalContext.current
    var charts by remember(song.dir, difficulty, tab) { mutableStateOf<List<ChartSample>?>(null) }
    var profile by remember(song.dir, difficulty, tab) { mutableStateOf<JSONObject?>(null) }
    var history by remember(song.dir, difficulty, tab) { mutableStateOf<RunHistory?>(null) }
    var sort by remember { mutableIntStateOf(0) }
    var selectedRun by remember { mutableStateOf<SavedRun?>(null) }
    var failed by remember(song.dir, difficulty, tab) { mutableStateOf(false) }
    LaunchedEffect(song.dir, difficulty, tab) {
        try {
            val result = withContext(Dispatchers.IO) {
                val candidates = if (tab == 0) songs.flatMap { entry -> entry.charts.map { Triple(entry, it.key, File(entry.dir, it.value)) } }
                    else song.charts.filterKeys { it == difficulty }.map { Triple(song, it.key, File(song.dir, it.value)) }
                val samples = mutableListOf<ChartSample>()
                candidates.chunked(24).forEach { batch ->
                    ensureActive()
                    val source = batch.mapNotNull { (entry, diff, file) -> runCatching { file.takeIf(File::isFile)?.readText()?.let { Triple(entry, diff, it) } }.getOrNull() }
                    if (source.isNotEmpty()) {
                        val parsed = JSONObject(RbPlayer.nativeAnalysis(JSONArray(source.map { it.third }).toString(), 2)).getJSONArray("charts")
                        for (index in 0 until parsed.length()) {
                            val row = parsed.getJSONObject(index)
                            val sourceRow = source[row.getInt("index")]
                            val features = row.getJSONObject("features")
                            val axes = features.getJSONObject("axes")
                            val tags = features.getJSONArray("tags")
                            samples.add(ChartSample(sourceRow.first, sourceRow.second, row.getString("chartHash"),
                                axes.keys().asSequence().associateWith { axes.getDouble(it) },
                                (0 until tags.length()).map(tags::getString), if (sourceRow.first.dir == song.dir) features else JSONObject()))
                        }
                    }
                }
                samples
            }
            val current = result.firstOrNull { it.song.dir == song.dir && it.diff == difficulty }
                ?: error("missing chart")
            if (tab == 0) {
                profile = withContext(Dispatchers.IO) {
                    val rows = JSONArray(result.map { item ->
                        JSONObject().put("axes", JSONObject(item.axes)).put("level", item.song.levels[item.diff])
                            .put("hash", item.hash).put("selected", item.song.dir == song.dir)
                            .put("achievement", RunStore(context.filesDir, item.song.dir.absolutePath, item.diff).best(item.hash))
                    }).toString()
                    JSONObject(RbPlayer.nativeAnalysis(rows, 1))
                }
            } else {
                history = withContext(Dispatchers.IO) { RunStore(context.filesDir, song.dir.absolutePath, difficulty).read(current.hash) }
            }
            charts = result
        } catch (cancelled: kotlinx.coroutines.CancellationException) {
            throw cancelled
        } catch (_: Exception) { failed = true }
    }
    GameModalDialog(onDismissRequest = onDismiss, title = stringResource(if (tab == 0) R.string.analysis_charts else R.string.analysis_runs), subtitle = song.title,
        actions = { GameGlassButton(stringResource(R.string.common_close), onDismiss, tone = GlassTone.Sapphire) }) {
        Column(Modifier.fillMaxWidth().weight(1f, false).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val data = charts
            if (failed) Text(stringResource(R.string.analysis_unavailable), color = GameTheme.InkMuted)
            if (data == null && !failed) Text(stringResource(R.string.analysis_loading), color = GameTheme.InkMuted)
            if (data != null && tab == 0) {
                val normalized = profile?.optJSONArray("normalized")
                if (data.size < 4 || normalized == null) Text(stringResource(R.string.analysis_raw), color = GameTheme.InkMuted)
                else Text(stringResource(R.string.analysis_corpus, data.size), color = GameTheme.InkMuted)
                val skipped = songs.sumOf { it.charts.size } - data.size
                if (skipped > 0) Text(stringResource(R.string.analysis_skip, skipped), color = GameTheme.InkMuted)
                val sameSong = data.withIndex().filter { it.value.song.dir == song.dir }.sortedBy { it.value.diff != difficulty }
                var compared by remember(data) { mutableStateOf(sameSong.take(4).map { it.value.diff }.toSet()) }
                val axes = sameSong.first().value.axes.keys.sorted()
                val series = sameSong.filter { it.value.diff in compared }.mapNotNull { row ->
                    normalized?.optJSONObject(row.index)?.let { values -> axes.associateWith { values.getDouble(it) } }
                }
                if (series.isNotEmpty()) {
                    Radar(series, Modifier.fillMaxWidth().height(216.dp))
                    Text(stringResource(R.string.analysis_compare), color = GameTheme.InkMuted)
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        sameSong.forEach { row ->
                            val diff = row.value.diff
                            val slot = sameSong.filter { it.value.diff in compared }.indexOf(row)
                            Text((if (slot >= 0) "✓ " else "+ ") + diff.uppercase(), Modifier.weight(1f).clickable {
                                compared = if (slot >= 0) compared - diff else if (compared.size < 4) compared + diff else compared
                            }.padding(vertical = 12.dp), color = radarColors.getOrNull(slot) ?: GameTheme.InkMuted)
                        }
                    }
                }
                sameSong.forEach { indexed ->
                    val item = indexed.value
                    if (series.isNotEmpty() && item.diff !in compared) return@forEach
                    val values = normalized?.optJSONObject(indexed.index)
                    Text((DIFF_NAMES[item.diff] ?: item.diff) + " · " + item.features.optInt("noteCount") + " NOTES · " + item.features.optInt("lengthMs") / 1000 + " s", color = GameTheme.GoldBright)
                    profile?.optJSONArray("ratings")?.optJSONObject(indexed.index)?.let { rating ->
                        fun display(key: String) = if (rating.isNull(key)) "—" else String.format(java.util.Locale.ROOT, "%.2f", rating.getDouble(key))
                        Text(stringResource(R.string.analysis_rating, display("structure"), display("fitted"), rating.getInt("count")), color = GameTheme.InkMuted)
                    }
                    Text(axes.mapIndexed { slot, axis ->
                        val raw = String.format(java.util.Locale.ROOT, "%.2f", item.axes[axis])
                        "${slot + 1} " + context.getString(chartAxisLabel(axis), raw) + (values?.let { " (P" + it.getInt(axis) + ")" } ?: "")
                    }.joinToString("   "), color = GameTheme.InkLight)
                    if (item.tags.isNotEmpty()) Text(item.tags.joinToString(" · ") { context.getString(chartTagLabel(it)) }, color = GameTheme.Gold)
                    DensityTimeline(item.features)
                }
                val player = profile?.optJSONObject("player")
                if ((profile?.optInt("samples") ?: 0) < 4 || player == null) Text(stringResource(R.string.analysis_minimum), color = GameTheme.InkMuted)
                else {
                    Text(stringResource(R.string.analysis_player, profile?.optInt("samples") ?: 0), color = GameTheme.GoldBright)
                    Radar(listOf(axes.associateWith(player::getDouble)), Modifier.fillMaxWidth().height(190.dp))
                    Text(axes.joinToString(" · ") { axis -> context.getString(chartAxisLabel(axis), String.format(java.util.Locale.ROOT, "%.1f%%", player.getDouble(axis))) }, color = GameTheme.InkLight)
                    profile?.optInt("practice", -1)?.takeIf { it >= 0 }?.let(data::getOrNull)?.let { item ->
                        GameGlassButton(stringResource(R.string.analysis_study) + " · " + item.song.title + " · " + item.diff.uppercase(), { onPractice(item.song, item.diff) }, tone = GlassTone.GoldOutline)
                    }
                }
            }
            if (data != null && tab == 1) {
                val runs = history?.matching.orEmpty()
                if (runs.isEmpty()) Text(stringResource(R.string.analysis_history_empty), color = GameTheme.InkMuted)
                else {
                    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        GameGlassButton(stringResource(R.string.analysis_by_date), { sort = 0 }, height = 36.dp)
                        GameGlassButton(stringResource(R.string.analysis_by_rate), { sort = 1 }, height = 36.dp)
                        GameGlassButton(stringResource(R.string.analysis_by_score), { sort = 2 }, height = 36.dp)
                    }
                    val ordered = when (sort) { 1 -> runs.sortedByDescending(SavedRun::achievement); 2 -> runs.sortedByDescending(SavedRun::score); else -> runs }
                    ReportHistoryLine(runs, sort == 2)
                    ordered.forEach { run ->
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Text(java.text.SimpleDateFormat("yyyy-MM-dd HH:mm", java.util.Locale.ROOT).format(java.util.Date(run.savedAt)) + " · " + run.rank + " · " + String.format(java.util.Locale.ROOT, "%.2f%%", run.achievement / 100.0) + " · " + run.score, Modifier.weight(1f), color = GameTheme.InkLight)
                            GameGlassButton(stringResource(R.string.analysis_open), { selectedRun = run }, height = 36.dp)
                        }
                    }
                }
                if ((history?.changedChartRuns ?: 0) > 0) Text(stringResource(R.string.analysis_history_changed, history?.changedChartRuns ?: 0), color = GameTheme.InkMuted)
            }
        }
    }
    selectedRun?.let { run -> ResultAnalysisDialog(run.report, false, song.title, difficulty, history, false) { selectedRun = null } }
}

@Composable
private fun DensityTimeline(features: JSONObject) {
    val bins = features.optJSONArray("timeline") ?: return
    val types = listOf("tap", "long", "slide", "switchLong")
    Text(types.joinToString(" · ") { type -> type.uppercase() + " " + (0 until bins.length()).sumOf { bins.getJSONObject(it).getInt(type) } } +
        " · TOP " + features.getInt("topCount") + " · SIDE " + features.getJSONArray("sideCounts").join("/") + " · PEAK " + features.getInt("peakStartMs") / 1000.0 + " s", color = GameTheme.InkMuted)
    val maximum = (0 until bins.length()).maxOfOrNull { bins.getJSONObject(it).optInt("count") }?.coerceAtLeast(1) ?: 1
    Canvas(Modifier.fillMaxWidth().height(48.dp)) {
        val width = size.width / bins.length().coerceAtLeast(1)
        for (index in 0 until bins.length()) {
            var bottom = size.height
            types.forEachIndexed { kind, type ->
                val height = size.height * bins.getJSONObject(index).getInt(type) / maximum
                bottom -= height
                drawRect(radarColors[kind], Offset(index * width, bottom), androidx.compose.ui.geometry.Size((width - 1).coerceAtLeast(1f), height))
            }
        }
        drawRect(Color(0x44FFCC55), Offset(width * features.optInt("peakStartMs") / 1000, 0f), androidx.compose.ui.geometry.Size(width * 4, size.height))
        val bpm = features.optJSONArray("bpmChangesMs") ?: JSONArray()
        for (index in 0 until bpm.length()) drawLine(Color(0xFF67B9ED), Offset(size.width * bpm.getInt(index) / features.optInt("lengthMs").coerceAtLeast(1), 0f), Offset(size.width * bpm.getInt(index) / features.optInt("lengthMs").coerceAtLeast(1), size.height), 1.dp.toPx())
    }
}

private val radarColors = listOf(GameTheme.GoldBright, Color(0xFF70D6A4), Color(0xFF67B9ED), Color(0xFFE89C53))

@Composable
private fun Radar(series: List<Map<String, Double>>, modifier: Modifier) {
    Canvas(modifier) {
        val axes = series.firstOrNull()?.keys?.toList().orEmpty()
        if (axes.size < 3) return@Canvas
        val center = Offset(size.width / 2, size.height / 2)
        val radius = minOf(size.width, size.height) * 0.36f
        val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
            textSize = 12.dp.toPx()
            textAlign = android.graphics.Paint.Align.CENTER
            color = 0xfff7dfb0.toInt()
        }
        axes.indices.forEach { index ->
            val angle = -PI / 2 + 2 * PI * index / axes.size
            val edge = Offset(center.x + radius * cos(angle).toFloat(), center.y + radius * sin(angle).toFloat())
            drawLine(Color(0x885D563F), center, edge)
            drawContext.canvas.nativeCanvas.drawText((index + 1).toString(), center.x + (edge.x - center.x) * 1.18f, center.y + (edge.y - center.y) * 1.18f + 4.dp.toPx(), paint)
        }
        for (ring in 1..4) {
            drawContext.canvas.nativeCanvas.drawText((ring * 25).toString(), center.x - 12.dp.toPx(), center.y - radius * ring / 4, paint)
            val path = Path()
            axes.forEachIndexed { index, _ ->
                val angle = -PI / 2 + 2 * PI * index / axes.size
                val point = Offset(center.x + (radius * ring / 4 * cos(angle)).toFloat(), center.y + (radius * ring / 4 * sin(angle)).toFloat())
                if (index == 0) path.moveTo(point.x, point.y) else path.lineTo(point.x, point.y)
            }
            path.close()
            drawPath(path, Color(0x665D563F), style = androidx.compose.ui.graphics.drawscope.Stroke(1.dp.toPx()))
        }
        series.forEachIndexed { index, values ->
            val path = Path()
            axes.forEachIndexed { axisIndex, axis ->
                val angle = -PI / 2 + 2 * PI * axisIndex / axes.size
                val point = Offset(center.x + (radius * values.getValue(axis).coerceIn(0.0, 100.0) / 100 * cos(angle)).toFloat(), center.y + (radius * values.getValue(axis).coerceIn(0.0, 100.0) / 100 * sin(angle)).toFloat())
                if (axisIndex == 0) path.moveTo(point.x, point.y) else path.lineTo(point.x, point.y)
            }
            path.close()
            drawPath(path, radarColors[index], style = androidx.compose.ui.graphics.drawscope.Stroke(2.dp.toPx()))
        }
    }
}
