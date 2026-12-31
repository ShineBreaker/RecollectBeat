package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.inset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

internal fun jrPermille(charge: Int, cell: Int) = (charge.coerceIn(0, 500) - 100 * cell).coerceIn(0, 100) * 10

internal fun lifePermille(current: Int, max: Int): Int =
    if (max <= 0) 0 else (current.coerceIn(0, max) * 1000L / max).toInt()

/** CLEAR 量表阶梯：0..70% 矮段（60% 高度），66..70% 斜坡抬起，70..100% 满高。 */
private const val CLEAR_LOW_TIER = 0.6f
private const val CLEAR_RAMP_START = 0.66f
private const val CLEAR_RAMP_END = 0.70f

internal fun lifeColor(value: Int): Color = when {
    value > 400 -> Color(0xFF4BE08B)
    value >= 200 -> Color(0xFFF5B942)
    else -> GameTheme.DangerRed
}

@Composable
internal fun ClearLifeGauge(frame: GameplayFrame, style: String, shakeScale: Float) {
    BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        if (maxHeight > maxWidth) {
            Box(Modifier.requiredSize(maxHeight, maxWidth).graphicsLayer { rotationZ = -90f }) {
                LifeStrip(frame, style, shakeScale)
            }
        } else {
            LifeStrip(frame, style, shakeScale)
        }
    }
}

@Composable
private fun LifeStrip(frame: GameplayFrame, style: String, shakeScale: Float) {
    val hard = frame.hard
    val versus = hard && frame.showRival
    val local = if (hard) lifePermille(frame.life(false), frame.lifeMax(false)) else frame.clear
    val color = when {
        hard -> if (frame.danger) GameTheme.DangerRed else lifeColor(local)
        frame.normalClear || local >= 700 -> GameTheme.GoldBright
        else -> GameTheme.LocalPinkLight
    }
    val staticSnapshot = LocalHudStaticSnapshot.current
    Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.SpaceEvenly) {
        if (style != "minimal") {
            Row(
                Modifier.fillMaxWidth().graphicsLayer {
                    translationX = if (staticSnapshot) 0f else frame.hudShake * shakeScale
                },
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                HudLabel(stringResource(if (hard) R.string.play_hud_life else R.string.play_hud_clear_gauge), GameTheme.GoldBright)
                HudLabel(if (hard) frame.life(false).toString() else "${(local / 10f).roundToInt()}%", color)
                if (versus) {
                    HudLabel(stringResource(R.string.hud_rival), GameTheme.OpponentBlueLight)
                    HudLabel(frame.life(true).toString(), GameTheme.Gold98)
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().fillMaxHeight(if (style.isArcade()) .85f else .5f).graphicsLayer {
                translationX = if (staticSnapshot) 0f
                else (if (hard) frame.barShake else frame.hudShake) * shakeScale
            },
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Box(Modifier.weight(1f)) {
                GaugeStrip(if (hard) GaugeRole.Life else GaugeRole.Clear, style, color, reverse = versus) { local }
            }
            if (versus) {
                Box(Modifier.weight(1f)) {
                    GaugeStrip(GaugeRole.RivalLife, style, GameTheme.OpponentBlueLight) {
                        lifePermille(frame.life(true), frame.lifeMax(true))
                    }
                }
            }
        }
    }
}

@Composable
internal fun ReflecGauge(frame: GameplayFrame, rival: Boolean, red: Boolean, style: String) {
    if (rival && !frame.showRival) return
    val tint = if (red) GameTheme.LocalPinkLight else GameTheme.OpponentBlueLight
    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        if (style != "minimal") HudLabel("JR", tint)
        Box(Modifier.weight(1f).height(7.dp)) {
            GaugeStrip(if (red) GaugeRole.Red else GaugeRole.Blue, style, tint, cells = 5) { cell ->
                jrPermille(frame.charge(rival), cell)
            }
        }
    }
}

/** AFP, then cropped bitmap, then vector. A strip reuses one decoder and scratch buffer for
 * all five JR cells; sampling happens only when the gauge is invalidated, not on every tick. */
@Composable
private fun GaugeStrip(
    role: GaugeRole,
    style: String,
    color: Color,
    cells: Int = 1,
    reverse: Boolean = false,
    value: (Int) -> Int,
) {
    val mesh = rememberGaugeMesh(role, style == "arcade_afp")
    val bundle = if (style.isArcade()) rememberPlayfieldSkin() else null
    val sprite = remember(bundle, role) {
        bundle?.takeIf { resolveBundledSprite(it.primary?.parsed, it.fallback?.parsed, role.sprite) != null }
    }
    Canvas(Modifier.fillMaxSize()) {
        val gap = 2.dp.toPx().coerceAtMost(size.width / (cells * 2))
        val w = (size.width - (cells - 1) * gap) / cells
        for (i in 0 until cells) {
            val left = (w + gap) * i
            inset(left, 0f, size.width - left - w, 0f) {
                val level = value(i)
                val fraction = level / 1000f
                val radius = CornerRadius(size.height / 2f)
                if (role == GaugeRole.Clear && mesh == null && sprite == null) {
                    SteppedClearGauge(fraction, color)
                    return@inset
                }
                drawRoundRect(Color(0xB8060A16), cornerRadius = radius)
                if (mesh?.draw(this, level) == true) return@inset
                val x = if (reverse) w * (1f - fraction) else 0f
                if (sprite != null) {
                    clipRect(x, 0f, x + w * fraction, size.height) {
                        drawSkinSprite(sprite, role.sprite, w / 2, size.height / 2, w, size.height)
                    }
                } else {
                    drawRoundRect(if (cells == 5 && level == 1000) GameTheme.GoldBright else color,
                        Offset(x, 0f), Size(w * fraction, size.height), radius)
                }
                if (role == GaugeRole.Clear) {
                    drawLine(GameTheme.Gold98, Offset(w * .7f, 0f), Offset(w * .7f, size.height), 1.5.dp.toPx())
                }
            }
        }
    }
}

/** 直角阶梯条：矩形外框 + 矮/高两段（中间斜坡过渡），进度按阶梯轮廓从左填充。 */
private fun DrawScope.SteppedClearGauge(fraction: Float, color: Color) {
    val w = size.width
    val h = size.height
    if (w <= 0f || h <= 0f) return
    val low = h * CLEAR_LOW_TIER
    val rampStart = w * CLEAR_RAMP_START
    val rampEnd = w * CLEAR_RAMP_END
    val lowTop = h - low
    val fill = w * fraction.coerceIn(0f, 1f)
    val frame = GameTheme.Gold98.copy(alpha = 0.22f)
    val contour = GameTheme.Gold98.copy(alpha = 0.5f)
    val stroke = 1.dp.toPx()
    val half = stroke / 2f
    drawRect(Color(0xB8060A16))
    if (fill > 0f) {
        val shape = Path().apply {
            moveTo(0f, h)
            lineTo(0f, lowTop)
            lineTo(rampStart, lowTop)
            lineTo(rampEnd, 0f)
            lineTo(w, 0f)
            lineTo(w, h)
            close()
        }
        clipRect(left = 0f, top = 0f, right = fill, bottom = h) { drawPath(shape, color) }
    }
    drawRect(frame, topLeft = Offset(half, half), size = Size(w - stroke, h - stroke), style = Stroke(stroke))
    drawLine(contour, Offset(half, lowTop), Offset(rampStart, lowTop), stroke)
    drawLine(contour, Offset(rampStart, lowTop), Offset(rampEnd, half), stroke)
}
