package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlin.math.roundToInt

/** K189. HARD and WHITE HARD have overlapping placements. The selected family is in front. */
@Composable
internal fun DifficultySlots(song: SongEntry?, diff: String?, unit: Dp, onSelect: (String) -> Unit) {
    if (song == null) return
    val start = remember(song.dir, diff) { System.nanoTime() }
    val track = MenuMovies.resultLayouts["main"]
    val frame by rememberPanelFrame(track, start)
    val order = if (diff == "w") listOf("b", "m", "h", "w") else listOf("b", "m", "w", "h")
    for (difficulty in order) {
        if (!song.charts.containsKey(difficulty)) continue
        key(difficulty) {
            val family = difficultyFamily(difficulty)
            val x = when (difficulty) { "b" -> 306; "m" -> 375; "h" -> 444; else -> 453 }
            val level = browseLevel(song.levels[difficulty])
            ResultPlacement(track, frame, "main_dif_$family", unit, x, 215, 80, 80) {
                DifficultySlot(song, difficulty, difficulty == diff, start, "music", unit, level)
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Box(Modifier.size(unit * 58).clickable(
                        onClickLabel = DIFF_NAMES[difficulty], interactionSource = null, indication = null,
                    ) {
                        val other = when (difficulty) { "h" -> "w"; "w" -> "h"; else -> null }
                        onSelect(if (difficulty == diff && other != null && other in song.charts) other else difficulty)
                    })
                }
            }
        }
    }
}

/** K190. Each available family owns its counter across song changes. For levels
 * the distance is below 20, so the cabinet's integer stride is always one. */
@Composable
private fun browseLevel(target: Int?): Int? {
    if (target == null || target !in 1..16) return null
    val shown = remember { mutableIntStateOf(1) }
    LaunchedEffect(target) {
        val from = shown.intValue
        val start = System.nanoTime()
        while (shown.intValue != target) withFrameNanos { time ->
            val steps = (((time - start).coerceAtLeast(0L) * 60) / 1_000_000_000L).coerceAtMost(15).toInt()
            shown.intValue = target.coerceIn(from - steps, from + steps)
        }
    }
    return shown.intValue
}

/** Use the named parent placements with the cabinet's base, additive light, rim, level and title order. */
@Composable
internal fun DifficultySlot(song: SongEntry, occupied: String, active: Boolean, start: Long, archive: String,
    unit: Dp, shownLevel: Int? = song.levels[occupied]) {
    val result = archive == "result"
    val family = difficultyFamily(occupied)
    val track = MenuMovies.resultLayouts[if (result) "music_main_dif" else "main_dif"]
    val frame by rememberPanelFrame(track, start)
    val special = occupied == "s"
    @Composable fun At(key: String, y: Int, w: Int, h: Int, body: @Composable () -> Unit) =
        ResultPlacement(track, frame, key, unit, 40, y, w, h, body)
    @Composable fun Art(name: String, tint: ColorFilter? = null) {
        uiBitmap(name, archive)?.let {
            Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds, colorFilter = tint)
        }
    }
    Box(Modifier.fillMaxSize()) {
        At("main_dif_base", 40, 58, 58) {
            if (special) DifficultyOrb(occupied, active, Modifier.fillMaxSize())
            else Art("main_dif_base_$family")
        }
        if (active) {
            At("main_dif_select_eff", 40, 80, 80) {
                // Both parent movies attach the child with AFP blend 8. In particular,
                // the black pixels of the imported opaque flipbook must add zero.
                Box(Modifier.fillMaxSize().graphicsLayer { blendMode = BlendMode.Plus },
                    contentAlignment = Alignment.Center) {
                    if (result && MenuMovies.resultDifficultyLight) {
                        ResultMovieSurface(ResultSlot.DifficultyLight, Modifier.fillMaxSize())
                    } else if (!result && MenuMovies.cardMovies[5]) {
                        CardMovie(5, true, start, Modifier.fillMaxSize())
                    } else {
                        DifficultyLight(start, archive, Modifier.size(unit * 46))
                    }
                }
            }
            At("main_dif_select", 40, 78, 62) { Art("main_dif_select") }
        }
        val level = song.levels[occupied]
        At("main_difas", 41, 36, 32) {
            levelGlyph(occupied, shownLevel, archive)?.let {
                Image(it, "${DIFF_NAMES[occupied]} Lv.$level", Modifier.fillMaxSize(),
                    contentScale = ContentScale.FillBounds, colorFilter = if (special) digitTint(occupied) else null)
            }
        }
        At("main_dif_title", 20, 50, 24) { Art("main_dif_title_$family", if (special) bannerTint(occupied) else null) }
    }
}

@Composable
private fun DifficultyLight(start: Long, archive: String, modifier: Modifier) {
    val sheet = uiBitmap("difficulty_light")
    val first = uiBitmap("time_eff_00", archive)
    val images = if (first != null) List(56) {
        uiBitmap("time_eff_%02d".format(java.util.Locale.ROOT, it), archive)
    } else emptyList()
    val frame = remember(start) { mutableIntStateOf(0) }
    LaunchedEffect(start) {
        while (true) withFrameNanos {
            frame.intValue = (((it - start).coerceAtLeast(0) * 60 / 1_000_000_000L) % 112 / 2).toInt()
        }
    }
    Canvas(modifier) {
        val i = frame.intValue
        val dst = IntSize(size.width.roundToInt(), size.height.roundToInt())
        val external = images.getOrNull(i)
        if (external != null) drawImage(external, dstSize = dst)
        else if (sheet != null) drawImage(sheet, srcOffset = IntOffset(i % 8 * 46, i / 8 * 46),
            srcSize = IntSize(46, 46), dstSize = dst)
    }
}
