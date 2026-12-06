package io.recollectbeat.player

import android.graphics.Matrix
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import kotlin.math.abs

private fun slotMatrix(track: ScorePanelTrack?, frame: ScorePanelFrame?, name: String, x: Float, y: Float): Matrix? {
    val slot = frame?.slots?.get(name)
    if (slot != null) return slot.matrix.takeIf { slot.alpha > 0f }
    if (name in track?.names.orEmpty()) return null
    return Matrix().apply { setTranslate(x, y) }
}

/** Canvas perspective is invisible to Compose hit testing. Invert the same
 * card and button matrices for a projected skin, in cabinet coordinates. */
@Composable
internal fun rememberResultButtons(
    root: ScorePanelTrack?, rootFrame: ScorePanelFrame?, music: ScorePanelTrack?, musicFrame: ScorePanelFrame?,
    back: () -> Unit, retry: () -> Unit,
): Modifier {
    val projected = rootFrame?.slots?.get("music")?.projective == true ||
        musicFrame?.slots?.get("result_next_bt")?.projective == true
    if (!projected) return Modifier
    val inverse by rememberUpdatedState(remember(root, rootFrame, music, musicFrame) {
        val panel = slotMatrix(root, rootFrame, "music", 384f, 247f)
        val button = slotMatrix(music, musicFrame, "result_next_bt", 616f, 207f)
        if (panel == null || button == null) null else Matrix(panel).run {
            preTranslate(-376f, -135f)
            preConcat(button)
            Matrix().takeIf { invert(it) }
        }
    })
    val onBack by rememberUpdatedState(back)
    val onRetry by rememberUpdatedState(retry)
    return Modifier.pointerInput(Unit) {
        fun buttonAt(position: Offset): Int {
            val x = position.x * 768f / size.width
            val y = position.y * 1360f / size.height
            if (abs(x - 570f) <= 120f && abs(y - 1145f) <= 45f) return 2
            val point = floatArrayOf(x, y)
            inverse?.mapPoints(point) ?: return 0
            return if (abs(point[0]) <= 120f && abs(point[1]) <= 45f) 1 else 0
        }
        awaitEachGesture {
            val first = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            val button = buttonAt(first.position)
            first.consume()
            var tap = true
            do {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == first.id } ?: break
                tap = tap && event.changes.size == 1 &&
                    (change.position - first.position).getDistance() <= viewConfiguration.touchSlop
                event.changes.forEach { it.consume() }
                if (!change.pressed && tap && button == buttonAt(change.position)) {
                    if (button == 1) onBack() else if (button == 2) onRetry()
                }
            } while (event.changes.any { it.pressed })
        }
    }
}
