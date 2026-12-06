package io.recollectbeat.player

import android.graphics.SurfaceTexture
import android.view.Surface
import android.view.TextureView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import java.util.concurrent.atomic.AtomicLong
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.roundToInt

/** The movie covers the whole result panel while its own 60 Hz root plays once (K155/K158). */
@Composable
internal fun ResultEntrance(state: HudState, card: @Composable BoxScope.(Int) -> Unit) {
    val clock = remember(state.resultStartNs) { mutableIntStateOf(0) }
    val duration = state.entranceFrames.takeIf { it > 0 } ?: 120
    val end = state.entranceLead + duration
    LaunchedEffect(state.resultStartNs, end, state.entranceSkipped) {
        while (!state.entranceSkipped && clock.intValue < end) {
            withFrameNanos { time ->
                clock.intValue = (((time - state.resultStartNs).coerceAtLeast(0L) * 60L) / 1_000_000_000L)
                    .coerceAtMost(end.toLong()).toInt()
            }
        }
    }
    val playing by remember(state.resultStartNs, state.entranceSkipped, end) {
        derivedStateOf { !state.entranceSkipped && clock.intValue < end }
    }
    Box(Modifier.fillMaxSize().graphicsLayer {
        // 0x10077c20 fades the frozen field over the result in 8-bit alpha.
        val remaining = if (state.entranceSkipped) 0 else 40 - clock.intValue.coerceIn(0, 40)
        alpha = (255 - remaining * 255 / 40) / 255f
    }) {
        // Even a target of 19 has settled after nineteen updates (0x10065bb0).
        val numberTick by remember(clock, state.entranceSkipped) {
            derivedStateOf { if (state.entranceSkipped) 19 else clock.intValue.coerceAtMost(19) }
        }
        Box(Modifier.fillMaxSize().then(if (playing) Modifier.clearAndSetSemantics {} else Modifier)) { card(numberTick) }
        if (playing) {
            BackHandler { RbPlayer.nativeSkipResultEntrance() }
            Box(Modifier.fillMaxSize()) {
                if (state.entranceFrames > 0) {
                    ResultMovieSurface(ResultSlot.Entrance, Modifier.fillMaxSize())
                } else {
                    BuiltinEntrance(state.normalClear) { (clock.intValue - state.entranceLead).coerceAtLeast(0) }
                }
                Box(Modifier.fillMaxSize().clickable(
                    interactionSource = null,
                    indication = null,
                    onClickLabel = "跳过结算动画",
                    onClick = RbPlayer::nativeSkipResultEntrance,
                ))
            }
        }
    }
}

internal enum class ResultSlot { Rank, Record, Title, RivalRank, Entrance, DifficultyLight }

private val resultSurfaceOwners = AtomicLong()

/** Each slot composites its transparent movie over the actual card artwork. */
@Composable
internal fun ResultMovieSurface(slot: ResultSlot, modifier: Modifier, label: String? = null) {
    val semantics = if (label == null) Modifier else Modifier.semantics { contentDescription = label }
    AndroidView(modifier = modifier.then(semantics), factory = { context ->
        val owner = resultSurfaceOwners.incrementAndGet()
        TextureView(context).apply {
            isOpaque = false
            surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
                    val surface = Surface(texture)
                    try {
                        RbPlayer.nativeSetResultSurface(slot.ordinal, owner, surface)
                    } finally {
                        surface.release()
                    }
                }
                override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {}
                override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {}
                override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
                    RbPlayer.nativeSetResultSurface(slot.ordinal, owner, null)
                    return true
                }
            }
        }
    })
}

/** Independent lettering for the first letter, word reveal and exit over the result panel. */
@Composable
private fun BuiltinEntrance(clear: Boolean, readTick: () -> Int) {
    val art = uiBitmap(if (clear) "result_title_clear" else "result_title_failed")
    Canvas(Modifier.fillMaxSize()) {
        val tick = readTick()
        val exit = ((tick - 84) / 15f).coerceIn(0f, 1f)
        val opacity = 1f - exit
        drawRect(Color.Black, alpha = 178f / 255f * opacity)
        if (art == null || tick == 0 || opacity == 0f) return@Canvas
        val fit = maxOf(size.width / 768f, size.height / 1360f)
        val wordWidth = if (clear) 442f else 420f
        val wordHeight = if (clear) 180f else 138f
        val cut = if (clear) 64 else 60
        val split = wordWidth * cut / 230f
        val srcCut = (art.width * cut / 230f).roundToInt()
        val left = (768f - wordWidth) * .5f
        val top = 635f - wordHeight * .5f
        withTransform({
            translate((size.width - 768f * fit) * .5f, (size.height - 1360f * fit) * .5f)
            scale(fit, fit, Offset.Zero)
        }) {
            if (tick >= 24 && (clear || tick < 84)) {
                val pos = IntOffset((left - 30f * exit).roundToInt(), top.roundToInt())
                val dst = IntSize(wordWidth.toInt(), wordHeight.toInt())
                drawImage(art, dstOffset = pos, dstSize = dst, alpha = opacity)
                if (clear && tick in 25..73) {
                    val glint = ((73 - tick) / 34f).coerceIn(0f, 1f)
                    clipRect(right = left + wordWidth * ((tick - 25) / 14f).coerceAtMost(1f), bottom = 1360f) {
                        drawImage(art, dstOffset = pos, dstSize = dst, alpha = glint, blendMode = BlendMode.Plus)
                    }
                }
            } else {
                val enter = (tick / 10f).coerceAtMost(1f)
                val zoom = if (tick < 24) (2f - enter).coerceAtLeast(1.1f) else 1f
                val initialX = left - 60f * (1f - enter) - (zoom - 1f) * split * .5f
                val initialY = top - (zoom - 1f) * wordHeight * .5f + 30f * exit
                drawImage(art, srcSize = IntSize(srcCut, art.height),
                    dstOffset = IntOffset(initialX.roundToInt(), initialY.roundToInt()),
                    dstSize = IntSize((split * zoom).roundToInt(), (wordHeight * zoom).roundToInt()),
                    alpha = enter * opacity)
                if (tick >= 10) {
                    val shift = (1f - (tick - 10) / 14f).coerceIn(0f, 1f)
                    val suffix = left + split + 24f * shift
                    val revealStart = if (clear) 11 else 10
                    val shown = ((tick - revealStart) / 14f).coerceIn(0f, 1f)
                    clipRect(right = suffix + (wordWidth - split) * shown, bottom = 1360f) {
                        drawImage(art, srcOffset = IntOffset(srcCut, 0), srcSize = IntSize(art.width - srcCut, art.height),
                            dstOffset = IntOffset(suffix.roundToInt(), (top + 20f * exit).roundToInt()),
                            dstSize = IntSize((wordWidth - split).roundToInt(), wordHeight.toInt()), alpha = opacity)
                    }
                }
            }
        }
    }
}
