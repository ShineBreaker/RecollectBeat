package io.recollectbeat.player

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.CreateNewFolder
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.EmojiEvents
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

/** Rank labels by `nativeRankIndex` (rbsim `ResultRate::rank`). */
internal val RANK_LABELS = listOf("C", "B", "A", "AA", "AAA", "AAA+", "S")

/** Soft-filter modal built on [GameModalDialog] with level presets, rank crests, and FlowRow tags. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun FilterModal(
    initial: SongFilter,
    songs: List<SongEntry>,
    onConfirm: (SongFilter) -> Unit,
    onDismiss: () -> Unit,
) {
    var levelMin by remember { mutableStateOf(initial.levelMin?.toString() ?: "") }
    var levelMax by remember { mutableStateOf(initial.levelMax?.toString() ?: "") }
    var bpmMin by remember { mutableStateOf(initial.bpmMin?.toString() ?: "") }
    var bpmMax by remember { mutableStateOf(initial.bpmMax?.toString() ?: "") }
    var tags by remember { mutableStateOf(initial.tags) }
    var artistQuery by remember { mutableStateOf(initial.artistQuery) }
    var recordKind by remember { mutableStateOf(initial.recordKind) }
    var recordRank by remember { mutableIntStateOf(initial.recordRank) }

    fun confirm() {
        fun intOf(text: String): Int? = text.trim().toIntOrNull()
        fun doubleOf(text: String): Double? = text.trim().toDoubleOrNull()?.takeIf { it.isFinite() }
        onConfirm(
            SongFilter(
                levelMin = intOf(levelMin),
                levelMax = intOf(levelMax),
                bpmMin = doubleOf(bpmMin),
                bpmMax = doubleOf(bpmMax),
                tags = tags,
                artistQuery = artistQuery,
                recordKind = recordKind,
                recordRank = recordRank,
            ),
        )
    }

    val context = LocalContext.current

    GameModalDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.select_filter_label),
        actions = {
            GameGlassButton(
                label = stringResource(R.string.select_filter_clear_all),
                tone = GlassTone.GoldOutline,
                height = 38.dp,
                onClick = {
                    levelMin = ""
                    levelMax = ""
                    bpmMin = ""
                    bpmMax = ""
                    tags = emptySet()
                    artistQuery = ""
                    recordKind = RecordKind.Any
                },
            )
            Spacer(Modifier.weight(1f))
            GameGlassButton(
                label = stringResource(R.string.common_cancel),
                tone = GlassTone.Sapphire,
                height = 38.dp,
                onClick = onDismiss,
            )
            GameGlassButton(
                label = stringResource(R.string.common_confirm),
                tone = GlassTone.Amethyst,
                height = 38.dp,
                onClick = ::confirm,
            )
        },
    ) {
        // Level presets + numeric bounds
        FilterSectionLabel(stringResource(R.string.select_filter_level))
        val presets = listOf(
            Triple("", "", stringResource(R.string.select_filter_preset_all)),
            Triple("1", "6", "1–6"),
            Triple("7", "9", "7–9"),
            Triple("10", "12", "10–12"),
            Triple("13", "", "13+"),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            presets.forEach { (lo, hi, label) ->
                val active = levelMin == lo && levelMax == hi
                PillChip(
                    label = label,
                    selected = active,
                    accent = GameTheme.GoldBright,
                    onClick = {
                        levelMin = lo
                        levelMax = hi
                    },
                    modifier = Modifier.weight(1f),
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GameTextInput(
                value = levelMin,
                onValueChange = { levelMin = it },
                label = stringResource(R.string.select_filter_min),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.weight(1f),
            )
            GameTextInput(
                value = levelMax,
                onValueChange = { levelMax = it },
                label = stringResource(R.string.select_filter_max),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.weight(1f),
            )
        }
        Text(
            stringResource(R.string.select_filter_bounds_hint),
            style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )

        // BPM bounds
        FilterSectionLabel("BPM")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GameTextInput(
                value = bpmMin,
                onValueChange = { bpmMin = it },
                label = stringResource(R.string.select_filter_min),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                modifier = Modifier.weight(1f),
            )
            GameTextInput(
                value = bpmMax,
                onValueChange = { bpmMax = it },
                label = stringResource(R.string.select_filter_max),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                modifier = Modifier.weight(1f),
            )
        }

        // Record & rank crest filter
        FilterSectionLabel(stringResource(R.string.select_filter_score))
        GameSegmentedControl(
            options = RecordKind.entries.map { it to context.getString(it.labelRes) },
            selected = recordKind,
            onSelect = { recordKind = it },
        )
        if (recordKind == RecordKind.RankAtLeast) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                RANK_LABELS.forEachIndexed { index, label ->
                    val hue = rankColor(index)
                    PillChip(
                        label = label,
                        selected = recordRank == index,
                        accent = hue,
                        onClick = { recordRank = index },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }

        // Tags wrapped in FlowRow
        val tagCounts = remember(songs) {
            songs.flatMap { it.tags }.groupingBy { it }.eachCount()
                .entries.sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenBy { it.key })
        }
        if (tagCounts.isNotEmpty()) {
            FilterSectionLabel(stringResource(R.string.select_filter_tags))
            Text(
                stringResource(R.string.select_filter_tags_hint),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
            FlowRow(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                tagCounts.forEach { (tag, count) ->
                    val selected = tag in tags
                    PillChip(
                        label = context.getString(R.string.select_filter_tag_chip, tag, count),
                        selected = selected,
                        accent = GameTheme.AmethystLight,
                        onClick = { tags = if (selected) tags - tag else tags + tag },
                    )
                }
            }
        }

        // Artist search
        FilterSectionLabel(stringResource(R.string.select_filter_artist))
        GameSearchField(
            value = artistQuery,
            onValueChange = { artistQuery = it },
            placeholder = stringResource(R.string.select_filter_artist_any),
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/** Long-press song card context menu with cover hero strip, folder move chips, and score actions. */
@Composable
internal fun SongContextModal(
    song: SongEntry,
    currentFolder: String?,
    rootCount: Int,
    folders: List<SongFolder>,
    onMoveTo: (String?) -> Unit,
    onNewFolder: () -> Unit,
    onViewScores: () -> Unit,
    onViewAnalysis: () -> Unit,
    onClearScores: () -> Unit,
    onDeleteSong: () -> Unit,
    onDismiss: () -> Unit,
) {
    val cover = remember(song.coverFile) { song.coverFile?.let(::decodeCover) }

    GameModalDialog(
        onDismissRequest = onDismiss,
        title = song.title,
        headerExtra = {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(
                    Modifier
                        .size(56.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(GameTheme.NocturneDeep),
                    contentAlignment = Alignment.Center,
                ) {
                    if (cover != null) {
                        Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    } else {
                        uiBitmap("mjs_none")?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
                    }
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(
                        song.title,
                        style = MaterialTheme.typography.titleMedium.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = GameTheme.GoldBright,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (song.artist.isNotBlank()) {
                        Text(
                            song.artist,
                            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                            color = GameTheme.InkMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                        song.bpm?.let { bpm ->
                            val bpmLabel = if (bpm == bpm.toInt().toDouble()) bpm.toInt().toString()
                            else String.format(java.util.Locale.ROOT, "%.1f", bpm)
                            GameValuePill(text = "BPM $bpmLabel", accent = GameTheme.InkMuted)
                        }
                        song.availableDiffs.forEach { diff ->
                            val dv = difficultyVisual(diff)
                            Box(
                                Modifier
                                    .clip(RoundedCornerShape(6.dp))
                                    .background(dv.core.copy(alpha = 0.85f))
                                    .padding(horizontal = 5.dp, vertical = 1.dp),
                            ) {
                                Text(
                                    text = song.levels[diff]?.toString() ?: dv.shortTag,
                                    style = MaterialTheme.typography.labelSmall.copy(
                                        fontFamily = GameSerif,
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.Bold,
                                    ),
                                    color = GameTheme.Gold98,
                                )
                            }
                        }
                    }
                }
            }
        },
        actions = {
            GameGlassButton(
                label = stringResource(R.string.common_cancel),
                tone = GlassTone.GoldOutline,
                height = 38.dp,
                onClick = onDismiss,
            )
        },
    ) {
        FilterSectionLabel(stringResource(R.string.select_move_to))
        Row(
            Modifier
                .fillMaxWidth()
                .fadingHorizontalScroll(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            FolderModalChip(
                name = stringResource(R.string.folder_unclassified),
                count = rootCount,
                selected = currentFolder == null,
                onClick = { onMoveTo(null) },
            )
            folders.forEach { folder ->
                FolderModalChip(
                    name = folder.name,
                    count = folder.songs.size,
                    selected = currentFolder == folder.name,
                    onClick = { onMoveTo(folder.name) },
                )
            }
            Row(
                Modifier
                    .clip(RoundedCornerShape(10.dp))
                    .background(GameTheme.Gold.copy(alpha = 0.16f))
                    .clickable(onClick = onNewFolder)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Icon(Icons.Rounded.CreateNewFolder, null, tint = GameTheme.GoldBright, modifier = Modifier.size(16.dp))
                Text(
                    stringResource(R.string.select_new_ellipsis),
                    style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                    color = GameTheme.GoldBright,
                    maxLines = 1,
                )
            }
        }

        if (!isLandscapeScreen()) {
        OrnamentDivider(Modifier.padding(vertical = 4.dp))

        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            GameGlassButton(
                label = stringResource(R.string.select_view_scores),
                tone = GlassTone.Sapphire,
                icon = Icons.Rounded.EmojiEvents,
                onClick = onViewScores,
                modifier = Modifier.weight(1f),
            )
            GameGlassButton(
                label = stringResource(R.string.analysis_charts),
                tone = GlassTone.Amethyst,
                onClick = onViewAnalysis,
                modifier = Modifier.weight(1f),
            )
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            GameGlassButton(
                label = stringResource(R.string.select_clear_scores),
                tone = GlassTone.Danger,
                icon = Icons.Rounded.DeleteOutline,
                onClick = onClearScores,
                modifier = Modifier.weight(1f),
            )
        }

        GameGlassButton(
            label = stringResource(R.string.select_delete_song),
            tone = GlassTone.Danger,
            icon = Icons.Rounded.DeleteOutline,
            onClick = onDeleteSong,
            modifier = Modifier.fillMaxWidth(),
        )
        } else {
            OrnamentDivider(Modifier.padding(vertical = 2.dp))
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GameGlassButton(
                        label = stringResource(R.string.select_view_scores),
                        tone = GlassTone.Sapphire,
                        icon = Icons.Rounded.EmojiEvents,
                        height = 34.dp,
                        onClick = onViewScores,
                        modifier = Modifier.weight(1f),
                    )
                    GameGlassButton(
                        label = stringResource(R.string.analysis_charts),
                        tone = GlassTone.Amethyst,
                        height = 34.dp,
                        onClick = onViewAnalysis,
                        modifier = Modifier.weight(1f),
                    )
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GameGlassButton(
                        label = stringResource(R.string.select_clear_scores),
                        tone = GlassTone.Danger,
                        icon = Icons.Rounded.DeleteOutline,
                        height = 34.dp,
                        onClick = onClearScores,
                        modifier = Modifier.weight(1f),
                    )
                    GameGlassButton(
                        label = stringResource(R.string.select_delete_song),
                        tone = GlassTone.Danger,
                        icon = Icons.Rounded.DeleteOutline,
                        height = 34.dp,
                        onClick = onDeleteSong,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

/** Sculpted per-difficulty score record cards with achievement progress bar and rank crest. */
@Composable
internal fun SongScoresModal(
    song: SongEntry,
    selectedDifficulty: String?,
    visible: Boolean = true,
    onDifficulty: (String?) -> Unit,
    onDismiss: () -> Unit,
    onOpenRun: (String, SavedRun, RunHistory) -> Unit,
) {
    val context = LocalContext.current
    val cover = remember(song.coverFile) { song.coverFile?.let(::decodeCover) }
    var histories by remember(song.dir.absolutePath) { mutableStateOf<Map<String, List<SavedRun>>?>(null) }
    var currentHashes by remember(song.dir.absolutePath) { mutableStateOf<Map<String, String?>?>(null) }
    var historyFailed by remember(song.dir.absolutePath) { mutableStateOf(false) }
    val scrollState = rememberScrollState()

    androidx.compose.runtime.LaunchedEffect(song.dir.absolutePath) {
        val result = runCatching {
            withContext(Dispatchers.IO) {
                val hashes = song.availableDiffs.associateWith { diff ->
                    runCatching {
                        val chart = File(song.dir, song.charts.getValue(diff)).readText()
                        JSONObject(RbPlayer.nativeAnalysis(chart, 0)).optString("chartHash").takeIf(String::isNotBlank)
                    }.getOrNull()
                }
                val runs = song.availableDiffs.associateWith { diff ->
                    RunStore(context.filesDir, song.dir.absolutePath, diff).readAll()
                }
                hashes to runs
            }
        }
        result.onSuccess {
            currentHashes = it.first
            histories = it.second
        }.onFailure { historyFailed = true }
    }

    if (!visible) return
    GameModalDialog(
        onDismissRequest = {
            if (selectedDifficulty != null) onDifficulty(null) else onDismiss()
        },
        title = stringResource(R.string.select_scores_title),
        contentScrollState = scrollState,
        headerExtra = {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(
                    Modifier
                        .size(46.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(GameTheme.NocturneDeep),
                    contentAlignment = Alignment.Center,
                ) {
                    if (cover != null) Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    else uiBitmap("mjs_none")?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
                }
                Column(Modifier.weight(1f)) {
                    Text(
                        stringResource(R.string.select_scores_title),
                        style = MaterialTheme.typography.titleMedium.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = GameTheme.GoldBright,
                    )
                    Text(
                        song.title,
                        style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                        color = GameTheme.InkMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        },
        actions = {
            if (selectedDifficulty != null) {
                GameGlassButton(
                    label = stringResource(R.string.common_back),
                    tone = GlassTone.Sapphire,
                    height = 38.dp,
                    onClick = { onDifficulty(null) },
                )
            }
            GameGlassButton(
                label = stringResource(R.string.common_close),
                tone = GlassTone.Sapphire,
                height = 38.dp,
                onClick = onDismiss,
            )
        },
    ) {
        val historyDiff = selectedDifficulty?.takeIf { it in song.availableDiffs }
        if (historyDiff != null) {
            Text(
                "${DIFF_NAMES[historyDiff] ?: historyDiff.uppercase()} · Lv.${song.levels[historyDiff] ?: "?"}",
                color = GameTheme.GoldBright,
                fontFamily = GameSerif,
                style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Bold),
            )
            val runs = histories?.get(historyDiff).orEmpty()
            val currentChart = currentHashes?.get(historyDiff)
            val bestScore = runs.maxOfOrNull(SavedRun::score)
            val bestRate = runs.maxOfOrNull(SavedRun::achievement)
            if (historyFailed) {
                Text(stringResource(R.string.analysis_history_error), color = Color(0xFFEF7886))
            } else if (histories == null) {
                Text(stringResource(R.string.analysis_history_loading), color = GameTheme.InkMuted)
            } else if (runs.isEmpty()) {
                Text(stringResource(R.string.analysis_history_empty), color = GameTheme.InkMuted)
            } else {
                Text(
                    stringResource(
                        R.string.select_scores_history_summary,
                        runs.size,
                        bestScore ?: 0,
                        String.format(java.util.Locale.ROOT, "%.2f", (bestRate ?: 0) / 100.0),
                    ),
                    color = GameTheme.GoldBright,
                    fontFamily = GameSerif,
                )
                runs.forEach { run ->
                    val changed = currentChart != null && run.chartHash != currentChart
                    val runMods = run.report.mods.mapNotNull(ModId::fromWireId)
                    val runMultiplier = run.report.scoreMultiplier
                    val shape = RoundedCornerShape(12.dp)
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(shape)
                            .background(Color(0x88090D1A), shape)
                            .clickable {
                                val matching = runs.filter { it.chartHash == run.chartHash }
                                onOpenRun(historyDiff, run, RunHistory(matching, runs.size - matching.size))
                            }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Text(
                                java.text.SimpleDateFormat("yyyy-MM-dd HH:mm", java.util.Locale.ROOT)
                                    .format(java.util.Date(run.savedAt)),
                                color = GameTheme.InkMuted,
                                style = MaterialTheme.typography.labelSmall,
                            )
                            Text(
                                "${run.rank} · ${run.score} · " + String.format(java.util.Locale.ROOT, "%.2f%%", run.achievement / 100.0),
                                color = GameTheme.InkLight,
                                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                            )
                            if (runMods.isNotEmpty() || (runMultiplier.isFinite() && kotlin.math.abs(runMultiplier - 1.0) > 1e-6)) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    if (runMods.isNotEmpty()) {
                                        ActiveModBadges(
                                            mods = runMods,
                                            rateLabel = run.report.modsRateLabel,
                                            maxVisible = 4,
                                            compact = true,
                                        )
                                    }
                                    if (runMultiplier.isFinite() && kotlin.math.abs(runMultiplier - 1.0) > 1e-6) {
                                        GameValuePill(
                                            text = modMultiplierValueLabel(runMultiplier),
                                            accent = GameTheme.GoldBright,
                                        )
                                    }
                                }
                            }
                            if (changed) Text(
                                stringResource(R.string.analysis_history_changed, 1),
                                color = GameTheme.InkMuted,
                                style = MaterialTheme.typography.labelSmall,
                            )
                        }
                        Text(
                            stringResource(R.string.analysis_open),
                            color = GameTheme.GoldBright,
                            style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                        )
                    }
                }
            }
        }
        if (historyDiff == null) song.availableDiffs.forEach { diff ->
            val dv = difficultyVisual(diff)
            val score = Records.bestScore(context, song.id, diff)
            val rate = Records.bestRate(context, song.id, diff)
            val combo = Records.bestCombo(context, song.id, diff)
            val area = Records.bestJudgeArea(context, song.id, diff)
            val bestMods = Records.bestMods(context, song.id, diff).mapNotNull(ModId::fromWireId)
            val bestModConfig = Records.bestModConfig(context, song.id, diff)
            val rankIdx = rate?.let { RbPlayer.nativeRankIndex(it) }
            val rankLabel = rankIdx?.let { RANK_LABELS.getOrNull(it) }
            val shape = RoundedCornerShape(12.dp)

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(shape)
                    .background(Color(0x88090D1A), shape)
                    .clickable { onDifficulty(diff) }
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                // Difficulty badge + level
                Column(
                    modifier = Modifier.width(68.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(6.dp))
                            .background(Brush.verticalGradient(listOf(dv.light.copy(alpha = 0.9f), dv.core, dv.deep)))
                            .padding(vertical = 2.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            dv.shortTag,
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                            ),
                            color = GameTheme.Gold98,
                        )
                    }
                    Text(
                        "Lv.${song.levels[diff] ?: "?"}",
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontFeatureSettings = "tnum",
                        ),
                        color = GameTheme.InkMuted,
                    )
                }

                // Score + rate progress bar + metadata
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (score == null && rate == null) {
                        Text(
                            stringResource(R.string.select_filter_record_unplayed),
                            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                            color = GameTheme.InkMuted,
                        )
                    } else {
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.Bottom,
                        ) {
                            Text(
                                score?.toString() ?: "—",
                                style = MaterialTheme.typography.titleMedium.copy(
                                    fontFamily = GameSerif,
                                    fontWeight = FontWeight.Bold,
                                    fontFeatureSettings = "tnum",
                                ),
                                color = GameTheme.Gold98,
                            )
                            rate?.let {
                                Text(
                                    String.format(java.util.Locale.ROOT, "%.2f%%", it / 100.0),
                                    style = MaterialTheme.typography.labelSmall.copy(
                                        fontFamily = GameSerif,
                                        fontWeight = FontWeight.Bold,
                                        fontFeatureSettings = "tnum",
                                    ),
                                    color = GameTheme.GoldBright,
                                )
                            }
                        }
                        if (bestMods.isNotEmpty()) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(5.dp),
                            ) {
                                ActiveModBadges(
                                    mods = bestMods,
                                    config = bestModConfig,
                                    maxVisible = if (bestModConfig.showsScoreMultiplier()) 3 else 4,
                                    compact = true,
                                )
                                if (bestModConfig.showsScoreMultiplier()) {
                                    GameValuePill(text = bestModConfig.scoreMultiplierLabel(), accent = GameTheme.GoldBright)
                                }
                            }
                        }
                        if (rate != null) {
                            val pct = (rate / 10_000f).coerceIn(0f, 1f)
                            Box(
                                Modifier
                                    .fillMaxWidth()
                                    .height(4.dp)
                                    .clip(RoundedCornerShape(2.dp))
                                    .background(Color.White.copy(alpha = 0.1f)),
                            ) {
                                Box(
                                    Modifier
                                        .fillMaxWidth(pct)
                                        .height(4.dp)
                                        .background(
                                            Brush.horizontalGradient(listOf(dv.core, GameTheme.GoldBright)),
                                        ),
                                )
                            }
                        }
                        val parts = buildList {
                            combo?.let { add(pluralStringResource(R.plurals.select_score_combo, it, it)) }
                            if (area != null && area != 100) {
                                add(stringResource(R.string.select_score_judge_area, area))
                            }
                        }
                        if (parts.isNotEmpty()) {
                            Text(
                                parts.joinToString(" · "),
                                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                                color = GameTheme.InkMuted,
                                maxLines = 1,
                            )
                        }
                    }
                }

                // Rank Crest
                val rColor = rankIdx?.let(::rankColor) ?: GameTheme.InkMuted.copy(alpha = 0.45f)
                Box(
                    modifier = Modifier
                        .size(46.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(rColor.copy(alpha = if (rankLabel != null) 0.18f else 0.06f)),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        rankLabel ?: "—",
                        style = MaterialTheme.typography.titleSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = rColor,
                        maxLines = 1,
                    )
                }
                Icon(
                    imageVector = Icons.Rounded.ChevronRight,
                    contentDescription = stringResource(R.string.analysis_open),
                    tint = GameTheme.GoldBright,
                    modifier = Modifier.size(20.dp),
                )
            }
        }
    }
}

@Composable
internal fun NewFolderModal(
    onConfirm: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var folderName by remember { mutableStateOf("") }
    val valid = isValidFolderName(folderName.trim())

    GameModalDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.select_new_category_folder),
        actions = {
            GameGlassButton(
                label = stringResource(R.string.common_cancel),
                tone = GlassTone.Sapphire,
                height = 38.dp,
                onClick = onDismiss,
            )
            GameGlassButton(
                label = stringResource(R.string.select_move),
                tone = GlassTone.Amethyst,
                enabled = valid,
                height = 38.dp,
                onClick = { onConfirm(folderName.trim()) },
            )
        },
    ) {
        GameTextInput(
            value = folderName,
            onValueChange = { folderName = it },
            label = stringResource(R.string.select_folder_name),
            isError = folderName.isNotEmpty() && !valid,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
internal fun ClearScoresConfirmModal(
    songTitle: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    GameModalDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.select_clear_scores),
        actions = {
            GameGlassButton(
                label = stringResource(R.string.common_cancel),
                tone = GlassTone.Sapphire,
                height = 38.dp,
                onClick = onDismiss,
            )
            GameGlassButton(
                label = stringResource(R.string.common_clear),
                tone = GlassTone.Danger,
                height = 38.dp,
                onClick = onConfirm,
            )
        },
    ) {
        Text(
            stringResource(R.string.select_clear_scores_confirm, songTitle),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
        )
    }
}

@Composable
internal fun DeleteSongConfirmModal(
    songTitle: String,
    songLocation: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    GameModalDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.select_delete_song),
        actions = {
            GameGlassButton(
                label = stringResource(R.string.common_cancel),
                tone = GlassTone.Sapphire,
                height = 38.dp,
                onClick = onDismiss,
            )
            GameGlassButton(
                label = stringResource(R.string.common_delete),
                tone = GlassTone.Danger,
                height = 38.dp,
                onClick = onConfirm,
            )
        },
    ) {
        Text(
            stringResource(R.string.select_delete_song_confirm, songTitle, songLocation),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
        )
    }
}

@Composable
private fun FilterSectionLabel(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelLarge.copy(
            fontFamily = GameSerif,
            fontWeight = FontWeight.Bold,
        ),
        color = GameTheme.GoldBright,
        modifier = Modifier.padding(top = 4.dp),
    )
}

@Composable
private fun PillChip(
    label: String,
    selected: Boolean,
    accent: Color,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(10.dp)
    Box(
        modifier = modifier
            .clip(shape)
            .background(
                if (selected) accent.copy(alpha = 0.34f) else Color(0x88090D1A),
                shape,
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 7.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = GameSerif,
                fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
            ),
            color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun FolderModalChip(
    name: String,
    count: Int,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(10.dp)
    Row(
        modifier = Modifier
            .clip(shape)
            .background(
                if (selected) GameTheme.AmethystCore.copy(alpha = 0.56f) else Color(0x88090D1A),
                shape,
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Icon(
            Icons.Rounded.Folder,
            contentDescription = null,
            tint = if (selected) GameTheme.GoldBright else GameTheme.Gold.copy(alpha = 0.75f),
            modifier = Modifier.size(15.dp),
        )
        Text(
            text = pluralStringResource(R.plurals.select_folder_chip, count, count, name),
            style = MaterialTheme.typography.labelMedium.copy(
                fontFamily = GameSerif,
                fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
            ),
            color = if (selected) GameTheme.Gold98 else GameTheme.InkLight,
            maxLines = 1,
        )
    }
}
