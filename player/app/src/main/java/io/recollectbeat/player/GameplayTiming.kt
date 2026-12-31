package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.json.JSONObject

internal fun errorFraction(errorX10: Int, rangeMs: Int) =
    (.5f + errorX10 / (20f * rangeMs.coerceIn(10, 500))).coerceIn(0f, 1f)

internal fun progressFraction(time: Int, duration: Int) =
    if (duration > 0) (time.toFloat() / duration).coerceIn(0f, 1f) else 0f

private fun deviationColor(delta: Int) = when {
    delta < -40 -> GameTheme.OpponentBlueLight
    delta > 40 -> GameTheme.LocalPinkLight
    else -> GameTheme.GoldBright
}

@Composable
internal fun TimingText(frame: GameplayFrame) {
    if (frame.samples == 0) return
    val last = if (frame.errorCount > 0) frame.errorX10(frame.errorCount - 1) else null
    HudLabel(
        stringResource(R.string.play_timing_hud, formatSignedMs(last?.div(10.0)), formatSignedMs(frame.meanX10 / 10.0), frame.samples),
        deviationColor(last ?: 0), 11,
    )
}

@Composable
internal fun TimingBar(frame: GameplayFrame, props: JSONObject?) {
    val rangeMs = props?.optInt("range_ms", 100) ?: 100
    val showUr = props?.optBoolean("show_ur", true) != false
    Column(
        Modifier.fillMaxSize(),
        verticalArrangement = Arrangement.spacedBy(2.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            HudLabel(stringResource(R.string.hud_early), GameTheme.OpponentBlueLight)
            Canvas(Modifier.weight(1f).height(13.dp)) {
                drawRoundRect(Color(0xB8060A16), cornerRadius = CornerRadius(3.dp.toPx()))
                val width = size.width
                val height = size.height
                drawLine(GameTheme.InkLight, Offset(width / 2f, 0f), Offset(width / 2f, height), 1.dp.toPx())
                val count = frame.errorCount
                for (i in 0 until count) {
                    val error = frame.errorX10(i)
                    val x = width * errorFraction(error, rangeMs)
                    drawLine(deviationColor(error).copy(alpha = .2f + .8f * (i + 1) / count),
                        Offset(x, height * .25f), Offset(x, height), 2.dp.toPx())
                }
                if (frame.samples > 0) {
                    drawCircle(GameTheme.Gold98, 2.5.dp.toPx(), Offset(width * errorFraction(frame.meanX10, rangeMs), height * .2f))
                }
            }
            HudLabel(stringResource(R.string.hud_late), GameTheme.LocalPinkLight)
        }
        if (showUr) {
            HudLabel("UR ${frame.urX10 / 10}.${frame.urX10 % 10}", GameTheme.InkLight)
        }
    }
}

@Composable
internal fun SongProgress(frame: GameplayFrame, props: JSONObject?) {
    val shape = props?.optString("shape")
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        if (shape == "remaining") {
            val seconds by remember(frame) {
                derivedStateOf { (frame.durationMs - frame.timeMs.coerceAtLeast(0)).coerceAtLeast(0) / 1000 }
            }
            HudLabel("${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}", GameTheme.InkLight)
        } else {
            Canvas(Modifier.fillMaxSize()) {
                val fraction = progressFraction(frame.timeMs, frame.durationMs)
                if (shape == "ring") {
                    drawCircle(GameTheme.GlassTrack, style = Stroke(2.dp.toPx()))
                    drawArc(GameTheme.GoldBright, -90f, fraction * 360f, false, style = Stroke(2.dp.toPx()))
                } else {
                    drawRect(GameTheme.GlassTrack)
                    drawRect(GameTheme.GoldBright, size = size.copy(width = size.width * fraction))
                }
            }
        }
    }
}
