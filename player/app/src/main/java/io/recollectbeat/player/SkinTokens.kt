package io.recollectbeat.player

import android.graphics.Typeface
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.io.File
import java.util.WeakHashMap
import kotlin.math.roundToInt

internal data class SkinSlice(val left: Int, val top: Int, val right: Int, val bottom: Int)

internal class SkinTokens(
    private val data: JSONObject = JSONObject(),
    private val asset: (String) -> File? = { null },
) {
    private val colors = buildMap {
        for (obj in listOf(data, data.skinMap("colors"), data.skinMap("difficulty"))) {
            for (name in obj.skinKeys()) {
                val hex = obj.optString(name).removePrefix("#")
                if (hex.length != 6 && hex.length != 8) continue
                val rgb = hex.toLongOrNull(16) ?: continue
                put(name, Color(if (hex.length == 6) rgb or 0xff000000 else rgb))
            }
        }
    }
    private fun number(key: String, max: Float) = data.optDouble(key, Double.NaN).toFloat()
        .takeIf { it.isFinite() }?.coerceIn(0f, max)

    private fun face(key: String): Typeface? {
        val file = asset(data.optString(key, "")) ?: return null
        if (file.extension.lowercase() !in setOf("ttf", "otf") || file.length() !in 1..16_777_216L) return null
        return runCatching { Typeface.createFromFile(file) }.getOrNull()
    }

    val serif = face("font_serif")?.let { FontFamily(it) }
    val numericFace = face("font_numeric")
    val numeric = numericFace?.let { FontFamily(it) }
    val cardCorner = number("card_corner_dp", 64f)?.dp
    val buttonCorner = number("button_corner_dp", 64f)?.dp
    val borderWidth = number("border_width_dp", 6f)?.dp
    val panelAlpha = number("panel_alpha", 1f)
    val scrim = number("backdrop_scrim_alpha", 1f)
    val shadows = data.optBoolean("text_shadow_enabled", true)
    val slices = buildMap {
        val map = data.skinMap("nine_slice")
        for (key in map.skinKeys()) {
            val a = map.optJSONArray(key) ?: continue
            if (a.length() != 4 || (0..3).any { a.optInt(it, -1) !in 0..8192 }) continue
            put(key.substringAfterLast('/').removeSuffix(".png"), SkinSlice(a.getInt(0), a.getInt(1), a.getInt(2), a.getInt(3)))
        }
    }

    fun color(name: String, default: Color) = colors[name] ?: default
}

internal var skinTokens by mutableStateOf(SkinTokens())
    private set

private val bitmapNames = WeakHashMap<ImageBitmap, String>()

internal fun publishSkinTokens(tokens: SkinTokens) {
    skinTokens = tokens
}

internal fun nameSkinBitmap(image: ImageBitmap, key: String) {
    synchronized(bitmapNames) { bitmapNames[image] = key }
}

internal fun skinSlice(image: ImageBitmap): SkinSlice? =
    synchronized(bitmapNames) { bitmapNames[image] }?.let { skinTokens.slices[it] }

/** Preserve each edge in source pixels; proportionally shrink both caps for a tiny destination. */
internal fun sliceCuts(length: Int, start: Int, end: Int): IntArray {
    val sum = start + end
    if (sum <= length) return intArrayOf(0, start, length - end, length)
    val split = (length * start.toFloat() / sum).roundToInt()
    return intArrayOf(0, split, split, length)
}

internal fun DrawScope.drawSkinSlices(bitmap: ImageBitmap, caps: SkinSlice, alpha: Float): Boolean {
    if (caps.left + caps.right >= bitmap.width || caps.top + caps.bottom >= bitmap.height) return false
    val sx = sliceCuts(bitmap.width, caps.left, caps.right)
    val sy = sliceCuts(bitmap.height, caps.top, caps.bottom)
    val dx = sliceCuts(size.width.roundToInt(), caps.left, caps.right)
    val dy = sliceCuts(size.height.roundToInt(), caps.top, caps.bottom)
    for (row in 0..2) for (col in 0..2) {
        val w = dx[col + 1] - dx[col]
        val h = dy[row + 1] - dy[row]
        if (w == 0 || h == 0) continue
        drawImage(
            bitmap, IntOffset(sx[col], sy[row]), IntSize(sx[col + 1] - sx[col], sy[row + 1] - sy[row]),
            IntOffset(dx[col], dy[row]), IntSize(w, h), alpha = alpha,
        )
    }
    return true
}

/** Optional chrome for any named panel, independent of the legacy horizontal button renderer. */
@Composable
internal fun SkinPanelImage(name: String, modifier: Modifier = Modifier) {
    val image = uiBitmap(name) ?: return
    val slice = skinTokens.slices[name]
    Canvas(modifier) {
        if (slice == null || !drawSkinSlices(image, slice, 1f)) {
            drawImage(image, dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()))
        }
    }
}
