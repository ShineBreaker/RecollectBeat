package io.recollectbeat.player

import android.content.Context
import android.graphics.BitmapFactory
import android.util.Log
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import kotlin.math.roundToInt

private const val ATLAS_TAG = "RecollectBeat"

/** Sprite rectangle inside the skin atlas coordinate space (pixels in `atlas.json`). */
internal data class SpriteRect(val x: Int, val y: Int, val w: Int, val h: Int)

/** Parsed metadata from `atlas.json`, decoupled from Android Bitmaps for JVM unit testing. */
internal data class ParsedAtlas(
    val width: Int,
    val height: Int,
    val sprites: Map<String, SpriteRect>,
    val roles: Map<String, String>,
)

/** Active playfield atlas bitmap paired with its parsed sprite/role dictionary. */
internal data class LoadedPlayfieldSkin(
    val atlas: ImageBitmap,
    val parsed: ParsedAtlas,
    val isImported: Boolean,
)

/**
 * Dual-atlas bundle mirroring `crates/rbrender`: optional imported [primary] layered above the
 * permanent bundled [fallback] (`assets/skin/atlas.{png,json}`).
 */
internal data class PlayfieldSkinBundle(
    val primary: LoadedPlayfieldSkin?,
    val fallback: LoadedPlayfieldSkin?,
    val preview: SkinPreview? = null,
)

/** Pure resolution helper (unit-tested on JVM): tries [primary] then [fallback]. */
internal fun resolveBundledSprite(
    primary: ParsedAtlas?,
    fallback: ParsedAtlas?,
    role: String,
    fallbackSprite: String? = PLAYFIELD_FALLBACKS[role],
): Pair<Boolean, SpriteRect>? {
    primary?.resolveSprite(role, fallbackSprite)?.let { return true to it }
    fallback?.resolveSprite(role, fallbackSprite)?.let { return false to it }
    return null
}

/** Validates that every declared sprite rect lies inside `[0, width] × [0, height]`. */
internal fun isValidAtlasManifest(parsed: ParsedAtlas): Boolean {
    if (parsed.width <= 0 || parsed.height <= 0) return false
    return parsed.sprites.values.all { s ->
        s.w > 0 && s.h > 0 &&
            s.x >= 0 && s.y >= 0 &&
            s.x.toLong() + s.w.toLong() <= parsed.width.toLong() &&
            s.y.toLong() + s.h.toLong() <= parsed.height.toLong()
    }
}

/**
 * Role-to-arcade-sprite fallback table mirroring `define_hot_roles!` in
 * `crates/rbrender/src/renderer/skin.rs` so both bundled and third-party skins resolve.
 */
internal val PLAYFIELD_FALLBACKS: Map<String, String> = mapOf(
    "tap_local" to "obj_normal_red",
    "tap_opponent" to "obj_normal_blue",
    "top_local" to "obj_top_red",
    "top_opponent" to "obj_top_blue",
    "wide_small_local" to "obj_bigbang_small_red",
    "wide_small_opponent" to "obj_bigbang_small_blue",
    "long_head_local" to "long_head_red",
    "long_head_opponent" to "long_head_blue",
    "vo_local" to "vo_local",
    "vo_opponent" to "vo_opponent",
    "vo_gold_local" to "vo_gold_local",
    "vo_gold_opponent" to "vo_gold_opponent",
    "long_head_vo_local" to "long_head_vo_local",
    "long_head_vo_opponent" to "long_head_vo_opponent",
    "slider_left_local" to "slider_left_local",
    "slider_left_opponent" to "slider_left_opponent",
    "slider_right_local" to "slider_right_local",
    "slider_right_opponent" to "slider_right_opponent",
    "slider_up_local" to "slider_up_local",
    "slider_up_opponent" to "slider_up_opponent",
    "slider_body" to "slider_body",
    "slider_end_local" to "slider_end_local",
    "slider_end_opponent" to "slider_end_opponent",
    "long_body_local" to "long_body_red",
    "long_body_opponent" to "long_body_blue",
    "long_tail_local" to "long_tail_red",
    "long_tail_opponent" to "long_tail_blue",
    "long_tail_bg_local" to "long_tail_bg_red",
    "long_tail_bg_opponent" to "long_tail_bg_blue",
    "douji_ring" to "eff_douji_normal",
    "douji_ring_classic" to "eff_douji_classic",
    "collection_ring" to "ef_jc_ring",
    "judge_line_local" to "line_normal_red",
    "judge_bg_local" to "line_normal_red_bg",
    "judge_line_opponent" to "line_normal_blue",
    "judge_bg_opponent" to "line_normal_blue_bg",
    "sub_line" to "sub_line",
    "line_top_parts" to "line_top_parts",
    "line_top_red" to "line_top_red",
    "line_top_blue" to "line_top_blue",
    "line_top_red_mark_you" to "line_top_red_mark_you",
    "line_top_blue_mark_you" to "line_top_blue_mark_you",
    "line_top_eff" to "line_top_eff",
    "top_assist_bg" to "top_assist_bg",
    "top_assist_line" to "top_assist_line",
    "hit_sparks" to "hit_sparks",
    "hit_column" to "hit_column",
    "slide_burst_flash" to "slide_burst_flash",
    "hold_loop_ring" to "hold_loop_ring",
    "hud_digits" to "hud_digits",
    "judge_just_00" to "judge_just_00",
)

/** Parses `atlas.json` safely; returns null on malformed JSON or invalid atlas dimensions. */
internal fun parsePlayfieldAtlasJson(jsonText: String): ParsedAtlas? = runCatching {
    val root = JSONObject(jsonText)
    val atlasObj = root.optJSONObject("atlas") ?: return@runCatching null
    val width = atlasObj.optInt("width", 0)
    val height = atlasObj.optInt("height", 0)
    if (width <= 0 || height <= 0) return@runCatching null

    val sprites = HashMap<String, SpriteRect>()
    val spritesObj = root.optJSONObject("sprites")
    if (spritesObj != null) {
        val keys = spritesObj.keys()
        while (keys.hasNext()) {
            val name = keys.next()
            val entry = spritesObj.optJSONObject(name) ?: continue
            val w = entry.optInt("w", 0)
            val h = entry.optInt("h", 0)
            if (w > 0 && h > 0) {
                sprites[name] = SpriteRect(
                    x = entry.optInt("x", 0),
                    y = entry.optInt("y", 0),
                    w = w,
                    h = h,
                )
            }
        }
    }

    val roles = HashMap<String, String>()
    val rolesObj = root.optJSONObject("roles")
    if (rolesObj != null) {
        val keys = rolesObj.keys()
        while (keys.hasNext()) {
            val role = keys.next()
            val target = rolesObj.optString(role, "")
            if (target.isNotEmpty()) roles[role] = target
        }
    }

    ParsedAtlas(width = width, height = height, sprites = sprites, roles = roles)
}.getOrNull()

/**
 * Resolves a role name to its sprite rectangle:
 * `roles[role]` → `sprites[target]`, then `sprites[role]`, then `fallbackSprite`.
 */
internal fun ParsedAtlas.resolveSprite(role: String, fallbackSprite: String? = PLAYFIELD_FALLBACKS[role]): SpriteRect? {
    roles[role]?.let { target ->
        sprites[target]?.let { return it }
    }
    sprites[role]?.let { return it }
    if (fallbackSprite != null) {
        sprites[fallbackSprite]?.let { return it }
    }
    return null
}

/**
 * Maps a JSON sprite rect into the decoded bitmap's pixel coordinates and clamps strictly
 * inside `[0, bmpW] × [0, bmpH]` so downsampled/odd-sized atlases never crash `drawImage`.
 */
internal fun scaleSpriteRect(
    rect: SpriteRect,
    jsonW: Int,
    jsonH: Int,
    bmpW: Int,
    bmpH: Int,
): Pair<IntOffset, IntSize> {
    if (jsonW <= 0 || jsonH <= 0 || bmpW <= 0 || bmpH <= 0) {
        return IntOffset.Zero to IntSize(1, 1)
    }
    val sx = bmpW.toDouble() / jsonW.toDouble()
    val sy = bmpH.toDouble() / jsonH.toDouble()
    val x0 = (rect.x * sx).roundToInt().coerceIn(0, (bmpW - 1).coerceAtLeast(0))
    val y0 = (rect.y * sy).roundToInt().coerceIn(0, (bmpH - 1).coerceAtLeast(0))
    val x1 = ((rect.x + rect.w) * sx).roundToInt().coerceIn(x0 + 1, bmpW)
    val y1 = ((rect.y + rect.h) * sy).roundToInt().coerceIn(y0 + 1, bmpH)
    return IntOffset(x0, y0) to IntSize((x1 - x0).coerceAtLeast(1), (y1 - y0).coerceAtLeast(1))
}

/** Cache for the active playfield atlas and imported stage animation preview textures. */
internal object PlayfieldSkinCache {
    var revision by mutableIntStateOf(0)
        private set

    @Volatile
    private var cachedSkin: PlayfieldSkinBundle? = null
    private val stageTextures = HashMap<String, ImageBitmap?>()

    /** Drops all cached playfield/stage preview textures so a newly imported skin takes effect immediately. */
    @Synchronized
    fun clear() {
        cachedSkin = null
        synchronized(stageTextures) { stageTextures.clear() }
        revision++
    }

    @Synchronized
    fun loadSkin(context: Context): PlayfieldSkinBundle? {
        cachedSkin?.let { return it }
        val appContext = context.applicationContext
        val bundled = tryLoadBundled(appContext)
        val imported = tryLoadImported(appContext)
        val loaded = if (imported != null || bundled != null) {
            PlayfieldSkinBundle(primary = imported, fallback = bundled, preview = SkinPreview(SkinStudio.active(context)))
        } else {
            null
        }
        cachedSkin = loaded
        return loaded
    }

    private fun tryLoadImported(context: Context): LoadedPlayfieldSkin? {
        val dir = SkinStudio.atlasDir(context)
        val png = File(dir, "atlas.png")
        val json = File(dir, "atlas.json")
        if (!png.isFile || !json.isFile) return null
        return runCatching {
            val parsed = parsePlayfieldAtlasJson(json.readText()) ?: return null
            if (!isValidAtlasManifest(parsed)) return null
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(png.absolutePath, bounds)
            if (bounds.outWidth != parsed.width || bounds.outHeight != parsed.height) return null
            val bitmap = decodeAtlasDownsampled(
                readBounds = { opts -> BitmapFactory.decodeFile(png.absolutePath, opts) },
                decode = { opts -> BitmapFactory.decodeFile(png.absolutePath, opts) },
            ) ?: return null
            LoadedPlayfieldSkin(bitmap.asImageBitmap(), parsed, isImported = true)
        }.onFailure {
            Log.w(ATLAS_TAG, "preview imported atlas unreadable: ${it.message}")
        }.getOrNull()
    }

    private fun tryLoadBundled(context: Context): LoadedPlayfieldSkin? = runCatching {
        val jsonText = context.assets.open("skin/atlas.json").bufferedReader().use { it.readText() }
        val parsed = parsePlayfieldAtlasJson(jsonText) ?: return null
        val bytes = context.assets.open("skin/atlas.png").use { it.readBytes() }
        val bitmap = decodeAtlasDownsampled(
            readBounds = { opts -> BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts) },
            decode = { opts -> BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts) },
        ) ?: return null
        LoadedPlayfieldSkin(bitmap.asImageBitmap(), parsed, isImported = false)
    }.onFailure {
        Log.w(ATLAS_TAG, "preview bundled atlas unreadable: ${it.message}")
    }.getOrNull()

    private fun decodeAtlasDownsampled(
        readBounds: (BitmapFactory.Options) -> android.graphics.Bitmap?,
        decode: (BitmapFactory.Options) -> android.graphics.Bitmap?,
    ): android.graphics.Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        readBounds(bounds)
        val longEdge = maxOf(bounds.outWidth, bounds.outHeight)
        var sample = 1
        // Keep preview atlas memory modest (~4 MB) while retaining crisp visuals on mobile screens.
        while (longEdge / sample > 2048) sample *= 2
        val opts = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = android.graphics.Bitmap.Config.ARGB_8888
        }
        return decode(opts)
    }

    @Synchronized
    fun loadStageTexture(context: Context, prefix: String, styleIndex: Int): ImageBitmap? {
        val slot = if (prefix == "gmbg") "stage.backdrop" else "stage.frame"
        val archiveName = SkinStudio.stageArchive(slot, if (styleIndex < 0) "" else "%s_%02d".format(prefix, styleIndex))
        if (archiveName.isEmpty()) {
            if (slot != "stage.backdrop") return null
            val file = SkinStudio.stageBackdropImage(context) ?: return null
            val cacheKey = file.path
            synchronized(stageTextures) {
                if (stageTextures.containsKey(cacheKey)) return stageTextures[cacheKey]
            }
            val image = runCatching {
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.absolutePath, bounds)
                val longEdge = maxOf(bounds.outWidth, bounds.outHeight)
                if (longEdge <= 0) return@runCatching null
                var sample = 1
                while (longEdge / sample > 768) sample *= 2
                val opts = BitmapFactory.Options().apply { inSampleSize = sample }
                BitmapFactory.decodeFile(file.absolutePath, opts)?.asImageBitmap()
            }.getOrNull()
            synchronized(stageTextures) { stageTextures[cacheKey] = image }
            return image
        }
        synchronized(stageTextures) {
            if (stageTextures.containsKey(archiveName)) return stageTextures[archiveName]
        }
        val decoded = runCatching {
            val dir = SkinStudio.textures(context, archiveName, slot)
            if (!dir.isDirectory) return@runCatching null
            val pngs = dir.listFiles()?.filter { it.isFile && it.extension.equals("png", ignoreCase = true) }
                .orEmpty()
            if (pngs.isEmpty()) return@runCatching null

            var bestFile: File? = null
            var bestScore = -1L
            var bestW = 0
            var bestH = 0
            for (file in pngs) {
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.absolutePath, bounds)
                val area = bounds.outWidth.toLong() * bounds.outHeight.toLong()
                if (area <= 0L) continue
                val lower = file.nameWithoutExtension.lowercase()
                val preferred = lower.contains("bg") || lower.contains("base") || lower.contains("frame")
                val score = if (preferred && area >= 64_000L) area * 2L else area
                if (score > bestScore) {
                    bestScore = score
                    bestFile = file
                    bestW = bounds.outWidth
                    bestH = bounds.outHeight
                }
            }
            val chosen = bestFile ?: return@runCatching null
            val longEdge = maxOf(bestW, bestH)
            var sample = 1
            while (longEdge / (sample * 2) >= 768) sample *= 2
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            BitmapFactory.decodeFile(chosen.absolutePath, opts)?.asImageBitmap()
        }.getOrNull()
        synchronized(stageTextures) { stageTextures[archiveName] = decoded }
        return decoded
    }
}

@Composable
internal fun rememberPlayfieldSkin(): PlayfieldSkinBundle? {
    val context = LocalContext.current
    val rev = PlayfieldSkinCache.revision
    return produceState<PlayfieldSkinBundle?>(initialValue = null, context, rev) {
        value = withContext(Dispatchers.IO) { PlayfieldSkinCache.loadSkin(context) }
    }.value
}

@Composable
internal fun rememberStageAnimTexture(prefix: String, styleIndex: Int): ImageBitmap? {
    val context = LocalContext.current
    val rev = PlayfieldSkinCache.revision
    return produceState<ImageBitmap?>(initialValue = null, context, prefix, styleIndex, rev) {
        value = withContext(Dispatchers.IO) {
            PlayfieldSkinCache.loadStageTexture(context, prefix, styleIndex)
        }
    }.value
}

@Composable
internal fun rememberJudgeJustTexture(): ImageBitmap? =
    uiBitmap("judge_just_00", "gmparts")

/** Draws a sprite (resolving primary imported atlas, then bundled built-in fallback) centred at `(cx, cy)`. */
internal fun DrawScope.drawSkinSprite(
    skin: PlayfieldSkinBundle,
    role: String,
    cx: Float,
    cy: Float,
    dstW: Float,
    dstH: Float,
    alpha: Float = 1f,
    rotationDeg: Float = 0f,
    additive: Boolean = false,
    cellCols: Int = 1,
    cellRows: Int = 1,
    cellCol: Int = 0,
    cellRow: Int = 0,
    colorFilter: ColorFilter? = null,
    fitBounds: Boolean = false,
): Boolean {
    val resolved = resolveBundledSprite(skin.primary?.parsed, skin.fallback?.parsed, role) ?: return false
    val (usePrimary, rect) = resolved
    val active = (if (usePrimary) skin.primary else skin.fallback) ?: return false
    val (baseOffset, baseSize) = scaleSpriteRect(
        rect = rect,
        jsonW = active.parsed.width,
        jsonH = active.parsed.height,
        bmpW = active.atlas.width,
        bmpH = active.atlas.height,
    )
    val cols = cellCols.coerceAtLeast(1)
    val rows = cellRows.coerceAtLeast(1)
    val col = cellCol.coerceIn(0, cols - 1)
    val row = cellRow.coerceIn(0, rows - 1)
    val cw = (baseSize.width / cols).coerceAtLeast(1)
    val ch = (baseSize.height / rows).coerceAtLeast(1)
    val sx = (baseOffset.x + col * cw).coerceIn(0, (active.atlas.width - 1).coerceAtLeast(0))
    val sy = (baseOffset.y + row * ch).coerceIn(0, (active.atlas.height - 1).coerceAtLeast(0))
    val sw = cw.coerceIn(1, (active.atlas.width - sx).coerceAtLeast(1))
    val sh = ch.coerceIn(1, (active.atlas.height - sy).coerceAtLeast(1))

    val metric = skin.preview?.metrics?.get(role)
    var scaledW = dstW * (metric?.width ?: 1f)
    var scaledH = dstH * (metric?.height ?: 1f)
    if (metric == null && kotlin.math.abs(dstW - dstH) < 0.5f && sw != sh) {
        val ratio = minOf(dstW / sw.toFloat(), dstH / sh.toFloat())
        scaledW = sw * ratio
        scaledH = sh * ratio
    }
    if (fitBounds && (scaledW > dstW || scaledH > dstH) && scaledW > 0f && scaledH > 0f) {
        val fit = minOf(dstW / scaledW, dstH / scaledH)
        scaledW *= fit
        scaledH *= fit
    }
    val dw = scaledW.roundToInt().coerceAtLeast(1)
    val dh = scaledH.roundToInt().coerceAtLeast(1)
    val blend = if (metric?.additive ?: additive) BlendMode.Plus else BlendMode.SrcOver
    val quality = if (metric?.nearest == true) androidx.compose.ui.graphics.FilterQuality.None else androidx.compose.ui.graphics.FilterQuality.Low
    val drawAlpha = alpha.coerceIn(0f, 1f)
    if (drawAlpha <= 0f) return true

    if (rotationDeg != 0f) {
        withTransform({
            rotate(degrees = rotationDeg, pivot = Offset(cx, cy))
        }) {
            drawImage(
                image = active.atlas,
                srcOffset = IntOffset(sx, sy),
                srcSize = IntSize(sw, sh),
                dstOffset = IntOffset((cx - dw / 2f).roundToInt(), (cy - dh / 2f).roundToInt()),
                dstSize = IntSize(dw, dh),
                alpha = drawAlpha,
                blendMode = blend,
                filterQuality = quality,
                colorFilter = colorFilter,
            )
        }
    } else {
        drawImage(
            image = active.atlas,
            srcOffset = IntOffset(sx, sy),
            srcSize = IntSize(sw, sh),
            dstOffset = IntOffset((cx - dw / 2f).roundToInt(), (cy - dh / 2f).roundToInt()),
            dstSize = IntSize(dw, dh),
            alpha = drawAlpha,
            blendMode = blend,
            filterQuality = quality,
            colorFilter = colorFilter,
        )
    }
    return true
}
