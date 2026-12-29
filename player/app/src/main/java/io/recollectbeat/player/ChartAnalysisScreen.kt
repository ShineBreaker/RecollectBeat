package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

internal data class ChartSample(
    val song: SongEntry,
    val diff: String,
    val hash: String,
    val axes: Map<String, Double>,
    val tags: List<String>,
    val features: JSONObject,
    val achievement: Int? = null,
)

private sealed interface CorpusState {
    data class Loading(val done: Int, val total: Int) : CorpusState
    data class Ready(val samples: List<ChartSample>, val invalid: Int, val total: Int, val profile: JSONObject?) : CorpusState
    data class Failed(val message: String) : CorpusState
}

private fun checkedAnalysis(raw: String): JSONObject {
    val result = JSONObject(raw)
    if (result.has("error")) error(result.optString("error"))
    return result
}

@Composable
private fun ChartSample.renderRaw(context: android.content.Context, normalized: JSONObject? = null, rating: JSONObject? = null) {
    Text((DIFF_NAMES[diff] ?: diff) + " · " + features.optInt("noteCount") + " NOTES · " + features.optInt("lengthMs") / 1000 + " s", color = GameTheme.GoldBright)
    rating?.let {
        fun display(key: String) = if (it.isNull(key)) "—" else String.format(java.util.Locale.ROOT, "%.2f", it.getDouble(key))
        Text(stringResource(R.string.analysis_rating, display("structure"), display("fitted"), it.getInt("count")), color = GameTheme.InkMuted)
    }
    AxisProfileBars(axes, normalized, context)
    TimelineBars(features)
    NoteTypeBars(features)
    SideBars(features)
    if (tags.isNotEmpty()) Text(tags.joinToString(" · ") { context.getString(chartTagLabel(it)) }, color = GameTheme.Gold)
}

@Composable
private fun AxisProfileBars(axes: Map<String, Double>, normalized: JSONObject?, context: android.content.Context) {
    if (axes.isEmpty()) return
    val maximum = axes.values.maxOfOrNull { it.coerceAtLeast(0.0) }?.takeIf { it > 0.0 } ?: 1.0
    Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
        axes.toSortedMap().entries.forEachIndexed { index, (axis, value) ->
            val percentile = normalized?.optInt(axis, -1)?.takeIf { it in 0..100 }
            val fraction = ((percentile?.toDouble()?.div(100.0)) ?: (value.coerceAtLeast(0.0) / maximum)).coerceIn(0.0, 1.0).toFloat()
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text((index + 1).toString(), color = GameTheme.Gold, modifier = Modifier.width(16.dp), style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            context.getString(chartAxisLabel(axis), String.format(java.util.Locale.ROOT, "%.2f", value)),
                            color = GameTheme.InkLight,
                            style = androidx.compose.material3.MaterialTheme.typography.labelSmall,
                            modifier = Modifier.weight(1f),
                        )
                        percentile?.let {
                            Text("P$it", color = GameTheme.GoldBright, style = androidx.compose.material3.MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Bold))
                        }
                    }
                    Canvas(Modifier.fillMaxWidth().height(13.dp)) {
                        val radius = CornerRadius(size.height / 2f)
                        drawRoundRect(GameTheme.GlassTrack, cornerRadius = radius)
                        if (fraction > 0f) {
                            val width = (size.width * fraction).coerceAtLeast(4.dp.toPx()).coerceAtMost(size.width)
                            drawRoundRect(
                                brush = Brush.horizontalGradient(listOf(GameTheme.Gold, GameTheme.GoldBright)),
                                topLeft = Offset.Zero,
                                size = Size(width, size.height),
                                cornerRadius = radius,
                            )
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TimelineBars(features: JSONObject) {
    val bins = features.optJSONArray("timeline") ?: return
    if (bins.length() == 0) return
    val maximum = (0 until bins.length()).maxOfOrNull { bins.getJSONObject(it).optInt("count") }?.coerceAtLeast(1) ?: 1
    Text(
        stringResource(R.string.analysis_timeline_density),
        color = GameTheme.GoldBright,
        style = androidx.compose.material3.MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Bold),
    )
    Canvas(Modifier.fillMaxWidth().height(132.dp)) {
        for (step in 0..4) {
            val y = size.height * step / 4f
            drawLine(Color(0x334D5873), Offset(0f, y), Offset(size.width, y), 1.dp.toPx())
        }
        val binWidth = size.width / bins.length()
        val types = analysisNoteKinds
        for (index in 0 until bins.length()) {
            val bin = bins.getJSONObject(index)
            var bottom = size.height
            types.forEachIndexed { kind, item ->
                val height = size.height * bin.optInt(item.key) / maximum
                if (height > 0f) {
                    drawRect(
                        item.color,
                        Offset(index * binWidth + 1f, bottom - height),
                        Size((binWidth - 2f).coerceAtLeast(2f), height),
                    )
                    bottom -= height
                }
            }
        }
        val length = features.optInt("lengthMs").coerceAtLeast(1)
        val peakStart = features.optInt("peakStartMs").coerceIn(0, length)
        drawRect(
            GameTheme.DoujiGoldLight.copy(alpha = 0.14f),
            Offset(size.width * peakStart / length, 0f),
            Size((size.width * 4_000 / length).coerceAtLeast(8.dp.toPx()), size.height),
        )
        val bpm = features.optJSONArray("bpmChangesMs") ?: JSONArray()
        for (index in 0 until bpm.length()) {
            val x = size.width * bpm.getInt(index).coerceIn(0, length) / length
            drawLine(GameTheme.SapphireLight.copy(alpha = 0.75f), Offset(x, 0f), Offset(x, size.height), 1.dp.toPx())
        }
        drawLine(GameTheme.Gold.copy(alpha = 0.55f), Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx())
    }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("0 s", color = GameTheme.InkMuted, style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
        Spacer(Modifier.weight(1f))
        Text("${features.optInt("lengthMs") / 1000} s", color = GameTheme.InkMuted, style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
    }
    FlowRow(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        analysisNoteKinds.forEach { item ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Canvas(Modifier.size(9.dp)) {
                    drawRoundRect(item.color, cornerRadius = CornerRadius(size.height / 2f))
                }
                Text(item.label, color = GameTheme.InkMuted, style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
            }
        }
    }
}

@Composable
private fun NoteTypeBars(features: JSONObject) {
    val bins = features.optJSONArray("timeline") ?: return
    val totals = analysisNoteKinds.map { item -> (0 until bins.length()).sumOf { bins.getJSONObject(it).optInt(item.key) } }
    val maximum = totals.maxOrNull()?.coerceAtLeast(1) ?: 1
    Text(
        stringResource(R.string.analysis_kinds),
        color = GameTheme.GoldBright,
        style = androidx.compose.material3.MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Bold),
    )
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        analysisNoteKinds.forEachIndexed { index, item ->
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(item.label, color = GameTheme.InkLight, modifier = Modifier.width(84.dp), style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
                Canvas(Modifier.weight(1f).height(14.dp)) {
                    val radius = CornerRadius(size.height / 2f)
                    drawRoundRect(GameTheme.GlassTrack, cornerRadius = radius)
                    if (totals[index] > 0) {
                        drawRoundRect(
                            item.color,
                            size = Size(size.width * totals[index] / maximum, size.height),
                            cornerRadius = radius,
                        )
                    }
                }
                Text(totals[index].toString(), color = GameTheme.InkLight, modifier = Modifier.width(28.dp), style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
            }
        }
    }
}

@Composable
private fun SideBars(features: JSONObject) {
    val sides = features.optJSONArray("sideCounts") ?: return
    val counts = listOf(sides.optInt(0), sides.optInt(1))
    val maximum = counts.maxOrNull()?.coerceAtLeast(1) ?: 1
    Text(
        stringResource(R.string.analysis_side_distribution),
        color = GameTheme.GoldBright,
        style = androidx.compose.material3.MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Bold),
    )
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        counts.forEachIndexed { index, count ->
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("SIDE $index", color = GameTheme.InkLight, modifier = Modifier.width(64.dp), style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
                Canvas(Modifier.weight(1f).height(14.dp)) {
                    val radius = CornerRadius(size.height / 2f)
                    drawRoundRect(GameTheme.GlassTrack, cornerRadius = radius)
                    if (count > 0) {
                        drawRoundRect(
                            if (index == 0) GameTheme.LocalPinkLight else GameTheme.OpponentBlueLight,
                            size = Size(size.width * count / maximum.coerceAtLeast(1), size.height),
                            cornerRadius = radius,
                        )
                    }
                }
                Text(count.toString(), color = GameTheme.InkLight, modifier = Modifier.width(28.dp), style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
            }
        }
        Text("TOP ${features.optInt("topCount")}", color = GameTheme.InkMuted, style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
    }
}

@Composable
internal fun LibraryAnalysis(songs: List<SongEntry>, song: SongEntry, difficulty: String, tab: Int, onDismiss: () -> Unit, onPractice: (SongEntry, String) -> Unit) {
    val context = LocalContext.current
    var selected by remember(song.dir, difficulty, tab) { mutableStateOf<ChartSample?>(null) }
    var selectedFailed by remember(song.dir, difficulty, tab) { mutableStateOf(false) }
    var corpus by remember(song.dir, difficulty, tab) { mutableStateOf<CorpusState>(CorpusState.Loading(0, 0)) }
    var corpusRetry by remember(song.dir, difficulty, tab) { mutableIntStateOf(0) }
    var profile by remember(song.dir, difficulty, tab) { mutableStateOf<JSONObject?>(null) }
    var history by remember(song.dir, difficulty, tab) { mutableStateOf<RunHistory?>(null) }
    var historyFailed by remember(song.dir, difficulty, tab) { mutableStateOf(false) }
    var sort by remember { mutableIntStateOf(0) }
    var selectedRun by remember { mutableStateOf<SavedRun?>(null) }
    val corpusProgress by ChartAnalysisCache.progress.collectAsState()

    // The selected chart must not wait for a whole-library scan. Raw structure appears first.
    LaunchedEffect(song.dir, difficulty, tab) {
        try {
            val current = withContext(Dispatchers.IO) {
                ChartAnalysisCache.readChart(context, song, difficulty) ?: run {
                    val file = File(song.dir, song.charts.getValue(difficulty))
                    val text = file.readText()
                    val result = checkedAnalysis(RbPlayer.nativeAnalysis(text, 0))
                    val features = result
                    val axes = features.getJSONObject("axes")
                    val tags = features.getJSONArray("tags")
                    ChartSample(song, difficulty, result.getString("chartHash"),
                        axes.keys().asSequence().associateWith { axes.getDouble(it) },
                        (0 until tags.length()).map(tags::getString), features)
                }
            }
            selected = current
            if (tab == 1) {
                history = withContext(Dispatchers.IO) { RunStore(context.filesDir, song.dir.absolutePath, difficulty).read(current.hash) }
            }
        } catch (cancelled: kotlinx.coroutines.CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            if (tab == 1) historyFailed = true else selectedFailed = true
        }
    }

    // Library features are parsed once into SQLite by prewarm; opening this screen reads those
    // rows and only re-assembles the lightweight percentile/profile request in memory.
    LaunchedEffect(song.dir, difficulty, tab, corpusRetry) {
        if (tab != 0) return@LaunchedEffect
        val total = songs.sumOf { it.charts.size }
        corpus = CorpusState.Loading(0, total)
        try {
            val result = withContext(Dispatchers.IO) {
                var snapshot = ChartAnalysisCache.readCorpus(context, songs, song.dir.absolutePath)
                if (snapshot == null) {
                    ChartAnalysisCache.prewarm(context, songs)
                    snapshot = ChartAnalysisCache.readCorpus(context, songs, song.dir.absolutePath)
                        ?: error(context.getString(R.string.analysis_unavailable))
                }
                val rows = JSONArray(snapshot.samples.map { item ->
                    JSONObject().put("axes", JSONObject(item.axes)).put("level", item.song.levels[item.diff])
                        .put("hash", item.hash).put("selected", item.song.dir == song.dir && item.diff == difficulty)
                        .put("achievement", item.achievement)
                }).toString()
                val computed = runCatching { checkedAnalysis(RbPlayer.nativeAnalysis(rows, 1)) }.getOrNull()
                Pair(snapshot, computed)
            }
            corpus = result.let { (snapshot, computed) ->
                profile = computed
                CorpusState.Ready(snapshot.samples, snapshot.invalid, snapshot.total, computed)
            }
        } catch (cancelled: kotlinx.coroutines.CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            corpus = CorpusState.Failed(error.localizedMessage ?: context.getString(R.string.analysis_unavailable))
        }
    }

    GameModalDialog(onDismissRequest = onDismiss, title = stringResource(if (tab == 0) R.string.analysis_charts else R.string.analysis_runs), subtitle = song.title,
        landscapeMaxWidth = 720.dp,
        actions = { GameGlassButton(stringResource(R.string.common_close), onDismiss, tone = GlassTone.Sapphire) }) {
        Column(Modifier.fillMaxWidth().padding(if (isLandscapeScreen()) 10.dp else 16.dp), verticalArrangement = Arrangement.spacedBy(if (isLandscapeScreen()) 6.dp else 10.dp)) {
            val current = selected
            if (selectedFailed) Text(stringResource(R.string.analysis_unavailable), color = GameTheme.InkMuted)
            else if (current == null) Text(stringResource(R.string.analysis_chart_loading), color = GameTheme.InkMuted)
            else if (tab == 0) {
                when (val state = corpus) {
                    is CorpusState.Loading -> Text(
                        if (corpusProgress.running) {
                            stringResource(
                                R.string.analysis_corpus_progress,
                                corpusProgress.done,
                                corpusProgress.total.coerceAtLeast(1),
                            )
                        } else if (state.total == 0) {
                            stringResource(R.string.analysis_chart_loading)
                        } else {
                            stringResource(R.string.analysis_corpus_progress, state.done, state.total)
                        },
                        color = GameTheme.InkMuted,
                    )
                    is CorpusState.Failed -> {
                        Text(state.message, color = GameTheme.InkMuted)
                        GameGlassButton(stringResource(R.string.common_retry), { corpusRetry++ }, tone = GlassTone.GoldOutline, height = 36.dp)
                    }
                    is CorpusState.Ready -> Unit
                }
                val data = (corpus as? CorpusState.Ready)?.samples.orEmpty()
                val selectedInCorpus = data.any { it.song.dir == song.dir && it.diff == difficulty }
                val profileReady = profile.takeIf { selectedInCorpus }
                if (data.size < 4 || profileReady?.optJSONArray("normalized") == null) {
                    Text(stringResource(R.string.analysis_raw), color = GameTheme.InkMuted)
                } else {
                    Text(stringResource(R.string.analysis_corpus, data.size), color = GameTheme.InkMuted)
                }
                (corpus as? CorpusState.Ready)?.let { state ->
                    val skipped = state.total - state.samples.size
                    if (skipped > 0) Text(stringResource(R.string.analysis_skip, skipped), color = GameTheme.InkMuted)
                }
                val corpusData = if (selectedInCorpus) data else listOf(current)
                val sameSong = corpusData.withIndex().filter { it.value.song.dir == song.dir }.sortedBy { it.value.diff != difficulty }
                val normalized = profileReady?.optJSONArray("normalized")
                if (normalized == null) {
                    current.renderRaw(context)
                } else {
                    var compared by remember(corpusData) { mutableStateOf(sameSong.take(4).map { it.value.diff }.toSet()) }
                    val axes = sameSong.first().value.axes.keys.sorted()
                    val series = sameSong.filter { it.value.diff in compared }.mapNotNull { row ->
                        normalized.optJSONObject(row.index)?.let { values -> axes.associateWith { values.getDouble(it) } }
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
                        item.renderRaw(context, normalized.optJSONObject(indexed.index), profileReady.optJSONArray("ratings")?.optJSONObject(indexed.index))
                    }
                    val player = profileReady.optJSONObject("player")
                    if (profileReady.optInt("samples") < 4 || player == null) Text(stringResource(R.string.analysis_minimum), color = GameTheme.InkMuted)
                    else {
                        Text(stringResource(R.string.analysis_player, profileReady.optInt("samples")), color = GameTheme.GoldBright)
                        Radar(listOf(axes.associateWith(player::getDouble)), Modifier.fillMaxWidth().height(190.dp))
                        Text(axes.joinToString(" · ") { axis -> context.getString(chartAxisLabel(axis), String.format(java.util.Locale.ROOT, "%.1f%%", player.getDouble(axis))) }, color = GameTheme.InkLight)
                        profileReady.optInt("practice", -1).takeIf { it >= 0 }?.let(corpusData::getOrNull)?.let { item ->
                            GameGlassButton(stringResource(R.string.analysis_study) + " · " + item.song.title + " · " + item.diff.uppercase(), { onPractice(item.song, item.diff) }, tone = GlassTone.GoldOutline)
                        }
                    }
                }
            } else {
                val runs = history?.matching.orEmpty()
                if (historyFailed) Text(stringResource(R.string.analysis_history_error), color = Color(0xFFEF7886))
                else if (history == null) Text(stringResource(R.string.analysis_history_loading), color = GameTheme.InkMuted)
                else if (runs.isEmpty()) Text(stringResource(R.string.analysis_history_empty), color = GameTheme.InkMuted)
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
    selectedRun?.let { run ->
        SavedRunResultScreen(
            run.report,
            false,
            song.title,
            difficulty,
            history,
            false,
            File(song.dir, song.charts.getValue(difficulty)).absolutePath,
        ) { selectedRun = null }
    }
}

private data class NoteKindVisual(val key: String, val label: String, val color: Color)

private val analysisNoteKinds = listOf(
    NoteKindVisual("tap", "TAP", GameTheme.GoldBright),
    NoteKindVisual("long", "LONG", Color(0xFF70D6A4)),
    NoteKindVisual("slide", "SLIDE", Color(0xFF67B9ED)),
    NoteKindVisual("slider", "SLIDER", Color(0xFFF06292)),
    NoteKindVisual("switchLong", "SWITCH LONG", Color(0xFFE89C53)),
)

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
            drawPath(path, radarColors[index].copy(alpha = 0.16f))
            drawPath(path, radarColors[index], style = Stroke(2.dp.toPx()))
        }
    }
}
