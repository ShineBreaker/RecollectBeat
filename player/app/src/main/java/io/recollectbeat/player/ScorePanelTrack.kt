package io.recollectbeat.player

import android.graphics.Matrix
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import org.json.JSONObject

/** Placement of replacement content in result_score_00's 376 × 636 coordinate space. */
internal class ScoreSlot(val matrix: Matrix, val alpha: Float) {
    val projective = !matrix.isAffine
}
internal class ScorePanelFrame(val tick: Int, val slots: Map<String, ScoreSlot>)

internal class ScorePanelTrack(json: JSONObject) {
    private val period = json.getInt("period")
    private val repeatFrom = json.getInt("repeat_from")
    private val frames = json.getJSONArray("frames").let { rows ->
        List(rows.length()) { index ->
            val row = rows.getJSONObject(index)
            val slots = row.getJSONObject("slots")
            ScorePanelFrame(row.getInt("tick"), slots.keys().asSequence().associateWith { name ->
                val values = slots.getJSONArray(name)
                val matrix = Matrix().apply { setValues(FloatArray(9) { values.getDouble(it).toFloat() }) }
                ScoreSlot(matrix, values.getDouble(9).toFloat().coerceIn(0f, 1f))
            })
        }
    }

    val names = frames.flatMap { it.slots.keys }.toSet()
    val animated get() = frames.size > 1

    fun frameAt(elapsed: Long): ScorePanelFrame {
        val tick = if (elapsed < period) elapsed.toInt()
            else repeatFrom + ((elapsed - repeatFrom) % (period - repeatFrom)).toInt()
        val index = frames.binarySearchBy(tick) { it.tick }
        return frames[if (index >= 0) index else -index - 2]
    }
}

@Composable
internal fun rememberPanelFrame(track: ScorePanelTrack?, startNs: Long): State<ScorePanelFrame?> {
    val frame = remember(track, startNs) { mutableStateOf(track?.frameAt(0)) }
    LaunchedEffect(track, startNs) {
        if (track != null && track.animated) {
            while (true) withFrameNanos { time ->
                frame.value = track.frameAt((time - startNs).coerceAtLeast(0L) * 60L / 1_000_000_000L)
            }
        }
    }
    return frame
}
