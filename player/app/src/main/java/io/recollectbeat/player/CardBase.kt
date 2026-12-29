package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class CardLight(val pulse: Float, val width: Float, val reveal: Float)

private val families = listOf("b", "m", "h", "wh")
private val recordReads = Dispatchers.IO.limitedParallelism(2)

/**The four difficulty bases share one 80-step clock. Their resting image is step zero. */
@Composable
internal fun CardBase(song: SongEntry, diff: String, family: String, dual: Boolean, origin: Long, w: Dp, h: Dp) {
    val directory = UserDataStorage.directory(LocalContext.current).resolve("just_collection")
    val slot = families.indexOf(family) + 1
    val imported = MenuMovies.cardMovies[slot]
    val complete by key(song.dir, diff, dual) {
        produceState(false) {
            value = withContext(recordReads) {
                RbPlayer.nativeCardComplete(song.dir.path, diff, directory.path, dual)
            }
        }
    }
    val base = uiBitmap("card_base_$family", "music")
    var ready by remember(imported, family, complete) { mutableStateOf(false) }
    if (!ready && base != null) {
        if (skinSlice(base) != null) HorizontalNinePatchImage(base, Modifier.fillMaxSize())
        else Image(base, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
    }
    // The logical canvas extends two pixels on all sides of the 322 x 152 plate.
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        val movie = Modifier.requiredSize(w * (326f / 322f), h * (156f / 152f))
        if (imported) CardMovie(slot, complete, origin, movie) { ready = true }
        else if (complete) CardBaseLight(origin, movie)
    }
}

@Composable
private fun CardBaseLight(origin: Long, modifier: Modifier) {
    val light = uiBitmap("card_base_light", "music") ?: return
    val tick = remember { mutableIntStateOf(0) }
    LaunchedEffect(origin) {
        while (true) withFrameNanos {
            tick.intValue = (((it - origin).coerceAtLeast(0) * 60 / 1_000_000_000L) % 80).toInt()
        }
    }
    Canvas(modifier) {
        val (pulse, edge, reveal) = MenuMovies.cardLight.getOrNull(tick.intValue) ?: return@Canvas
        withTransform({ scale(size.width / 326f, size.height / 156f, Offset.Zero) }) {
            drawImage(light, dstSize = IntSize(326, 156), alpha = pulse, blendMode = BlendMode.Plus)
            if (reveal > 0) clipRect(0f, 0f, edge, 156f) {
                drawImage(light, dstSize = IntSize(326, 156), alpha = reveal, blendMode = BlendMode.Plus)
            }
        }
    }
}
