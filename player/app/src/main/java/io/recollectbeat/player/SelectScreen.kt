package io.recollectbeat.player

import android.content.Context
import android.graphics.BitmapFactory
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyHorizontalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.input.KeyboardType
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
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

private const val TAG = "RecollectBeat"

/** Cache shared chrome across the visible cards, including imported bitmap bindings. */
private object UiBitmaps {
    private val cache = HashMap<String, ImageBitmap?>()
    var revision by mutableStateOf(0)
        private set

    /** Drops every cached chrome bitmap so a freshly imported skin is picked up. */
    fun clear() {
        cache.clear()
        revision++
    }

    /** Two-tier chrome lookup, same rule as the playfield atlas: the arcade export at
     * `files/skin/ui/<name>.png` (device-local, never bundled) wins over the committed
     * self-drawn `assets/ui/<name>.png`; a missing file falls through to the next tier. */
    fun load(context: Context, name: String, archive: String?): ImageBitmap? =
        cache.getOrPut("${archive.orEmpty()}/$name") {
            val skin = skinDir(context)
            val images = listOfNotNull(
                archive?.let { File(skin, "anim/textures/$it/$name.png") },
                File(skin, "ui/$name.png"),
            )
            images.firstNotNullOfOrNull { file ->
                if (!file.isFile) null else runCatching {
                    BitmapFactory.decodeFile(file.path)?.asImageBitmap()
                }.getOrNull()
            } ?: loadBundled(context, name)
        }

    private fun loadBundled(context: Context, name: String): ImageBitmap? =
        runCatching {
            context.assets.open("ui/$name.png").use { BitmapFactory.decodeStream(it) }
                ?.asImageBitmap()
        }.getOrNull()
}

@Composable
internal fun uiBitmap(name: String, archive: String? = null): ImageBitmap? {
    val context = LocalContext.current
    return remember(name, archive, UiBitmaps.revision) { UiBitmaps.load(context, name, archive) }
}

/** Import pipeline state shared by the settings import page. Kept outside composition so a
 *  running import survives closing and reopening the dialog; `version` bumps on every
 *  completion and keys the inventory recount. */
private object ImportCenter {
    val running = mutableStateMapOf<String, Boolean>()
    val results = mutableStateMapOf<String, String>()
    var version by mutableIntStateOf(0)
        private set

    val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + Dispatchers.Main)

    /** Serial per key: a second pick for the same kind while one runs is dropped. */
    fun start(key: String, work: () -> String, onDone: (String) -> Unit = {}) {
        if (running[key] == true) return
        running[key] = true
        scope.launch {
            val text = withContext(Dispatchers.IO) {
                runCatching(work).getOrElse { "失败：${it.message ?: it.javaClass.simpleName}" }
            }
            running[key] = false
            results[key] = text
            Log.i(TAG, "import $key: $text")
            version++
            onDone(text)
        }
    }
}

/** Look up only the supplied poses. A skin can override any subset of a bundled flipbook. */
@Composable
internal fun uiFrameOverrides(archive: String, names: List<String>): List<ImageBitmap?> {
    val context = LocalContext.current
    return remember(context, archive, names, UiBitmaps.revision) {
        val skin = skinDir(context)
        val files = buildSet {
            File(skin, "anim/textures/$archive").list()?.let { addAll(it) }
            File(skin, "ui").list()?.let { addAll(it) }
        }
        names.map { name -> if ("$name.png" in files) UiBitmaps.load(context, name, archive) else null }
    }
}

/** Decodes a cover bitmap downsampled to ~256 px on the long edge. */
internal fun decodeCover(file: File): ImageBitmap? = runCatching {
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

/** Difficulty hues from the arcade screenshots: BASIC green, MEDIUM amber, HARD red, etc. */
private fun difficultyColor(diff: String): Color = when (diff) {
    "b" -> Color(0xFF4FC46A)
    "m" -> Color(0xFFE8A13A)
    "h" -> Color(0xFFE05244)
    "s" -> Color(0xFF4E9DF5)
    "w" -> Color(0xFFE8E9ED)
    else -> Color(0xFFE05244)
}


/** Digit tint for the purple WH glyph variant: white on blue, dark on silver. */
internal fun digitTint(diff: String): ColorFilter? = when (diff) {
    "s" -> ColorFilter.tint(Color.White, BlendMode.SrcIn)
    "w" -> ColorFilter.tint(Color(0xFF3A3440), BlendMode.SrcIn)
    else -> null
}

/** Banner tint for the purple WH banner variant so it follows the SPECIAL/WHITE HARD hue. */
internal fun bannerTint(diff: String): ColorFilter? = when (diff) {
    "s" -> ColorFilter.tint(difficultyColor("s"), BlendMode.SrcIn)
    "w" -> ColorFilter.tint(difficultyColor("w"), BlendMode.SrcIn)
    else -> null
}

/**
 * Compose-drawn difficulty orb. The bundled `*_dif_base_*` PNGs only cover green/amber/red/
 * purple, while the arcade palette also needs blue SPECIAL and silver WHITE HARD; drawing the
 * orb keeps every difficulty on the same gold-rimmed language.
 */
@Composable
internal fun DifficultyOrb(
    diff: String,
    active: Boolean,
    modifier: Modifier = Modifier,
    dimWhenInactive: Boolean = true,
) {
    val hue = difficultyColor(diff)
    val alpha = if (active || !dimWhenInactive) 1f else 0.45f
    Canvas(modifier.alpha(alpha)) {
        val center = Offset(size.width / 2f, size.height / 2f)
        val radius = size.minDimension / 2f
        if (active) {
            drawCircle(hue.copy(alpha = 0.18f), radius = radius, center = center)
            drawCircle(
                hue.copy(alpha = 0.38f),
                radius = radius * 0.96f,
                center = center,
                style = Stroke(width = radius * 0.08f),
            )
        }
        drawCircle(GameTheme.GoldDim, radius = radius * 0.98f, center = center)
        drawCircle(
            brush = Brush.radialGradient(
                colors = listOf(
                    Color.White.copy(alpha = 0.55f),
                    hue,
                    hue.copy(alpha = 0.72f),
                    Color(0xFF201608),
                ),
                center = Offset(size.width * 0.36f, size.height * 0.30f),
                radius = radius * 1.5f,
            ),
            radius = radius * 0.86f,
            center = center,
        )
        drawCircle(
            GameTheme.GoldBright.copy(alpha = if (active) 1f else 0.6f),
            radius = radius * 0.86f,
            center = center,
            style = Stroke(width = radius * 0.065f),
        )
        drawCircle(
            Color.White.copy(alpha = if (active) 0.55f else 0.3f),
            radius = radius * 0.16f,
            center = Offset(size.width * 0.37f, size.height * 0.28f),
        )
    }
}

data class BrowsePick(val song: SongEntry, val diff: String)

/** Sort orders for the song grid; [SongSortMode.Level] uses the active browse difficulty. */
enum class SongSortMode(val menuLabel: String, val shortLabel: String) {
    Title("标题", "标题"),
    Artist("曲师", "曲师"),
    Level("等级（当前难度）", "等级"),
    Record("成绩评价", "评价"),
    Bpm("BPM", "BPM"),
}

/** Record condition of the filter panel; [rank] applies only to [RankAtLeast]. */
enum class RecordKind(val label: String) {
    Any("任意"),
    Unplayed("未游玩"),
    Played("已游玩"),
    RankAtLeast("评价 ≥"),
}

/** Rank labels by `nativeRankIndex` (rbsim `ResultRate::rank`). */
private val RANK_LABELS = listOf("C", "B", "A", "AA", "AAA", "AAA+", "S")

/**
 * Soft filter of the song grid: everything here is package/record data, no folder structure.
 * A single bound is a degenerate interval (that exact value); an empty pair is unbounded.
 * Unknown values (level, BPM, record) never satisfy a bound that is set.
 */
data class SongFilter(
    val playableOnly: Boolean = false,
    val levelMin: Int? = null,
    val levelMax: Int? = null,
    val bpmMin: Double? = null,
    val bpmMax: Double? = null,
    val generations: Set<Int> = emptySet(),
    val genres: Set<Int> = emptySet(),
    val artistQuery: String = "",
    val recordKind: RecordKind = RecordKind.Any,
    val recordRank: Int = 4,
) {
    /** How many conditions differ from the default; drives the 筛选 button badge. */
    fun activeCount(): Int =
        listOf(
            playableOnly,
            levelMin != null || levelMax != null,
            bpmMin != null || bpmMax != null,
            generations.isNotEmpty(),
            genres.isNotEmpty(),
            artistQuery.isNotBlank(),
            recordKind != RecordKind.Any,
        ).count { it }

    /** [rate] is the best achievement basis points at [diff], null when never played. */
    fun matches(song: SongEntry, diff: String, rate: Int?, rankIndex: (Int) -> Int): Boolean {
        if (playableOnly && diff !in song.charts) return false
        if (levelMin != null || levelMax != null) {
            val level = song.levelAt(diff) ?: return false
            val lo = levelMin ?: levelMax!!
            val hi = levelMax ?: levelMin!!
            if (level < minOf(lo, hi) || level > maxOf(lo, hi)) return false
        }
        if (bpmMin != null || bpmMax != null) {
            val bpm = song.bpm ?: return false
            val lo = bpmMin ?: bpmMax!!
            val hi = bpmMax ?: bpmMin!!
            if (bpm < minOf(lo, hi) || bpm > maxOf(lo, hi)) return false
        }
        if (generations.isNotEmpty() && song.version !in generations) return false
        if (genres.isNotEmpty() && song.genreId !in genres) return false
        if (artistQuery.isNotBlank() &&
            !song.artist.contains(artistQuery.trim(), ignoreCase = true)
        ) {
            return false
        }
        return when (recordKind) {
            RecordKind.Any -> true
            RecordKind.Unplayed -> rate == null
            RecordKind.Played -> rate != null
            RecordKind.RankAtLeast -> rate != null && rankIndex(rate) >= recordRank
        }
    }
}

/** Level at [diff], but only when the song actually carries a chart for that difficulty. */
private fun SongEntry.levelAt(diff: String): Int? =
    if (charts.containsKey(diff)) levels[diff] else null

/**
 * Title and artist sort ascending; level and record sort descending (matching the web viewer's
 * level sort, `library.mjs` `filtered()`), with unknown values last; BPM ascends.
 * [rates] maps package path to best-rate basis points at [diff] (absent = unplayed).
 */
private fun songComparator(
    sort: SongSortMode,
    diff: String,
    rates: Map<String, Int>,
): Comparator<SongEntry> {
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

        SongSortMode.Record ->
            Comparator<SongEntry> { a, b ->
                val rateA = rates[a.dir.absolutePath]
                val rateB = rates[b.dir.absolutePath]
                when {
                    rateA == null && rateB == null -> 0
                    rateA == null -> 1
                    rateB == null -> -1
                    else -> rateB.compareTo(rateA)
                }
            }.then(byTitle)

        SongSortMode.Bpm ->
            Comparator<SongEntry> { a, b ->
                val bpmA = a.bpm
                val bpmB = b.bpm
                when {
                    bpmA == null && bpmB == null -> 0
                    bpmA == null -> 1
                    bpmB == null -> -1
                    else -> bpmA.compareTo(bpmB)
                }
            }.then(byTitle)
    }
}

/**
 * Browse state of the song select, held by the app root so it survives select→play→select
 * navigation (the select tree is disposed on the way out). The browse difficulty is not here:
 * it is a persisted setting ([PlayerSettings.currentDifficulty]).
 */
class SelectUiState {
    /** Current classification folder; null = the library root (folder cards + root songs). */
    var folder by mutableStateOf<String?>(null)
    /** Selected package by directory path (ids repeat across folders). */
    var browsePath by mutableStateOf<String?>(null)
    var query by mutableStateOf("")
    /** Search and filtering span the whole library instead of the current folder. */
    var allLibrary by mutableStateOf(false)
    var sortMode by mutableStateOf(SongSortMode.Title)
    var filter by mutableStateOf(SongFilter())
}

/**
 * Song-select screen (A2): detail panel over a card grid. Layout proportions follow the arcade
 * structure documented in `.agents/workfile/main/analysis/web-select-layout.md` §6: card 322:152,
 * detail panel 752:270, H/WH share the third slot.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SelectScreen(
    state: SelectUiState,
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    sfx: SfxPlayer?,
    onDecide: (SongEntry, String) -> Unit,
) {
    val context = LocalContext.current
    val taxonomy = remember { Taxonomy.load(context) }
    val scope = rememberCoroutineScope()
    var library by remember { mutableStateOf<Library?>(null) }
    var showSettings by remember { mutableStateOf(false) }
    var showFilter by remember { mutableStateOf(false) }
    var moveError by remember { mutableStateOf<String?>(null) }
    var showNewMoveFolder by remember { mutableStateOf(false) }

    fun rescan() {
        scope.launch {
            library = withContext(Dispatchers.IO) {
                scanLibrary(songsDir(context), taxonomy)
            }
        }
    }

    androidx.compose.runtime.LaunchedEffect(Unit) { rescan() }

    val lib = library
    val all = lib?.allSongs.orEmpty()
    val browseSong = state.browsePath?.let { path -> all.firstOrNull { it.dir.absolutePath == path } }
    // One browse difficulty for the whole grid, persisted in settings: every card shows it.
    val activeDiff = settings.currentDifficulty
    // Folder of each package by path, for search-result badges outside their folder.
    val folderOf = remember(lib) {
        buildMap<String, String?> {
            lib?.rootSongs?.forEach { put(it.dir.absolutePath, null) }
            lib?.folders?.forEach { folder -> folder.songs.forEach { put(it.dir.absolutePath, folder.name) } }
        }
    }
    val scoped = when {
        state.allLibrary -> all
        state.folder == UNCLASSIFIED_FOLDER -> lib?.rootSongs.orEmpty()
        state.folder != null -> lib?.folders?.firstOrNull { it.name == state.folder }?.songs.orEmpty()
        else -> lib?.rootSongs.orEmpty()
    }
    val searched = if (state.query.isBlank()) {
        scoped
    } else {
        val needle = state.query.trim().lowercase()
        scoped.filter { song ->
            song.title.lowercase().contains(needle) ||
                song.artist.lowercase().contains(needle) ||
                song.versionName.lowercase().contains(needle) ||
                song.genre.lowercase().contains(needle) ||
                song.id.lowercase() == needle
        }
    }
    // Best-rate basis points per package at the browse difficulty, for the record sort and
    // filter. Rebuilt when the library or the difficulty changes; reads are in-memory prefs.
    val rates = remember(lib, activeDiff) {
        lib?.allSongs?.mapNotNull { song ->
            Records.bestRate(context, song.id, activeDiff)?.let { song.dir.absolutePath to it }
        }?.toMap().orEmpty()
    }
    val list = searched
        .filter { state.filter.matches(it, activeDiff, rates[it.dir.absolutePath]) { rate -> RbPlayer.nativeRankIndex(rate) } }
        .sortedWith(songComparator(state.sortMode, activeDiff, rates))
    // Folder cards matching a root-view search (the songs themselves come from `list`).
    val matchingFolders = if (state.folder == null && !state.allLibrary && state.query.isNotBlank()) {
        val needle = state.query.trim().lowercase()
        lib?.folders?.filter { it.name.lowercase().contains(needle) }.orEmpty()
    } else {
        emptyList()
    }

    // K194. The detail panel's coefficient/level toggle is a browse-time display mode.
    var skillRateMode by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
    // The main_base bitmap prints its own "BPM" label, so the slot carries the value only.
    // The scan already resolved each package's BPM (package field or chart head).
    val bpmText = browseSong?.bpm?.let { bpm ->
        if (bpm == bpm.toInt().toDouble()) bpm.toInt().toString()
        else String.format(java.util.Locale.ROOT, "%.1f", bpm)
    } ?: "—"

    fun cycleDifficulty() {
        val next = DIFFS[(DIFFS.indexOf(activeDiff) + 1) % DIFFS.size]
        onSettings(settings.copy(currentDifficulty = next))
    }

    fun moveBrowseTo(folder: String?) {
        val song = browseSong ?: return
        scope.launch {
            val problem = withContext(Dispatchers.IO) {
                movePackage(songsDir(context), song, folder)
            }
            if (problem == null) {
                val parent = folder?.let { File(songsDir(context), it) } ?: songsDir(context)
                state.browsePath = File(parent, song.dir.name).absolutePath
                moveError = null
                sfx?.play("confirm")
            } else {
                moveError = problem
            }
            rescan()
        }
    }

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "RecollectBeat",
                style = MaterialTheme.typography.titleLarge,
                fontFamily = GameSerif,
                fontStyle = androidx.compose.ui.text.font.FontStyle.Italic,
                color = GameTheme.GoldBright,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = { sfx?.play("open"); showSettings = true }) {
                Text("设置", color = GameTheme.Gold, fontFamily = GameSerif)
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedTextField(
                value = state.query,
                onValueChange = { state.query = it },
                modifier = Modifier.weight(1f),
                singleLine = true,
                label = { Text("搜索") },
            )
            TextButton(
                onClick = {
                    state.allLibrary = !state.allLibrary
                    sfx?.play("cycle")
                },
            ) {
                Text(
                    "全库",
                    color = if (state.allLibrary) GameTheme.GoldBright else GameTheme.InkMuted,
                    fontFamily = GameSerif,
                )
            }
            SelectMenuButton(
                label = "排序",
                value = state.sortMode.shortLabel,
                options = SongSortMode.entries.map { it to it.menuLabel },
                selected = state.sortMode,
                onSelect = {
                    state.sortMode = it
                    sfx?.play("cycle")
                },
            )
            TextButton(onClick = {
                showFilter = true
                sfx?.play("open")
            }) {
                val count = state.filter.activeCount()
                Text(
                    if (count == 0) "筛选" else "筛选 ($count)",
                    color = if (count == 0) GameTheme.Gold else GameTheme.GoldBright,
                    fontFamily = GameSerif,
                )
            }
        }
        // Browse difficulty for the whole grid: switching it here re-skins every card.
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 2.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (diff in DIFFS) {
                val selected = diff == activeDiff
                TextButton(
                    onClick = {
                        if (!selected) {
                            onSettings(settings.copy(currentDifficulty = diff))
                            sfx?.play("cycle")
                        }
                    },
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 2.dp, vertical = 8.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Text(
                        DIFF_NAMES[diff] ?: diff,
                        color = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
                        fontFamily = GameSerif,
                        style = MaterialTheme.typography.labelSmall,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
        if (state.folder != null) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(onClick = {
                    state.folder = null
                    sfx?.play("back")
                }) {
                    Text("‹ 全部", color = GameTheme.Gold, fontFamily = GameSerif)
                }
                Text(
                    "/ ${state.folder}",
                    color = GameTheme.InkMuted,
                    fontFamily = GameSerif,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        OrnamentDivider(Modifier.padding(horizontal = 16.dp, vertical = 4.dp))

        when {
            library == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            lib != null && lib.songCount == 0 -> EmptyLibrary()
            else -> {
                if (state.folder == null) {
                    val shownFolders = if (state.query.isNotBlank() && !state.allLibrary) {
                        matchingFolders
                    } else {
                        lib?.folders.orEmpty()
                    }
                    val showRootChip = lib != null && lib.rootSongs.isNotEmpty() &&
                        (state.query.isBlank() || !state.allLibrary)
                    if (shownFolders.isNotEmpty() || showRootChip) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState())
                                .padding(horizontal = 12.dp, vertical = 2.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            if (showRootChip) {
                                FolderChip(
                                    name = UNCLASSIFIED_FOLDER,
                                    count = lib.rootSongs.size,
                                    selected = false,
                                ) {
                                    state.folder = UNCLASSIFIED_FOLDER
                                    sfx?.play("open")
                                }
                            }
                            shownFolders.forEach { folder ->
                                FolderChip(name = folder.name, count = folder.songs.size, selected = false) {
                                    state.folder = folder.name
                                    sfx?.play("open")
                                }
                            }
                        }
                    }
                }
                DetailPanel(
                    song = browseSong,
                    diff = browseSong?.takeIf { activeDiff in it.charts }?.let { activeDiff },
                    bpmText = bpmText,
                    skillRateMode = skillRateMode,
                    onToggleSkillRate = { sfx?.play("cycle"); skillRateMode = !skillRateMode },
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp)
                        .aspectRatio(752f / 270f),
                    onSelect = { key ->
                        sfx?.play("cycle")
                        onSettings(settings.copy(currentDifficulty = key))
                    },
                    onCycle = {
                        sfx?.play("cycle")
                        cycleDifficulty()
                    },
                    onDecide = {
                        val song = browseSong
                        if (song != null && activeDiff in song.charts) {
                            sfx?.play("decide")
                            onDecide(song, activeDiff)
                        }
                    },
                )
                if (browseSong != null && lib != null) {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 12.dp, vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            "移动到",
                            color = GameTheme.InkMuted,
                            fontFamily = GameSerif,
                            style = MaterialTheme.typography.bodySmall,
                        )
                        FolderChip(
                            name = UNCLASSIFIED_FOLDER,
                            count = lib.rootSongs.size,
                            selected = folderOf[browseSong.dir.absolutePath] == null,
                        ) { moveBrowseTo(null) }
                        lib.folders.forEach { folder ->
                            FolderChip(
                                name = folder.name,
                                count = folder.songs.size,
                                selected = folderOf[browseSong.dir.absolutePath] == folder.name,
                            ) { moveBrowseTo(folder.name) }
                        }
                        FolderChip(name = "新建…", count = 0, selected = false) {
                            showNewMoveFolder = true
                        }
                    }
                    if (moveError != null) {
                        Text(
                            moveError!!,
                            color = GameTheme.InkMuted,
                            fontFamily = GameSerif,
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                }
                if (list.isEmpty()) {
                    Box(
                        Modifier.fillMaxWidth().padding(vertical = 24.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            "没有符合条件的曲目",
                            color = GameTheme.InkMuted,
                            fontFamily = GameSerif,
                        )
                    }
                }
                val gridState = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
                BoxWithConstraints(Modifier.fillMaxSize().padding(horizontal = 12.dp).clipToBounds()) {
                    val (columnPitch, rowPitch) = MenuMovies.cardPitch
                    // Width sets the card density exactly as before (720dp of usable width is
                    // the reference 3x248 layout); the row count adapts to the leftover height
                    // instead of being hardwired to 3. When even the minimum row count
                    // overflows, the cards squash vertically rather than crop.
                    val cardScale = maxWidth / 744f
                    val paddingY = cardScale * 8f
                    val freeH = (maxHeight - paddingY).value.coerceAtLeast(0f)
                    val scale = cardScale.value
                    val idealRowH = scale * rowPitch
                    val rowGap = scale * (rowPitch - 152f)
                    val maxRows = maxOf(1, ((freeH + rowGap) / idealRowH).toInt().coerceAtLeast(1))
                    var rows = maxRows
                    var cardHf = scale * 152f
                    while (rows > 1 && rows * cardHf + (rows - 1) * rowGap > freeH) {
                        rows -= 1
                    }
                    if (rows * cardHf + (rows - 1) * rowGap > freeH) {
                        cardHf = maxOf((freeH - (rows - 1) * rowGap) / rows, 1f)
                    }
                    val width = cardScale * 322
                    val columnGap = cardScale * (columnPitch - 322f)
                    val density = androidx.compose.ui.platform.LocalDensity.current
                    val pitchPx = with(density) { (width.roundToPx() + columnGap.roundToPx()).coerceAtLeast(1).toFloat() }
                    val fling = remember(gridState, pitchPx) { CardColumnFling(gridState, pitchPx) }
                    val cardOrigin = remember { System.nanoTime() }
                    if (MenuMovies.cardMovies.any { it }) CardMovie(-1, false, cardOrigin, Modifier.requiredSize(1.dp))
                    CardSelectionFrame(gridState, browseSong?.dir?.absolutePath, cardOrigin)
                    LazyHorizontalGrid(
                        rows = GridCells.Fixed(rows),
                        state = gridState,
                        flingBehavior = fling,
                        contentPadding = androidx.compose.foundation.layout.PaddingValues(top = cardScale * 2, bottom = cardScale * 6),
                        modifier = Modifier.fillMaxWidth().height((rows * cardHf + (rows - 1) * rowGap).dp + paddingY),
                        horizontalArrangement = Arrangement.spacedBy(columnGap),
                        verticalArrangement = Arrangement.spacedBy(cardScale * (rowPitch - 152f)),
                    ) {
                        items(list, key = { it.dir.absolutePath }) { song ->
                            val selected = state.browsePath == song.dir.absolutePath
                            SongCard(
                                song = song,
                                selected = selected,
                                dual = settings.dualPlay,
                                cardOrigin = cardOrigin,
                                browseDiff = activeDiff,
                                skillMode = skillRateMode,
                                folderName = if (state.allLibrary) folderOf[song.dir.absolutePath] else null,
                                onClick = {
                                    if (selected) {
                                        sfx?.play("cycle")
                                        cycleDifficulty()
                                    } else {
                                        sfx?.play("select")
                                        state.browsePath = song.dir.absolutePath
                                    }
                                },
                                modifier = Modifier.width(width).height(cardHf.dp),
                            )
                        }
                    }
                }
            }
        }
    }

    if (showNewMoveFolder) {
        var folderName by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { showNewMoveFolder = false },
            title = { Text("新建分类文件夹", fontFamily = GameSerif, color = GameTheme.GoldBright) },
            text = {
                OutlinedTextField(
                    value = folderName,
                    onValueChange = { folderName = it },
                    singleLine = true,
                    label = { Text("文件夹名") },
                    isError = folderName.isNotEmpty() && !isValidFolderName(folderName.trim()),
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                TextButton(
                    enabled = isValidFolderName(folderName.trim()),
                    onClick = {
                        showNewMoveFolder = false
                        moveBrowseTo(folderName.trim())
                    },
                ) {
                    Text("移动", color = GameTheme.GoldBright, fontFamily = GameSerif)
                }
            },
            dismissButton = {
                TextButton(onClick = { showNewMoveFolder = false }) {
                    Text("取消", color = GameTheme.Gold, fontFamily = GameSerif)
                }
            },
        )
    }

    if (showFilter) {
        FilterDialog(
            initial = state.filter,
            taxonomy = taxonomy,
            onConfirm = { filter ->
                state.filter = filter
                showFilter = false
                sfx?.play("close")
            },
            onDismiss = { showFilter = false },
        )
    }

    if (showSettings) {
        SettingsDialog(
            settings = settings,
            onChange = onSettings,
            onLibraryChanged = { rescan() },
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
    /** Runs on every option tap, selection or not — used for hit-sound previews. */
    onPreview: ((T) -> Unit)? = null,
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
                        onPreview?.invoke(option)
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
    onLibraryChanged: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text("关闭", color = GameTheme.Gold, fontFamily = GameSerif)
            }
        },
        title = {
            Text(
                "设置",
                fontFamily = GameSerif,
                color = GameTheme.GoldBright,
            )
        },
        containerColor = GameTheme.PanelDarkSolid,
        text = {
            // Original-style pagination (docs/ui-design.md section F): page 1 display, page 2
            // audio, page 3 calibration/debug. The arcade's page 3 is online-only content that
            // does not exist here, so the pages collapse to three.
            var page by remember { mutableStateOf(1) }
            val context = LocalContext.current
            Column(
                Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    listOf(1 to "表示", 2 to "音效", 3 to "判定", 4 to "导入").forEach { (index, label) ->
                        SettingChoice(
                            label = label,
                            selected = page == index,
                            onClick = { page = index },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }

                if (page == 1) {
                SettingsGroup("显示")

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("双人模式", Modifier.weight(1f))
                    Switch(
                        checked = settings.dualPlay,
                        onCheckedChange = { onChange(settings.copy(dualPlay = it)) },
                    )
                }
                SettingsHint("两侧判定线都由触摸判定，HI-SPEED 锁定 1x（原版规则）；分数与槽合并显示，HARD 的 HP 按谱面半侧分别扣除")

                if (!settings.dualPlay) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        SettingsLabel("游玩侧（カラーセレクト）", Modifier.weight(1f))
                        SelectMenuButton(
                            label = "",
                            value = settings.playColor.label,
                            options = PlayColor.entries.map { it to it.label },
                            selected = settings.playColor,
                            onSelect = { onChange(settings.copy(playColor = it)) },
                        )
                    }
                    SettingsHint("红侧对应谱面 side 0，蓝侧对应 side 1。选择随机时，每次加载曲目会选定一侧。")
                }

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("显示对手半场", Modifier.weight(1f))
                    Switch(
                        checked = settings.showOpponent,
                        onCheckedChange = { onChange(settings.copy(showOpponent = it)) },
                        enabled = !settings.dualPlay,
                    )
                }
                if (settings.dualPlay) {
                    SettingsHint("双人模式两侧都由触摸判定，对手半场始终显示")
                } else {
                    SettingsHint("开启时显示原版上半 CPU 的物件、判定线与 RIVAL 计分（尚未与实机录像对齐，默认关闭）；关闭后单人游玩只显示本地半场，成绩结算不受影响")
                }

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("AUTOPLAY（自动游玩）", Modifier.weight(1f))
                    Switch(
                        checked = settings.autoplay,
                        onCheckedChange = { onChange(settings.copy(autoplay = it)) },
                    )
                }
                SettingsHint("机器全 JUST 演示游玩，开局前的 READY 面板也能临时改；照常进结算但不写入成绩与 Just Collection")

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("跳过 READY 面板", Modifier.weight(1f))
                    Switch(
                        checked = settings.skipReadyPanel,
                        onCheckedChange = { onChange(settings.copy(skipReadyPanel = it)) },
                    )
                }
                SettingsHint("进曲直接开始；关掉了才能再调每曲的 HI-SPEED 与红蓝侧")

                SettingsLabel("HI-SPEED ${"%.1f".format(if (settings.dualPlay) 1.0f else settings.hiSpeed)}x")
                if (settings.dualPlay) {
                    SettingsHint("双人模式下锁定 1x")
                }
                // 0.1 granularity matches the original's ±0.1 fine tuning (user request);
                // the READY stepper keeps 0.5 as the long-press coarse step.
                Slider(
                    value = if (settings.dualPlay) 1.0f else settings.hiSpeed,
                    enabled = !settings.dualPlay,
                    onValueChange = { raw ->
                        // Round in integer tenths: /step*step float math drifts below the
                        // intended value and toInt() then truncates it a notch too low.
                        val stepped = (raw * 10).roundToInt() / 10f
                        onChange(
                            settings.copy(
                                hiSpeed = stepped.coerceIn(
                                    PlayerSettings.HI_SPEED_MIN,
                                    PlayerSettings.HI_SPEED_MAX,
                                ),
                            ),
                        )
                    },
                    valueRange = PlayerSettings.HI_SPEED_MIN..PlayerSettings.HI_SPEED_MAX,
                    steps = 29,
                )

                SettingsLabel("音符大小 ${settings.noteSizeSteps}")
                SettingsHint("MINI -3 … 0 … +1 MAX，只影响绘制")
                Slider(
                    value = settings.noteSizeSteps.toFloat(),
                    onValueChange = { raw ->
                        onChange(
                            settings.copy(
                                noteSizeSteps = raw.roundToInt().coerceIn(
                                    PlayerSettings.NOTE_SIZE_MIN,
                                    PlayerSettings.NOTE_SIZE_MAX,
                                ),
                            ),
                        )
                    },
                    valueRange =
                        PlayerSettings.NOTE_SIZE_MIN.toFloat()..PlayerSettings.NOTE_SIZE_MAX.toFloat(),
                    steps = 3,
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    SettingsHint("MINI -3")
                    SettingsHint("MAX +1")
                }

                // Judgement captions: user request — they read oversized and low on phones,
                // so both size and zone position are tunable. Position is the fraction inside
                // the caption zone from the judgement line toward the ring line; 50 centres
                // the caption with equal margins.
                SettingsLabel("判定文字大小 ${settings.judgeTextSize}%")
                Slider(
                    value = settings.judgeTextSize.toFloat(),
                    onValueChange = { raw ->
                        onChange(
                            settings.copy(
                                judgeTextSize = raw.roundToInt().coerceIn(
                                    PlayerSettings.JUDGE_TEXT_SIZE_MIN,
                                    PlayerSettings.JUDGE_TEXT_SIZE_MAX,
                                ),
                            ),
                        )
                    },
                    valueRange =
                        PlayerSettings.JUDGE_TEXT_SIZE_MIN.toFloat()..PlayerSettings.JUDGE_TEXT_SIZE_MAX.toFloat(),
                    steps = 14,
                )
                SettingsLabel("判定文字位置 ${settings.judgeTextPos}%")
                SettingsHint("0% 贴判定线，100% 贴判定环；50% 上下等距")
                Slider(
                    value = settings.judgeTextPos.toFloat(),
                    onValueChange = { raw ->
                        onChange(
                            settings.copy(
                                judgeTextPos = raw.roundToInt().coerceIn(
                                    PlayerSettings.JUDGE_TEXT_POS_MIN,
                                    PlayerSettings.JUDGE_TEXT_POS_MAX,
                                ),
                            ),
                        )
                    },
                    valueRange =
                        PlayerSettings.JUDGE_TEXT_POS_MIN.toFloat()..PlayerSettings.JUDGE_TEXT_POS_MAX.toFloat(),
                    steps = 11,
                )

                // Judgement area: one factor scales every touch rectangle (width and height
                // together); timing windows are untouched. Applies to the next song loaded;
                // a run away from 100% is marked on the result screen and in the record.
                SettingsLabel("判定区域 ${settings.judgeAreaPercent}%")
                SettingsHint("点击范围按此比例缩放（100% 为原版）；游玩场地装饰开启时，判定线上各车道与判定环上会画出判定区域（金色实线为普通音符，细虚线为长条与滑动横条）")
                Slider(
                    value = settings.judgeAreaPercent.toFloat(),
                    onValueChange = { raw ->
                        onChange(
                            settings.copy(
                                judgeAreaPercent = raw.roundToInt().coerceIn(
                                    PlayerSettings.JUDGE_AREA_MIN,
                                    PlayerSettings.JUDGE_AREA_MAX,
                                ),
                            ),
                        )
                    },
                    valueRange =
                        PlayerSettings.JUDGE_AREA_MIN.toFloat()..PlayerSettings.JUDGE_AREA_MAX.toFloat(),
                    steps = 19,
                )

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("Just Collection · 标记未达 JUST 的音符", Modifier.weight(1f))
                    Switch(
                        checked = settings.justCollection,
                        onCheckedChange = { onChange(settings.copy(justCollection = it)) },
                    )
                }

                SettingsLabel("场地背景")
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (style in 0..2) {
                        SettingChoice(
                            label = "样式 ${style + 1}",
                            selected = settings.backgroundStyle == style,
                            onClick = { onChange(settings.copy(backgroundStyle = style)) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }

                SettingsLabel("场地外框")
                for (first in listOf(0, 3)) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (style in first..first + 2) {
                            SettingChoice(
                                label = "样式 ${style + 1}",
                                selected = settings.frameStyle == style,
                                onClick = { onChange(settings.copy(frameStyle = style)) },
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }

                SettingsLabel("多押特效")
                Row(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    SettingChoice(
                        label = "标准",
                        selected = !settings.multiFxClassic,
                        onClick = { onChange(settings.copy(multiFxClassic = false)) },
                        modifier = Modifier.weight(1f),
                    )
                    SettingChoice(
                        label = "经典",
                        selected = settings.multiFxClassic,
                        onClick = { onChange(settings.copy(multiFxClassic = true)) },
                        modifier = Modifier.weight(1f),
                    )
                }

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("下半场使用第二套击打特效", Modifier.weight(1f))
                    Switch(
                        checked = settings.alternateLowerHits,
                        onCheckedChange = { onChange(settings.copy(alternateLowerHits = it)) },
                    )
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("上半场使用第二套击打特效", Modifier.weight(1f))
                    Switch(
                        checked = settings.alternateUpperHits,
                        onCheckedChange = { onChange(settings.copy(alternateUpperHits = it)) },
                    )
                }

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("车道提示光柱", Modifier.weight(1f))
                    Switch(
                        checked = settings.laneGuide,
                        onCheckedChange = { onChange(settings.copy(laneGuide = it)) },
                    )
                }
                SettingsHint("提前在判定槽位亮起光柱，预告有音符将落到该处")

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("游玩场地装饰", Modifier.weight(1f))
                    Switch(
                        checked = settings.playfieldDecor,
                        onCheckedChange = { onChange(settings.copy(playfieldDecor = it)) },
                    )
                }
                SettingsHint("程序绘制的场地装饰：车道分隔线、白色外框、入场线，以及判定区域（金色实线：普通音符，各车道在判定线上、TOP 音符在判定环上；白色细虚线：长条；青色细虚线：滑动横条；均随判定区域设置缩放）；关闭后只剩纯色场地与判定线")

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("同押连线", Modifier.weight(1f))
                    Switch(
                        checked = settings.simBeam,
                        onCheckedChange = { onChange(settings.copy(simBeam = it)) },
                    )
                }
                SettingsHint("原版没有的扩展显示：用横线连接同刻到达的物件；关闭后只保留同押环")
                if (settings.simBeam) {
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        SettingsLabel("连线颜色", Modifier.weight(1f))
                        listOf(
                            0xFFC833 to "金",
                            0xFF4D9E to "粉",
                            0x53A8FF to "蓝",
                            0xEEEEEE to "白",
                        ).forEach { (rgb, label) ->
                            SettingChoice(
                                label = label,
                                selected = settings.simBeamColor == rgb,
                                onClick = { onChange(settings.copy(simBeamColor = rgb)) },
                            )
                        }
                    }
                }
                }

                if (page == 3) {
                SettingsGroup("调试")

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("调试模式", Modifier.weight(1f))
                    Switch(
                        checked = settings.debugMode,
                        onCheckedChange = { onChange(settings.copy(debugMode = it)) },
                    )
                }
                SettingsHint("游玩屏显示精确时间轴与快照导出按钮，快照写入应用私有目录 files/debug-dumps/")
                }

                if (page == 2) {
                SettingsGroup("音效")

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("打击音", Modifier.weight(1f))
                    Switch(
                        checked = settings.hitSfxEnabled,
                        onCheckedChange = { onChange(settings.copy(hitSfxEnabled = it)) },
                    )
                }
                SettingsLabel("音量 ${settings.hitSfxVolume}")
                Slider(
                    value = settings.hitSfxVolume.toFloat(),
                    onValueChange = { raw ->
                        onChange(
                            settings.copy(
                                hitSfxVolume = raw.roundToInt().coerceIn(
                                    PlayerSettings.SFX_VOLUME_MIN,
                                    PlayerSettings.SFX_VOLUME_MAX,
                                ),
                            ),
                        )
                    },
                    valueRange =
                        PlayerSettings.SFX_VOLUME_MIN.toFloat()..PlayerSettings.SFX_VOLUME_MAX.toFloat(),
                    enabled = settings.hitSfxEnabled,
                )

                // Hit sound family picker: everything dropped under files/sfx/hit/ shows
                // by bare name (docs/assets.md); empty dir collapses to the synth default.
                val hitSounds = remember { scanHitSounds(context) }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("打击音效", Modifier.weight(1f))
                    SelectMenuButton(
                        label = "",
                        value = settings.hitSound.ifEmpty { "默认" },
                        options = listOf("" to "默认") + hitSounds.map { it to it },
                        selected = settings.hitSound,
                        onSelect = { onChange(settings.copy(hitSound = it)) },
                        // Tapping an option must sound it right away (user request), even when
                        // it is already the selected family.
                        onPreview = { HitSoundPreview.play(context, it) },
                    )
                }
                if (hitSounds.isEmpty()) {
                    SettingsHint("把音效放进应用目录 sfx/hit/ 即可在此选择（目录为家族，单文件三档同音）")
                }

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("正解音（判定音）", Modifier.weight(1f))
                    Switch(
                        checked = settings.correctSfxEnabled,
                        onCheckedChange = { onChange(settings.copy(correctSfxEnabled = it)) },
                    )
                }
                SettingsLabel("音量 ${settings.correctSfxVolume}")
                Slider(
                    value = settings.correctSfxVolume.toFloat(),
                    onValueChange = { raw ->
                        onChange(
                            settings.copy(
                                correctSfxVolume = raw.roundToInt().coerceIn(
                                    PlayerSettings.SFX_VOLUME_MIN,
                                    PlayerSettings.SFX_VOLUME_MAX,
                                ),
                            ),
                        )
                    },
                    valueRange =
                        PlayerSettings.SFX_VOLUME_MIN.toFloat()..PlayerSettings.SFX_VOLUME_MAX.toFloat(),
                    enabled = settings.correctSfxEnabled,
                )

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("UI 音效", Modifier.weight(1f))
                    Switch(
                        checked = settings.uiSounds,
                        onCheckedChange = { onChange(settings.copy(uiSounds = it)) },
                    )
                }

                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("低延迟音频", Modifier.weight(1f))
                    Switch(
                        checked = settings.lowLatencyAudio,
                        onCheckedChange = { onChange(settings.copy(lowLatencyAudio = it)) },
                    )
                }
                SettingsHint("实验：重启歌曲生效")
                }

                if (page == 3) {
                SettingsGroup("判定与校准")

                SettingsLabel("音频偏移 ${settings.audioOffsetMs} ms")
                SettingsHint("正值 = 音符更晚到达")
                Slider(
                    value = settings.audioOffsetMs.toFloat(),
                    onValueChange = { raw ->
                        val stepped = (raw / 5f).toInt() * 5
                        onChange(settings.copy(audioOffsetMs = stepped))
                    },
                    valueRange = -100f..100f,
                    steps = 39,
                )
                SettingsHint("先用默认 0；游玩中如果总感觉早/晚，再回到这里微调。")
                }

                if (page == 4) {
                SettingsGroup("导入")

                val zipMime = arrayOf("application/zip", "application/octet-stream", "*/*")
                fun errSuffix(errors: List<String>) =
                    if (errors.isEmpty()) "" else " — 错误：${errors.take(2).joinToString()}"

                val taxonomy = remember { Taxonomy.load(context) }
                var classifyKey by remember { mutableStateOf(ClassifyKey.Generation) }
                // Import destination, encoded as auto | root | folder:<name> | new.
                var targetChoice by remember { mutableStateOf("auto") }
                var newFolderName by remember { mutableStateOf("") }
                val existingFolders = androidx.compose.runtime.produceState(
                    initialValue = emptyList<String>(),
                    ImportCenter.version,
                ) {
                    value = withContext(Dispatchers.IO) {
                        scanLibrary(songsDir(context), taxonomy).folders.map { it.name }
                    }
                }.value
                val importTarget: ImportTarget = when {
                    targetChoice == "root" -> ImportTarget.Root
                    targetChoice == "new" -> ImportTarget.Folder(newFolderName.trim())
                    targetChoice.startsWith("folder:") ->
                        ImportTarget.Folder(targetChoice.removePrefix("folder:"))
                    else -> ImportTarget.Auto(classifyKey)
                }
                val newFolderInvalid = targetChoice == "new" && !isValidFolderName(newFolderName.trim())

                fun classifyLabel(key: ClassifyKey): String = when (key) {
                    ClassifyKey.Generation -> "作品世代"
                    ClassifyKey.Genre -> "乐曲种类"
                    ClassifyKey.Artist -> "曲师"
                    ClassifyKey.None -> "不分类"
                }

                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    SettingsLabel("自动分类依据", Modifier.weight(1f))
                    SelectMenuButton(
                        label = "依据",
                        value = classifyLabel(classifyKey),
                        options = ClassifyKey.entries.map { it to classifyLabel(it) },
                        selected = classifyKey,
                        onSelect = { classifyKey = it },
                    )
                }
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    SettingsLabel("导入到", Modifier.weight(1f))
                    val options = buildList<Pair<String, String>> {
                        add("auto" to "按依据自动分类")
                        add("root" to UNCLASSIFIED_FOLDER)
                        existingFolders.forEach { add("folder:$it" to it) }
                        add("new" to "新建文件夹…")
                    }
                    SelectMenuButton(
                        label = "目标",
                        value = options.firstOrNull { it.first == targetChoice }?.second ?: "按依据自动分类",
                        options = options,
                        selected = targetChoice,
                        onSelect = { targetChoice = it },
                    )
                }
                if (targetChoice == "new") {
                    OutlinedTextField(
                        value = newFolderName,
                        onValueChange = { newFolderName = it },
                        singleLine = true,
                        label = { Text("新文件夹名") },
                        isError = newFolderInvalid,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    if (newFolderInvalid) {
                        SettingsHint("文件夹名不能为空、不能含 / \\，也不能叫「$UNCLASSIFIED_FOLDER」")
                    }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    SettingsLabel("整理曲库", Modifier.weight(1f))
                    if (ImportCenter.running["organize"] == true) {
                        CircularProgressIndicator(
                            Modifier.height(18.dp).width(18.dp),
                            strokeWidth = 2.dp,
                        )
                    } else {
                        TextButton(
                            enabled = !newFolderInvalid,
                            onClick = {
                                ImportCenter.start(
                                    "organize",
                                    work = {
                                        val r = organizeLibrary(songsDir(context), classifyKey, taxonomy)
                                        "按${classifyLabel(classifyKey)}整理：移动 ${r.moved} 首，保留 ${r.stayed} 首" +
                                            errSuffix(r.errors)
                                    },
                                    onDone = { onLibraryChanged() },
                                )
                            },
                        ) {
                            Text("整理", color = GameTheme.Gold, fontFamily = GameSerif)
                        }
                    }
                }
                SettingsHint(ImportCenter.results["organize"] ?: "把根目录的曲包按上面的依据移进对应文件夹；已分类的不动")

                // Inventory recounts whenever an import finishes anywhere in this session.
                val inventory = androidx.compose.runtime.produceState(
                    initialValue = "统计中…",
                    ImportCenter.version,
                ) {
                    value = withContext(Dispatchers.IO) {
                        val songCount = scanLibrary(songsDir(context), Taxonomy.load(context)).songCount
                        val skinCount = skinDir(context).walk().count { it.isFile }
                        val hitRoot = File(sfxDir(context), "hit")
                        val hitCount = hitRoot.listFiles()?.size ?: 0
                        "曲库 $songCount 首 · 皮肤文件 $skinCount · 打击音效家族 $hitCount"
                    }
                }
                Text(
                    inventory.value,
                    style = MaterialTheme.typography.bodySmall,
                    color = GameTheme.InkMuted,
                )

                val treeImporter = rememberLauncherForActivityResult(
                    ActivityResultContracts.OpenDocumentTree(),
                ) { uri ->
                    if (uri != null) {
                        ImportCenter.start(
                            "songsDir",
                            work = {
                                val r = importTree(context, uri, songsDir(context), importTarget, taxonomy)
                                "${r.songs} 首 / ${r.files} 个文件" + errSuffix(r.errors)
                            },
                            onDone = { onLibraryChanged() },
                        )
                    }
                }
                val zipSongImporter = rememberLauncherForActivityResult(
                    ActivityResultContracts.OpenDocument(),
                ) { uri ->
                    if (uri != null) {
                        ImportCenter.start(
                            "songsZip",
                            work = {
                                val r = importZip(context, uri, songsDir(context), importTarget, taxonomy)
                                "${r.songs} 首 / ${r.files} 个文件" + errSuffix(r.errors)
                            },
                            onDone = { onLibraryChanged() },
                        )
                    }
                }
                val skinZipImporter = rememberLauncherForActivityResult(
                    ActivityResultContracts.OpenDocument(),
                ) { uri ->
                    if (uri != null) {
                        ImportCenter.start(
                            "skin",
                            work = {
                                val r = importSkinZip(context, uri, skinDir(context))
                                // Atlases live in native memory; reload so the skin applies
                                // without a restart, then drop the cached chrome bitmaps.
                                val log = installSkin(context)
                                UiBitmaps.clear()
                                "${r.files} 个文件，$log" + errSuffix(r.errors)
                            },
                        )
                    }
                }
                val sfxZipImporter = rememberLauncherForActivityResult(
                    ActivityResultContracts.OpenDocument(),
                ) { uri ->
                    if (uri != null) {
                        ImportCenter.start(
                            "sfx",
                            work = {
                                val r = importSfxZip(context, uri, sfxDir(context))
                                "${r.files} 个文件" + errSuffix(r.errors)
                            },
                        )
                    }
                }

                @Composable
                fun importRow(key: String, title: String, action: () -> Unit) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        SettingsLabel(title, Modifier.weight(1f))
                        if (ImportCenter.running[key] == true) {
                            CircularProgressIndicator(
                                Modifier.height(18.dp).width(18.dp),
                                strokeWidth = 2.dp,
                            )
                        } else {
                            TextButton(onClick = action) {
                                Text("选择文件", color = GameTheme.Gold, fontFamily = GameSerif)
                            }
                        }
                    }
                    SettingsHint(ImportCenter.results[key] ?: "尚未导入")
                }

                importRow("songsDir", "曲包（目录）") { if (!newFolderInvalid) treeImporter.launch(null) }
                importRow("songsZip", "曲包（压缩包）") { if (!newFolderInvalid) zipSongImporter.launch(zipMime) }
                importRow("skin", "皮肤压缩包") { skinZipImporter.launch(zipMime) }
                importRow("sfx", "音效压缩包") { sfxZipImporter.launch(zipMime) }
                SettingsHint("曲包是含 song.json 的歌曲目录或其集合；导入会覆盖同名文件，重复导入即更新。")
                }
            }
        },
    )
}

@Composable
private fun SettingsGroup(title: String) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        OrnamentDivider()
        Text(
            title,
            style = MaterialTheme.typography.titleSmall,
            fontFamily = GameSerif,
            color = GameTheme.GoldBright,
        )
    }
}

@Composable
private fun SettingsLabel(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier = modifier,
        style = MaterialTheme.typography.bodyMedium,
        color = GameTheme.InkLight,
        fontFamily = GameSerif,
    )
}

@Composable
private fun SettingsHint(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = GameTheme.InkMuted,
    )
}

@Composable
private fun SettingChoice(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier
            .clip(RoundedCornerShape(8.dp))
            .background(if (selected) GameTheme.GoldDim.copy(alpha = 0.45f) else GameTheme.PanelDark)
            .border(
                1.dp,
                if (selected) GameTheme.GoldBright else GameTheme.LineGold,
                RoundedCornerShape(8.dp),
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 9.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            style = MaterialTheme.typography.bodyMedium,
            color = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
            fontFamily = GameSerif,
        )
    }
}

/**
 * Soft-filter editor: everything is package/record data, independent of folders. Bounds are
 * typed as text; one bound alone means that exact value (a degenerate interval).
 */
@Composable
private fun FilterDialog(
    initial: SongFilter,
    taxonomy: Taxonomy,
    onConfirm: (SongFilter) -> Unit,
    onDismiss: () -> Unit,
) {
    var playableOnly by remember { mutableStateOf(initial.playableOnly) }
    var levelMin by remember { mutableStateOf(initial.levelMin?.toString() ?: "") }
    var levelMax by remember { mutableStateOf(initial.levelMax?.toString() ?: "") }
    var bpmMin by remember { mutableStateOf(initial.bpmMin?.toString() ?: "") }
    var bpmMax by remember { mutableStateOf(initial.bpmMax?.toString() ?: "") }
    var generations by remember { mutableStateOf(initial.generations) }
    var genres by remember { mutableStateOf(initial.genres) }
    var artistQuery by remember { mutableStateOf(initial.artistQuery) }
    var recordKind by remember { mutableStateOf(initial.recordKind) }
    var recordRank by remember { mutableIntStateOf(initial.recordRank) }

    fun confirm() {
        fun intOf(text: String): Int? = text.trim().toIntOrNull()
        fun doubleOf(text: String): Double? = text.trim().toDoubleOrNull()?.takeIf { it.isFinite() }
        onConfirm(
            SongFilter(
                playableOnly = playableOnly,
                levelMin = intOf(levelMin),
                levelMax = intOf(levelMax),
                bpmMin = doubleOf(bpmMin),
                bpmMax = doubleOf(bpmMax),
                generations = generations,
                genres = genres,
                artistQuery = artistQuery,
                recordKind = recordKind,
                recordRank = recordRank,
            ),
        )
    }

    @Composable
    fun chipRow(labels: List<Pair<String, Boolean>>, onToggle: (Int) -> Unit) {
        labels.chunked(3).forEach { row ->
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                row.forEachIndexed { offset, (label, selected) ->
                    SettingChoice(
                        label = label,
                        selected = selected,
                        onClick = { onToggle(labels.indexOf(row[offset]) ) },
                        modifier = Modifier.weight(1f),
                    )
                }
                repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("筛选", fontFamily = GameSerif, color = GameTheme.GoldBright) },
        text = {
            Column(
                Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    SettingsLabel("仅当前难度可玩", Modifier.weight(1f))
                    Switch(checked = playableOnly, onCheckedChange = { playableOnly = it })
                }
                SettingsLabel("谱面等级（当前难度）")
                SettingsHint("填一个数即该等级；都空为不限")
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = levelMin,
                        onValueChange = { levelMin = it },
                        label = { Text("下限") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.weight(1f),
                    )
                    OutlinedTextField(
                        value = levelMax,
                        onValueChange = { levelMax = it },
                        label = { Text("上限") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.weight(1f),
                    )
                }
                SettingsLabel("BPM")
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = bpmMin,
                        onValueChange = { bpmMin = it },
                        label = { Text("下限") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                        modifier = Modifier.weight(1f),
                    )
                    OutlinedTextField(
                        value = bpmMax,
                        onValueChange = { bpmMax = it },
                        label = { Text("上限") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                        modifier = Modifier.weight(1f),
                    )
                }
                SettingsLabel("我的成绩")
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    RecordKind.entries.forEach { kind ->
                        SettingChoice(
                            label = kind.label,
                            selected = recordKind == kind,
                            onClick = { recordKind = kind },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                if (recordKind == RecordKind.RankAtLeast) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        RANK_LABELS.forEachIndexed { index, label ->
                            SettingChoice(
                                label = label,
                                selected = recordRank == index,
                                onClick = { recordRank = index },
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
                SettingsLabel("作品世代")
                chipRow(
                    labels = (1..6).map { version ->
                        (taxonomy.generationName(version) ?: "世代 $version") to (version in generations)
                    },
                ) { index ->
                    val version = index + 1
                    generations = if (version in generations) generations - version else generations + version
                }
                SettingsLabel("乐曲种类")
                chipRow(
                    labels = taxonomy.genres.mapIndexed { id, name -> name to (id in genres) },
                ) { index -> genres = if (index in genres) genres - index else genres + index }
                SettingsLabel("曲师包含")
                OutlinedTextField(
                    value = artistQuery,
                    onValueChange = { artistQuery = it },
                    singleLine = true,
                    placeholder = { Text("不填为不限") },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = ::confirm) {
                Text("确定", color = GameTheme.GoldBright, fontFamily = GameSerif)
            }
        },
        dismissButton = {
            Row {
                TextButton(onClick = {
                    playableOnly = false
                    levelMin = ""
                    levelMax = ""
                    bpmMin = ""
                    bpmMax = ""
                    generations = emptySet()
                    genres = emptySet()
                    artistQuery = ""
                    recordKind = RecordKind.Any
                }) {
                    Text("清除", color = GameTheme.InkMuted, fontFamily = GameSerif)
                }
                TextButton(onClick = onDismiss) {
                    Text("取消", color = GameTheme.Gold, fontFamily = GameSerif)
                }
            }
        },
    )
}

/** One classification folder on the root view: name plus its package count. */
@Composable
private fun FolderChip(name: String, count: Int, selected: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .border(1.dp, GameTheme.Gold, RoundedCornerShape(8.dp))
            .background(GameTheme.PanelDarkSolid, RoundedCornerShape(8.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            "$name · $count 首",
            color = if (selected) GameTheme.GoldBright else GameTheme.Gold,
            fontFamily = GameSerif,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
        )
    }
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
            fontFamily = GameSerif,
            color = GameTheme.GoldBright,
        )
        OrnamentDivider(Modifier.padding(horizontal = 60.dp))
        Text(
            "打开 设置 → 导入 导入曲包：可选一个含 song.json 的目录，或一个 zip 压缩包。",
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
    bpmText: String,
    skillRateMode: Boolean = false,
    onToggleSkillRate: () -> Unit = {},
    modifier: Modifier = Modifier,
    onSelect: (String) -> Unit,
    onCycle: () -> Unit,
    onDecide: () -> Unit,
) {
    val base = uiBitmap("main_base")
    val decideBase = uiBitmap("main_decide_bt_base")
    BoxWithConstraints(modifier.clipToBounds()) {
        val w = maxWidth
        val h = maxHeight
        // Text is sized from the box, not from a fixed sp: the card keeps the bitmap aspect, so
        // a fixed size overflows the dashed frames on high-density phones (and looked tiny on
        // the 3K tablet). 9.8% of the card height is the frame height's comfortable fill.
        val titleSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.062f).toSp() }
        val artistSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.056f).toSp() }
        val bpmSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.048f).toSp() }
        if (base != null) {
            Image(
                bitmap = base,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.FillBounds,
            )
        }
        // Cover parchment measured on the original main_base (752x270): x 0.020-0.352,
        // y 0.044-0.963. The difficulty-colored jacket plate (main_mj_base, 218x218) centers
        // inside it (approximation: exact arcade inset unmeasured); the jacket leaves the
        // plate's dark rim visible, ~1.8% of the plate per side.
        val plateKey = when (diff) {
            "b" -> "main_mj_base_b"
            "m" -> "main_mj_base_m"
            "w" -> "main_mj_base_wh"
            else -> "main_mj_base_h" // h and the unmapped s both fall back to the red plate
        }
        Box(
            Modifier
                .offset(x = w * 0.0413f, y = h * 0.0996f)
                .width(w * 0.2899f)
                .height(h * 0.8074f),
            contentAlignment = Alignment.Center,
        ) {
            uiBitmap(plateKey)?.let {
                Image(
                    bitmap = it,
                    contentDescription = null,
                    modifier = Modifier.fillMaxSize(),
                    contentScale = ContentScale.FillBounds,
                )
            }
            val cover = remember(song?.coverFile) { song?.coverFile?.let(::decodeCover) }
            val jacketModifier = Modifier
                .fillMaxWidth(0.963f)
                .fillMaxHeight(0.963f)
            when {
                cover != null -> Image(
                    bitmap = cover,
                    contentDescription = null,
                    modifier = jacketModifier,
                    contentScale = ContentScale.Crop,
                )
                else -> uiBitmap("mj_none")?.let {
                    Image(
                        bitmap = it,
                        contentDescription = null,
                        modifier = jacketModifier,
                        contentScale = ContentScale.Fit,
                    )
                }
            }
        }
        // Slots measured on the original main_base (752x270): frame column x 0.352-0.658;
        // BPM y 0.093-0.170, MUSIC y 0.241-0.348, ARTIST y 0.419-0.526, DIFFICULTY y 0.596-0.904.
        // Both skins share this geometry (docs/assets.md).
        Box(
            Modifier
                .offset(x = w * 0.352f, y = h * 0.093f)
                .width(w * 0.292f)
                .height(h * 0.077f),
            contentAlignment = Alignment.CenterStart,
        ) {
            Text(
                bpmText,
                style = frameText(bpmSize),
                color = GameTheme.ArcadeInk,
                maxLines = 1,
                overflow = TextOverflow.Clip,
                // The bitmap prints "BPM |" at the frame's left; the value starts after it.
                modifier = Modifier.padding(start = 52.dp),
            )
        }
        Box(
            Modifier
                .offset(x = w * 0.352f, y = h * 0.241f)
                .width(w * 0.292f)
                .height(h * 0.107f),
            contentAlignment = Alignment.CenterStart,
        ) {
            Text(
                song?.title ?: "",
                style = frameText(titleSize),
                color = GameTheme.ArcadeInk,
                maxLines = 1,
                overflow = TextOverflow.Clip,
                modifier = Modifier
                    .padding(start = 6.dp)
                    .basicMarquee(),
            )
        }
        Box(
            Modifier
                .offset(x = w * 0.352f, y = h * 0.419f)
                .width(w * 0.292f)
                .height(h * 0.107f),
            contentAlignment = Alignment.CenterStart,
        ) {
            Text(
                song?.artist ?: "",
                style = frameText(artistSize),
                color = GameTheme.ArcadeInk,
                maxLines = 1,
                overflow = TextOverflow.Clip,
                modifier = Modifier
                    .padding(start = 6.dp)
                    .basicMarquee(),
            )
        }
        Box(Modifier.offset(x = w * 0.352f, y = h * 0.596f)
            .width(w * 0.296f).height(h * 0.36f)
            .clickable(enabled = song != null, onClick = onCycle))
        DifficultySlots(song, diff, w / 752, skillRateMode, onToggleSkillRate, onSelect)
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
                "游玩这首",
                style = MaterialTheme.typography.titleSmall,
                fontFamily = GameSerif,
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

/** 0x100c3070 indexes the level glyphs from zero. */
@Composable
internal fun levelGlyph(diff: String, level: Int?, archive: String = "music"): ImageBitmap? =
    level?.takeIf { it in 1..16 }?.let {
        uiBitmap("main_difas_${difficultyFamily(diff)}_${"%02d".format(java.util.Locale.ROOT, it - 1)}", archive)
    }

/** K194, 0x101212c0/0x1010e130. Coefficient digits bind `main_skillas_<a|b>_<family>_<digit>`
 * on the panel and `match_skillas_*` on the cards; the exported archives only carry the
 * placeholder glyphs, so a missing match texture falls back to the main one either way.
 * `a` is the wide single-digit sprite of main_difas, `b` the narrow pair digit. */
@Composable
internal fun skillGlyph(diff: String, wide: Char, digit: Int, archive: String = "music"): ImageBitmap? =
    digit.takeIf { it in 0..9 }?.let {
        val suffix = "${wide}_${difficultyFamily(diff)}_${"%02d".format(java.util.Locale.ROOT, it)}"
        uiBitmap("match_skillas_$suffix", "matching") ?: uiBitmap("main_skillas_$suffix", archive)
    }

/** Line style for text inside the bitmap frames: CJK fonts carry ascent/descent padding far
 * taller than the glyphs, so a frame-height box centers the padded line and the visible ink
 * slides to the bottom edge. Removing font padding and pinning the line height makes
 * CenterStart true vertical centering with equal margins above and below. */
private val frameLineStyle = androidx.compose.ui.text.style.LineHeightStyle(
    alignment = androidx.compose.ui.text.style.LineHeightStyle.Alignment.Center,
    trim = androidx.compose.ui.text.style.LineHeightStyle.Trim.Both,
)

private fun frameText(size: androidx.compose.ui.unit.TextUnit, weight: androidx.compose.ui.text.font.FontWeight? = null) =
    androidx.compose.ui.text.TextStyle(
        fontFamily = GameSerif,
        fontSize = size,
        lineHeight = size,
        fontWeight = weight,
        lineHeightStyle = frameLineStyle,
        platformStyle = androidx.compose.ui.text.PlatformTextStyle(includeFontPadding = false),
    )

/** Song card 322:152 with arcade slot percentages (analysis §6): cover/text/orb positions. */
@Composable
private fun SongCard(
    song: SongEntry,
    selected: Boolean,
    dual: Boolean,
    cardOrigin: Long,
    browseDiff: String?,
    skillMode: Boolean = false,
    /** Folder the song lives in, shown as a badge when the grid spans folders. */
    folderName: String? = null,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val family = difficultyFamily(browseDiff ?: song.preferredDiff() ?: "b")
    val orbDiff = browseDiff ?: song.preferredDiff() ?: "b"
    val context = LocalContext.current
    val rank = remember(song.id, orbDiff) {
        Records.bestRate(context, song.id, orbDiff)?.let(RbPlayer::nativeRankIndex)
    }
    // K194 / FUN_1010e130: unlike the panel orbs the card digits do not roll — the toggle
    // instantly rebinds level glyphs to coefficient glyphs. A song without a valid
    // coefficient hides the digits exactly like a negative counter target.
    val coefficient = if (skillMode) song.skillCoefficients[orbDiff]?.coerceIn(1, 99) else null
    val singleDigit = when {
        skillMode -> if (coefficient != null && coefficient < 10) skillGlyph(orbDiff, 'a', coefficient) else null
        else -> levelGlyph(orbDiff, song.levels[orbDiff])
    }
    val tensDigit = if (skillMode && coefficient != null && coefficient >= 10) {
        skillGlyph(orbDiff, 'b', coefficient / 10 % 10)
    } else null
    val unitsDigit = if (skillMode && coefficient != null && coefficient >= 10) {
        skillGlyph(orbDiff, 'b', coefficient % 10)
    } else null
    var touches by remember { androidx.compose.runtime.mutableIntStateOf(0) }
    // No chart at the browse difficulty: the card dims and carries no digits.
    val playable = orbDiff in song.charts
    BoxWithConstraints(
        modifier
            .alpha(if (playable) 1f else 0.45f)
            .clickable(interactionSource = null, indication = null) {
                touches++
                onClick()
            }
            .cardTouch(touches),
    ) {
        val w = maxWidth
        val h = maxHeight
        // Text is sized from the box, not from a fixed sp: the card keeps the bitmap aspect, so
        // a fixed size overflows the dashed frames on high-density phones (and looked tiny on
        // the 3K tablet). 9.8% of the card height is the frame height's comfortable fill.
        val titleSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.118f).toSp() }
        val artistSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.104f).toSp() }
        val bpmSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.048f).toSp() }
        CardBase(song, orbDiff, family, dual, cardOrigin, w, h)
        if (folderName != null) {
            Text(
                folderName,
                color = GameTheme.GoldBright,
                fontFamily = GameSerif,
                style = MaterialTheme.typography.labelSmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(end = w * 0.03f, top = h * 0.04f)
                    .width(w * 0.4f),
            )
        }
        // Jacket inside the bitmap's red frame (measured x 5.1-43.5%, y 10.2-91.4%), inset
        // by the frame stroke so the art does not cover the border.
        Box(
            Modifier
                .offset(x = w * 0.062f, y = h * 0.12f)
                .width(w * 0.362f)
                .aspectRatio(1f),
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
        // Text inside the bitmap's dashed boxes, measured on card_base (644x304):
        // title x 45.5-92.1% y 15.5-27.0%, artist x same y 39.1-50.7%. The text centres
        // vertically in its box; before this it was drawn at arbitrary offsets and never sat
        // inside the frames. Serif face throughout — the arcade typesets everything in it.
        // Geometry contract: the self-drawn SVGs were aligned to the original textures
        // pixel-for-pixel (docs/assets.md), so these fractions fit either skin.
        Box(
            Modifier
                .offset(x = w * 0.444f, y = h * 0.158f)
                .width(w * 0.457f)
                .height(h * 0.125f),
            contentAlignment = Alignment.CenterStart,
        ) {
            Text(
                song.title,
                style = frameText(titleSize, androidx.compose.ui.text.font.FontWeight.Bold),
                maxLines = 1,
                overflow = TextOverflow.Clip,
                modifier = Modifier
                    .padding(horizontal = 6.dp)
                    .basicMarquee(),
            )
        }
        Box(
            Modifier
                .offset(x = w * 0.444f, y = h * 0.362f)
                .width(w * 0.457f)
                .height(h * 0.125f),
            contentAlignment = Alignment.CenterStart,
        ) {
            Text(
                song.artist,
                style = frameText(artistSize),
                maxLines = 1,
                overflow = TextOverflow.Clip,
                modifier = Modifier
                    .padding(horizontal = 6.dp)
                    .basicMarquee(),
            )
        }
        if (rank != null) {
            // K152: the 322x152 card is centred at (170,90) in music/card.
            // The rank and base keep their template origins after load_bitmap.
            val backing = uiBitmap("match_card_rank_base", "matching")
            val grade = uiBitmap("match_card_rank_0$rank", "matching")
            if (backing != null) {
                Image(backing, null, Modifier
                    .offset(w * (143f / 322f), h * (78f / 152f))
                    .width(w * (backing.width / 322f)).height(h * (backing.height / 152f)),
                    contentScale = ContentScale.FillBounds)
            }
            val label = listOf("C", "B", "A", "AA", "AAA", "AAA+", "S")[rank]
            val slot = Modifier.offset(w * (179f / 322f), h * (81f / 152f))
            if (grade != null) {
                Image(grade, label, slot.width(w * (grade.width / 322f)).height(h * (grade.height / 152f)),
                    contentScale = ContentScale.FillBounds)
            } else {
                Box(slot.width(w * (38f / 322f)).height(h * (20f / 152f)),
                    contentAlignment = Alignment.Center) {
                    Text(label, style = frameText(titleSize, androidx.compose.ui.text.font.FontWeight.Bold),
                        maxLines = 1)
                }
            }
        }
        // Orb: right 9.3%, bottom 15%, width 13%, square; level digits inside.
        // Orb inside the bitmap's dashed square, measured at x 75.6-93.2%, y 59.2-90.8% —
        // inset a touch so the orb graphic does not overlap the dashes.
        Box(
            Modifier
                .offset(x = w * 0.748f, y = h * 0.59f)
                .width(w * 0.15f)
                .aspectRatio(1f),
            contentAlignment = Alignment.Center,
        ) {
            DifficultyOrb(
                diff = orbDiff,
                active = selected,
                modifier = Modifier.fillMaxSize(),
                dimWhenInactive = false,
            )
            // music/card keeps the 36x32 main_difas quad centred in the 52px orb base; the
            // two-digit coefficient pair shifts 9px left and 8px right of centre (K194).
            if (singleDigit != null) {
                Image(
                    bitmap = singleDigit,
                    contentDescription = null,
                    modifier = Modifier.fillMaxHeight(32f / 52f).aspectRatio(36f / 32f),
                    contentScale = ContentScale.Fit,
                    colorFilter = digitTint(orbDiff),
                )
            }
            if (tensDigit != null && unitsDigit != null) {
                // Digit quads are 20x32 like the panel pair; inside the orb the tens glyph
                // centre sits 9/52 of the orb width left of centre, the units 8/52 right.
                BoxWithConstraints(Modifier.fillMaxSize()) {
                    val orbW = maxWidth
                    Image(
                        bitmap = tensDigit,
                        contentDescription = null,
                        modifier = Modifier
                            .align(Alignment.Center)
                            .offset(x = -orbW * (9f / 52f))
                            .fillMaxHeight(32f / 52f)
                            .aspectRatio(20f / 32f),
                        contentScale = ContentScale.Fit,
                    )
                    Image(
                        bitmap = unitsDigit,
                        contentDescription = null,
                        modifier = Modifier
                            .align(Alignment.Center)
                            .offset(x = orbW * (8f / 52f))
                            .fillMaxHeight(32f / 52f)
                            .aspectRatio(20f / 32f),
                        contentScale = ContentScale.Fit,
                    )
                }
            }
        }

    }
}
