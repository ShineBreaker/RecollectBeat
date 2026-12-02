package io.recollectbeat.player

import android.content.Context
import android.graphics.BitmapFactory
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

private const val TAG = "RecollectBeat"

/** Small in-memory cache for the skin bitmaps in `assets/ui/`; they never change at runtime. */
private object UiBitmaps {
    private val cache = HashMap<String, ImageBitmap?>()

    fun load(context: Context, name: String): ImageBitmap? =
        cache.getOrPut(name) {
            runCatching {
                context.assets.open("ui/$name.png").use { BitmapFactory.decodeStream(it) }
                    ?.asImageBitmap()
            }.getOrNull()
        }
}

@Composable
internal fun uiBitmap(name: String): ImageBitmap? {
    val context = LocalContext.current
    return remember(name) { UiBitmaps.load(context, name) }
}

/** Decodes a cover bitmap downsampled to ~256 px on the long edge. */
private fun decodeCover(file: File): ImageBitmap? = runCatching {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.absolutePath, bounds)
    val longEdge = maxOf(bounds.outWidth, bounds.outHeight)
    var sample = 1
    while (longEdge / (sample * 2) >= 256) sample *= 2
    val opts = BitmapFactory.Options().apply { inSampleSize = sample }
    BitmapFactory.decodeFile(file.absolutePath, opts)?.asImageBitmap()
}.getOrNull()

/** Which art family a difficulty uses (WHITE HARD shares the purple HARD family). */
fun difficultyFamily(diff: String): String =
    if (diff == "b" || diff == "m" || diff == "h") diff else "wh"

/** Browse difficulty after (re)selecting a card — a port of viewer `cycleBrowseDiff`. */
fun cycleBrowseDiff(song: SongEntry, browse: Pair<String, String>?, selectionDiff: String?): String? {
    val diffs = song.availableDiffs
    if (diffs.isEmpty()) return null
    if (browse?.first == song.id) {
        val index = diffs.indexOf(browse.second)
        return diffs[(index + 1) % diffs.size]
    }
    if (selectionDiff != null && diffs.contains(selectionDiff)) return selectionDiff
    val preferred = song.preferredDiff()
    return if (preferred != null && diffs.contains(preferred)) preferred else diffs.first()
}

data class BrowsePick(val song: SongEntry, val diff: String)

/** Sort orders for the song grid; [SongSortMode.Level] uses the active browse difficulty. */
private enum class SongSortMode(val menuLabel: String, val shortLabel: String) {
    Title("标题", "标题"),
    Artist("曲师", "曲师"),
    Level("等级（当前难度）", "等级"),
}

/** Filters for the song grid, all relative to the active browse difficulty. */
private enum class SongFilterMode(val menuLabel: String, val shortLabel: String) {
    All("全部", "全部"),
    Playable("仅当前难度可玩", "可玩"),
    Level10("等级≥10", "≥10"),
    Level12("等级≥12", "≥12"),
}

/** Level at [diff], but only when the song actually carries a chart for that difficulty. */
private fun SongEntry.levelAt(diff: String): Int? =
    if (charts.containsKey(diff)) levels[diff] else null

private fun SongEntry.matchesFilter(filter: SongFilterMode, diff: String): Boolean {
    val level = levelAt(diff)
    return when (filter) {
        SongFilterMode.All -> true
        SongFilterMode.Playable -> charts.containsKey(diff)
        SongFilterMode.Level10 -> level != null && level >= 10
        SongFilterMode.Level12 -> level != null && level >= 12
    }
}

/**
 * Title and artist sort ascending; level sorts descending (matching the web viewer's level sort,
 * `library.mjs` `filtered()`), with songs missing the active difficulty last.
 */
private fun songComparator(sort: SongSortMode, diff: String): Comparator<SongEntry> {
    val byTitle = compareBy(String.CASE_INSENSITIVE_ORDER) { song: SongEntry -> song.title }
    return when (sort) {
        SongSortMode.Title -> byTitle
        SongSortMode.Artist ->
            compareBy(String.CASE_INSENSITIVE_ORDER) { song: SongEntry -> song.artist }.then(byTitle)

        SongSortMode.Level ->
            Comparator<SongEntry> { a, b ->
                val levelA = a.levelAt(diff)
                val levelB = b.levelAt(diff)
                when {
                    levelA == null && levelB == null -> 0
                    levelA == null -> 1
                    levelB == null -> -1
                    else -> levelB.compareTo(levelA)
                }
            }.then(byTitle)
    }
}

/**
 * Song-select screen (A2): detail panel over a card grid. Layout proportions follow the arcade
 * structure documented in `.agents/workfile/main/analysis/web-select-layout.md` §6: card 322:152,
 * detail panel 752:270, H/WH share the third slot.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SelectScreen(
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    sfx: SfxPlayer?,
    onDecide: (SongEntry, String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var songs by remember { mutableStateOf<List<SongEntry>?>(null) }
    var importLog by remember { mutableStateOf<String?>(null) }
    var importing by remember { mutableStateOf(false) }
    var showSettings by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var sortMode by androidx.compose.runtime.saveable.rememberSaveable {
        mutableStateOf(SongSortMode.Title)
    }
    var filterMode by androidx.compose.runtime.saveable.rememberSaveable {
        mutableStateOf(SongFilterMode.All)
    }

    // (song id, browse diff) — survives select→play→select navigation.
    var browse by androidx.compose.runtime.saveable.rememberSaveable {
        mutableStateOf<Pair<String, String>?>(null)
    }
    var lastDecidedDiff by androidx.compose.runtime.saveable.rememberSaveable {
        mutableStateOf<String?>(null)
    }

    fun rescan() {
        scope.launch {
            songs = withContext(Dispatchers.IO) { scanLibrary(songsDir(context)) }
        }
    }

    val importer = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            importing = true
            scope.launch {
                val result = withContext(Dispatchers.IO) {
                    importTree(context, uri, songsDir(context))
                }
                importing = false
                importLog = buildString {
                    append("${result.songs} songs, ${result.files} files")
                    if (result.errors.isNotEmpty()) {
                        append(" — errors: ${result.errors.take(3).joinToString()}")
                    }
                }
                Log.i(TAG, "import: $importLog")
                rescan()
            }
        }
    }

    androidx.compose.runtime.LaunchedEffect(Unit) { rescan() }

    val all = songs.orEmpty()
    val browseSong = browse?.let { (id, _) -> all.firstOrNull { it.id == id } }
    val browseDiff = browse?.second
    // Before the first card is selected there is no browse difficulty; use the last decided one,
    // then HARD (head of the catalog preference order) so level sort/filter stays well-defined.
    val activeDiff = browseDiff ?: lastDecidedDiff ?: "h"
    val searched = if (query.isBlank()) {
        all
    } else {
        val needle = query.trim().lowercase()
        all.filter { song ->
            song.title.lowercase().contains(needle) ||
                song.artist.lowercase().contains(needle) ||
                song.versionName.lowercase().contains(needle) ||
                song.id.lowercase() == needle
        }
    }
    val list = searched
        .filter { it.matchesFilter(filterMode, activeDiff) }
        .sortedWith(songComparator(sortMode, activeDiff))

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "RecollectBeat",
                style = MaterialTheme.typography.titleLarge,
                fontFamily = androidx.compose.ui.text.font.FontFamily.Serif,
                fontStyle = androidx.compose.ui.text.font.FontStyle.Italic,
                color = GameTheme.GoldBright,
                modifier = Modifier.weight(1f),
            )
            if (importing) {
                CircularProgressIndicator(Modifier.height(20.dp).width(20.dp), strokeWidth = 2.dp)
            }
            TextButton(onClick = { sfx?.play("open"); importer.launch(null) }, enabled = !importing) {
                Text(if (importing) "Importing…" else "Import", color = GameTheme.Gold, fontFamily = androidx.compose.ui.text.font.FontFamily.Serif)
            }
            TextButton(onClick = { sfx?.play("open"); showSettings = true }) {
                Text("设置", color = GameTheme.Gold, fontFamily = androidx.compose.ui.text.font.FontFamily.Serif)
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                modifier = Modifier.weight(1f),
                singleLine = true,
                label = { Text("搜索") },
            )
            SelectMenuButton(
                label = "排序",
                value = sortMode.shortLabel,
                options = SongSortMode.entries.map { it to it.menuLabel },
                selected = sortMode,
                onSelect = {
                    sortMode = it
                    sfx?.play("cycle")
                },
            )
            SelectMenuButton(
                label = "筛选",
                value = filterMode.shortLabel,
                options = SongFilterMode.entries.map { it to it.menuLabel },
                selected = filterMode,
                onSelect = {
                    filterMode = it
                    sfx?.play("cycle")
                },
            )
        }
        OrnamentDivider(Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
        importLog?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(horizontal = 16.dp),
            )
        }

        when {
            songs == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            list.isEmpty() -> EmptyLibrary()
            else -> {
                DetailPanel(
                    song = browseSong,
                    diff = browseDiff,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp)
                        .aspectRatio(752f / 270f),
                    onCycle = {
                        browseSong?.let { song ->
                            val next = cycleBrowseDiff(song, browse, lastDecidedDiff)
                            if (next != null) {
                                sfx?.play("cycle")
                                browse = song.id to next
                            }
                        }
                    },
                    onDecide = {
                        if (browseSong != null && browseDiff != null) {
                            sfx?.play("decide")
                            lastDecidedDiff = browseDiff
                            onDecide(browseSong, browseDiff)
                        }
                    },
                )
                LazyVerticalGrid(
                    columns = GridCells.Fixed(2),
                    modifier = Modifier.fillMaxSize().padding(horizontal = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(list, key = { it.dir.absolutePath }) { song ->
                        SongCard(
                            song = song,
                            selected = browse?.first == song.id,
                            browseDiff = if (browse?.first == song.id) browseDiff else null,
                            onClick = {
                                val next = cycleBrowseDiff(song, browse, lastDecidedDiff)
                                if (next != null) {
                                    sfx?.play("select")
                                    browse = song.id to next
                                }
                            },
                            modifier = Modifier.aspectRatio(322f / 152f),
                        )
                    }
                }
            }
        }
    }

    if (showSettings) {
        SettingsDialog(
            settings = settings,
            onChange = onSettings,
            onDismiss = { sfx?.play("close"); showSettings = false },
        )
    }
}

/** Compact gold-framed dropdown used by the search bar; closes without firing on same-value picks. */
@Composable
private fun <T> SelectMenuButton(
    label: String,
    value: String,
    options: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier) {
        Column(
            Modifier
                .goldFrame(8.dp)
                .clickable { expanded = true }
                .padding(horizontal = 9.dp, vertical = 5.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                label,
                style = MaterialTheme.typography.labelSmall,
                fontFamily = GameSerif,
                color = GameTheme.InkMuted,
                maxLines = 1,
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    value,
                    style = MaterialTheme.typography.labelMedium,
                    fontFamily = GameSerif,
                    color = GameTheme.GoldBright,
                    maxLines = 1,
                )
                Text(
                    "▾",
                    style = MaterialTheme.typography.labelSmall,
                    color = GameTheme.GoldDim,
                    modifier = Modifier.padding(start = 2.dp),
                )
            }
        }
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            containerColor = GameTheme.PanelDarkSolid,
            shape = RoundedCornerShape(8.dp),
            border = BorderStroke(1.dp, GameTheme.LineGold),
        ) {
            options.forEach { (option, optionLabel) ->
                DropdownMenuItem(
                    text = {
                        Text(
                            optionLabel,
                            fontFamily = GameSerif,
                            color = if (option == selected) GameTheme.GoldBright else GameTheme.InkLight,
                        )
                    },
                    onClick = {
                        expanded = false
                        if (option != selected) onSelect(option)
                    },
                )
            }
        }
    }
}

@Composable
private fun SettingsDialog(
    settings: PlayerSettings,
    onChange: (PlayerSettings) -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text("关闭", color = GameTheme.Gold, fontFamily = androidx.compose.ui.text.font.FontFamily.Serif)
            }
        },
        title = {
            Text(
                "设置",
                fontFamily = androidx.compose.ui.text.font.FontFamily.Serif,
                color = GameTheme.GoldBright,
            )
        },
        containerColor = GameTheme.PanelDarkSolid,
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    "Hi-Speed ${"%.1f".format(settings.hiSpeed)}x",
                    color = GameTheme.InkLight,
                    fontFamily = androidx.compose.ui.text.font.FontFamily.Serif,
                )
                Slider(
                    value = settings.hiSpeed,
                    onValueChange = { raw ->
                        val stepped = (raw / PlayerSettings.HI_SPEED_STEP).toInt() * PlayerSettings.HI_SPEED_STEP
                        onChange(settings.copy(hiSpeed = stepped.coerceIn(PlayerSettings.HI_SPEED_MIN, PlayerSettings.HI_SPEED_MAX)))
                    },
                    valueRange = PlayerSettings.HI_SPEED_MIN..PlayerSettings.HI_SPEED_MAX,
                    steps = 5,
                )
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("UI 音效", Modifier.weight(1f), color = GameTheme.InkLight)
                    Switch(
                        checked = settings.uiSounds,
                        onCheckedChange = { onChange(settings.copy(uiSounds = it)) },
                    )
                }
                Text(
                    "音频偏移 ${settings.audioOffsetMs} ms（正值 = 音符更晚到达）",
                    color = GameTheme.InkLight,
                    fontFamily = androidx.compose.ui.text.font.FontFamily.Serif,
                )
                Slider(
                    value = settings.audioOffsetMs.toFloat(),
                    onValueChange = { raw ->
                        val stepped = (raw / 5f).toInt() * 5
                        onChange(settings.copy(audioOffsetMs = stepped))
                    },
                    valueRange = -100f..100f,
                    steps = 39,
                )
                Text(
                    "先用默认 0；游玩中如果总感觉早/晚，再回到这里微调。",
                    style = MaterialTheme.typography.bodySmall,
                    color = GameTheme.InkMuted,
                )
            }
        },
    )
}

@Composable
private fun EmptyLibrary() {
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            "曲库为空",
            style = MaterialTheme.typography.titleLarge,
            fontFamily = androidx.compose.ui.text.font.FontFamily.Serif,
            color = GameTheme.GoldBright,
        )
        OrnamentDivider(Modifier.padding(horizontal = 60.dp))
        Text(
            "点右上角 Import 选一个包含曲包的目录（每首歌一个子目录，含 song.json）。",
            style = MaterialTheme.typography.bodyMedium,
            color = GameTheme.InkMuted,
        )
    }
}

/** Detail panel: arcade `main_base` proportions (752:270) with slot-accurate absolute layout. */
@Composable
private fun DetailPanel(
    song: SongEntry?,
    diff: String?,
    modifier: Modifier = Modifier,
    onCycle: () -> Unit,
    onDecide: () -> Unit,
) {
    val base = uiBitmap("main_base")
    val decideBase = uiBitmap("main_decide_bt_base")
    BoxWithConstraints(modifier.clipToBounds()) {
        val w = maxWidth
        val h = maxHeight
        if (base != null) {
            Image(
                bitmap = base,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.FillBounds,
            )
        }
        // Cover: left 2.4%, top 9.3%, width 32.8%, height 81.5%.
        Box(
            Modifier
                .offset(x = w * 0.024f, y = h * 0.093f)
                .width(w * 0.328f)
                .height(h * 0.815f),
            contentAlignment = Alignment.Center,
        ) {
            val cover = remember(song?.coverFile) { song?.coverFile?.let(::decodeCover) }
            when {
                cover != null -> Image(
                    bitmap = cover,
                    contentDescription = null,
                    modifier = Modifier.fillMaxSize(),
                    contentScale = ContentScale.Crop,
                )
                else -> uiBitmap("mj_none")?.let {
                    Image(
                        bitmap = it,
                        contentDescription = null,
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.Fit,
                    )
                }
            }
        }
        // Title slot: left 37%, top 24.1%, width 27%.
        Text(
            song?.title ?: "",
            style = MaterialTheme.typography.titleSmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.offset(x = w * 0.37f, y = h * 0.241f).width(w * 0.27f),
        )
        // Artist slot: left 37%, top 41.9%.
        Text(
            song?.artist ?: "",
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.offset(x = w * 0.37f, y = h * 0.419f).width(w * 0.27f),
        )
        // Orb band: left 35.2%, top 68.1%, width 29.5%, height 22.3% — three slots, H/WH interleave.
        Box(
            Modifier
                .offset(x = w * 0.352f, y = h * 0.681f)
                .width(w * 0.295f)
                .height(h * 0.223f)
                .clickable(onClick = onCycle),
        ) {
            DifficultySlots(song, diff, Modifier.fillMaxSize())
        }
        // DECIDE: right 2%, bottom 5%, width 28.5%, height 29.6%.
        Box(
            Modifier
                .align(Alignment.BottomEnd)
                .offset(x = -w * 0.02f, y = -h * 0.05f)
                .width(w * 0.285f)
                .height(h * 0.296f)
                .clickable(enabled = song != null && diff != null, onClick = onDecide),
            contentAlignment = Alignment.Center,
        ) {
            if (decideBase != null) {
                Image(
                    bitmap = decideBase,
                    contentDescription = null,
                    modifier = Modifier.fillMaxSize(),
                    contentScale = ContentScale.Fit,
                    alpha = if (song != null && diff != null) 1f else 0.4f,
                )
            }
            Text(
                "播放这首乐曲",
                style = MaterialTheme.typography.titleSmall,
                maxLines = 1,
                color = if (song != null && diff != null) {
                    MaterialTheme.colorScheme.onSurface
                } else {
                    MaterialTheme.colorScheme.onSurface.copy(alpha = 0.4f)
                },
            )
        }
    }
}

/** Three difficulty slots in arcade order inside the band; the third interleaves H/WH art. */
@Composable
private fun DifficultySlots(song: SongEntry?, diff: String?, modifier: Modifier = Modifier) {
    val hasW = song?.charts?.containsKey("w") == true
    Row(modifier, horizontalArrangement = Arrangement.SpaceEvenly) {
        listOf("b", "m", "h").forEach { slotKey ->
            val occupied = when {
                song == null -> null
                slotKey == "h" -> when {
                    diff == "w" && song.charts.containsKey("w") -> "w"
                    diff == "h" && song.charts.containsKey("h") -> "h"
                    song.charts.containsKey("h") -> "h"
                    song.charts.containsKey("w") -> "w"
                    else -> null
                }
                song.charts.containsKey(slotKey) -> slotKey
                else -> null
            }
            if (occupied != null && song != null) {
                val active = diff == occupied || (slotKey == "h" && (diff == "h" || diff == "w"))
                DifficultySlot(
                    song = song,
                    occupied = occupied,
                    active = active,
                    modifier = Modifier
                        .fillMaxHeight()
                        .weight(if (slotKey == "h" && hasW) 1.3f else 1f),
                )
            } else {
                Box(Modifier.fillMaxHeight().weight(1f))
            }
        }
    }
}

/** One detail orb: banner on top, baked orb base, level digits inside, selection deco when active. */
@Composable
private fun DifficultySlot(song: SongEntry, occupied: String, active: Boolean, modifier: Modifier = Modifier) {
    val family = difficultyFamily(occupied)
    val orb = uiBitmap("main_dif_base_$family")
    val banner = uiBitmap("main_dif_title_$family")
    val deco = uiBitmap("main_dif_select")
    val level = song.levels[occupied]
    val digits = level?.takeIf { it in 1..16 }?.let {
        uiBitmap("main_difas_${family}_${"%02d".format(it)}")
    }
    Box(modifier) {
        if (banner != null) {
            Image(
                bitmap = banner,
                contentDescription = null,
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .fillMaxWidth(0.62f)
                    .aspectRatio(50f / 24f),
                contentScale = ContentScale.Fit,
            )
        }
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxHeight(0.82f)
                .aspectRatio(1f),
            contentAlignment = Alignment.Center,
        ) {
            if (orb != null) {
                Image(
                    bitmap = orb,
                    contentDescription = null,
                    modifier = Modifier.fillMaxSize(),
                    alpha = if (active) 1f else 0.45f,
                )
            }
            if (digits != null) {
                Image(
                    bitmap = digits,
                    contentDescription = "${DIFF_NAMES[occupied]} Lv.$level",
                    modifier = Modifier.fillMaxHeight(0.4f).aspectRatio(36f / 32f),
                    contentScale = ContentScale.Fit,
                    alpha = if (active) 1f else 0.45f,
                )
            }
            if (active && deco != null) {
                Image(
                    bitmap = deco,
                    contentDescription = null,
                    modifier = Modifier.fillMaxSize(),
                    contentScale = ContentScale.Fit,
                )
            }
        }
    }
}

/** Song card 322:152 with arcade slot percentages (analysis §6): cover/text/orb positions. */
@Composable
private fun SongCard(
    song: SongEntry,
    selected: Boolean,
    browseDiff: String?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val family = difficultyFamily(browseDiff ?: song.preferredDiff() ?: "b")
    val base = uiBitmap("card_base_$family")
    val frame = uiBitmap("card_select")
    val orb = uiBitmap("card_dif_base_$family")
    val orbDiff = browseDiff ?: song.preferredDiff() ?: "b"
    val digits = song.levels[orbDiff]?.takeIf { it in 1..16 }?.let {
        uiBitmap("main_difas_${difficultyFamily(orbDiff)}_${"%02d".format(it)}")
    }
    BoxWithConstraints(
        modifier
            .clipToBounds()
            .clickable(onClick = onClick),
    ) {
        val w = maxWidth
        val h = maxHeight
        if (base != null) {
            Image(
                bitmap = base,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.FillBounds,
            )
        }
        // Jacket: left 4.7%, top 9.2%, width 36.8%, square.
        Box(
            Modifier
                .offset(x = w * 0.047f, y = h * 0.092f)
                .width(w * 0.368f)
                .height(w * 0.368f),
        ) {
            val cover = remember(song.coverFile) { song.coverFile?.let(::decodeCover) }
            when {
                cover != null -> Image(
                    bitmap = cover,
                    contentDescription = song.title,
                    modifier = Modifier.fillMaxSize(),
                    contentScale = ContentScale.Crop,
                )
                else -> uiBitmap("mjs_none")?.let {
                    Image(
                        bitmap = it,
                        contentDescription = null,
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.Fit,
                    )
                }
            }
        }
        // Text zone: left 46.5%, width 45.5%; title at top 16.4%, artist at top 36.8%.
        Text(
            song.title,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier
                .offset(x = w * 0.465f, y = h * 0.164f)
                .width(w * 0.455f),
        )
        Text(
            song.artist,
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier
                .offset(x = w * 0.465f, y = h * 0.368f)
                .width(w * 0.455f),
        )
        // Orb: right 9.3%, bottom 15%, width 13%, square; level digits inside.
        Box(
            Modifier
                .align(Alignment.BottomEnd)
                .offset(x = -w * 0.093f, y = -h * 0.15f)
                .width(w * 0.13f)
                .height(w * 0.13f),
            contentAlignment = Alignment.Center,
        ) {
            if (orb != null) {
                Image(bitmap = orb, contentDescription = null, modifier = Modifier.fillMaxSize())
            }
            if (digits != null) {
                Image(
                    bitmap = digits,
                    contentDescription = null,
                    modifier = Modifier.fillMaxHeight(0.4f).aspectRatio(36f / 32f),
                    contentScale = ContentScale.Fit,
                )
            }
        }
        if (selected && frame != null) {
            Image(
                bitmap = frame,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.FillBounds,
            )
        }
    }
}
