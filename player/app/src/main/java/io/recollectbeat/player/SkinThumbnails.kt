package io.recollectbeat.player

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapRegionDecoder
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.util.Log
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import kotlin.math.roundToInt

private const val THUMBNAIL_MAX_EDGE = 160

internal data class SkinPreviewItem(val slot: String, val ref: String, val component: JSONObject?)

/** Slot -> representative sprite role precedence used for visual thumbnails. */
private val previewRoleOrder: Map<String, List<String>> = mapOf(
    "note.tap" to listOf("tap_local", "obj_normal_red", "tap_opponent", "gold_local"),
    "note.top" to listOf("top_local", "obj_top_red", "top_opponent"),
    "note.vo" to listOf("vo_local", "vo_gold_local", "vo_opponent"),
    "note.hold" to listOf("long_head_local", "long_head_red", "long_body_local", "long_tail_local"),
    "note.switch_long" to listOf("switch_head_on", "swich_on", "switch_head_off", "switch_body_on"),
    "note.slider" to listOf("slider_left_local", "slider_up_local", "slider_body", "slider_end_local"),
    "note.slide_wide" to listOf("wide_small_local", "wide_big_local", "obj_bigbang_small_red"),
    "note.modifiers" to listOf("douji_ring", "eff_douji_normal", "douji_ring_classic", "chain_local"),
    "stage.judge_line" to listOf("judge_line_local", "line_normal_red", "judge_bg_local"),
    "stage.top_rings" to listOf("line_top_eff", "sub_ring_up", "line_top_parts", "line_top_red"),
    "stage.guides" to listOf("top_assist_line", "top_assist_bg", "sub_line"),
    "fx.judgement_caption" to listOf("judge_just_00", "judge_great"),
    "fx.hit" to listOf("hit_sparks", "hit_column"),
    "fx.keep" to listOf("hold_loop_ring", "hold_loop_glow", "hold_loop_sparks"),
    "fx.slide_hit" to listOf("slide_burst_flash", "slide_burst_orbit"),
    "fx.miss_damage" to listOf("miss_flare", "damage_eff_red", "miss_sparks"),
    "fx.reflec_flight" to listOf("hit_column"),
    "fx.milestone" to listOf("danger_font", "fullcombo_text_00"),
    "hud.style" to listOf("hud_digits", "score_0", "hud_labels"),
)

/** Slots whose default rendering is procedural rather than a bundled sprite. */
private val proceduralDefaultSlots = setOf("stage.backdrop", "stage.panel", "stage.frame", "fx.judgement_caption")

/** Slot preference when previewing a whole pack or preset. */
private val representativePreviewSlots = listOf(
    "note.tap", "note.top", "note.hold", "stage.backdrop", "fx.hit", "ui.chrome",
    "note.slide_wide", "note.modifiers", "stage.judge_line", "stage.top_rings",
    "stage.guides", "fx.judgement_caption",
)

internal fun isVisualSkinSlot(slot: String): Boolean = !slot.startsWith("audio.") && slot != "hud.layout"

internal fun pickSlotPreviewRole(slot: String, availableKeys: Set<String>): String? {
    previewRoleOrder[slot]?.firstOrNull { it in availableKeys }?.let { return it }
    return availableKeys.firstOrNull()
}

internal fun previewSheetCellRect(imgW: Int, imgH: Int, cols: Int, rows: Int, first: Int, end: Int): IntArray {
    val columns = cols.coerceAtLeast(1)
    val lines = rows.coerceAtLeast(1)
    val total = columns * lines
    val start = first.coerceIn(0, total - 1)
    val last = (end - 1).coerceAtLeast(start).coerceAtMost(total - 1)
    val stop = (last + 1).coerceAtLeast(start + 1)
    val frame = (start + ((stop - start) * 2) / 5).coerceIn(start, last)
    val cellW = imgW.coerceAtLeast(0) / columns
    val cellH = imgH.coerceAtLeast(0) / lines
    return intArrayOf((frame % columns) * cellW, (frame / columns) * cellH, cellW, cellH)
}

internal fun packPreviewItems(pack: JSONObject, limit: Int = 4): List<SkinPreviewItem> {
    val packId = pack.optString("id")
    if (packId.isBlank()) return emptyList()
    val bySlot = LinkedHashMap<String, JSONObject>()
    for (component in pack.skinItems("components")) {
        val slot = component.optString("slot")
        if (isVisualSkinSlot(slot) && !bySlot.containsKey(slot)) bySlot[slot] = component
    }
    val ordered = buildList {
        for (slot in representativePreviewSlots) bySlot[slot]?.let { add(slot to it) }
        for ((slot, component) in bySlot) if (slot !in representativePreviewSlots) add(slot to component)
    }
    return ordered.take(limit).map { (slot, component) ->
        SkinPreviewItem(slot, "$packId#${component.optString("id")}", component)
    }
}

internal fun profilePreviewItems(
    profile: JSONObject,
    components: Map<String, JSONObject>,
    limit: Int = 4,
): List<SkinPreviewItem> {
    val slots = profile.skinMap("slots")
    val chosen = LinkedHashMap<String, String>()
    fun consider(slot: String) {
        if (!isVisualSkinSlot(slot) || chosen.containsKey(slot)) return
        val ref = slots.optString(slot, "")
        if (ref.isNotBlank() && ref != "builtin#none") chosen[slot] = ref
    }
    for (slot in representativePreviewSlots) if (slots.has(slot)) consider(slot)
    for (slot in slots.skinKeys()) consider(slot)
    return chosen.entries.sortedBy { if (it.value == DEFAULT_SKIN) 1 else 0 }.take(limit).map { (slot, ref) ->
        SkinPreviewItem(slot, ref, components[ref])
    }
}

internal fun skinComponentCatalog(packs: List<JSONObject>): Map<String, JSONObject> = buildMap {
    for (pack in packs) {
        val packId = pack.optString("id")
        if (packId.isBlank()) continue
        for (component in pack.skinItems("components")) {
            put("$packId#${component.optString("id")}", component)
        }
    }
}

/** Bounded, thread-safe thumbnail cache keyed by skin revision. */
internal object SkinThumbnailCache {
    private const val MAX_ENTRIES = 128
    private val missing = Any()
    private val cache = LruCache<String, Any>(MAX_ENTRIES)
    private var cachedRevision = Int.MIN_VALUE
    private val lock = Any()
    private val assetLock = Any()

    internal fun load(context: Context, slot: String, ref: String, component: JSONObject?, revision: Int): ImageBitmap? {
        if (ref == "builtin#none") return null
        val key = "$revision|$slot|$ref"
        synchronized(lock) {
            if (cachedRevision != revision) {
                cache.evictAll()
                cachedRevision = revision
            }
            cache.get(key)?.let { return if (it === missing) null else it as ImageBitmap }
        }
        val decoded = runCatching { decode(context.applicationContext, slot, ref, component) }
            .onFailure { Log.w("RecollectBeat", "skin thumbnail failed: $slot/$ref: ${it.message}") }
            .getOrNull()
        cache.put(key, decoded ?: missing)
        return decoded
    }

    private fun decode(context: Context, slot: String, ref: String, component: JSONObject?): ImageBitmap? {
        if (!isVisualSkinSlot(slot)) return null
        return when {
            ref.isEmpty() || ref == DEFAULT_SKIN -> decodeDefault(context, slot)
            component == null -> null
            else -> decodeComponent(context, slot, ref, component)
        }
    }

    private fun packAsset(context: Context, ref: String): File? =
        synchronized(assetLock) { runCatching { SkinStudio.asset(context, ref) }.getOrNull() }

    private fun decodeDefault(context: Context, slot: String): ImageBitmap? {
        if (slot == "ui.chrome") return decodeAssetDownsampled(context, "ui/bg_select.png")
        if (slot in proceduralDefaultSlots) return null
        return runCatching {
            val json = context.assets.open("skin/atlas.json").bufferedReader().use { it.readText() }
            val parsed = parsePlayfieldAtlasJson(json) ?: return null
            val available = linkedSetOf<String>().apply {
                addAll(parsed.roles.keys)
                addAll(parsed.sprites.keys)
            }
            val role = pickSlotPreviewRole(slot, available) ?: return null
            val rect = parsed.resolveSprite(role) ?: return null
            val region = gridCellRect(Rect(rect.x, rect.y, rect.x + rect.w, rect.y + rect.h), role)
            decodeRegionFromAsset(context, "skin/atlas.png", region)
        }.getOrNull()
    }

    private fun decodeComponent(context: Context, slot: String, ref: String, component: JSONObject): ImageBitmap? {
        val packId = ref.substringBefore('#').ifBlank { component.optString("pack") }
        if (packId.isBlank()) return null

        val sprites = component.optJSONObject("sprites")
        if (sprites != null && sprites.length() > 0) {
            val keys = linkedSetOf<String>()
            sprites.keys().forEach { keys.add(it) }
            val role = pickSlotPreviewRole(slot, keys) ?: return null
            val raw = sprites.opt(role)
            val spec = when (raw) {
                is JSONObject -> raw
                is String -> JSONObject().put("src", raw)
                else -> null
            }
            val src = spec?.optString("src").orEmpty()
            if (src.isNotBlank()) {
                val file = packAsset(context, "$packId#$src") ?: return null
                val rect = spec?.optJSONArray("rect")?.let(::rectFromArray)
                return decodeSpriteFile(file, rect, role)
            }
        }

        val backdrop = component.optJSONObject("backdrop")
        if (backdrop != null && backdrop.optString("engine") == "layered_image") {
            val src = when (val normal = backdrop.opt("normal")) {
                is JSONObject -> normal.optString("src")
                is String -> normal
                else -> ""
            }
            if (src.isNotBlank()) {
                val file = packAsset(context, "$packId#$src") ?: return null
                return decodeFileDownsampled(file)
            }
        }

        val effect = component.optJSONObject("effect")
        if (effect != null && effect.optString("engine") == "spritesheet") {
            val sheet = effect.optJSONObject("per_side")?.optJSONObject("local") ?: effect
            val src = sheet.optString("src")
            if (src.isNotBlank()) {
                val file = packAsset(context, "$packId#$src") ?: return null
                val grid = sheet.optJSONArray("grid") ?: effect.optJSONArray("grid")
                val frames = sheet.optJSONArray("frames") ?: effect.optJSONArray("frames")
                val cols = grid?.optInt(0, 0) ?: 0
                val rows = grid?.optInt(1, 0) ?: 0
                val first = frames?.optInt(0, 0) ?: 0
                val end = frames?.optInt(1, 0) ?: 0
                if (cols >= 1 && rows >= 1 && end > first) {
                    val base = sheet.optJSONArray("rect")?.let(::rectFromArray) ?: fileBounds(file) ?: return null
                    val cell = previewSheetCellRect(base.width(), base.height(), cols, rows, first, end)
                    val region = Rect(
                        base.left + cell[0],
                        base.top + cell[1],
                        base.left + cell[0] + cell[2],
                        base.top + cell[1] + cell[3],
                    )
                    return decodeRegionFromFile(file, region)
                }
                return decodeFileDownsampled(file)
            }
        }

        val ui = component.optJSONObject("ui")
        if (ui != null && ui.length() > 0) {
            val key = listOf("bg_select", "card_base_h", "main_base").firstOrNull { ui.has(it) }
                ?: ui.keys().asSequence().firstOrNull()
            val path = key?.let { ui.optString(it) }.orEmpty()
            if (path.isNotBlank()) {
                val file = packAsset(context, "$packId#$path") ?: return null
                return decodeFileDownsampled(file)
            }
        }

        val archive = component.optString("legacy_archive").ifBlank {
            val animations = component.optJSONObject("animations")
            val clip = animations?.keys()?.asSequence()?.sorted()?.firstOrNull()?.let { animations.optJSONObject(it) }
            clip?.optString("archive").orEmpty().ifBlank {
                effect?.takeIf { it.optString("engine") == "afp" }?.optString("archive").orEmpty()
            }
        }
        if (archive.isNotBlank()) {
            val anchor = packAsset(context, "$packId#anim/$archive.anim.json") ?: return null
            val dir = File(anchor.parentFile, "textures/$archive")
            val ranked = dir.listFiles().orEmpty()
                .filter { it.isFile && it.extension.equals("png", ignoreCase = true) }
                .mapNotNull { file ->
                    val bounds = fileBounds(file) ?: return@mapNotNull null
                    val area = bounds.width().toLong() * bounds.height().toLong()
                    if (area <= 0L) null
                    else Triple(file, area, file.nameWithoutExtension.lowercase())
                }
            if (ranked.isNotEmpty()) {
                val chosen = when (slot) {
                    "stage.backdrop", "stage.frame" -> {
                        val named = ranked.filter {
                            it.third.contains("bg") || it.third.contains("base") || it.third.contains("frame")
                        }
                        (named.ifEmpty { ranked }).maxByOrNull { it.second }
                    }
                    "fx.judgement_caption" ->
                        ranked.firstOrNull { it.third.contains("just") } ?: ranked.maxByOrNull { it.second }
                    else -> ranked.maxByOrNull { it.second }
                }
                if (chosen != null) return decodeFileDownsampled(chosen.first)
            }
        }
        return null
    }

    private fun decodeSpriteFile(file: File, rect: Rect?, role: String): ImageBitmap? {
        if (role == "hit_sparks" || role == "hud_digits") {
            val base = rect ?: fileBounds(file) ?: return null
            val cell = gridCellRect(base, role)
            return decodeRegionFromFile(file, cell)
        }
        return if (rect != null) decodeRegionFromFile(file, rect) else decodeFileDownsampled(file)
    }

    /** Crops sheet frames for the bundled 10x3 hit sheet and 10x4 HUD digit sheet. */
    private fun gridCellRect(region: Rect, role: String): Rect = when (role) {
        "hit_sparks" -> gridCellRect(region, 10, 3, 14)
        "hud_digits" -> gridCellRect(region, 10, 4, 7)
        else -> region
    }

    private fun gridCellRect(region: Rect, cols: Int, rows: Int, frame: Int): Rect {
        val cellW = region.width() / cols
        val cellH = region.height() / rows
        if (cellW <= 0 || cellH <= 0) return region
        val col = frame % cols
        val row = (frame / cols) % rows
        return Rect(
            region.left + col * cellW,
            region.top + row * cellH,
            region.left + (col + 1) * cellW,
            region.top + (row + 1) * cellH,
        )
    }

    private fun rectFromArray(array: JSONArray): Rect? {
        if (array.length() < 4) return null
        val x = array.optInt(0, -1)
        val y = array.optInt(1, -1)
        val w = array.optInt(2, 0)
        val h = array.optInt(3, 0)
        if (x < 0 || y < 0 || w <= 0 || h <= 0) return null
        return Rect(x, y, x + w, y + h)
    }

    private fun fileBounds(file: File): Rect? = runCatching {
        val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, opts)
        if (opts.outWidth > 0 && opts.outHeight > 0) Rect(0, 0, opts.outWidth, opts.outHeight) else null
    }.getOrNull()

    private fun sampleSize(longEdge: Int, maxEdge: Int): Int {
        if (longEdge <= 0 || maxEdge <= 0) return 1
        var sample = 1
        while (longEdge / (sample * 2) >= maxEdge) sample *= 2
        return sample
    }

    private fun scaleDown(bitmap: Bitmap, maxEdge: Int = THUMBNAIL_MAX_EDGE): Bitmap {
        val longEdge = maxOf(bitmap.width, bitmap.height)
        if (longEdge <= maxEdge) return bitmap
        val scale = maxEdge.toFloat() / longEdge
        val width = (bitmap.width * scale).roundToInt().coerceAtLeast(1)
        val height = (bitmap.height * scale).roundToInt().coerceAtLeast(1)
        val scaled = Bitmap.createScaledBitmap(bitmap, width, height, true)
        if (scaled !== bitmap) bitmap.recycle()
        return scaled
    }

    private fun decodeFileDownsampled(file: File, maxEdge: Int = THUMBNAIL_MAX_EDGE): ImageBitmap? = runCatching {
        val bounds = fileBounds(file) ?: return null
        val opts = BitmapFactory.Options().apply {
            inSampleSize = sampleSize(maxOf(bounds.width(), bounds.height()), maxEdge)
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        val bitmap = BitmapFactory.decodeFile(file.absolutePath, opts) ?: return null
        scaleDown(bitmap, maxEdge).asImageBitmap()
    }.getOrNull()

    private fun decodeAssetDownsampled(context: Context, path: String, maxEdge: Int = THUMBNAIL_MAX_EDGE): ImageBitmap? =
        runCatching {
            val bounds = context.assets.open(path).use { stream ->
                val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeStream(stream, null, opts)
                opts
            }
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            val opts = BitmapFactory.Options().apply {
                inSampleSize = sampleSize(maxOf(bounds.outWidth, bounds.outHeight), maxEdge)
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            val bitmap = context.assets.open(path).use { BitmapFactory.decodeStream(it, null, opts) } ?: return null
            scaleDown(bitmap, maxEdge).asImageBitmap()
        }.getOrNull()

    private fun decodeRegionFromFile(file: File, region: Rect, maxEdge: Int = THUMBNAIL_MAX_EDGE): ImageBitmap? =
        decodeRegion({ file.inputStream() }, region, maxEdge)

    private fun decodeRegionFromAsset(
        context: Context,
        path: String,
        region: Rect,
        maxEdge: Int = THUMBNAIL_MAX_EDGE,
    ): ImageBitmap? = decodeRegion({ context.assets.open(path) }, region, maxEdge)

    private fun decodeRegion(open: () -> InputStream, region: Rect, maxEdge: Int): ImageBitmap? =
        runCatching {
            val bounds = open().use { stream ->
                val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeStream(stream, null, opts)
                opts
            }
            val width = bounds.outWidth
            val height = bounds.outHeight
            if (width <= 0 || height <= 0) return null
            val x0 = region.left.coerceIn(0, width - 1)
            val y0 = region.top.coerceIn(0, height - 1)
            val x1 = region.right.coerceIn(x0 + 1, width)
            val y1 = region.bottom.coerceIn(y0 + 1, height)
            val clamped = Rect(x0, y0, x1, y1)
            val opts = BitmapFactory.Options().apply {
                inSampleSize = sampleSize(maxOf(clamped.width(), clamped.height()), maxEdge)
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            val stream = open()
            try {
                val decoder = BitmapRegionDecoder.newInstance(stream) ?: return null
                try {
                    val bitmap = decoder.decodeRegion(clamped, opts) ?: return null
                    scaleDown(bitmap, maxEdge).asImageBitmap()
                } finally {
                    decoder.recycle()
                }
            } finally {
                stream.close()
            }
        }.getOrNull()
}

@Composable
internal fun rememberSkinOptionThumbnail(slot: String, ref: String, component: JSONObject?): ImageBitmap? {
    val context = LocalContext.current
    val revision = SkinStudio.revision
    return produceState<ImageBitmap?>(null, context, slot, ref, revision) {
        value = withContext(Dispatchers.IO) {
            SkinThumbnailCache.load(context, slot, ref, component, revision)
        }
    }.value
}

private val wideSkinTileSlots = setOf(
    "note.slide_wide", "stage.judge_line", "stage.top_rings", "stage.guides",
    "stage.backdrop", "stage.panel", "stage.frame", "ui.chrome", "hud.style",
)

internal fun skinTileWidth(slot: String): Dp = if (slot in wideSkinTileSlots) 84.dp else 64.dp

@Composable
internal fun SkinSpriteTile(
    slot: String,
    ref: String,
    component: JSONObject? = null,
    selected: Boolean = false,
    onClick: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
    width: Dp = skinTileWidth(slot),
    height: Dp = 54.dp,
    showBadge: Boolean = true,
    contentPadding: Dp = if (width < 48.dp) 3.dp else 6.dp,
    containerColor: Color? = null,
) {
    val bitmap = rememberSkinOptionThumbnail(slot, ref, component)
    val shape = RoundedCornerShape(if (height <= 32.dp) 8.dp else 12.dp)
    val background = containerColor ?: if (selected) GameTheme.AmethystCore.copy(alpha = 0.44f) else Color(0xFF13192E)
    Box(
        modifier
            .size(width, height)
            .clip(shape)
            .background(background, shape)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier),
    ) {
        when {
            ref == "builtin#none" -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Icon(
                    imageVector = Icons.Rounded.Block,
                    contentDescription = null,
                    tint = Color.White.copy(alpha = 0.32f),
                    modifier = Modifier.size(minOf(width, height) * 0.42f),
                )
            }
            bitmap != null -> {
                if (slot == "stage.backdrop" || slot == "ui.chrome") {
                    Image(
                        bitmap = bitmap,
                        contentDescription = null,
                        modifier = Modifier.matchParentSize(),
                        contentScale = ContentScale.Crop,
                    )
                } else {
                    Box(
                        Modifier.fillMaxSize().padding(contentPadding),
                        contentAlignment = Alignment.Center,
                    ) {
                        Image(
                            bitmap = bitmap,
                            contentDescription = null,
                            modifier = Modifier.fillMaxSize(),
                            contentScale = ContentScale.Fit,
                        )
                    }
                }
            }
            else -> Box(
                Modifier.fillMaxSize().padding(contentPadding),
                contentAlignment = Alignment.Center,
            ) {
                SkinTileFallback(slot)
            }
        }
        if (selected && showBadge) {
            Box(
                Modifier
                    .align(Alignment.TopEnd)
                    .padding(4.dp)
                    .size(14.dp)
                    .background(GameTheme.GoldBright, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Check,
                    contentDescription = null,
                    tint = GameTheme.NocturneDeep,
                    modifier = Modifier.size(10.dp),
                )
            }
        }
    }
}

@Composable
private fun SkinTileFallback(slot: String) {
    val justPaint = remember {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.rgb(232, 210, 155)
            textAlign = Paint.Align.CENTER
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        }
    }
    Canvas(Modifier.fillMaxSize()) {
        val w = size.width
        val h = size.height
        if (w <= 0f || h <= 0f) return@Canvas
        if (slot in proceduralDefaultSlots) {
            drawRect(
                brush = Brush.verticalGradient(listOf(Color(0xFF20284A), Color(0xFF0B0F1E)), startY = 0f, endY = h),
                size = Size(w, h),
            )
            when (slot) {
                "stage.backdrop", "stage.panel" -> {
                    val laneWidth = w * 0.12f
                    val gap = w * 0.08f
                    var left = (w - laneWidth * 3f - gap * 2f) / 2f
                    repeat(3) {
                        drawRect(
                            color = Color(0xFFB866EB).copy(alpha = 0.22f),
                            topLeft = Offset(left, h * 0.12f),
                            size = Size(laneWidth, h * 0.76f),
                        )
                        left += laneWidth + gap
                    }
                }
                "stage.frame" -> {
                    val inset = minOf(w, h) * 0.09f
                    drawRoundRect(
                        color = Color(0xFFE8D29B).copy(alpha = 0.72f),
                        topLeft = Offset(inset, inset),
                        size = Size(w - inset * 2f, h - inset * 2f),
                        cornerRadius = CornerRadius(inset * 0.55f),
                        style = Stroke(width = (minOf(w, h) * 0.035f).coerceAtLeast(1.2f)),
                    )
                }
                else -> {
                    justPaint.textSize = h * 0.34f
                    val baseline = h / 2f - (justPaint.ascent() + justPaint.descent()) / 2f
                    drawContext.canvas.nativeCanvas.drawText("JUST", w / 2f, baseline, justPaint)
                }
            }
        } else {
            drawGenericFallback(slot)
        }
    }
}

private fun DrawScope.drawGenericFallback(slot: String) {
    val w = size.width
    val h = size.height
    val center = Offset(w / 2f, h / 2f)
    val radius = minOf(w, h) * 0.26f
    when {
        slot.startsWith("fx.") -> drawCircle(Color.White.copy(alpha = 0.22f), radius = radius, center = center)
        slot.startsWith("stage.") -> drawRoundRect(
            color = Color(0xFFE8D29B).copy(alpha = 0.5f),
            topLeft = Offset(w * 0.12f, center.y - h * 0.05f),
            size = Size(w * 0.76f, h * 0.1f),
            cornerRadius = CornerRadius(h * 0.05f),
        )
        else -> drawRoundRect(
            color = Color(0xFFB866EB).copy(alpha = 0.55f),
            topLeft = Offset(center.x - radius, center.y - radius),
            size = Size(radius * 2f, radius * 2f),
            cornerRadius = CornerRadius(radius * 0.35f),
        )
    }
}

/** Horizontal strip of real sprite thumbnails for mixing one slot. */
@Composable
internal fun SkinVisualChoices(
    slot: String,
    refs: List<String>,
    current: String,
    componentOf: (String) -> JSONObject?,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier.fillMaxWidth().fadingHorizontalScroll(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        refs.distinct().forEach { ref ->
            SkinSpriteTile(
                slot = slot,
                ref = ref,
                component = if (ref.isEmpty() || ref == DEFAULT_SKIN || ref == "builtin#none") null else componentOf(ref),
                selected = ref == current,
                onClick = { if (ref != current) onSelect(ref) },
            )
        }
    }
}

/** Borderless solid capsule choices used by non-visual slots and theme selection. */
@Composable
internal fun SkinPillChoices(
    values: List<String>,
    current: String,
    labelOf: (String) -> String,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier.fillMaxWidth().fadingHorizontalScroll(),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        values.distinct().forEach { ref ->
            val selected = ref == current
            val shape = RoundedCornerShape(50)
            Box(
                Modifier
                    .clip(shape)
                    .background(if (selected) GameTheme.AmethystCore.copy(alpha = 0.44f) else Color(0xFF13192E), shape)
                    .clickable { if (ref != current) onSelect(ref) }
                    .padding(horizontal = 12.dp, vertical = 7.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = labelOf(ref),
                    color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                    style = MaterialTheme.typography.labelMedium,
                    maxLines = 1,
                )
            }
        }
    }
}

/** One-row visual preview strip for pack and preset cards. */
@Composable
internal fun SkinPreviewStrip(items: List<SkinPreviewItem>, modifier: Modifier = Modifier) {
    if (items.isEmpty()) return
    Row(
        modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        items.forEach { item ->
            SkinSpriteTile(
                slot = item.slot,
                ref = item.ref,
                component = item.component,
                width = 52.dp,
                height = 38.dp,
                showBadge = false,
                contentPadding = 4.dp,
            )
        }
    }
}
