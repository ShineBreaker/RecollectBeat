package io.recollectbeat.player

import android.content.Context
import android.graphics.BitmapFactory
import androidx.annotation.StringRes
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyHorizontalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.FilterList
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.CompletableFuture
import kotlin.math.roundToInt

/** Candidate bitmap names in lookup order; duplicate fallback names are dropped. */
internal fun uiBitmapCandidates(name: String, fallbacks: List<String>): List<String> =
    (listOf(name) + fallbacks).distinct()

/** Device-local skin files for one bitmap name, in archive-texture then skin-ui order. */
internal fun uiBitmapSkinFiles(skinRoot: File, name: String, archive: String?): List<File> =
    listOfNotNull(
        archive?.let { File(skinRoot, "anim/textures/$it/$name.png") },
        File(skinRoot, "ui/$name.png"),
        File(skinRoot, "ui/$name.jpg"),
        File(skinRoot, "ui/$name.jpeg"),
        File(skinRoot, "ui/$name.webp"),
    )

/**
 * Loads the first available bitmap in priority order: for each candidate name, archive texture
 * file, skin ui file, then the bundled asset; a failed decode falls through to the next tier.
 */
internal fun <T> firstUiBitmap(
    candidates: List<String>,
    skinRoot: File,
    archive: String?,
    decodeFile: (File) -> T?,
    loadBundled: (String) -> T?,
): T? = candidates.firstNotNullOfOrNull { candidate ->
    uiBitmapSkinFiles(skinRoot, candidate, archive).firstNotNullOfOrNull { file ->
        if (!file.isFile) null else decodeFile(file)
    } ?: loadBundled(candidate)
}

/** Cache shared chrome across the visible cards, including imported bitmap bindings. */
internal fun invalidateSkinBitmaps() = UiBitmaps.clear()

private object UiBitmaps {
    private val cache = HashMap<String, ImageBitmap?>()
    var revision by mutableStateOf(0)
        private set

    /** Drops every cached chrome bitmap so a freshly imported skin is picked up. */
    fun clear() {
        synchronized(cache) { cache.clear() }
        revision++
    }

    /** Chrome lookup: archive texture, then skin ui, then bundled asset, per candidate name
     * (localized variant before the base asset). A missing or undecodable file falls through. */
    fun load(
        context: Context,
        name: String,
        archive: String?,
        fallbacks: List<String> = emptyList(),
    ): ImageBitmap? {
        val locale = context.resources.configuration.locales[0].toLanguageTag()
        val candidates = uiBitmapCandidates(name, fallbacks).flatMap { base ->
            if (base.endsWith("_en") || base.endsWith("_ja")) listOf(base) else localizedAssetCandidates(base, locale)
        }.distinct()
        val key = "${SkinStudio.revision}/${archive.orEmpty()}/${candidates.joinToString("/")}"
        synchronized(cache) {
            if (cache.containsKey(key)) return cache[key]
        }
        val root = SkinStudio.atlasDir(context)
        val textures = archive?.let { SkinStudio.textures(context, it, if (it == "gmparts") "fx.judgement_caption" else "ui.chrome") }
        val decoded = candidates.firstNotNullOfOrNull { candidate ->
            val files = listOfNotNull(textures?.let { File(it, "$candidate.png") }) + uiBitmapSkinFiles(root, candidate, null)
            files.firstNotNullOfOrNull decode@{ file ->
                if (!file.isFile) return@decode null
                runCatching {
                    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                    BitmapFactory.decodeFile(file.path, bounds)
                    val opts = BitmapFactory.Options().apply { inSampleSize = 1 }
                    while (maxOf(bounds.outHeight, bounds.outWidth) / opts.inSampleSize > 2048) opts.inSampleSize *= 2
                    BitmapFactory.decodeFile(file.path, opts)?.asImageBitmap()
                }.getOrNull()
            } ?: loadBundled(context, candidate)
        }
        decoded?.let { nameSkinBitmap(it, name) }
        synchronized(cache) { cache[key] = decoded }
        return decoded
    }

    private fun loadBundled(context: Context, name: String): ImageBitmap? =
        runCatching {
            context.assets.open("ui/$name.png").use { BitmapFactory.decodeStream(it) }
                ?.asImageBitmap()
        }.getOrNull()
}

@Composable
internal fun uiBitmap(
    name: String,
    archive: String? = null,
    fallbacks: List<String> = emptyList(),
): ImageBitmap? {
    val context = LocalContext.current
    return remember(context, name, archive, fallbacks, UiBitmaps.revision) {
        UiBitmaps.load(context, name, archive, fallbacks)
    }
}

private fun sortLabel(context: Context, mode: SongSortMode): String =
    mode.labelRes?.let { context.getString(it) } ?: "BPM"

/**
 * Owns one audition MediaPlayer at a time. It never releases a player while prepareAsync is
 * still in flight: NDK MediaCodec teardown can race a pending prepare on some devices. A
 * superseded selection waits for that prepare to finish before reusing the player, and
 * disposal defers release until then. `stopAndRelease` completes its returned future only
 * after the native player is released so play-screen SoundPool decoding cannot overlap it.
 */
private class PreviewPlayback(private val handler: android.os.Handler) {
    private data class Request(val path: String, val startMs: Int)

    private var player: android.media.MediaPlayer? = null
    private var preparing = false
    private var pending: Request? = null
    private var releaseWhenPrepared = false
    private val releaseWaiters = mutableListOf<CompletableFuture<Unit>>()

    private val stopRunnable = Runnable {
        val current = player ?: return@Runnable
        runCatching { if (current.isPlaying) current.pause() }
    }

    fun play(path: String?, startSeconds: Double) {
        handler.removeCallbacks(stopRunnable)
        val startMs = (startSeconds * 1000).toInt()
        pending = path?.let { Request(it, startMs) }
        releaseWhenPrepared = false
        val current = player
        when {
            current == null -> pending?.let(::begin)
            preparing -> Unit
            else -> {
                runCatching { current.reset() }
                pending?.let { begin(it) }
            }
        }
    }

    private fun begin(request: Request) {
        pending = request
        val current = player ?: runCatching { android.media.MediaPlayer() }.getOrNull() ?: return
        player = current
        preparing = true
        current.setOnPreparedListener { prepared ->
            if (player !== prepared) return@setOnPreparedListener
            preparing = false
            if (releaseWhenPrepared) {
                releaseWhenPrepared = false
                pending = null
                releaseNow()
                return@setOnPreparedListener
            }
            val next = pending
            pending = null
            if (next == null || next != request) {
                runCatching { prepared.reset() }
                next?.let(::begin)
                return@setOnPreparedListener
            }
            runCatching {
                if (request.startMs > 0) prepared.seekTo(request.startMs)
                prepared.start()
                handler.removeCallbacks(stopRunnable)
                handler.postDelayed(stopRunnable, 10_000)
            }
        }
        current.setOnErrorListener { failed, _, _ ->
            if (player === failed) {
                preparing = false
                releaseWhenPrepared = false
                pending = null
                releaseNow()
            }
            true
        }
        val started = runCatching {
            current.setDataSource(request.path)
            current.prepareAsync()
        }
        if (started.isFailure && player === current) {
            preparing = false
            releaseNow()
        }
    }

    fun stopAndRelease(): CompletableFuture<Unit> {
        handler.removeCallbacks(stopRunnable)
        pending = null
        val released = CompletableFuture<Unit>()
        if (preparing) {
            releaseWhenPrepared = true
            releaseWaiters += released
            return released
        }
        releaseWaiters += released
        releaseNow()
        return released
    }

    private fun releaseNow() {
        val current = player
        player = null
        if (current != null) {
            current.setOnPreparedListener(null)
            current.setOnErrorListener(null)
            runCatching { current.release() }
        }
        releaseWaiters.forEach { it.complete(Unit) }
        releaseWaiters.clear()
    }
}

/** Look up only the supplied poses. A skin can override any subset of a bundled flipbook. */
@Composable
internal fun uiFrameOverrides(archive: String, names: List<String>): List<ImageBitmap?> {
    val context = LocalContext.current
    return remember(context, archive, names, UiBitmaps.revision) {
        val skin = SkinStudio.atlasDir(context)
        val files = buildSet {
            SkinStudio.textures(context, archive, "ui.chrome").list()?.let { addAll(it) }
            File(skin, "ui").list()?.let { addAll(it) }
        }
        names.map { name -> if ("$name.png" in files) UiBitmaps.load(context, name, archive) else null }
    }
}

private object CoverThumbnails : android.util.LruCache<Pair<File, Long>, ImageBitmap>(12 * 1024 * 1024) {
    override fun sizeOf(key: Pair<File, Long>, value: ImageBitmap) = value.width * value.height * 4
}

@Composable
private fun songThumbnail(song: SongEntry?): ImageBitmap? {
    val file = song?.coverFile ?: return null
    val key = file to song.coverRevision
    var image by remember(key) { mutableStateOf(CoverThumbnails.get(key)) }
    LaunchedEffect(key) {
        if (image == null) {
            image = withContext(Dispatchers.IO) {
                CoverThumbnails.get(key) ?: decodeCover(file)?.also { CoverThumbnails.put(key, it) }
            }
        }
    }
    return image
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

/**
 * Glossy blue rounded jacket plate for SPECIAL (`s`), matching the bundled
 * `main_mj_base_*` 218x218 bevel style (gradient + dark rim + white inner highlight).
 */
@Composable
internal fun SpecialJacketPlate(modifier: Modifier = Modifier) {
    Canvas(modifier) {
        val unitPx = size.minDimension / 218f
        drawRoundRect(
            brush = Brush.linearGradient(
                colors = listOf(Color(0xFF9CD6FF), difficultyColor("s"), Color(0xFF1D5FA8)),
                start = Offset.Zero,
                end = Offset(size.width * 0.3f, size.height),
            ),
            cornerRadius = CornerRadius(8f * unitPx),
        )
        drawRoundRect(
            color = Color(0xFF123F73),
            cornerRadius = CornerRadius(8f * unitPx),
            style = Stroke(width = 1.2f * unitPx),
        )
        val inset = 3f * unitPx
        drawRoundRect(
            color = Color.White.copy(alpha = 0.45f),
            topLeft = Offset(inset, inset),
            size = Size(size.width - inset * 2f, size.height - inset * 2f),
            cornerRadius = CornerRadius(6.5f * unitPx),
            style = Stroke(width = 0.9f * unitPx),
        )
    }
}

data class BrowsePick(val song: SongEntry, val diff: String)

/** Sort orders for the song grid; [SongSortMode.Level] uses the active browse difficulty. */
enum class SongSortMode(@get:StringRes val labelRes: Int?) {
    Title(R.string.select_sort_title),
    Artist(R.string.select_sort_artist),
    Level(R.string.select_sort_level),
    Record(R.string.select_sort_record),
    Bpm(null),
}

internal fun selectHistoryDifficulty(available: List<String>, preferred: String?, current: String): String =
    current.takeIf { it in available }
        ?: preferred?.takeIf { it in available }
        ?: available.firstOrNull().orEmpty()

/** Record condition of the filter panel; [rank] applies only to [RankAtLeast]. */
enum class RecordKind(@get:StringRes val labelRes: Int) {
    Any(R.string.select_filter_record_any),
    Unplayed(R.string.select_filter_record_unplayed),
    Played(R.string.select_filter_record_played),
    RankAtLeast(R.string.select_filter_record_rank_at_least),
}

/**
 * Soft filter of the song grid: everything here is package/record data, no folder structure.
 * A single bound is a degenerate interval (that exact value); an empty pair is unbounded.
 * Unknown values (level, BPM, record) never satisfy a bound that is set.
 */
data class SongFilter(
    val levelMin: Int? = null,
    val levelMax: Int? = null,
    val bpmMin: Double? = null,
    val bpmMax: Double? = null,
    val tags: Set<String> = emptySet(),
    val artistQuery: String = "",
    val recordKind: RecordKind = RecordKind.Any,
    val recordRank: Int = 4,
) {
    /** How many conditions differ from the default; drives the 筛选 button badge. */
    fun activeCount(): Int =
        listOf(
            levelMin != null || levelMax != null,
            bpmMin != null || bpmMax != null,
            tags.isNotEmpty(),
            artistQuery.isNotBlank(),
            recordKind != RecordKind.Any,
        ).count { it }

    /** [rate] is the best achievement basis points at [diff], null when never played. */
    fun matches(song: SongEntry, diff: String, rate: Int?, rankIndex: (Int) -> Int): Boolean {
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
        if (tags.isNotEmpty() && song.tags.none { it in tags }) return false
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

/** Geometry of the horizontal song grid mapped to the quick scrollbar. */
internal data class ScrollbarGeometry(
    val totalColumns: Int,
    val visibleColumns: Int,
    val firstColumn: Int,
) {
    val maxFirstColumn: Int get() = (totalColumns - visibleColumns).coerceAtLeast(0)
}

internal fun scrollbarGeometry(
    itemCount: Int,
    rows: Int,
    firstVisibleItemIndex: Int,
    visibleItemCount: Int,
): ScrollbarGeometry {
    val rowCount = rows.coerceAtLeast(1)
    val total = ((itemCount.coerceAtLeast(0) + rowCount - 1) / rowCount).coerceAtLeast(1)
    val visible = ((visibleItemCount.coerceAtLeast(0) + rowCount - 1) / rowCount).coerceIn(1, total)
    val maxFirst = (total - visible).coerceAtLeast(0)
    val first = (firstVisibleItemIndex.coerceAtLeast(0) / rowCount).coerceIn(0, maxFirst)
    return ScrollbarGeometry(total, visible, first)
}

/** Item index to hand to LazyGridState.scrollToItem for a pointer fraction across the track. */
internal fun scrollbarTargetIndex(
    geometry: ScrollbarGeometry,
    fraction: Float,
    rows: Int,
    itemCount: Int,
): Int {
    if (itemCount <= 0) return 0
    val first = if (geometry.maxFirstColumn == 0) {
        0
    } else {
        (fraction.coerceIn(0f, 1f) * geometry.maxFirstColumn).roundToInt()
    }
    return (first * rows.coerceAtLeast(1)).coerceAtMost(itemCount - 1)
}

/** Geometry for the height-driven landscape song-card grid; all values are dp numbers. */
internal data class LandscapeCardGridMetrics(
    val rows: Int,
    val cardWidth: Float,
    val cardHeight: Float,
    val rowGap: Float,
    val columnGap: Float,
    val topPadding: Float,
    val bottomPadding: Float,
) {
    val contentPaddingY: Float get() = topPadding + bottomPadding
    val gridContentHeight: Float
        get() = rows * cardHeight + (rows - 1) * rowGap + contentPaddingY
}

/**
 * Height-first metrics for the landscape song grid. Row count follows [availHeight] (1 row below
 * 150dp, 2 rows on landscape phones, 3-4 rows on tablets); card size is then derived from the
 * remaining height so cards never balloon from screen width down to a single row. Every card keeps
 * the exact 322:152 ratio and spacing stays proportional to the arcade card pitch.
 */
internal fun computeLandscapeCardGridMetrics(
    availWidth: Float,
    availHeight: Float,
    scrollbarReserve: Float = 24f,
    columnPitch: Float = 328f,
    rowPitch: Float = 154f,
): LandscapeCardGridMetrics {
    val safeW = if (availWidth.isFinite()) availWidth.coerceAtLeast(1f) else 1f
    val safeH = if (availHeight.isFinite()) availHeight.coerceAtLeast(1f) else 1f
    val reserve = if (scrollbarReserve.isFinite()) scrollbarReserve.coerceAtLeast(0f) else 0f
    val rows = when {
        safeH < 150f -> 1
        safeH < 320f -> 2
        safeH < 490f -> 3
        else -> 4
    }
    val gapRatioY = ((rowPitch.takeIf { it.isFinite() } ?: 154f) - 152f).coerceAtLeast(0f) / 152f
    val gapRatioX = ((columnPitch.takeIf { it.isFinite() } ?: 328f) - 322f).coerceAtLeast(0f) / 322f
    val aspect = 322f / 152f
    val usableH = (safeH - reserve).coerceAtLeast(1f)
    // Total height of `rows` cards plus pitch-proportional gaps and the 2/6 cardScale top/bottom
    // content padding equals cardHeight * heightDenominator.
    val heightDenominator = rows + (rows - 1) * gapRatioY + (8f / 152f)
    val cardHeightFromHeight = usableH / heightDenominator
    val maxCardWidth = minOf(322f, safeW / (2.05f * (1f + gapRatioX)))
    val cardHeight = cardHeightFromHeight.coerceAtMost(maxCardWidth / aspect).coerceAtLeast(1f)
    val cardWidth = cardHeight * aspect
    val scale = cardHeight / 152f
    return LandscapeCardGridMetrics(
        rows = rows,
        cardWidth = cardWidth,
        cardHeight = cardHeight,
        rowGap = cardHeight * gapRatioY,
        columnGap = cardWidth * gapRatioX,
        topPadding = scale * 2f,
        bottomPadding = scale * 6f,
    )
}
/** A sleek recessed capsule thumb along the bottom of the grid: press or drag to jump columns. */
@Composable
private fun QuickScrollbar(
    gridState: LazyGridState,
    rows: Int,
    itemCount: Int,
    modifier: Modifier = Modifier,
) {
    val scope = rememberCoroutineScope()
    val scrollbarDescription = stringResource(R.string.select_quick_scrollbar)
    var dragging by remember { mutableStateOf(false) }
    Canvas(
        modifier
            .height(24.dp)
            .pointerInput(gridState, rows, itemCount) {
                fun seek(x: Float) {
                    if (itemCount <= 0) return
                    val width = size.width
                    if (width <= 0) return
                    val visible = gridState.layoutInfo.visibleItemsInfo.size
                    val geometry = scrollbarGeometry(itemCount, rows, gridState.firstVisibleItemIndex, visible)
                    val target = scrollbarTargetIndex(geometry, x / width, rows, itemCount)
                    scope.launch { gridState.scrollToItem(target) }
                }
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    dragging = true
                    seek(down.position.x)
                    down.consume()
                    try {
                        horizontalDrag(down.id) { change ->
                            seek(change.position.x)
                            change.consume()
                        }
                    } finally {
                        dragging = false
                    }
                }
            }
            .semantics { contentDescription = scrollbarDescription }
            .fadingEdges(horizontal = 18.dp)
    ) {
        if (itemCount <= 0) return@Canvas
        val visible = gridState.layoutInfo.visibleItemsInfo.size
        val geometry = scrollbarGeometry(itemCount, rows, gridState.firstVisibleItemIndex, visible)
        val width = size.width
        val trackHeight = 6.dp.toPx()
        val thumbHeight = if (dragging) 12.dp.toPx() else 9.dp.toPx()
        val centerY = size.height / 2
        drawRoundRect(
            color = Color(0x8C080C18),
            topLeft = Offset(0f, centerY - trackHeight / 2),
            size = Size(width, trackHeight),
            cornerRadius = CornerRadius(trackHeight / 2),
        )
        val thumbWidth = maxOf(36.dp.toPx(), width * geometry.visibleColumns / geometry.totalColumns)
            .coerceAtMost(width)
        val fraction = if (geometry.maxFirstColumn == 0) 0f else geometry.firstColumn.toFloat() / geometry.maxFirstColumn
        val left = (width - thumbWidth) * fraction
        drawRoundRect(
            brush = Brush.horizontalGradient(
                if (dragging) {
                    listOf(GameTheme.GoldBright, GameTheme.Gold98, GameTheme.GoldBright)
                } else {
                    listOf(GameTheme.GoldDim, GameTheme.GoldBright, GameTheme.Gold)
                },
                startX = left,
                endX = left + thumbWidth,
            ),
            topLeft = Offset(left, centerY - thumbHeight / 2),
            size = Size(thumbWidth, thumbHeight),
            cornerRadius = CornerRadius(thumbHeight / 2),
        )
    }
}

/**
 * Browse state of the song select, held by the app root so it survives select→play→select
 * navigation (the select tree is disposed on the way out). The browse difficulty is not here:
 * it is a persisted setting ([PlayerSettings.currentDifficulty]).
 */
class SelectUiState internal constructor(internal val index: LibraryIndex = songIndex) {
    internal val library: Library? get() = index.library
    internal val gridState by lazy { LazyGridState() }

    private data class Query(
        val folder: String?, val all: Boolean, val search: String, val sort: SongSortMode,
        val filter: SongFilter, val diff: String, val records: Int?,
    )

    private var lastLibrary: Library? = null
    private var lastQuery: Query? = null
    private var result = emptyList<SongEntry>()
    private var visiblePaths = emptySet<String>()
    internal fun isVisible(path: String?) = path != null && path in visiblePaths

    /** Keep one result across disposal. Only record-dependent queries need a full rates map. */
    internal fun songs(lib: Library?, diff: String, records: Int, bestRate: (String) -> Int?): List<SongEntry> {
        if (lib == null) return emptyList()
        val needsRates = sortMode == SongSortMode.Record || filter.recordKind != RecordKind.Any
        val key = Query(folder, allLibrary, query.trim().lowercase(), sortMode, filter, diff, records.takeIf { needsRates })
        if (lib === lastLibrary && key == lastQuery) return result
        val scoped = when {
            key.all -> lib.allSongs
            key.folder == null || key.folder == UNCLASSIFIED_FOLDER -> lib.rootSongs
            else -> lib.folders.firstOrNull { it.name == key.folder }?.songs.orEmpty()
        }
        val rates = mutableMapOf<String, Int>()
        val needle = key.search
        result = scoped.asSequence().filter { diff in it.charts }.filter { song ->
            needle.isEmpty() || song.title.lowercase().contains(needle) || song.artist.lowercase().contains(needle) ||
                song.tags.any { it.lowercase().contains(needle) } || song.id.lowercase() == needle
        }.filter { song ->
            val rate = if (needsRates) bestRate(song.id) else null
            if (rate != null) rates[song.dir.absolutePath] = rate
            key.filter.matches(song, diff, rate) { RbPlayer.nativeRankIndex(it) }
        }.sortedWith(songComparator(key.sort, diff, rates)).toList()
        visiblePaths = result.mapTo(HashSet()) { it.dir.absolutePath }
        lastLibrary = lib
        lastQuery = key
        return result
    }

    /** Current classification folder; null = the library root (folder cards + root songs). */
    var folder by mutableStateOf<String?>(null)
    /** Selected package by directory path (ids repeat across folders). */
    var browsePath by mutableStateOf<String?>(null)
    var query by mutableStateOf("")
    /** Whether the grid spans the whole library (the default) instead of the current folder. */
    var allLibrary by mutableStateOf(true)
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
    onStartPlay: (SongEntry, String, CompletableFuture<Unit>) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var showSettings by remember { mutableStateOf(false) }
    var settingsInitialTab by remember { mutableStateOf(CustomizeTab.Display) }
    var showFilter by remember { mutableStateOf(false) }
    var libraryError by remember { mutableStateOf<UiText?>(null) }
    // Long-press card menu: the song the menu is for, plus the dialogs it opens.
    var menuSong by remember { mutableStateOf<SongEntry?>(null) }
    var newFolderTarget by remember { mutableStateOf<SongEntry?>(null) }
    var analysisTarget by remember { mutableStateOf<Pair<SongEntry, String>?>(null) }
    var readySettingsTarget by remember { mutableStateOf<Pair<SongEntry, String>?>(null) }
    var readySettingsTab by remember { mutableStateOf(ReadyTab.Basics) }
    var scoresSong by remember { mutableStateOf<SongEntry?>(null) }
    var scoresDifficulty by remember { mutableStateOf<String?>(null) }
    var selectedScore by remember { mutableStateOf<Triple<SongEntry, String, SavedRun>?>(null) }
    var selectedScoreHistory by remember { mutableStateOf<RunHistory?>(null) }
    var replayTarget by remember { mutableStateOf<Triple<SongEntry, String, String>?>(null) }
    var confirmClearSong by remember { mutableStateOf<SongEntry?>(null) }
    var confirmDeleteSong by remember { mutableStateOf<SongEntry?>(null) }
    var recordsVersion by remember { mutableIntStateOf(Records.revision) }
    val lib = state.library
    val all = lib?.allSongs.orEmpty()
    val browseSong = state.browsePath?.let { lib?.byPath?.get(it) }

    // Audition playback: selecting a song plays its recorded preview point (the arcade
    // cut offset) for up to ten seconds, or the head of the audio when no offset is
    // recorded. Each selection owns a fresh MediaPlayer so a late prepareAsync callback
    // can only touch the instance it belongs to.
    val previewHandler = androidx.compose.runtime.remember {
        android.os.Handler(android.os.Looper.getMainLooper())
    }
    val previewPlayback = androidx.compose.runtime.remember {
        PreviewPlayback(previewHandler)
    }
    androidx.compose.runtime.DisposableEffect(previewPlayback) {
        onDispose {
            previewPlayback.stopAndRelease()
        }
    }
    androidx.compose.runtime.LaunchedEffect(browseSong?.dir?.absolutePath) {
        val song = browseSong
        previewPlayback.play(song?.audioFile?.absolutePath, song?.previewStart ?: 0.0)
    }
    // One browse difficulty for the whole grid, persisted in settings: every card shows it.
    val activeDiff = settings.currentDifficulty
    val folderOf = lib?.folderOf.orEmpty()
    val list = state.songs(lib, activeDiff, recordsVersion) { Records.bestRate(context, it, activeDiff) }
    // Reconcile on a new result, not while a move's new path still awaits validation.
    LaunchedEffect(list) {
        if (list.isNotEmpty() && !state.isVisible(state.browsePath)) {
            state.browsePath = list.first().dir.absolutePath
        }
    }
    val effectiveBrowseSong = browseSong ?: list.firstOrNull()
    // Folder cards matching a root-view search (the songs themselves come from `list`).
    val matchingFolders = if (state.folder == null && !state.allLibrary && state.query.isNotBlank()) {
        val needle = state.query.trim().lowercase()
        lib?.folders?.filter { it.name.lowercase().contains(needle) }.orEmpty()
    } else {
        emptyList()
    }

    //The detail panel's coefficient/level toggle is a browse-time display mode.
    var skillRateMode by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
    // The main_base bitmap prints its own "BPM" label, so the slot carries the value only.
    // The scan already resolved each package's BPM (package field or chart head).
    val bpmText = effectiveBrowseSong?.bpm?.let { bpm ->
        if (bpm == bpm.toInt().toDouble()) bpm.toInt().toString()
        else String.format(java.util.Locale.ROOT, "%.1f", bpm)
    } ?: "—"

    fun cycleDifficulty() {
        val next = DIFFS[(DIFFS.indexOf(activeDiff) + 1) % DIFFS.size]
        onSettings(settings.copy(currentDifficulty = next))
    }

    fun moveSongTo(song: SongEntry, folder: String?) {
        scope.launch {
            val problem = withContext(Dispatchers.IO) {
                movePackage(songsDir(context), song, folder).also { state.index.invalidate() }
            }
            if (problem == null) {
                val parent = folder?.let { File(songsDir(context), it) } ?: songsDir(context)
                val newPath = File(parent, song.dir.name).absolutePath
                if (state.browsePath == song.dir.absolutePath) state.browsePath = newPath
                libraryError = null
                sfx?.play("confirm")
            } else {
                libraryError = problem
            }
        }
    }

    val bgArt = uiBitmap("bg_select")

    // Atmospheric Nocturne-over-Alpine-Sky backdrop so parchment cards & gold chrome pop.
    Box(Modifier.fillMaxSize().background(GameTheme.NocturneDeep)) {
        if (bgArt != null) {
            Image(
                bitmap = bgArt,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Crop,
                alpha = 0.55f,
            )
        }
        Box(
            Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        listOf(
                            Color(0xB80B0F1E),
                            Color(0x660E1428),
                            Color(0xC20B0F1E),
                        ),
                    ),
                ),
        )

        StudioLayoutHost("select", Modifier.fillMaxSize()) {
        // Symmetric top and bottom safe margins for full-screen / edge-to-edge displays.
        val safeV = symmetricVerticalSafePadding()
        if (isLandscapeScreen()) {
            LandscapeSelectConsole(
                state = state,
                settings = settings,
                onSettings = onSettings,
                sfx = sfx,
                lib = lib,
                list = list,
                folderOf = folderOf,
                matchingFolders = matchingFolders,
                browseSong = effectiveBrowseSong,
                activeDiff = activeDiff,
                bpmText = bpmText,
                skillRateMode = skillRateMode,
                onToggleSkillRate = { sfx?.play("cycle"); skillRateMode = !skillRateMode },
                onCycle = ::cycleDifficulty,
                onDecide = {
                    val song = effectiveBrowseSong
                    if (song != null && activeDiff in song.charts) {
                        if (settings.skipReadyPanel) {
                            sfx?.play("decide")
                            onStartPlay(song, activeDiff, previewPlayback.stopAndRelease())
                        } else {
                            sfx?.play("open")
                            readySettingsTab = ReadyTab.Basics
                            readySettingsTarget = song to activeDiff
                        }
                    }
                },
                onPlaySettings = {
                    val song = effectiveBrowseSong
                    if (song != null && activeDiff in song.charts) {
                        sfx?.play("open")
                        readySettingsTab = ReadyTab.Basics
                        readySettingsTarget = song to activeDiff
                    }
                },
                onOpenCustomize = { tab ->
                    sfx?.play("open")
                    settingsInitialTab = tab
                    showSettings = true
                },
                onOpenFilter = {
                    showFilter = true
                    sfx?.play("open")
                },
                onOpenDetails = { song ->
                    sfx?.play("open")
                    menuSong = song
                },
                libraryError = libraryError,
                recordsVersion = recordsVersion,
            )
        } else {
        Column(Modifier.fillMaxSize().padding(top = safeV, bottom = safeV)) {
            // Arcade top header bar
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                StudioNode("select", "brand_header") {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            "RecollectBeat",
                            style = MaterialTheme.typography.titleLarge.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                                fontStyle = FontStyle.Italic,
                                shadow = Shadow(Color(0xCC0B0F1E), Offset(0f, 2f), 6f),
                            ),
                            color = GameTheme.GoldBright,
                            maxLines = 1,
                        )
                        if (lib != null && lib.songCount > 0) {
                            GameValuePill(
                                text = stringResource(R.string.select_song_count, list.size),
                                accent = GameTheme.InkMuted,
                            )
                        }
                    }
                }
                Spacer(Modifier.weight(1f))
                StudioNode("select", "settings_button") {
                    GameGlassButton(
                        label = stringResource(R.string.select_open_settings),
                        tone = GlassTone.Amethyst,
                        icon = Icons.Rounded.Tune,
                        height = 36.dp,
                        corner = 18.dp,
                        onClick = {
                            sfx?.play("open")
                            settingsInitialTab = CustomizeTab.Display
                            showSettings = true
                        },
                    )
                }
            }

            // Unified 40dp borderless command bar: Search | All Songs | Sort | Filter
            StudioNode("select", "command_bar") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GameSearchField(
                        value = state.query,
                        onValueChange = { state.query = it },
                        placeholder = stringResource(R.string.select_search_label),
                        modifier = Modifier.weight(1f),
                    )
                    val allShape = RoundedCornerShape(10.dp)
                    Box(
                        modifier = Modifier
                            .height(36.dp)
                            .clip(allShape)
                            .background(
                                if (state.allLibrary) GameTheme.Gold.copy(alpha = 0.24f) else Color(0x8C090D1A),
                                allShape,
                            )
                            .clickable {
                                state.allLibrary = !state.allLibrary
                                sfx?.play("cycle")
                            }
                            .padding(horizontal = 10.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            stringResource(R.string.select_all_library),
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontFamily = GameSerif,
                                fontWeight = if (state.allLibrary) FontWeight.Bold else FontWeight.Normal,
                            ),
                            color = if (state.allLibrary) GameTheme.GoldBright else GameTheme.InkMuted,
                            maxLines = 1,
                        )
                    }
                    SelectMenuButton(
                        value = sortLabel(context, state.sortMode),
                        options = SongSortMode.entries.map { it to sortLabel(context, it) },
                        selected = state.sortMode,
                        onSelect = {
                            state.sortMode = it
                            sfx?.play("cycle")
                        },
                    )
                    val filterCount = state.filter.activeCount()
                    val filterShape = RoundedCornerShape(10.dp)
                    Row(
                        modifier = Modifier
                            .height(36.dp)
                            .clip(filterShape)
                            .background(
                                if (filterCount > 0) GameTheme.AmethystCore.copy(alpha = 0.72f) else Color(0x8C090D1A),
                                filterShape,
                            )
                            .clickable {
                                showFilter = true
                                sfx?.play("open")
                            }
                            .padding(horizontal = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.FilterList,
                            contentDescription = null,
                            tint = if (filterCount > 0) GameTheme.GoldBright else GameTheme.Gold,
                            modifier = Modifier.size(16.dp),
                        )
                        Text(
                            if (filterCount == 0) {
                                stringResource(R.string.select_filter_label)
                            } else {
                                stringResource(R.string.select_filter_label_count, filterCount)
                            },
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontFamily = GameSerif,
                                fontWeight = if (filterCount > 0) FontWeight.Bold else FontWeight.Normal,
                            ),
                            color = if (filterCount > 0) GameTheme.Gold98 else GameTheme.GoldBright,
                            maxLines = 1,
                        )
                    }
                }
            }

            // Single unified borderless difficulty tonal rail
            StudioNode("select", "difficulty_rail") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 4.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color(0x88090D1A))
                        .padding(3.dp),
                    horizontalArrangement = Arrangement.spacedBy(3.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    for (diff in DIFFS) {
                        val selected = diff == activeDiff
                        val dv = difficultyVisual(diff)
                        val tabShape = RoundedCornerShape(9.dp)
                        Column(
                            modifier = Modifier
                                .weight(1f)
                                .height(32.dp)
                                .clip(tabShape)
                                .background(
                                    if (selected) dv.core.copy(alpha = 0.42f) else Color.Transparent,
                                    tabShape,
                                )
                                .clickable {
                                    if (!selected) {
                                        onSettings(settings.copy(currentDifficulty = diff))
                                        sfx?.play("cycle")
                                    }
                                },
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Spacer(Modifier.height(2.dp))
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
                                modifier = Modifier.padding(horizontal = 3.dp),
                            ) {
                                Box(
                                    Modifier
                                        .size(6.dp)
                                        .background(if (selected) dv.light else dv.core.copy(alpha = 0.72f), CircleShape),
                                )
                                Text(
                                    DIFF_NAMES[diff] ?: diff,
                                    color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                                    style = MaterialTheme.typography.labelSmall.copy(
                                        fontFamily = GameSerif,
                                        fontSize = 10.sp,
                                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                                    ),
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Box(
                                Modifier
                                    .fillMaxWidth(if (selected) 0.65f else 0f)
                                    .height(2.dp)
                                    .background(dv.light, RoundedCornerShape(1.dp)),
                            )
                        }
                    }
                }
            }

            if (state.folder != null && !state.allLibrary) {
                StudioNode("select", "folder_breadcrumb") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 12.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Row(
                            modifier = Modifier
                                .clip(RoundedCornerShape(10.dp))
                                .background(Color(0x99141C34))
                                .clickable {
                                    state.folder = null
                                    sfx?.play("back")
                                }
                                .padding(horizontal = 10.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Icon(
                                Icons.AutoMirrored.Rounded.ArrowBack,
                                contentDescription = null,
                                tint = GameTheme.GoldBright,
                                modifier = Modifier.size(14.dp),
                            )
                            Text(
                                stringResource(R.string.select_back_all),
                                color = GameTheme.GoldBright,
                                fontFamily = GameSerif,
                                style = MaterialTheme.typography.labelMedium,
                            )
                        }
                        val folderName = state.folder.orEmpty()
                        val folderLabel = if (folderName == UNCLASSIFIED_FOLDER) {
                            stringResource(R.string.folder_unclassified)
                        } else {
                            folderName
                        }
                        Text(
                            stringResource(R.string.select_folder_path, folderLabel),
                            color = GameTheme.InkLight,
                            fontFamily = GameSerif,
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            Spacer(Modifier.height(4.dp))

            when {
                lib == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = GameTheme.GoldBright)
                }
                lib.songCount == 0 -> EmptyLibrary(
                    onOpenImport = {
                        sfx?.play("open")
                        settingsInitialTab = CustomizeTab.Library
                        showSettings = true
                    },
                )
                else -> {
                if (state.folder == null && !state.allLibrary) {
                    val shownFolders = if (state.query.isNotBlank()) {
                        matchingFolders
                    } else {
                        lib.folders
                    }
                    val showRootChip = lib.rootSongs.isNotEmpty()
                    if (shownFolders.isNotEmpty() || showRootChip) {
                        StudioNode("select", "folder_breadcrumb") {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .fadingHorizontalScroll()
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
                }
                StudioNode("select", "detail_panel", Modifier.fillMaxWidth().padding(horizontal = 12.dp).aspectRatio(752f / 270f)) {
                    DetailPanel(
                        song = effectiveBrowseSong,
                        diff = effectiveBrowseSong?.takeIf { activeDiff in it.charts }?.let { activeDiff },
                        bpmText = bpmText,
                        settings = settings,
                        skillRateMode = skillRateMode,
                        onToggleSkillRate = { sfx?.play("cycle"); skillRateMode = !skillRateMode },
                        modifier = Modifier.fillMaxSize(),
                        onSelect = { key ->
                            sfx?.play("cycle")
                            onSettings(settings.copy(currentDifficulty = key))
                        },
                        onCycle = {
                            sfx?.play("cycle")
                            cycleDifficulty()
                        },
                        onDecide = {
                            val song = effectiveBrowseSong
                            if (song != null && activeDiff in song.charts) {
                                if (settings.skipReadyPanel) {
                                    sfx?.play("decide")
                                    onStartPlay(
                                        song,
                                        activeDiff,
                                        previewPlayback.stopAndRelease(),
                                    )
                                } else {
                                    sfx?.play("open")
                                    readySettingsTab = ReadyTab.Basics
                                    readySettingsTarget = song to activeDiff
                                }
                            }
                        },
                        onPlaySettings = {
                            val song = effectiveBrowseSong
                            if (song != null && activeDiff in song.charts) {
                                sfx?.play("open")
                                readySettingsTab = ReadyTab.Basics
                                readySettingsTarget = song to activeDiff
                            }
                        },
                        onDetails = {
                            effectiveBrowseSong?.let { song ->
                                sfx?.play("open")
                                menuSong = song
                            }
                        },
                    )
                }
                libraryError?.let { error ->
                    Text(
                        error.resolve(context),
                        color = GameTheme.InkMuted,
                        fontFamily = GameSerif,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 16.dp),
                    )
                }
                if (list.isEmpty()) {
                    Box(
                        Modifier.fillMaxWidth().padding(vertical = 24.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            stringResource(R.string.select_no_matching_songs),
                            color = GameTheme.InkMuted,
                            fontFamily = GameSerif,
                        )
                    }
                }
                val gridState = state.gridState
                StudioNode("select", "song_grid", Modifier.fillMaxWidth().weight(1f).padding(horizontal = 12.dp)) {
                    BoxWithConstraints(Modifier.fillMaxSize().clipToBounds()) {
                        val (columnPitch, rowPitch) = MenuMovies.cardPitch
                        // The stock page is width-driven. In an edited box keep the card pitch
                        // independent of its width, so dragging an edge reveals or removes columns.
                        val compact = studioWidgetProps("song_grid")?.optBoolean("compact") == true
                        val cardScale = when {
                            !studioMoved("song_grid") -> maxWidth / 744f
                            compact -> minOf(maxWidth, 108.dp) / 322f
                            else -> minOf(maxWidth, 148.dp) / 322f
                        }
                        val paddingY = cardScale * 8f
                        val scrollbarReserve = 24.dp
                        val freeH = (maxHeight - paddingY - scrollbarReserve).value.coerceAtLeast(0f)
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
                            modifier = Modifier
                                .fillMaxWidth()
                                .height((rows * cardHf + (rows - 1) * rowGap).dp + paddingY)
                                .fadingEdges(gridState, horizontal = 28.dp),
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
                                    recordsVersion = recordsVersion,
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
                                    onLongPress = {
                                        sfx?.play("open")
                                        menuSong = song
                                    },
                                    modifier = Modifier.width(width).height(cardHf.dp),
                                )
                            }
                        }
                        StudioNode("select", "quick_scrollbar", Modifier.align(Alignment.BottomCenter).fillMaxWidth()) {
                            QuickScrollbar(
                                gridState = gridState,
                                rows = rows,
                                itemCount = list.size,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
            }
        }
        }
        }
        }

        // Full-screen Customize Studio overlay (in-tree for ProvideLocalized + SAF registry owner)
        AnimatedVisibility(
            visible = showSettings,
            enter = fadeIn() + slideInVertically { it / 18 },
            exit = fadeOut() + slideOutVertically { it / 18 },
        ) {
            CustomizeScreen(
                settings = settings,
                onChange = onSettings,
                onLibraryChanged = { state.index.invalidate() },
                sfx = sfx,
                initialTab = settingsInitialTab,
                onDismiss = {
                    sfx?.play("close")
                    showSettings = false
                },
                onClearBitmaps = {
                    UiBitmaps.clear()
                    PlayfieldSkinCache.clear()
                },
            )
        }
    }

    readySettingsTarget?.let { (song, diff) ->
        val songInfo = SongInfo(
            title = song.title,
            artist = song.artist,
            difficulty = diff,
            level = song.levels[diff],
            notes = 0,
            durationS = 0.0,
            bpm = song.bpm?.let { bpm ->
                if (bpm == bpm.toInt().toDouble()) bpm.toInt().toString()
                else String.format(java.util.Locale.ROOT, "%.1f", bpm)
            }.orEmpty(),
        )
        BackHandler { readySettingsTarget = null }
        Box(
            Modifier
                .fillMaxSize()
                .background(Color(0xA6080B16))
                .clickable(
                    interactionSource = remember { androidx.compose.foundation.interaction.MutableInteractionSource() },
                    indication = null,
                    onClick = {},
                )
                .then(
                    if (isLandscapeScreen()) {
                        val safe = screenSafePadding()
                        Modifier.padding(
                            start = safe.start + 4.dp,
                            end = safe.end + 4.dp,
                            top = safe.top + 4.dp,
                            bottom = safe.bottom + 4.dp,
                        )
                    } else {
                        Modifier.padding(horizontal = 16.dp, vertical = symmetricVerticalSafePadding() + 8.dp)
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            ReadyPanel(
                entry = song,
                song = songInfo,
                loadingSong = false,
                selectedTab = readySettingsTab,
                onSelectTab = { readySettingsTab = it },
                settings = settings,
                onSettings = onSettings,
                onReload = {},
                onBack = {
                    sfx?.play("back")
                    readySettingsTarget = null
                },
                onPlay = {
                    if (diff in song.charts) {
                        readySettingsTarget = null
                        onStartPlay(song, diff, previewPlayback.stopAndRelease())
                    }
                },
                sfx = sfx,
            )
        }
    }

    newFolderTarget?.let { target ->
        NewFolderModal(
            onConfirm = { name ->
                newFolderTarget = null
                moveSongTo(target, name)
            },
            onDismiss = { newFolderTarget = null },
        )
    }

    menuSong?.let { song ->
        SongContextModal(
            song = song,
            currentFolder = folderOf[song.dir.absolutePath],
            rootCount = lib?.rootSongs?.size ?: 0,
            folders = lib?.folders.orEmpty(),
            onMoveTo = { folder ->
                menuSong = null
                moveSongTo(song, folder)
            },
            onNewFolder = {
                menuSong = null
                newFolderTarget = song
            },
            onViewScores = {
                menuSong = null
                scoresSong = song
                scoresDifficulty = null
                sfx?.play("open")
            },
            onViewAnalysis = {
                menuSong = null
                val diff = selectHistoryDifficulty(song.availableDiffs, song.preferredDiff(), activeDiff)
                if (diff.isNotBlank()) analysisTarget = song to diff
                sfx?.play("open")
            },
            onClearScores = {
                menuSong = null
                confirmClearSong = song
                sfx?.play("open")
            },
            onDeleteSong = {
                menuSong = null
                confirmDeleteSong = song
                sfx?.play("open")
            },
            onDismiss = { menuSong = null },
        )
    }

    analysisTarget?.let { (target, diff) ->
        LibraryAnalysis(all, target, diff, 0,
            onDismiss = { analysisTarget = null },
            onPractice = { song, diff ->
                state.browsePath = song.dir.absolutePath
                onSettings(settings.copy(currentDifficulty = diff))
                analysisTarget = null
            },
        )
    }

    scoresSong?.let { song ->
        SongScoresModal(
            song = song,
            selectedDifficulty = scoresDifficulty,
            visible = selectedScore == null && replayTarget == null,
            onDifficulty = { scoresDifficulty = it },
            onDismiss = {
                selectedScore = null
                selectedScoreHistory = null
                scoresDifficulty = null
                scoresSong = null
            },
            onOpenRun = { diff, run, history ->
                scoresDifficulty = diff
                selectedScore = Triple(song, diff, run)
                selectedScoreHistory = history
            },
        )
    }

    selectedScore?.let { (song, diff, run) ->
        SavedRunResultScreen(
            report = run.report,
            failed = false,
            title = song.title,
            difficulty = diff,
            history = selectedScoreHistory,
            historyFailed = false,
            chartPath = File(song.dir, song.charts.getValue(diff)).absolutePath,
            onReplay = { trace -> replayTarget = Triple(song, diff, trace) },
            onDismiss = {
                selectedScore = null
                selectedScoreHistory = null
            },
        )
    }

    replayTarget?.let { (song, diff, trace) ->
        PlayScreen(
            settings = settings,
            onSettings = onSettings,
            entry = song,
            difficulty = diff,
            previewReleased = CompletableFuture.completedFuture(Unit),
            sfx = sfx,
            onExit = { replayTarget = null },
            replayTrace = trace,
        )
    }

    confirmClearSong?.let { song ->
        ClearScoresConfirmModal(
            songTitle = song.title,
            onConfirm = {
                Records.clearSong(context, song.id)
                scope.launch(Dispatchers.IO) {
                    DIFFS.forEach { RunStore(context.filesDir, song.dir.absolutePath, it).clear() }
                    ChartAnalysisCache.clearSongAchievements(context, song.dir.absolutePath)
                }
                recordsVersion = Records.revision
                confirmClearSong = null
                sfx?.play("confirm")
            },
            onDismiss = { confirmClearSong = null },
        )
    }

    confirmDeleteSong?.let { song ->
        DeleteSongConfirmModal(
            songTitle = song.title,
            songLocation = song.dir.relativeTo(songsDir(context)).path,
            onConfirm = {
                confirmDeleteSong = null
                scope.launch {
                    val deleted = withContext(Dispatchers.IO) {
                        deletePackage(songsDir(context), song).also { state.index.invalidate() }
                    }
                    if (deleted) {
                        withContext(Dispatchers.IO) { ChartAnalysisCache.removeSong(context, song.dir.absolutePath) }
                        if (state.browsePath == song.dir.absolutePath) state.browsePath = null
                        libraryError = null
                        sfx?.play("confirm")
                    } else {
                        libraryError = UiText.Res(R.string.library_error_delete_failed, listOf(UiText.Raw(song.title)))
                    }
                }
            },
            onDismiss = { confirmDeleteSong = null },
        )
    }

    if (showFilter) {
        FilterModal(
            initial = state.filter,
            songs = all,
            onConfirm = { filter ->
                state.filter = filter
                showFilter = false
                sfx?.play("close")
            },
            onDismiss = { showFilter = false },
        )
    }
}

/** One classification folder on the root view: icon, name, and package count badge. */
@Composable
private fun FolderChip(name: String, count: Int, selected: Boolean, onClick: () -> Unit) {
    val displayName = if (name == UNCLASSIFIED_FOLDER) {
        stringResource(R.string.folder_unclassified)
    } else {
        name
    }
    val shape = RoundedCornerShape(10.dp)
    Row(
        modifier = Modifier
            .clip(shape)
            .background(
                if (selected) GameTheme.AmethystCore.copy(alpha = 0.56f) else Color(0x99141C34),
                shape,
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(
            imageVector = Icons.Rounded.Folder,
            contentDescription = null,
            tint = if (selected) GameTheme.GoldBright else GameTheme.Gold,
            modifier = Modifier.size(16.dp),
        )
        Text(
            displayName,
            color = if (selected) GameTheme.Gold98 else GameTheme.GoldBright,
            fontFamily = GameSerif,
            fontWeight = FontWeight.SemiBold,
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
        )
        Box(
            Modifier
                .clip(RoundedCornerShape(6.dp))
                .background(GameTheme.Gold.copy(alpha = 0.18f))
                .padding(horizontal = 5.dp, vertical = 1.dp),
        ) {
            Text(
                count.toString(),
                color = GameTheme.GoldBright,
                fontFamily = GameSerif,
                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun EmptyLibrary(onOpenImport: () -> Unit) {
    val landscape = isLandscapeScreen()
    Box(
        Modifier.fillMaxSize().padding(if (landscape) 12.dp else 28.dp),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .then(if (landscape) Modifier.widthIn(max = 520.dp) else Modifier)
                .fillMaxWidth()
                .goldFrame(corner = 20.dp),
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 28.dp, vertical = 32.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    Modifier
                        .size(58.dp)
                        .clip(CircleShape)
                        .background(
                            Brush.radialGradient(
                                listOf(GameTheme.AmethystLight.copy(alpha = 0.35f), GameTheme.NocturneDark),
                            ),
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.LibraryMusic,
                        contentDescription = null,
                        tint = GameTheme.GoldBright,
                        modifier = Modifier.size(30.dp),
                    )
                }
                Text(
                    stringResource(R.string.select_empty_library_title),
                    style = MaterialTheme.typography.titleLarge.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                    ),
                    color = GameTheme.GoldBright,
                )
                OrnamentDivider(Modifier.padding(horizontal = 36.dp))
                Text(
                    stringResource(R.string.select_empty_library_hint),
                    style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted,
                    textAlign = TextAlign.Center,
                )
                Spacer(Modifier.height(4.dp))
                GameGlassButton(
                    label = stringResource(R.string.select_empty_library_action),
                    tone = GlassTone.Amethyst,
                    icon = Icons.Rounded.LibraryMusic,
                    onClick = onOpenImport,
                )
            }
        }
    }
}

/** Detail panel: arcade `main_base` proportions (752:270) with slot-accurate absolute layout. */
@Composable
private fun DetailPanel(
    song: SongEntry?,
    diff: String?,
    bpmText: String,
    settings: PlayerSettings,
    skillRateMode: Boolean = false,
    onToggleSkillRate: () -> Unit = {},
    modifier: Modifier = Modifier,
    onSelect: (String) -> Unit,
    onCycle: () -> Unit,
    onDecide: () -> Unit,
    onPlaySettings: () -> Unit,
    onDetails: () -> Unit,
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
            else -> "main_mj_base_h"
        }
        Box(
            Modifier
                .offset(x = w * 0.0413f, y = h * 0.0996f)
                .width(w * 0.2899f)
                .height(h * 0.8074f),
            contentAlignment = Alignment.Center,
        ) {
            if (diff == "s") {
                SpecialJacketPlate(Modifier.fillMaxSize())
            } else {
                uiBitmap(plateKey)?.let {
                    Image(
                        bitmap = it,
                        contentDescription = null,
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.FillBounds,
                    )
                }
            }
            val cover = songThumbnail(song)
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
                    .padding(start = 2.dp)
                    .fadingMarquee(),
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
                    .padding(start = 2.dp)
                    .fadingMarquee(),
            )
        }
        Box(Modifier.offset(x = w * 0.352f, y = h * 0.596f)
            .width(w * 0.296f).height(h * 0.36f)
            .clickable(enabled = song != null, onClick = onCycle))
        DifficultySlots(song, diff, w / 752, skillRateMode, onToggleSkillRate, onSelect)
        val decideWidth = w * 0.285f
        val actionHeight = h * 0.26f
        val actionGap = h * 0.04f
        Row(
            Modifier
                .align(Alignment.BottomEnd)
                .offset(x = -w * 0.02f, y = -h * 0.32f)
                .width(decideWidth),
            horizontalArrangement = Arrangement.spacedBy(actionGap),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                GameGlassButton(
                    label = stringResource(R.string.play_ready_title_short),
                    onClick = onPlaySettings,
                    tone = GlassTone.Parchment,
                    icon = Icons.Rounded.Tune,
                    iconOnly = true,
                    iconSize = 17.dp,
                    enabled = song != null && diff != null,
                    height = actionHeight,
                    corner = actionHeight / 2,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (settings.mods.anyEnabled) {
                    val badgeCount = settings.mods.enabled.size
                    Box(
                        Modifier
                            .align(Alignment.TopEnd)
                            .offset(x = 2.dp, y = (-3).dp)
                            .defaultMinSize(minWidth = 18.dp, minHeight = 18.dp)
                            .clip(RoundedCornerShape(9.dp))
                            .background(GameTheme.LocalPink)
                            .border(1.dp, GameTheme.GoldBright, RoundedCornerShape(9.dp))
                            .padding(horizontal = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            badgeCount.toString(),
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                                fontSize = 9.sp,
                            ),
                            color = GameTheme.Gold98,
                            maxLines = 1,
                        )
                    }
                }
            }
            GameGlassButton(
                label = stringResource(R.string.select_details_short),
                onClick = onDetails,
                tone = GlassTone.Parchment,
                icon = Icons.Rounded.Info,
                iconOnly = true,
                iconSize = 17.dp,
                enabled = song != null,
                height = actionHeight,
                corner = actionHeight / 2,
                modifier = Modifier.weight(1f),
            )
        }
        // DECIDE: right 2%, bottom 5%, width 28.5%, height 29.6%.
        StudioNode("select", "decide_action", Modifier.align(Alignment.BottomEnd).offset(x = -w * 0.02f, y = -h * 0.035f).width(decideWidth).height(h * 0.255f)) {
            Box(
                Modifier.fillMaxSize()
                    .clickable(enabled = song != null && diff != null, onClick = onDecide),
                contentAlignment = Alignment.Center,
            ) {
                if (decideBase != null) {
                    HorizontalNinePatchImage(
                        bitmap = decideBase,
                        modifier = Modifier.fillMaxSize(),
                        alpha = if (song != null && diff != null) 1f else 0.4f,
                    )
                }
                Text(
                    stringResource(R.string.select_decide_start),
                    style = MaterialTheme.typography.titleSmall.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        fontStyle = FontStyle.Italic,
                        shadow = Shadow(Color(0xCC0B0F1E), Offset(0f, 2f), 5f),
                    ),
                    maxLines = 1,
                    color = if (song != null && diff != null) {
                        GameTheme.Gold98
                    } else {
                        GameTheme.Gold98.copy(alpha = 0.42f)
                    },
                )
            }
        }
    }
}

/** Landscape flagship console: single-row command bar, left detail stage and right card grid. */
@Composable
private fun LandscapeSelectConsole(
    state: SelectUiState,
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    sfx: SfxPlayer?,
    lib: Library?,
    list: List<SongEntry>,
    folderOf: Map<String, String?>,
    matchingFolders: List<SongFolder>,
    browseSong: SongEntry?,
    activeDiff: String,
    bpmText: String,
    skillRateMode: Boolean,
    onToggleSkillRate: () -> Unit,
    onCycle: () -> Unit,
    onDecide: () -> Unit,
    onPlaySettings: () -> Unit,
    onOpenCustomize: (CustomizeTab) -> Unit,
    onOpenFilter: () -> Unit,
    onOpenDetails: (SongEntry) -> Unit,
    libraryError: UiText?,
    recordsVersion: Int,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val safe = screenSafePadding()
    Column(
        modifier
            .fillMaxSize()
            .padding(
                start = safe.start,
                end = safe.end,
                top = safe.top,
                bottom = safe.bottom,
            )
            .padding(horizontal = 10.dp, vertical = 5.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        // Top fused command bar (~42dp): brand + count | search + all + sort + filter | settings.
        Row(
            Modifier.fillMaxWidth().height(42.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            StudioNode("select", "brand_header") {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        "RecollectBeat",
                        style = MaterialTheme.typography.titleMedium.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                            fontStyle = FontStyle.Italic,
                            fontSize = 16.sp,
                            shadow = Shadow(Color(0xCC0B0F1E), Offset(0f, 2f), 6f),
                        ),
                        color = GameTheme.GoldBright,
                        maxLines = 1,
                    )
                    if (lib != null && lib.songCount > 0) {
                        GameValuePill(
                            text = stringResource(R.string.select_song_count, list.size),
                            accent = GameTheme.InkMuted,
                        )
                    }
                }
            }
            StudioNode("select", "command_bar", Modifier.weight(1f)) {
                Row(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GameSearchField(
                        value = state.query,
                        onValueChange = { state.query = it },
                        placeholder = stringResource(R.string.select_search_label),
                        modifier = Modifier.weight(1f),
                    )
                    val allShape = RoundedCornerShape(10.dp)
                    Box(
                        modifier = Modifier
                            .height(34.dp)
                            .clip(allShape)
                            .background(
                                if (state.allLibrary) GameTheme.Gold.copy(alpha = 0.24f) else Color(0x8C090D1A),
                                allShape,
                            )
                            .clickable {
                                state.allLibrary = !state.allLibrary
                                sfx?.play("cycle")
                            }
                            .padding(horizontal = 9.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            stringResource(R.string.select_all_library),
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontFamily = GameSerif,
                                fontWeight = if (state.allLibrary) FontWeight.Bold else FontWeight.Normal,
                            ),
                            color = if (state.allLibrary) GameTheme.GoldBright else GameTheme.InkMuted,
                            maxLines = 1,
                        )
                    }
                    SelectMenuButton(
                        value = sortLabel(context, state.sortMode),
                        options = SongSortMode.entries.map { it to sortLabel(context, it) },
                        selected = state.sortMode,
                        onSelect = {
                            state.sortMode = it
                            sfx?.play("cycle")
                        },
                    )
                    val filterCount = state.filter.activeCount()
                    val filterShape = RoundedCornerShape(10.dp)
                    Row(
                        modifier = Modifier
                            .height(34.dp)
                            .clip(filterShape)
                            .background(
                                if (filterCount > 0) GameTheme.AmethystCore.copy(alpha = 0.72f) else Color(0x8C090D1A),
                                filterShape,
                            )
                            .clickable(onClick = onOpenFilter)
                            .padding(horizontal = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.FilterList,
                            contentDescription = null,
                            tint = if (filterCount > 0) GameTheme.GoldBright else GameTheme.Gold,
                            modifier = Modifier.size(15.dp),
                        )
                        Text(
                            if (filterCount == 0) {
                                stringResource(R.string.select_filter_label)
                            } else {
                                stringResource(R.string.select_filter_label_count, filterCount)
                            },
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontFamily = GameSerif,
                                fontWeight = if (filterCount > 0) FontWeight.Bold else FontWeight.Normal,
                            ),
                            color = if (filterCount > 0) GameTheme.Gold98 else GameTheme.GoldBright,
                            maxLines = 1,
                        )
                    }
                }
            }
            StudioNode("select", "settings_button") {
                GameGlassButton(
                    label = stringResource(R.string.select_open_settings),
                    tone = GlassTone.Amethyst,
                    icon = Icons.Rounded.Tune,
                    height = 34.dp,
                    corner = 17.dp,
                    onClick = { onOpenCustomize(CustomizeTab.Display) },
                )
            }
        }

        when {
            lib == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = GameTheme.GoldBright)
            }
            lib.songCount == 0 -> Box(
                Modifier.fillMaxWidth().weight(1f),
                contentAlignment = Alignment.Center,
            ) {
                EmptyLibrary(onOpenImport = { onOpenCustomize(CustomizeTab.Library) })
            }
            else -> BoxWithConstraints(Modifier.fillMaxWidth().weight(1f)) {
                val leftW = (maxWidth * 0.39f).coerceIn(248.dp, 380.dp)
                Row(
                    Modifier.fillMaxWidth().fillMaxHeight(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                StudioNode("select", "detail_panel", Modifier.width(leftW).fillMaxHeight()) {
                    LandscapeDetailStage(
                        song = browseSong,
                        recordsVersion = recordsVersion,
                        activeDiff = activeDiff,
                        diff = browseSong?.takeIf { activeDiff in it.charts }?.let { activeDiff },
                        bpmText = bpmText,
                        settings = settings,
                        skillRateMode = skillRateMode,
                        onToggleSkillRate = onToggleSkillRate,
                        onSelect = { key ->
                            sfx?.play("cycle")
                            onSettings(settings.copy(currentDifficulty = key))
                        },
                        onDecide = onDecide,
                        onPlaySettings = onPlaySettings,
                        onDetails = { browseSong?.let(onOpenDetails) },
                        modifier = Modifier.fillMaxSize(),
                    )
                }

                // Right column: 30dp difficulty rail + folder nav + height-driven card grid.
                Column(
                    Modifier.weight(1f).fillMaxHeight(),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    StudioNode("select", "difficulty_rail") {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(30.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(Color(0x88090D1A))
                                .padding(2.dp),
                            horizontalArrangement = Arrangement.spacedBy(3.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            for (diff in DIFFS) {
                                val selected = diff == activeDiff
                                val dv = difficultyVisual(diff)
                                Box(
                                    modifier = Modifier
                                        .weight(1f)
                                        .fillMaxHeight()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(if (selected) dv.core.copy(alpha = 0.42f) else Color.Transparent)
                                        .clickable {
                                            if (!selected) {
                                                onSettings(settings.copy(currentDifficulty = diff))
                                                sfx?.play("cycle")
                                            }
                                        },
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
                                        modifier = Modifier.padding(horizontal = 3.dp),
                                    ) {
                                        Box(
                                            Modifier
                                                .size(5.dp)
                                                .background(if (selected) dv.light else dv.core, CircleShape),
                                        )
                                        Text(
                                            DIFF_NAMES[diff] ?: diff,
                                            color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                                            style = MaterialTheme.typography.labelSmall.copy(
                                                fontFamily = GameSerif,
                                                fontSize = 10.sp,
                                                fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                                            ),
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }
                        }
                    }

                    if (!state.allLibrary) {
                        StudioNode("select", "folder_breadcrumb") {
                            Row(
                                Modifier.fillMaxWidth().height(30.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                if (state.folder != null) {
                                    Row(
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(8.dp))
                                            .background(Color(0x99141C34))
                                            .clickable {
                                                state.folder = null
                                                sfx?.play("back")
                                            }
                                            .padding(horizontal = 8.dp, vertical = 4.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(3.dp),
                                    ) {
                                        Icon(
                                            Icons.AutoMirrored.Rounded.ArrowBack,
                                            contentDescription = null,
                                            tint = GameTheme.GoldBright,
                                            modifier = Modifier.size(13.dp),
                                        )
                                        Text(
                                            stringResource(R.string.select_back_all),
                                            color = GameTheme.GoldBright,
                                            fontFamily = GameSerif,
                                            style = MaterialTheme.typography.labelSmall,
                                            maxLines = 1,
                                        )
                                    }
                                }
                                Row(
                                    modifier = Modifier
                                        .weight(1f)
                                        .fadingHorizontalScroll(),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    if (state.folder == null) {
                                        val shownFolders = if (state.query.isNotBlank()) {
                                            matchingFolders
                                        } else {
                                            lib.folders
                                        }
                                        val showRootChip = lib.rootSongs.isNotEmpty()
                                        if (showRootChip) {
                                            LandscapeFolderChip(
                                                name = stringResource(R.string.folder_unclassified),
                                                count = lib.rootSongs.size,
                                            ) {
                                                state.folder = UNCLASSIFIED_FOLDER
                                                sfx?.play("open")
                                            }
                                        }
                                        shownFolders.forEach { folder ->
                                            LandscapeFolderChip(name = folder.name, count = folder.songs.size) {
                                                state.folder = folder.name
                                                sfx?.play("open")
                                            }
                                        }
                                    } else {
                                        Text(
                                            stringResource(
                                                R.string.select_folder_path,
                                                if (state.folder == UNCLASSIFIED_FOLDER) {
                                                    stringResource(R.string.folder_unclassified)
                                                } else {
                                                    state.folder.orEmpty()
                                                },
                                            ),
                                            color = GameTheme.InkLight,
                                            fontFamily = GameSerif,
                                            style = MaterialTheme.typography.labelMedium,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }
                        }
                    }

                    if (list.isEmpty()) {
                        Box(
                            Modifier.fillMaxWidth().padding(vertical = 4.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                stringResource(R.string.select_no_matching_songs),
                                color = GameTheme.InkMuted,
                                fontFamily = GameSerif,
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                    }

                    val gridState = state.gridState
                    StudioNode("select", "song_grid", Modifier.fillMaxWidth().weight(1f)) {
                        BoxWithConstraints(Modifier.fillMaxSize().clipToBounds()) {
                            val (columnPitch, rowPitch) = MenuMovies.cardPitch
                            val compact = studioWidgetProps("song_grid")?.optBoolean("compact") == true
                            val metrics = computeLandscapeCardGridMetrics(
                                availWidth = when {
                                    !studioMoved("song_grid") -> maxWidth.value
                                    compact -> 230f
                                    else -> 322f
                                },
                                availHeight = maxHeight.value,
                                scrollbarReserve = 24f,
                                columnPitch = columnPitch,
                                rowPitch = rowPitch,
                            )
                            val density = androidx.compose.ui.platform.LocalDensity.current
                            val widthDp = metrics.cardWidth.dp
                            val heightDp = metrics.cardHeight.dp
                            val columnGap = metrics.columnGap.dp
                            val rowGap = metrics.rowGap.dp
                            val pitchPx = with(density) {
                                (widthDp.roundToPx() + columnGap.roundToPx()).coerceAtLeast(1).toFloat()
                            }
                            val fling = remember(gridState, pitchPx) { CardColumnFling(gridState, pitchPx) }
                            val cardOrigin = remember { System.nanoTime() }
                            if (MenuMovies.cardMovies.any { it }) {
                                CardMovie(-1, false, cardOrigin, Modifier.requiredSize(1.dp))
                            }
                            CardSelectionFrame(gridState, browseSong?.dir?.absolutePath, cardOrigin)
                            LazyHorizontalGrid(
                                rows = GridCells.Fixed(metrics.rows),
                                state = gridState,
                                flingBehavior = fling,
                                contentPadding = PaddingValues(
                                    start = 6.dp,
                                    end = 6.dp,
                                    top = metrics.topPadding.dp,
                                    bottom = metrics.bottomPadding.dp,
                                ),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(metrics.gridContentHeight.dp)
                                    .fadingEdges(gridState, horizontal = 24.dp),
                                horizontalArrangement = Arrangement.spacedBy(columnGap),
                                verticalArrangement = Arrangement.spacedBy(rowGap),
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
                                        recordsVersion = recordsVersion,
                                        folderName = if (state.allLibrary) folderOf[song.dir.absolutePath] else null,
                                        onClick = {
                                            if (selected) {
                                                sfx?.play("cycle")
                                                onCycle()
                                            } else {
                                                sfx?.play("select")
                                                state.browsePath = song.dir.absolutePath
                                            }
                                        },
                                        onLongPress = {
                                            sfx?.play("open")
                                            onOpenDetails(song)
                                        },
                                        modifier = Modifier.width(widthDp).height(heightDp),
                                    )
                                }
                            }
                            StudioNode("select", "quick_scrollbar", Modifier.align(Alignment.BottomCenter).fillMaxWidth()) {
                                QuickScrollbar(
                                    gridState = gridState,
                                    rows = metrics.rows,
                                    itemCount = list.size,
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                        }
                    }
                    libraryError?.let { error ->
                        Text(
                            error.resolve(context),
                            color = GameTheme.InkMuted,
                            fontFamily = GameSerif,
                            style = MaterialTheme.typography.labelSmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
                }
        }
    }
}


@Composable
private fun LandscapeFolderChip(name: String, count: Int, onClick: () -> Unit) {
    val shape = RoundedCornerShape(8.dp)
    Row(
        modifier = Modifier
            .height(26.dp)
            .clip(shape)
            .background(Color(0x99141C34), shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(
            imageVector = Icons.Rounded.Folder,
            contentDescription = null,
            tint = GameTheme.Gold,
            modifier = Modifier.size(13.dp),
        )
        Text(
            name,
            color = GameTheme.GoldBright,
            fontFamily = GameSerif,
            fontWeight = FontWeight.SemiBold,
            style = MaterialTheme.typography.labelSmall,
            maxLines = 1,
        )
        Text(
            count.toString(),
            color = GameTheme.InkMuted,
            fontFamily = GameSerif,
            style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
            maxLines = 1,
        )
    }
}

/** Vertical arcade detail stage for landscape: jacket/title, difficulty row, mod strip, action dock. */
@Composable
private fun LandscapeDetailStage(
    song: SongEntry?,
    recordsVersion: Int,
    activeDiff: String,
    diff: String?,
    bpmText: String,
    settings: PlayerSettings,
    skillRateMode: Boolean,
    onToggleSkillRate: () -> Unit,
    onSelect: (String) -> Unit,
    onDecide: () -> Unit,
    onPlaySettings: () -> Unit,
    onDetails: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val decideBase = uiBitmap("main_decide_bt_base")
    val plateKey = when (diff) {
        "b" -> "main_mj_base_b"
        "m" -> "main_mj_base_m"
        "w" -> "main_mj_base_wh"
        else -> "main_mj_base_h"
    }
    val canPlay = song != null && diff != null
    Column(
        modifier
            .clipToBounds()
            .goldFrame(18.dp)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Column(
            Modifier.fillMaxWidth().weight(1f).fadingVerticalScroll(),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val coverSize = (maxWidth * 0.31f).coerceIn(82.dp, 112.dp)
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    Box(
                        Modifier.size(coverSize),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (diff == "s") {
                            SpecialJacketPlate(Modifier.fillMaxSize())
                        } else {
                            uiBitmap(plateKey)?.let {
                                Image(
                                    bitmap = it,
                                    contentDescription = null,
                                    modifier = Modifier.fillMaxSize(),
                                    contentScale = ContentScale.FillBounds,
                                )
                            }
                        }
                        val cover = songThumbnail(song)
                        val jacketModifier = Modifier
                            .fillMaxWidth(0.94f)
                            .fillMaxHeight(0.94f)
                            .clip(RoundedCornerShape(4.dp))
                        when {
                            cover != null -> Image(
                                bitmap = cover,
                                contentDescription = song?.title ?: "",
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
                    Column(
                        Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(
                            song?.title ?: stringResource(R.string.select_no_matching_songs),
                            style = MaterialTheme.typography.titleSmall.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                            ),
                            color = GameTheme.GoldBright,
                            maxLines = 1,
                            modifier = Modifier.fillMaxWidth().fadingMarquee(),
                        )
                        Text(
                            song?.artist.orEmpty(),
                            style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif),
                            color = GameTheme.InkMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                            GameValuePill(text = "BPM $bpmText", accent = GameTheme.Gold)
                        }
                        // Best score / Rank / Skill summary capsule; tapping cycles the readout and
                        // toggles skillRateMode just like the portrait detail panel's rate toggle.
                        var statMode by remember(song?.id, activeDiff) { mutableIntStateOf(0) }
                        val bestScore = remember(song?.id, activeDiff, recordsVersion) {
                            song?.let { Records.bestScore(context, it.id, activeDiff) }
                        }
                        val bestRate = remember(song?.id, activeDiff, recordsVersion) {
                            song?.let { Records.bestRate(context, it.id, activeDiff) }
                        }
                        val bestMods = remember(song?.id, activeDiff, recordsVersion) {
                            song?.let { Records.bestMods(context, it.id, activeDiff) }.orEmpty().mapNotNull(ModId::fromWireId)
                        }
                        val bestModConfig = remember(song?.id, activeDiff, recordsVersion) {
                            song?.let { Records.bestModConfig(context, it.id, activeDiff) } ?: ModConfig()
                        }
                        val caption = when (statMode % 3) {
                            0 -> bestScore?.let { stringResource(R.string.play_ready_best_score, it) }
                                ?: stringResource(R.string.select_stat_best)
                            1 -> {
                                val rank = bestRate?.let { RANK_LABELS.getOrNull(RbPlayer.nativeRankIndex(it)) }
                                val pct = bestRate?.let { String.format(java.util.Locale.ROOT, "%.2f%%", it / 100.0) } ?: "—"
                                "${stringResource(R.string.select_stat_rank)} ${rank ?: "—"} · $pct"
                            }
                            else -> {
                                val coef = song?.skillCoefficients?.get(activeDiff)
                                val tag = stringResource(R.string.select_stat_skill)
                                if (coef != null) "$tag $coef" else "$tag —"
                            }
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(Color(0x99141C34))
                                    .border(0.7.dp, GameTheme.Gold.copy(alpha = 0.38f), RoundedCornerShape(8.dp))
                                    .clickable(enabled = song != null) {
                                        statMode = (statMode + 1) % 3
                                        onToggleSkillRate()
                                    }
                                    .padding(horizontal = 7.dp, vertical = 4.dp),
                            ) {
                                Text(
                                    caption,
                                    style = MaterialTheme.typography.labelSmall.copy(
                                        fontFamily = GameSerif,
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.SemiBold,
                                    ),
                                    color = if (skillRateMode) GameTheme.GoldBright else GameTheme.InkLight,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            if (bestMods.isNotEmpty()) {
                                ActiveModBadges(
                                    mods = bestMods,
                                    config = bestModConfig,
                                    maxVisible = if (bestModConfig.showsScoreMultiplier()) 2 else 3,
                                    compact = true,
                                )
                            }
                            if (bestModConfig.showsScoreMultiplier()) {
                                GameValuePill(text = bestModConfig.scoreMultiplierLabel(), accent = GameTheme.GoldBright)
                            }
                        }
                    }
                }
            }

            // Difficulty selector row: all DIFFS capsules, bidirectionally linked with the right rail.
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                DIFFS.forEach { d ->
                    val dv = difficultyVisual(d)
                    val available = song?.charts?.containsKey(d) == true
                    val selected = d == activeDiff
                    val shape = RoundedCornerShape(10.dp)
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .alpha(if (available) 1f else 0.34f)
                            .clip(shape)
                            .background(if (selected) dv.core.copy(alpha = 0.52f) else Color(0x88141C34), shape)
                            .border(
                                width = if (selected) 1.dp else 0.6.dp,
                                color = if (selected) GameTheme.GoldBright else dv.core.copy(alpha = 0.35f),
                                shape = shape,
                            )
                            .clickable(enabled = available) { onSelect(d) }
                            .padding(vertical = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Text(
                            dv.shortTag,
                            style = MaterialTheme.typography.labelSmall.copy(fontSize = 8.sp),
                            color = if (selected) GameTheme.Gold98 else dv.light,
                            maxLines = 1,
                        )
                        val lv = song?.levels?.get(d)
                        val glyph = if (available) levelGlyph(d, lv) else null
                        if (glyph != null) {
                            Image(
                                bitmap = glyph,
                                contentDescription = lv?.toString(),
                                modifier = Modifier.height(15.dp),
                                contentScale = ContentScale.Fit,
                            )
                        } else {
                            Text(
                                if (available && lv != null) "Lv.$lv" else "—",
                                style = MaterialTheme.typography.labelSmall.copy(
                                    fontFamily = GameSerif,
                                    fontSize = 10.sp,
                                    fontWeight = FontWeight.Bold,
                                ),
                                color = GameTheme.Gold98,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }

            if (settings.mods.anyEnabled) {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0x73131A2B))
                        .border(0.7.dp, GameTheme.GoldDim.copy(alpha = 0.4f), RoundedCornerShape(10.dp))
                        .fadingHorizontalScroll()
                        .padding(horizontal = 7.dp, vertical = 5.dp),
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (settings.mods.autoplay) {
                        GameValuePill(
                            text = stringResource(R.string.play_ready_unranked_tag),
                            accent = GameTheme.LocalPinkLight,
                        )
                    } else {
                        GameValuePill(
                            text = settings.mods.scoreMultiplierLabel(),
                            accent = GameTheme.GoldBright,
                        )
                    }
                    ActiveModBadges(
                        mods = settings.mods.orderedEnabled(),
                        config = settings.mods,
                        maxVisible = 6,
                        compact = true,
                    )
                }
            }
        }

        // Fixed bottom action dock: never scrolled away.
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                GameGlassButton(
                    label = stringResource(R.string.play_ready_title_short),
                    onClick = onPlaySettings,
                    tone = GlassTone.Parchment,
                    icon = Icons.Rounded.Tune,
                    iconSize = 14.dp,
                    enabled = canPlay,
                    height = 34.dp,
                    corner = 17.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (settings.mods.anyEnabled) {
                    val badgeCount = settings.mods.enabled.size
                    Box(
                        Modifier
                            .align(Alignment.TopEnd)
                            .offset(x = 3.dp, y = (-5).dp)
                            .defaultMinSize(minWidth = 17.dp, minHeight = 17.dp)
                            .clip(RoundedCornerShape(9.dp))
                            .background(GameTheme.LocalPink)
                            .border(1.dp, GameTheme.GoldBright, RoundedCornerShape(9.dp))
                            .padding(horizontal = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            badgeCount.toString(),
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                                fontSize = 9.sp,
                            ),
                            color = GameTheme.Gold98,
                            maxLines = 1,
                        )
                    }
                }
            }
            GameGlassButton(
                label = stringResource(R.string.select_details_short),
                onClick = onDetails,
                tone = GlassTone.GoldOutline,
                icon = Icons.Rounded.Info,
                iconSize = 15.dp,
                enabled = song != null,
                height = 34.dp,
                corner = 17.dp,
                modifier = Modifier.weight(1f),
            )
        }
        StudioNode("select", "decide_action") {
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(42.dp)
                    .alpha(if (canPlay) 1f else 0.42f)
                    .clickable(enabled = canPlay, onClick = onDecide),
                contentAlignment = Alignment.Center,
            ) {
                if (decideBase != null) {
                    HorizontalNinePatchImage(
                        bitmap = decideBase,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    Box(
                        Modifier
                            .fillMaxSize()
                            .background(
                                Brush.verticalGradient(listOf(GameTheme.AmethystLight, GameTheme.AmethystDeep)),
                                RoundedCornerShape(21.dp),
                            )
                            .border(1.dp, GameTheme.GoldBright, RoundedCornerShape(21.dp)),
                    )
                }
                Text(
                    stringResource(R.string.select_decide_start),
                    style = MaterialTheme.typography.titleSmall.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        fontStyle = FontStyle.Italic,
                        shadow = Shadow(Color(0xCC0B0F1E), Offset(0f, 2f), 5f),
                    ),
                    color = GameTheme.Gold98,
                    maxLines = 1,
                )
            }
        }
    }
}

/** indexes the level glyphs from zero. */
@Composable
internal fun levelGlyph(diff: String, level: Int?, archive: String = "music"): ImageBitmap? =
    level?.takeIf { it in 1..16 }?.let {
        uiBitmap("main_difas_${difficultyFamily(diff)}_${"%02d".format(java.util.Locale.ROOT, it - 1)}", archive)
    }

/**, /. Coefficient digits bind `main_skillas_<a|b>_<family>_<digit>`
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
    /** Bumped when records are cleared so cached rank badges recompose. */
    recordsVersion: Int = 0,
    /** Folder the song lives in, shown as a badge when the grid spans folders. */
    folderName: String? = null,
    onClick: () -> Unit,
    onLongPress: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val family = difficultyFamily(browseDiff ?: song.preferredDiff() ?: "b")
    val orbDiff = browseDiff ?: song.preferredDiff() ?: "b"
    val context = LocalContext.current
    val rank = remember(song.id, orbDiff, recordsVersion) {
        Records.bestRate(context, song.id, orbDiff)?.let(RbPlayer::nativeRankIndex)
    }
    // / : unlike the panel orbs the card digits do not roll — the toggle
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
    BoxWithConstraints(
        modifier
            .combinedClickable(interactionSource = null, indication = null, onClick = {
                touches++
                onClick()
            }, onLongClick = {
                touches++
                onLongPress()
            })
            .cardTouch(touches),
    ) {
        val w = maxWidth
        val h = maxHeight
        // Text is sized from the box, not from a fixed sp: the card keeps the bitmap aspect, so
        // a fixed size overflows the dashed frames on high-density phones (and looked tiny on
        // the 3K tablet). 10.6% of the card height keeps the title inside its dashed frame.
        val titleSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.106f).toSp() }
        val artistSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.104f).toSp() }
        val bpmSize = with(androidx.compose.ui.platform.LocalDensity.current) { (h * 0.048f).toSp() }
        CardBase(song, orbDiff, family, dual, cardOrigin, w, h)
        if (folderName != null) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(end = w * 0.03f, top = h * 0.04f)
                    .clip(RoundedCornerShape(6.dp))
                    .background(Color(0xD9101528))
                    .border(0.6.dp, GameTheme.Gold.copy(alpha = 0.72f), RoundedCornerShape(6.dp))
                    .padding(horizontal = 5.dp, vertical = 1.5.dp),
            ) {
                Text(
                    folderName,
                    color = GameTheme.GoldBright,
                    fontFamily = GameSerif,
                    style = MaterialTheme.typography.labelSmall.copy(fontSize = 9.sp, lineHeight = 11.sp),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        // Jacket inside the bitmap's red frame (measured x 5.1-43.5%, y 10.2-91.4%), inset
        // by the frame stroke so the art does not cover the border.
        Box(
            Modifier
                .offset(x = w * 0.062f, y = h * 0.12f)
                .width(w * 0.362f)
                .aspectRatio(1f),
        ) {
            val cover = songThumbnail(song)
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
                style = frameText(titleSize, FontWeight.Bold),
                color = GameTheme.ArcadeInk,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .padding(horizontal = 2.dp)
                    .then(if (selected) Modifier.fadingMarquee() else Modifier),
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
                color = GameTheme.ArcadeInk,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .padding(horizontal = 2.dp)
                    .then(if (selected) Modifier.fadingMarquee() else Modifier),
            )
        }
        if (rank != null) {
            // the 322x152 card is centred at (170,90) in music/card.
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
            // two-digit coefficient pair shifts 9px left and 8px right of centre.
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
