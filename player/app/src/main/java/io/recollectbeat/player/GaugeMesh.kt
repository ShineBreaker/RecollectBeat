package io.recollectbeat.player

import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.BlendMode
import android.graphics.Canvas
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

internal enum class GaugeRole(val wire: Int, val sprite: String) {
    Clear(0, "cl_gauge"), Red(1, "jr_gauge_tubu_red"), Blue(2, "jr_gauge_tubu_blue"),
    Life(3, "reflesia_life_gauge_you"), RivalLife(4, "reflesia_life_gauge_rival"),
}

/** Each gauge owns its native sample buffer. A generation change cancels the entire mesh, not
 * just the first missing texture. Decode once off the UI thread, never in the draw callback. */
@Composable
internal fun rememberGaugeMesh(role: GaugeRole, enabled: Boolean): GaugeMesh? {
    if (!enabled) return null
    val context = LocalContext.current
    val revision = SkinStudio.revision
    var mesh by remember(role, revision) { mutableStateOf<GaugeMesh?>(null) }
    var refresh by remember(role, revision) { mutableIntStateOf(0) }
    LaunchedEffect(role, revision, refresh) {
        mesh = withContext(Dispatchers.IO) {
            val info = RbPlayer.nativeHudGaugeInfo(role.wire) ?: return@withContext null
            GaugeMesh.load(role, info, SkinStudio.atlasDir(context)) { refresh++ }
        }
    }
    return mesh
}

internal fun gaugeTextureDir(atlas: File, path: String): File {
    val root = atlas.resolve(path).canonicalFile
    require(root.toPath().startsWith(atlas.canonicalFile.resolve("anim").toPath()))
    return root
}

internal const val TRIANGLE_WORDS = 22

/** XY and UV have different reference rectangles. Do not clamp authored overhangs. */
internal fun projectGaugeTriangle(
    data: FloatArray, base: Int, width: Float, height: Float, textureWidth: Int, textureHeight: Int,
    xy: FloatArray, uv: FloatArray,
) {
    for (v in 0..2) {
        val p = base + 10 + 4 * v
        xy[2 * v] = data[p] * width
        xy[2 * v + 1] = data[p + 1] * height
        uv[2 * v] = data[p + 2] * textureWidth
        uv[2 * v + 1] = data[p + 3] * textureHeight
    }
}

private class GaugeTexture(val shader: BitmapShader, val width: Int, val height: Int)

internal class GaugeMesh private constructor(
    private val role: GaugeRole,
    private val generation: Long,
    private val data: FloatArray,
    private val textures: Array<GaugeTexture>,
    private val invalidate: () -> Unit,
) {
    private val xy = FloatArray(6)
    private val uv = FloatArray(6)
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG).apply { color = android.graphics.Color.WHITE }
    private val matrix = FloatArray(20)
    private var expired = false
    private var hasFilter = false

    /** 0 triangles is an authored empty frame, unlike -1 (stale generation). */
    fun draw(scope: DrawScope, value: Int): Boolean {
        if (expired) return false
        val count = RbPlayer.nativeSampleHudGauge(role.wire, generation, value.coerceIn(0, 1000), data)
        if (count !in 0..data.size / TRIANGLE_WORDS) {
            expired = true
            invalidate()
            return false
        }
        val canvas = scope.drawContext.canvas.nativeCanvas
        for (i in 0 until count) {
            val base = i * TRIANGLE_WORDS
            val texture = textures.getOrNull(data[base].toInt())
            paint.shader = texture?.shader
            paint.blendMode = when (data[base + 1].toInt()) {
                8 -> BlendMode.PLUS
                3 -> BlendMode.MULTIPLY
                4 -> BlendMode.SCREEN
                else -> BlendMode.SRC_OVER
            }
            updateFilter(base)
            projectGaugeTriangle(data, base, scope.size.width, scope.size.height,
                texture?.width ?: 1, texture?.height ?: 1, xy, uv)
            canvas.drawVertices(
                Canvas.VertexMode.TRIANGLES, 6, xy, 0, if (texture != null) uv else null, 0,
                null, 0, null, 0, 0, paint,
            )
        }
        return true
    }

    private fun updateFilter(base: Int) {
        var changed = !hasFilter
        var identity = true
        for (c in 0..3) {
            val mul = data[base + 2 + c]
            val add = data[base + 6 + c] * 255f
            if (mul != 1f || add != 0f) identity = false
            if (matrix[c * 6] != mul || matrix[c * 5 + 4] != add) changed = true
            matrix[c * 6] = mul
            matrix[c * 5 + 4] = add
        }
        if (changed) paint.colorFilter = if (identity) null else ColorMatrixColorFilter(matrix)
        hasFilter = true
    }

    companion object {
        fun load(role: GaugeRole, info: String, atlas: File, invalidate: () -> Unit): GaugeMesh? = runCatching {
            val json = JSONObject(info)
            val capacity = json.getInt("maxFloats")
            require(capacity in 0..1_048_576)
            val root = gaugeTextureDir(atlas, json.optString("textureDir", "anim/textures/gmparts"))
            val names = json.getJSONArray("textures")
            var pixels = 0L
            val textures = Array(names.length()) { index ->
                val file = root.resolve(names.getString(index) + ".png").canonicalFile
                require(file.parentFile == root)
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.path, bounds)
                require(bounds.outWidth > 0 && bounds.outHeight > 0)
                pixels += bounds.outWidth.toLong() * bounds.outHeight
                require(pixels <= 8_388_608)
                val bitmap = requireNotNull(BitmapFactory.decodeFile(file.path))
                GaugeTexture(BitmapShader(bitmap, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP), bitmap.width, bitmap.height)
            }
            GaugeMesh(role, json.getLong("generation"), FloatArray(capacity), textures, invalidate)
        }.getOrNull()
    }
}
