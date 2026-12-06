package io.recollectbeat.player

import android.graphics.SurfaceTexture
import android.view.Surface
import android.view.TextureView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.FlingBehavior
import androidx.compose.foundation.gestures.ScrollScope
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.viewinterop.AndroidView
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sin

/** K178. Settle the column from its current drag position over 40 cabinet steps. */
internal class CardColumnFling(private val grid: LazyGridState, private val pitch: Float) : FlingBehavior {
    override suspend fun ScrollScope.performFling(initialVelocity: Float): Float {
        val offset = grid.firstVisibleItemScrollOffset.toFloat()
        val target = when {
            initialVelocity > pitch -> pitch
            initialVelocity < -pitch -> 0f
            else -> (offset / pitch).roundToInt() * pitch
        }
        settleColumn(target - offset)
        return 0f
    }
}

internal suspend fun ScrollScope.settleColumn(distance: Float) {
    if (abs(distance) < 0.5f) return
    val start = withFrameNanos { it }
    var scrolled = 0f
    var step = 0
    while (step < 40) {
        step = withFrameNanos { ((it - start) * 60 / 1_000_000_000L).coerceAtMost(40).toInt() }
        val delta = distance * sin(step * Math.PI / 80).toFloat() - scrolled
        val consumed = scrollBy(delta)
        scrolled += consumed
        if (abs(delta - consumed) > 0.5f) break
    }
}

private val surfaceIds = AtomicLong()

/** Slot -1 holds the shared menu device across scrolling and difficulty changes. */
@Composable
internal fun CardMovie(slot: Int, playing: Boolean, origin: Long, modifier: Modifier, onFrame: () -> Unit = {}) {
    val latestFrame by androidx.compose.runtime.rememberUpdatedState(onFrame)
    androidx.compose.runtime.key(slot, playing, origin) {
        AndroidView(modifier = modifier, factory = { context ->
            val owner = surfaceIds.incrementAndGet()
            TextureView(context).apply {
                isOpaque = false
                surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
                        val surface = Surface(texture)
                        try {
                            RbPlayer.nativeSetCardSurface(owner, slot, playing, origin, surface)
                        } finally {
                            surface.release()
                        }
                    }
                    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {}
                    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) { latestFrame() }
                    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
                        RbPlayer.nativeSetCardSurface(owner, slot, playing, origin, null)
                        return true
                    }
                }
            }
        })
    }
}

internal data class CardPose(val x: Float, val y: Float, val shadow: Float)
private val restingCard = CardPose(0f, 0f, 1f)

/** K168. The artwork moves with card_base. Its shadow stays at (173,93). */
@Composable
internal fun Modifier.cardTouch(sequence: Int): Modifier {
    val poses = MenuMovies.cardTouch
    val shadow = uiBitmap("card_base_sdw", "music")
    var tick by remember { mutableIntStateOf(-1) }
    LaunchedEffect(sequence, poses) {
        tick = -1
        if (sequence == 0 || poses.isEmpty()) return@LaunchedEffect
        val start = withFrameNanos { it }
        tick = 0
        while (tick < poses.lastIndex) withFrameNanos { now ->
            tick = ((now - start) * 60 / 1_000_000_000L).coerceAtMost(poses.lastIndex.toLong()).toInt()
        }
    }
    return drawWithContent {
        val pose = poses.getOrNull(tick) ?: restingCard
        val sx = size.width / 322f
        val sy = size.height / 152f
        if (shadow != null && pose.shadow > 0f) {
            withTransform({ scale(sx, sy, Offset.Zero) }) {
                drawImage(shadow, dstOffset = IntOffset(-1, -1), dstSize = IntSize(330, 160), alpha = pose.shadow)
            }
        }
        translate(pose.x * sx, pose.y * sy) { this@drawWithContent.drawContent() }
    }
}

/** K161. The music/card anchors are (170,90) for the base and (172,92) for the selection. */
@Composable
internal fun CardSelectionFrame(grid: LazyGridState, selected: String?, origin: Long) {
    val card by remember(grid, selected) {
        derivedStateOf { grid.layoutInfo.visibleItemsInfo.firstOrNull { it.key == selected } }
    }
    val item = card ?: return
    val scale = item.size.width / 322f
    val density = LocalDensity.current
    val width = with(density) { (318f * scale).toDp() }
    val height = with(density) { (160f * scale).toDp() }
    Box(Modifier.offset {
        IntOffset(item.offset.x + (4f * scale).roundToInt(),
            item.offset.y + ((item.size.height - 160f * scale) * .5f + 2f * scale).roundToInt())
    }.requiredSize(width, height)) {
        val imported = MenuMovies.cardMovies[0]
        var movieReady by remember(imported) { mutableStateOf(false) }
        if (!movieReady) BuiltinSelectionFrame()
        if (imported) CardMovie(0, true, origin, Modifier.fillMaxSize()) { movieReady = true }

    }
}

@Composable
private fun BuiltinSelectionFrame() {
    val frame = uiBitmap("card_select", "music")
    if (frame != null) {
        Image(frame, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
    }
    val tick = remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) {
        val start = withFrameNanos { it }
        while (true) withFrameNanos { now ->
            tick.intValue = ((now - start) % 2_000_000_000L * 60 / 1_000_000_000L).toInt()
        }
    }
    val bar = uiBitmap("card_select_eff_01", "music")
    val shine = uiBitmap("card_select_eff_00", "music")
    Canvas(Modifier.fillMaxSize()) {
        val step = tick.intValue
        val pulse = (abs(60 - step) * 128 / 60) / 255f
        val sweep = step % 40
        val alpha = (minOf(sweep, 40 - sweep, 7) * 255 / 10) / 255f
        val distance = sweep * 267f / 40f
        withTransform({ scale(size.width / 318f, size.height / 160f, Offset.Zero) }) {
            for (edge in 0..1) {
                val y = if (edge == 0) 4 else 156
                if (bar != null) drawImage(bar, dstOffset = IntOffset(1, y - 2),
                    dstSize = IntSize(316, 4), alpha = pulse, blendMode = BlendMode.Plus)
                if (shine != null) withTransform({
                    translate(if (edge == 0) 24f + distance else 294f - distance, y.toFloat())
                    if (edge == 1) rotate(180f, Offset.Zero)
                }) {
                    drawImage(shine, dstOffset = IntOffset(-25, -2), dstSize = IntSize(50, 4),
                        alpha = alpha, blendMode = BlendMode.Plus)
                }
            }
        }
    }
}
