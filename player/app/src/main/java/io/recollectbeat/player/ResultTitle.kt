package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics

/** K170. The magenta bitmap stays behind three two-step coloured overlays. */
@Composable
internal fun RecordBadge(startNs: Long, modifier: Modifier) {
    val ink = uiBitmap("record_word")
    val art = (0..3).map { uiBitmap("sc_newrecord_0$it", "result") }
    val tick = remember(startNs) { mutableIntStateOf(0) }
    LaunchedEffect(startNs) {
        while (true) withFrameNanos { now ->
            tick.intValue = (((now - startNs).coerceAtLeast(0L) * 60 / 1_000_000_000L) % 8).toInt()
        }
    }
    Box(modifier.semantics { contentDescription = "NEW RECORD" }) {
        @Composable
        fun Layer(index: Int) {
            val image = art[index] ?: ink ?: return
            Image(image, null, Modifier.matchParentSize(), contentScale = ContentScale.FillBounds,
                colorFilter = if (art[index] == null) ColorFilter.tint(recordColors[index]) else null)
        }
        Layer(3)
        val pose = tick.intValue / 2
        if (pose < 3) Layer(pose)
    }
}

private val recordColors = listOf(Color(0xFFFFD344), Color(0xFF81E847), Color(0xFF38DCFF), Color(0xFFF04CD5))

/** K155. The title occupies a 230x94 logical slot. The clear title glints for part
 * of its 180-step cycle. Failed keeps the same lettering throughout. */
@Composable
internal fun ResultTitle(clear: Boolean, label: String, startNs: Long, modifier: Modifier) {
    val image = uiBitmap(if (clear) "result_title_clear" else "result_title_failed")
    if (image == null) {
        Text(label, fontFamily = GameSerif, color = GameTheme.GoldBright)
        return
    }
    Box(modifier) {
        Image(image, label, Modifier.matchParentSize(), contentScale = ContentScale.FillBounds)
        if (clear) {
            val tick = remember(startNs) { mutableIntStateOf(0) }
            LaunchedEffect(startNs) {
                while (true) withFrameNanos { frame ->
                    val elapsed = (frame - startNs).coerceAtLeast(0L)
                    tick.intValue = ((elapsed % 3_000_000_000L) * 60 / 1_000_000_000L).toInt()
                }
            }
            Box(Modifier.matchParentSize().drawWithCache {
                val star = Path().apply {
                    moveTo(0f, -11f)
                    quadraticTo(1f, -1.5f, 9f, 0f)
                    quadraticTo(1.2f, 1.3f, 0f, 11f)
                    quadraticTo(-1.2f, 1.3f, -9f, 0f)
                    quadraticTo(-1f, -1.5f, 0f, -11f)
                    close()
                }
                onDrawBehind {
                    withTransform({ scale(size.width / 230f, size.height / 94f, Offset.Zero) }) {
                        for ((start, x, y) in clearGlints) {
                            val age = tick.intValue - start
                            if (age !in 1..29) continue
                            val fade = ((30 - age) / 20f).coerceAtMost(1f)
                            val radius = .7f * minOf(age / 10f, fade)
                            withTransform({
                                translate(x, y)
                                rotate(age * 1.5f, Offset.Zero)
                                scale(radius, radius, Offset.Zero)
                            }) {
                                drawPath(star, Color(0xFFFFF6CC), alpha = fade, blendMode = BlendMode.Plus)
                            }
                        }
                    }
                }
            })
        }
    }
}

private data class Glint(val frame: Int, val x: Float, val y: Float)

private val clearGlints = listOf(
    Glint(10, 29f, 40f), Glint(10, 87f, 51f),
    Glint(20, 118f, 12f), Glint(20, 137f, 51f),
    Glint(30, 16f, 80f), Glint(30, 163f, 52f),
    Glint(40, 184f, 51f),
)

private val rankNames = listOf("C", "B", "A", "AA", "AAA", "AAA+", "S")
private val triplePlusStars = listOf(Glint(0, 85f, 12f), Glint(10, 48f, 64f), Glint(22, 14f, 15f), Glint(32, 130f, 46f))
private val sRankStars = listOf(Glint(0, 84f, 15f), Glint(10, 50f, 49f), Glint(22, 18f, 25f), Glint(32, 122f, 44f))

// K171. AFP quantizes each opacity key to an unsigned byte.
private val rankPulse = intArrayOf(
    0, 8, 17, 25, 34, 42, 51, 59, 68, 76, 85, 93, 102, 110, 119,
    128, 135, 144, 152, 161, 169, 178, 186, 195, 203, 212, 220, 229, 237, 246,
    255, 246, 237, 228, 219, 210, 202, 193, 184, 175, 166, 157, 149, 140, 131,
    123, 114, 105, 97, 88, 79, 70, 61, 52, 44, 35, 26, 17, 8, 0,
)
private val rankStarAlpha = intArrayOf(
    255, 255, 255, 191, 128, 128, 128, 191, 255, 255, 255, 191, 128, 128, 128,
    191, 255, 255, 255, 191, 128, 128, 128, 191, 255, 255, 255, 191, 128, 128,
    128, 190, 255, 255, 255, 191, 128, 128, 128, 191, 255, 255, 255, 191, 128,
    128, 128, 191, 255, 255, 255, 191, 128, 128, 128, 255, 255, 128, 128, 128,
)

@Composable
internal fun ResultRank(label: String, startNs: Long, modifier: Modifier) {
    val index = rankNames.indexOf(label)
    val rank = if (index >= 0) uiBitmap("result_rank_l_0$index", "result") else null
    if (rank == null) {
        Text(label, modifier = modifier, fontFamily = GameSerif, color = GameTheme.GoldBright)
        return
    }
    if (index < 5) {
        Image(rank, label, modifier, contentScale = ContentScale.FillBounds)
        return
    }
    val star = uiBitmap("clear_star", "result")
    val tick = remember(startNs) { mutableIntStateOf(0) }
    LaunchedEffect(startNs) {
        while (true) withFrameNanos { now ->
            tick.intValue = ((((now - startNs).coerceAtLeast(0L) % 2_000_000_000L) * 60) / 1_000_000_000L).toInt()
        }
    }
    Canvas(modifier.semantics { contentDescription = label }) {
        val frame = tick.intValue
        withTransform({ scale(size.width / 140f, size.height / 70f, Offset.Zero) }) {
            val extent = IntSize(140, 70)
            drawImage(rank, dstSize = extent)
            if (frame < rankPulse.size && rankPulse[frame] > 0) {
                drawImage(rank, dstSize = extent, alpha = rankPulse[frame] / 255f, blendMode = BlendMode.Plus)
            }
            if (star != null) {
                for ((start, x, y) in if (index == 5) triplePlusStars else sRankStars) {
                    val age = frame - start
                    if (age !in 1..59) continue
                    val radius = minOf(1f, age / 10f, (60 - age) / 30f)
                    withTransform({
                        translate(x, y)
                        rotate(age * (90f / 59f), Offset.Zero)
                        scale(radius, radius, Offset.Zero)
                    }) {
                        drawImage(star, dstOffset = IntOffset(-11, -11), dstSize = IntSize(22, 22),
                            alpha = rankStarAlpha[age] / 255f, blendMode = BlendMode.Plus)
                    }
                }
            }
        }
    }
}
