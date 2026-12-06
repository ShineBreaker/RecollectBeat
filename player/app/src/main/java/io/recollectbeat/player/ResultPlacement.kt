package io.recollectbeat.player

import android.graphics.Matrix
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.unit.Dp
import kotlin.math.atan2
import kotlin.math.hypot

/** K185. The three ordinary panels are children of named movie centres in result/result. */
@Composable
internal fun ResultPlacement(
    track: ScorePanelTrack?, frame: ScorePanelFrame?, name: String, unit: Dp,
    x: Int, y: Int, width: Int, height: Int, content: @Composable () -> Unit,
) {
    val slot = frame?.slots?.get(name)
    if (slot == null && track?.names?.contains(name) == true) return
    val opacity = slot?.alpha ?: 1f
    if (opacity <= 0f) return
    val m = remember(slot) { slot?.let { FloatArray(9).also(it.matrix::getValues) } }
    val w = m?.get(8) ?: 1f
    if (w == 0f) return
    val cx = m?.let { it[2] / w } ?: x.toFloat()
    val cy = m?.let { it[5] / w } ?: y.toFloat()
    val bounds = Modifier.offset(unit * (cx - width / 2f), unit * (cy - height / 2f))
        .size(unit * width, unit * height)
    if (m == null) {
        // K189. Both stock H/WH locators have the authored scale 1034/1024.
        val hardOrb = name == "main_dif_h" || name == "main_dif_wh"
        Box(if (hardOrb) bounds.graphicsLayer { scaleX = 1.009765625f; scaleY = scaleX } else bounds) { content() }
        return
    }
    val px = m[6] / w
    val py = m[7] / w
    val a = m[0] / w - cx * px
    val b = m[3] / w - cy * px
    val c = m[1] / w - cx * py
    val d = m[4] / w - cy * py
    // Two rotations and a signed scale preserve shear and reflections on both the
    // painted card and its Compose hit targets. Pure translation needs no layers.
    var transformed = bounds
    if (a != 1f || b != 0f || c != 0f || d != 1f || opacity != 1f) {
        val sum = atan2(b - c, a + d)
        val difference = atan2(b + c, a - d)
        val outer = Math.toDegrees(((sum + difference) * .5f).toDouble()).toFloat()
        val inner = Math.toDegrees(((sum - difference) * .5f).toDouble()).toFloat()
        val positive = hypot(a + d, b - c)
        val negative = hypot(a - d, b + c)
        transformed = transformed.graphicsLayer {
            alpha = opacity
            rotationZ = outer
            scaleX = (positive + negative) * .5f
            scaleY = (positive - negative) * .5f
        }.graphicsLayer { rotationZ = inner }
    }
    if (px != 0f || py != 0f) {
        val perspective = remember(px, py) { Matrix() }
        transformed = transformed.drawWithContent {
            val scale = unit.toPx()
            val canvas = drawContext.canvas.nativeCanvas
            canvas.save()
            canvas.translate(center.x, center.y)
            perspective.setValues(floatArrayOf(1f, 0f, 0f, 0f, 1f, 0f, px / scale, py / scale, 1f))
            canvas.concat(perspective)
            canvas.translate(-center.x, -center.y)
            drawContent()
            canvas.restore()
        }
    }
    Box(transformed) { content() }
}
