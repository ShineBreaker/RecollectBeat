package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
internal fun DifficultySlots(song: SongEntry?, diff: String?, unit: Dp, skillMode: Boolean,
    onToggleSkill: () -> Unit, onSelect: (String) -> Unit) {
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
                // K194. One counter per orb is shared by both modes: switching targets it from
                // the current level to the coefficient and back, striding like the cabinet.
                val target = if (skillMode) skillTarget(song.skillCoefficients[difficulty])
                    else song.levels[difficulty]?.let { it - 1 }
                val shown = browseCounter(target, initial = if (skillMode) 1 else 0)
            ResultPlacement(track, frame, "main_dif_$family", unit, x, 215, 80, 80) {
                    DifficultySlot(song, difficulty, difficulty == diff, start, "music", unit,
                        shownLevel = if (skillMode) null else shown?.plus(1),
                        shownCoefficient = if (skillMode) shown else null)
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
    SkillRateButton(skillMode, track, frame, unit, onToggleSkill)
}

/** K194. The cabinet's two-digit coefficient caps at 99. Missing coefficients hide the
 * digits entirely, the same treatment as an invalid level (0x10120e60 stores -1). */
private fun skillTarget(coefficient: Int?): Int? = coefficient?.coerceIn(1, 99)

/** K190/K194. One counter per orb across song changes, shared by level and coefficient
 * targets. FUN_10065ab0/0x10065bb0: with EDI = min(distance, 10) the stride per 60 Hz
 * tick is max(1, distance / 10) — one level per tick, coefficients over 20 units apart
 * cross several digits in a single step. */
@Composable
private fun browseCounter(target: Int?, initial: Int): Int? {
    if (target == null) return null
    val shown = remember { mutableIntStateOf(initial) }
    LaunchedEffect(target) {
        val from = shown.intValue
        val start = System.nanoTime()
        val stride = kotlin.math.max(1, kotlin.math.abs(target - from) / 10)
        while (shown.intValue != target) withFrameNanos { time ->
            val steps = (((time - start).coerceAtLeast(0L) * 60) / 1_000_000_000L).coerceAtMost(90).toInt()
            shown.intValue = target.coerceIn(from - steps * stride, from + steps * stride)
        }
    }
    return shown.intValue
}

/** K194. Per-tick plate displacement of main_change_bt's touch label (0x101212c0 plays it
 * once per press): eight twentieths-increment steps down-right, then back. */
private val changeBtTouch = listOf(
    0.2f, 0.5f, 0.8f, 1f, 1.2f, 1.5f, 1.8f, 2f, 1.6f, 1.3f, 1f, 0.7f, 0.3f, 0f, 0f,
)

/** K194. The plate of main_change_bt sits at (429,173) of the 752 x 270 panel, the bitmap
 * quad 102 x 20 centred in its 106 x 24 scene. Purple bt_00 offers the skill-rate display
 * while levels show, green bt_01 the way back. The cabinet's invisible hit shape reaches
 * (222,162) but overlaps the orbs and DECIDE there, so the effective target is the plate. */
@Composable
private fun SkillRateButton(skillMode: Boolean, track: ScorePanelTrack?, frame: ScorePanelFrame?,
    unit: Dp, onToggle: () -> Unit) {
    val art = uiBitmap(if (skillMode) "main_change_bt_01" else "main_change_bt_00", "music")
    var press by remember { mutableIntStateOf(0) }
    var touch by remember { mutableIntStateOf(-1) }
    LaunchedEffect(press) {
        if (press == 0) return@LaunchedEffect
        val start = withFrameNanos { it }
        touch = 0
        while (touch < changeBtTouch.lastIndex) withFrameNanos { now ->
            touch = ((now - start) * 60 / 1_000_000_000L)
                .coerceAtMost(changeBtTouch.lastIndex.toLong()).toInt()
        }
    }
    ResultPlacement(track, frame, "main_change_bt", unit, 429, 173, 102, 20) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            val shift = changeBtTouch.getOrElse(touch) { 0f }
            Box(Modifier.offset(unit * shift, unit * shift)) {
                art?.let {
                    Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                }
            }
        }
        Box(Modifier.fillMaxSize().clickable(
            onClickLabel = if (skillMode) "レベル表示へ切替" else "スキルレート表示へ切替",
            interactionSource = null, indication = null,
        ) {
            press += 1
            onToggle()
        })
    }
}

/** Use the named parent placements with the cabinet's base, additive light, rim, level and title order. */
@Composable
internal fun DifficultySlot(song: SongEntry, occupied: String, active: Boolean, start: Long, archive: String,
    unit: Dp, shownLevel: Int? = song.levels[occupied], shownCoefficient: Int? = null) {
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
            val coefficient = shownCoefficient
            if (coefficient != null) {
                if (!special && coefficient < 10) {
                    // K194. One-digit coefficients keep the main_difas slot with the wide
                    // main_skillas_a glyph; two digits move to the narrow b pair.
                    skillGlyph(occupied, 'a', coefficient, archive)?.let {
                        Image(it, "${DIFF_NAMES[occupied]} 系数 $coefficient", Modifier.fillMaxSize(),
                            contentScale = ContentScale.FillBounds)
                    }
                }
            } else {
                levelGlyph(occupied, shownLevel, archive)?.let {
                    Image(it, "${DIFF_NAMES[occupied]} Lv.$level", Modifier.fillMaxSize(),
                        contentScale = ContentScale.FillBounds, colorFilter = if (special) digitTint(occupied) else null)
                }
            }
        }
        if (shownCoefficient != null && shownCoefficient >= 10 && !special) {
            // Original centres in the orb's 80 x 80 space: tens (31,41), units (48,41);
            // the authored texture quads are 20 x 32 (shape 15 of music/main_dif).
            ResultPlacement(track, frame, "main_skillas_10", unit, 31, 41, 20, 32) {
                skillGlyph(occupied, 'b', shownCoefficient / 10 % 10, archive)?.let {
                    Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                }
            }
            ResultPlacement(track, frame, "main_skillas_01", unit, 48, 41, 20, 32) {
                skillGlyph(occupied, 'b', shownCoefficient % 10, archive)?.let {
                    Image(it, "${DIFF_NAMES[occupied]} 系数 $shownCoefficient",
                        Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                }
            }
        }
        At("main_dif_title", 20, 50, 24) { Art("main_dif_title_$family", if (special) bannerTint(occupied) else null) }
    }
}

private val lightFrames = List(56) { "time_eff_" + it.toString().padStart(2, '0') }

@Composable
private fun DifficultyLight(start: Long, archive: String, modifier: Modifier) {
    val sheet = uiBitmap("difficulty_light")
    val images = uiFrameOverrides(archive, lightFrames)
    val frame = remember(start) { mutableIntStateOf(0) }
    LaunchedEffect(start) {
        while (true) withFrameNanos {
            frame.intValue = (((it - start).coerceAtLeast(0) * 60 / 1_000_000_000L) % 112 / 2).toInt()
        }
    }
    Canvas(modifier) {
        val i = frame.intValue
        val dst = IntSize(size.width.roundToInt(), size.height.roundToInt())
        val external = images[i]
        if (external != null) drawImage(external, dstSize = dst)
        else if (sheet != null) drawImage(sheet, srcOffset = IntOffset(i % 8 * 46, i / 8 * 46),
            srcSize = IntSize(46, 46), dstSize = dst)
    }
}
