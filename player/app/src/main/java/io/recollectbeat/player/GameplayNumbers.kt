package io.recollectbeat.player

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

internal fun String.isArcade() = this == "arcade_bitmap" || this == "arcade_afp"

@Composable
internal fun HudLabel(text: String, tint: Color, fontSize: Int = 10, modifier: Modifier = Modifier) {
    OutlinedHudText(
        text, MaterialTheme.typography.labelSmall.copy(
            fontFamily = GameSerif, fontWeight = FontWeight.Bold, fontSize = fontSize.sp,
            lineHeight = (fontSize + 2).sp, fontFeatureSettings = "tnum",
        ), tint, 1.6.dp, modifier, maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

@Composable
internal fun PlayNumber(frame: GameplayFrame, combo: Boolean, rival: Boolean, red: Boolean, style: String) {
    if (rival && !frame.showRival) return
    val number = when {
        !combo -> if (rival) frame.rivalScore else frame.score
        rival -> frame.rivalCombo
        else -> frame.combo
    }.coerceAtLeast(0)
    if (combo && number == 0) return
    val gold = combo && frame.unbroken(rival)
    val staticSnapshot = LocalHudStaticSnapshot.current
    val pulse = remember { Animatable(1f) }
    if (combo && !staticSnapshot) LaunchedEffect(number) {
        pulse.snapTo(1.12f)
        pulse.animateTo(1f, tween(160))
    }
    val skin = if (style.isArcade()) rememberPlayfieldSkin() else null
    val glyphs = remember(skin, combo, rival, red, gold) {
        skin?.let { hudGlyphs(it, combo, rival, red, gold) }
    }
    Box(Modifier.fillMaxSize().graphicsLayer {
        val scale = if (staticSnapshot) 1f else pulse.value
        scaleX = scale
        scaleY = scale
    }, contentAlignment = Alignment.Center) {
        if (glyphs != null && skin != null) {
            BitmapNumber(skin, glyphs, number.toString(), below = combo != rival)
        } else {
            val accent = if (red) GameTheme.LocalPinkLight else GameTheme.OpponentBlueLight
            val large = combo && !rival
            val fontSize = when { large -> 46; rival -> 15; else -> 20 }
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                if (style != "minimal") {
                    HudLabel(
                        when {
                            combo -> "COMBO"
                            rival -> stringResource(R.string.hud_rival)
                            else -> "SCORE"
                        },
                        if (rival) accent else GameTheme.GoldBright, if (large) 12 else 10,
                    )
                }
                OutlinedHudText(
                    if (combo || style == "minimal") number.toString() else number.toString().padStart(7, '0'),
                    MaterialTheme.typography.titleLarge.copy(
                        fontFamily = GameSerif, fontWeight = FontWeight.Bold, fontSize = fontSize.sp,
                        lineHeight = (fontSize + 2).sp, fontFeatureSettings = "tnum",
                    ),
                    when { gold -> GameTheme.GoldBright; rival -> accent; else -> GameTheme.Gold98 },
                    if (large) 3.dp else 2.dp, maxLines = 1,
                )
            }
        }
    }
}

/** Prefer named loose glyphs over the bundled 10×4 digits and 3×2 label sheets. */
internal class HudGlyphs(val digits: List<String>, val label: String, val sheetRow: Int, val labelCell: Int)

internal fun hudGlyphs(skin: PlayfieldSkinBundle, combo: Boolean, rival: Boolean, red: Boolean, gold: Boolean): HudGlyphs? {
    val color = if (combo) (if (gold) "yellow" else "white") else (if (red) "red" else "blue")
    val side = if (rival) "rival" else "you"
    val size = if (rival) "small" else "big"
    val prefix = if (combo) "combo_${size}_as_$color" else "score_as_small_$color"
    val label = if (combo) "combo_${size}_$color" else "score_${side}_$color"
    val digits = List(10) { "${prefix}_0$it" }
    fun has(role: String) = resolveBundledSprite(skin.primary?.parsed, skin.fallback?.parsed, role) != null
    if (has(label) && digits.all(::has)) return HudGlyphs(digits, label, -1, -1)
    if (!has("hud_digits") || !has("hud_labels")) return null
    val row = if (combo) (if (gold) 3 else 2) else (if (red) 0 else 1)
    return HudGlyphs(List(10) { "hud_digits" }, "hud_labels", row, row + if (combo || rival) 2 else 0)
}

@Composable
private fun BitmapNumber(skin: PlayfieldSkinBundle, glyphs: HudGlyphs, text: String, below: Boolean) {
    Canvas(Modifier.fillMaxSize()) {
        val sheet = glyphs.sheetRow >= 0
        val labelH = size.height * .18f
        val digitH = minOf(size.height * .76f, size.width * 1.27f / text.length)
        val advance = digitH * .79f
        val y = if (below) size.height * .38f else size.height * .62f
        drawSkinSprite(skin, glyphs.label, center.x, if (below) size.height - labelH / 2 else labelH / 2,
            minOf(size.width, labelH * 6), labelH, cellCols = if (sheet) 3 else 1, cellRows = if (sheet) 2 else 1,
            cellCol = glyphs.labelCell % 3, cellRow = glyphs.labelCell / 3)
        text.forEachIndexed { index, ch ->
            val digit = ch - '0'
            val x = center.x + (index - (text.length - 1) / 2f) * advance
            drawSkinSprite(skin, glyphs.digits[digit], x, y, advance, digitH, cellCols = if (sheet) 10 else 1,
                cellRows = if (sheet) 4 else 1, cellCol = digit, cellRow = glyphs.sheetRow)
        }
    }
}

private val countLabels = listOf("just", "great", "good", "keep", "miss").map { "cl_gauge_judge_$it" }
private val countDigits = List(10) { "cl_gauge_judge_as_0$it" }

@Composable
internal fun JudgementCounts(frame: GameplayFrame, vertical: Boolean, style: String) {
    val skin = if (style.isArcade()) rememberPlayfieldSkin() else null
    val bitmap = remember(skin) {
        skin != null && (countLabels + countDigits).all {
            resolveBundledSprite(skin.primary?.parsed, skin.fallback?.parsed, it) != null
        }
    }
    if (skin != null && bitmap) {
        Canvas(Modifier.fillMaxSize()) {
            val cellWidth = if (vertical) size.width else size.width / 5
            val cellHeight = if (vertical) size.height / 5 else size.height
            for (i in 0..4) {
                val left = if (vertical) 0f else i * cellWidth
                val y = if (vertical) (i + .5f) * cellHeight else cellHeight / 2
                val h = minOf(cellHeight * .74f, cellWidth * .17f)
                drawSkinSprite(skin, countLabels[i], left + cellWidth * .28f, y, cellWidth * .50f, h)
                var value = frame.count(i).coerceAtLeast(0)
                var digits = 1
                var remaining = value
                while (remaining >= 10) { remaining /= 10; digits++ }
                val advance = cellWidth * .36f / maxOf(4, digits)
                var x = left + cellWidth * .96f - advance / 2
                do {
                    drawSkinSprite(skin, countDigits[value % 10], x, y, advance, h)
                    x -= advance
                    value /= 10
                } while (value > 0)
            }
        }
    } else if (vertical) {
        LandscapeCountsCard(frame.count(0), frame.count(1), frame.count(2), frame.count(3), frame.count(4))
    } else {
        HorizontalCounts(frame.count(0), frame.count(1), frame.count(2), frame.count(3), frame.count(4))
    }
}

private val rankMarks = floatArrayOf(.55f, .65f, .80f, .90f, .95f, .98f)

@Composable
internal fun AccuracyRank(frame: GameplayFrame, props: JSONObject?) {
    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (props?.optBoolean("show_rank", true) != false) {
            val rank = frame.rankIndex
            OutlinedHudText(
                RANK_LABELS.getOrNull(rank) ?: "C",
                MaterialTheme.typography.headlineSmall.copy(
                    fontFamily = GameSerif, fontWeight = FontWeight.Bold, fontStyle = FontStyle.Italic, fontSize = 30.sp,
                ),
                when (rank) { 4, 5, 6 -> GameTheme.GoldBright; 2, 3 -> GameTheme.LocalPinkLight; else -> GameTheme.InkLight },
                2.6.dp, Modifier.widthIn(min = 38.dp), maxLines = 1,
            )
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            if (props?.optBoolean("show_accuracy", true) != false) {
                val bp = frame.achievementBp
                HudLabel("AR ${bp / 100}.${(bp % 100).toString().padStart(2, '0')}%", GameTheme.GoldBright)
            }
            if (props?.optBoolean("show_bar", true) != false) {
                Canvas(Modifier.fillMaxWidth().height(6.dp)) {
                    val radius = CornerRadius(size.height / 2)
                    drawRoundRect(Color(0xA8060A16), cornerRadius = radius)
                    drawRoundRect(Brush.horizontalGradient(listOf(GameTheme.LocalPinkLight, GameTheme.GoldBright)),
                        size = Size(size.width * frame.achievementBp / 10000f, size.height), cornerRadius = radius)
                    for (mark in rankMarks) {
                        val x = mark * size.width
                        drawLine(GameTheme.Gold98.copy(.55f), Offset(x, 0f), Offset(x, size.height), 1.dp.toPx())
                    }
                }
            }
        }
    }
}
