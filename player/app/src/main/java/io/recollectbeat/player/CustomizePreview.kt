package io.recollectbeat.player

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** Tabs of the full-screen Customize Studio. */
enum class CustomizeTab { Display, Audio, Judgement, Library }

/** Highlights which visual subsystem the live preview monitor emphasizes. */
enum class PreviewFocus { General, Speed, NotesAndText, Effects, Hitbox }

/** Linearly maps audio offset (-300..+300 ms) into a normalized bar fraction [0..1]; 0 ms = 0.5. */
internal fun offsetBarFraction(offsetMs: Int): Float {
    val min = PlayerSettings.AUDIO_OFFSET_MIN.toFloat()
    val max = PlayerSettings.AUDIO_OFFSET_MAX.toFloat()
    return ((offsetMs.coerceIn(PlayerSettings.AUDIO_OFFSET_MIN, PlayerSettings.AUDIO_OFFSET_MAX) - min) / (max - min))
        .coerceIn(0f, 1f)
}

/** Maps effective hi-speed (1.0..3.0, forced to 1.0 in dual mode) into [0..1]. */
internal fun hiSpeedFraction(hiSpeed: Float, dualPlay: Boolean): Float {
    val effective = if (dualPlay) PlayerSettings.HI_SPEED_MIN else hiSpeed
    val span = PlayerSettings.HI_SPEED_MAX - PlayerSettings.HI_SPEED_MIN
    return ((effective - PlayerSettings.HI_SPEED_MIN) / span).coerceIn(0f, 1f)
}

/** Steps hi-speed in exact integer tenths without IEEE-754 truncation drift. */
internal fun stepHiSpeed(current: Float, delta: Float): Float =
    (((current + delta) * 10f).roundToInt() / 10f)
        .coerceIn(PlayerSettings.HI_SPEED_MIN, PlayerSettings.HI_SPEED_MAX)

/** Scales hitbox bracket previews linearly from 50%..150% -> 0.5f..1.5f. */
internal fun judgeAreaPreviewScale(percent: Int): Float =
    percent.coerceIn(PlayerSettings.JUDGE_AREA_MIN, PlayerSettings.JUDGE_AREA_MAX) / 100f

/** Maps `judgeTextPos` (20..80, 0 = judge line, 100 = TOP ring line) to normalized caption position. */
internal fun previewCaptionYFraction(posPercent: Int): Float =
    posPercent.coerceIn(PlayerSettings.JUDGE_TEXT_POS_MIN, PlayerSettings.JUDGE_TEXT_POS_MAX) / 100f

/**
 * Interactive 60 fps live mini playfield rendered with the **actual active game skin**
 * (`files/skin/atlas.{png,json}` when imported, else bundled `assets/skin/atlas.{png,json}`,
 * plus imported `gmbg_NN` / `gmframe_NN` / `gmparts/judge_just_00` textures).
 * Individual missing sprites fall back gracefully to crisp vector shapes.
 */
@Composable
fun PlayfieldPreviewStage(
    settings: PlayerSettings,
    focus: PreviewFocus,
    expanded: Boolean,
    onToggleExpanded: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val skin = rememberPlayfieldSkin()
    val isPhone = PlayerSettings.isPhoneDevice(LocalConfiguration.current.smallestScreenWidthDp)
    val stageBg = rememberStageAnimTexture("gmbg", settings.backgroundStyle)
    val stageFrame = rememberStageAnimTexture("gmframe", settings.frameStyle)
    val judgeJustTex = rememberJudgeJustTexture()

    var phase by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(expanded) {
        if (!expanded) return@LaunchedEffect
        var lastNs = 0L
        while (true) {
            withFrameNanos { ns ->
                if (lastNs != 0L) {
                    val dt = ((ns - lastNs) / 1_000_000_000f).coerceIn(0f, 0.05f)
                    phase = (phase + dt) % 1000f
                }
                lastNs = ns
            }
        }
    }

    val effectiveSpeed = if (settings.dualPlay) 1.0f else settings.hiSpeed
    val speedLabel = "×" + String.format(java.util.Locale.ROOT, "%.1f", effectiveSpeed)
    val summary = buildString {
        append(speedLabel)
        append(" · ")
        append(if (settings.noteSizeSteps >= 0) "+${settings.noteSizeSteps}" else "${settings.noteSizeSteps}")
        append(" · ")
        append("${settings.judgeAreaPercent}%")
    }
    val shape = RoundedCornerShape(16.dp)

    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Color(0xD90A0E1B), shape),
    ) {
        // Clean borderless monitor header bar (expand/collapse handle)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(36.dp)
                .background(Color(0xB3141C34))
                .clickable(onClick = onToggleExpanded)
                .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                Modifier
                    .size(6.dp)
                    .background(if (expanded) GameTheme.TopEmeraldLight else GameTheme.GoldDim, CircleShape),
            )
            Icon(
                imageVector = Icons.Rounded.Visibility,
                contentDescription = null,
                tint = GameTheme.GoldBright,
                modifier = Modifier.size(14.dp),
            )
            Text(
                text = stringResource(R.string.settings_preview_title),
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.8.sp,
                ),
                color = GameTheme.GoldBright,
                maxLines = 1,
            )
            if (settings.dualPlay) PreviewTag("DUAL", GameTheme.OpponentBlueLight)
            if (settings.mods.anyEnabled) {
                val tag = if (settings.mods.enabled == setOf(ModId.AUTOPLAY)) {
                    "AUTO"
                } else {
                    "MOD ×${settings.mods.enabled.size}"
                }
                PreviewTag(tag, GameTheme.GoldBright)
            }
            if (settings.multiFxClassic) PreviewTag("CLASSIC", GameTheme.AmethystLight)
            Box(Modifier.weight(1f))
            Text(
                text = summary,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontFeatureSettings = "tnum",
                ),
                color = GameTheme.InkMuted,
                maxLines = 1,
            )
            Icon(
                imageVector = if (expanded) Icons.Rounded.KeyboardArrowUp else Icons.Rounded.KeyboardArrowDown,
                contentDescription = stringResource(R.string.settings_preview_toggle),
                tint = GameTheme.Gold,
                modifier = Modifier.size(18.dp),
            )
        }

        AnimatedVisibility(
            visible = expanded,
            enter = expandVertically() + fadeIn(),
            exit = shrinkVertically() + fadeOut(),
        ) {
            val shakeOffsetPx = if (settings.bigbangShake) {
                val p = (phase * 0.55f) % 1f
                if (p < 0.16f) {
                    val decay = 1f - p / 0.16f
                    sin(p * 120f) * decay * 6f
                } else {
                    0f
                }
            } else {
                0f
            }

            BoxWithConstraints(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(196.dp)
                    .fadingEdges(horizontal = 24.dp, vertical = 10.dp)
                    .background(GameTheme.NocturneDeep),
            ) {
                val h = maxHeight
                val density = LocalDensity.current

                // Geometry fractions inside the live preview stage
                val upperJudgeFrac = 0.15f
                val ringLineFrac = 0.58f
                val lowerJudgeFrac = 0.85f
                val captionFrac = previewCaptionYFraction(settings.judgeTextPos)
                val captionYFrac = lowerJudgeFrac - (lowerJudgeFrac - ringLineFrac) * captionFrac

                // Real imported stage background movie frame when selected & present
                if (stageBg != null) {
                    Image(
                        bitmap = stageBg,
                        contentDescription = null,
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.Crop,
                        alpha = 0.82f,
                    )
                }

                Canvas(Modifier.fillMaxSize()) {
                    val sw = size.width
                    val sh = size.height
                    val upperJudgeY = sh * upperJudgeFrac
                    val ringY = sh * ringLineFrac
                    val lowerJudgeY = sh * lowerJudgeFrac

                    if (stageBg == null) {
                        val bgTop = if (settings.backgroundStyle >= 0) Color(0xFF202A52) else Color(0xFF0D1226)
                        val bgBot = if (settings.backgroundStyle >= 0) Color(0xFF1A1E3E) else Color(0xFF151C38)
                        drawRect(brush = Brush.verticalGradient(listOf(bgTop, bgBot, Color(0xFF0B0F1E))))
                    } else {
                        drawRect(color = Color(0x330B0F1E))
                    }

                    // Subtle vertical lane dividers
                    for (i in 1..4) {
                        val lx = sw * (0.14f + i * 0.144f)
                        drawLine(
                            color = Color.White.copy(alpha = 0.055f),
                            start = Offset(lx, upperJudgeY),
                            end = Offset(lx, lowerJudgeY),
                            strokeWidth = 0.8.dp.toPx(),
                        )
                    }

                    // Sub-line guide (real atlas sprite when present)
                    val subY = (upperJudgeY + lowerJudgeY) * 0.5f
                    if (skin == null || !drawSkinSprite(skin, "sub_line", sw * 0.5f, subY, sw, 4.dp.toPx(), alpha = 0.25f)) {
                        drawLine(
                            color = Color.White.copy(alpha = 0.08f),
                            start = Offset(0f, subY),
                            end = Offset(sw, subY),
                            strokeWidth = 0.8.dp.toPx(),
                        )
                    }

                    // Determine side color roles matching PlayScreen rules
                    val localIsRed = when {
                        settings.dualPlay -> false
                        settings.playColor == PlayColor.Red -> true
                        settings.playColor == PlayColor.Blue -> false
                        else -> sin(phase * 1.9f) >= 0f
                    }
                    val rivalIsRed = !localIsRed
                    val localLineColor = if (localIsRed) GameTheme.LocalPinkLight else GameTheme.OpponentBlueLight
                    val rivalLineColor = if (rivalIsRed) GameTheme.LocalPinkLight else GameTheme.OpponentBlueLight
                    val noteScale = settings.noteScale(isPhone)
                    val noteDia = 24.dp.toPx() * noteScale
                    val ringDia = 28.dp.toPx() * noteScale
                    val beatGlow = 0.55f + 0.45f * (0.5f + 0.5f * cos(phase * 5.2f))
                    val rivalVisible = settings.opponentOpacityPercent > 0 || settings.dualPlay
                    val rivalAlpha = if (settings.dualPlay) 0.94f else settings.opponentOpacityPercent / 100f * 0.94f

                    // ---- Judgement Lines (real judge_bg_* + judge_line_*) ----
                    val rivalLineRole = if (rivalIsRed) "judge_line_local" else "judge_line_opponent"
                    val rivalBgRole = if (rivalIsRed) "judge_bg_local" else "judge_bg_opponent"
                    val localLineRole = if (localIsRed) "judge_line_local" else "judge_line_opponent"
                    val localBgRole = if (localIsRed) "judge_bg_local" else "judge_bg_opponent"

                    val rivalDrawn = skin != null && run {
                        drawSkinSprite(skin, rivalBgRole, sw * 0.5f, upperJudgeY, sw, 26.dp.toPx(), alpha = rivalAlpha * beatGlow * 0.72f, additive = true)
                        drawSkinSprite(skin, rivalLineRole, sw * 0.5f, upperJudgeY, sw, 6.dp.toPx(), alpha = rivalAlpha)
                    }
                    if (!rivalDrawn) drawJudgeLineFallback(sw, upperJudgeY, rivalLineColor, rivalAlpha, beatGlow)

                    val localDrawn = skin != null && run {
                        drawSkinSprite(skin, localBgRole, sw * 0.5f, lowerJudgeY, sw, 28.dp.toPx(), alpha = beatGlow * 0.78f, additive = true)
                        drawSkinSprite(skin, localLineRole, sw * 0.5f, lowerJudgeY, sw, 6.5.dp.toPx(), alpha = 1f)
                    }
                    if (!localDrawn) drawJudgeLineFallback(sw, lowerJudgeY, localLineColor, 1f, beatGlow)

                    // ---- Real HUD Score Digits (swaying on bigbangShake) ----
                    val hudCx = sw * 0.5f + shakeOffsetPx.dp.toPx()
                    val scoreRow = if (localIsRed) 0 else 1
                    val scoreDigits = listOf(0, 1, 2, 4, 5, 0)
                    val digitW = 11.dp.toPx()
                    val digitH = 14.dp.toPx()
                    val scoreTotalW = digitW * scoreDigits.size
                    var digitsDrawn = false
                    if (skin != null) {
                        scoreDigits.forEachIndexed { idx, d ->
                            val ok = drawSkinSprite(
                                skin = skin,
                                role = "hud_digits",
                                cx = hudCx - scoreTotalW / 2f + digitW * (idx + 0.5f),
                                cy = 11.dp.toPx(),
                                dstW = digitW,
                                dstH = digitH,
                                alpha = 0.92f,
                                cellCols = 10,
                                cellRows = 4,
                                cellCol = d,
                                cellRow = scoreRow,
                            )
                            if (ok) digitsDrawn = true
                        }
                    }
                    if (!digitsDrawn) {
                        drawRoundRect(
                            color = localLineColor.copy(alpha = 0.55f),
                            topLeft = Offset(hudCx - 28.dp.toPx(), 6.dp.toPx()),
                            size = Size(56.dp.toPx(), 6.dp.toPx()),
                            cornerRadius = CornerRadius(3.dp.toPx()),
                        )
                    }

                    // ---- 3 TOP Judgement Rings (exact 4-layer arcade order from rings.rs) ----
                    val ringXs = listOf(sw * 0.22f, sw * 0.50f, sw * 0.78f)
                    val ringMarkRole = if (localIsRed) "line_top_red_mark_you" else "line_top_blue_mark_you"
                    val ringLineRole = if (localIsRed) "line_top_red" else "line_top_blue"
                    val ringRotDeg = -((phase * 60f) % 60f) * (360f / 60f)
                    ringXs.forEach { rx ->
                        val drewRing = skin != null && run {
                            val p0 = drawSkinSprite(skin, "line_top_parts", rx, ringY, ringDia, ringDia, alpha = 0.92f)
                            drawSkinSprite(skin, ringMarkRole, rx, ringY, ringDia, ringDia, alpha = 0.5f + 0.45f * beatGlow)
                            drawSkinSprite(skin, ringLineRole, rx, ringY, ringDia, ringDia * 0.16f, alpha = 0.9f)
                            drawSkinSprite(skin, "line_top_eff", rx, ringY, ringDia, ringDia, alpha = 0.88f, rotationDeg = ringRotDeg, additive = true)
                            p0
                        }
                        if (!drewRing) {
                            val r = ringDia / 2f
                            drawCircle(GameTheme.GoldBright.copy(alpha = 0.7f), radius = r, center = Offset(rx, ringY), style = Stroke(width = 1.5.dp.toPx()))
                            drawLine(localLineColor, Offset(rx - r * 0.72f, ringY), Offset(rx + r * 0.72f, ringY), strokeWidth = 1.2.dp.toPx())
                        }
                    }

                    // ---- Lane Guide (real top_assist_bg + rising top_assist_line) ----
                    val speedCycle = 0.48f + effectiveSpeed * 0.24f
                    val topProg = (phase * speedCycle * 0.8f + 0.3f) % 1f
                    if (settings.laneGuide) {
                        val guideH = (lowerJudgeY - ringY).coerceAtLeast(24.dp.toPx())
                        val guideW = 26.dp.toPx()
                        val guideAlpha = (0.38f + 0.32f * sin(topProg * PI.toFloat())).coerceIn(0.18f, 0.72f)
                        val drewBg = skin != null && drawSkinSprite(
                            skin,
                            "top_assist_bg",
                            ringXs[1],
                            (ringY + lowerJudgeY) * 0.5f,
                            guideW,
                            guideH,
                            alpha = guideAlpha,
                            additive = true,
                        )
                        if (!drewBg) {
                            drawRect(
                                brush = Brush.verticalGradient(
                                    listOf(GameTheme.TopEmeraldLight.copy(alpha = guideAlpha * 0.55f), Color.Transparent),
                                    startY = ringY,
                                    endY = lowerJudgeY,
                                ),
                                topLeft = Offset(ringXs[1] - guideW / 2f, ringY),
                                size = Size(guideW, guideH),
                            )
                        }
                        if (skin != null) {
                            for (c in 0..1) {
                                val cyFrac = (phase * 1.4f + c * 0.5f) % 1f
                                val cy = lowerJudgeY - guideH * cyFrac
                                drawSkinSprite(
                                    skin,
                                    "top_assist_line",
                                    ringXs[1],
                                    cy,
                                    22.dp.toPx(),
                                    18.dp.toPx(),
                                    alpha = guideAlpha * (1f - kotlin.math.abs(cyFrac - 0.5f) * 1.2f).coerceIn(0.2f, 1f),
                                    additive = true,
                                )
                            }
                        }
                    }

                    // ---- Hitbox Brackets (scaled by judgeAreaPercent) ----
                    if (settings.judgeAreaOverlay || focus == PreviewFocus.Hitbox) {
                        val scale = judgeAreaPreviewScale(settings.judgeAreaPercent)
                        val boxW = 36.dp.toPx() * scale
                        val boxH = 20.dp.toPx() * scale
                        ringXs.forEachIndexed { idx, bx ->
                            val tint = when (idx) {
                                0 -> Color(0xFFFFD65C) // tap
                                1 -> Color(0xFFFFFFFF) // long
                                else -> Color(0xFF53D6FF) // slide
                            }
                            drawHitboxBrackets(bx, lowerJudgeY, boxW, boxH, tint.copy(alpha = 0.85f))
                        }
                        val topBox = 24.dp.toPx() * scale
                        drawHitboxBrackets(ringXs[1], ringY, topBox, topBox * 0.85f, Color(0xFFFFD65C).copy(alpha = 0.78f))
                    }

                    // ---- Real Long Hold Note on left-outer lane ----
                    val longProg = (phase * speedCycle * 0.65f + 0.15f) % 1f
                    val longHeadY = upperJudgeY + (lowerJudgeY - upperJudgeY) * longProg
                    val longTailY = (longHeadY - 38.dp.toPx()).coerceAtLeast(upperJudgeY)
                    val longX = sw * 0.12f
                    val longBodyRole = if (localIsRed) "long_body_local" else "long_body_opponent"
                    val longHeadRole = if (localIsRed) "long_head_local" else "long_head_opponent"
                    val longTailBgRole = if (localIsRed) "long_tail_bg_local" else "long_tail_bg_opponent"
                    val longTailRole = if (localIsRed) "long_tail_local" else "long_tail_opponent"
                    if (skin != null) {
                        val bodyH = (longHeadY - longTailY).coerceAtLeast(1f)
                        drawSkinSprite(skin, longBodyRole, longX, (longHeadY + longTailY) * 0.5f, noteDia * 0.72f, bodyH, alpha = 0.92f)
                        drawSkinSprite(skin, longTailBgRole, longX, longTailY, noteDia * 0.85f, noteDia * 0.85f, alpha = 0.85f)
                        drawSkinSprite(skin, longTailRole, longX, longTailY, noteDia * 0.82f, noteDia * 0.82f, alpha = 0.95f)
                        drawSkinSprite(skin, longHeadRole, longX, longHeadY, noteDia * 0.92f, noteDia * 0.92f, alpha = 1f)
                    }

                    // ---- Real Simultaneous-Press Chord Pair ----
                    val chordProg = (phase * speedCycle) % 1f
                    val chordY = upperJudgeY + (lowerJudgeY - upperJudgeY) * chordProg
                    val chordLeftX = sw * 0.30f
                    val chordRightX = sw * 0.72f

                    if (settings.simBeam) {
                        val beamColor = Color(0xFF000000L or (settings.simBeamColor.toLong() and 0xFFFFFFL))
                        drawLine(beamColor.copy(alpha = 0.36f), Offset(chordLeftX, chordY), Offset(chordRightX, chordY), strokeWidth = 6.dp.toPx(), cap = StrokeCap.Round)
                        drawLine(Color.White.copy(alpha = 0.9f), Offset(chordLeftX, chordY), Offset(chordRightX, chordY), strokeWidth = 1.6.dp.toPx(), cap = StrokeCap.Round)
                    }

                    val localTapRole = if (localIsRed) "tap_local" else "tap_opponent"
                    val doujiRole = if (settings.multiFxClassic) "douji_ring_classic" else "douji_ring"
                    val doujiSize = noteDia * (if (settings.multiFxClassic) 1.9f else 1.48f)
                    listOf(chordLeftX, chordRightX).forEach { nx ->
                        val drewDouji = skin != null && drawSkinSprite(
                            skin,
                            doujiRole,
                            nx,
                            chordY,
                            doujiSize,
                            doujiSize,
                            alpha = if (settings.multiFxClassic) 0.9f else 0.96f,
                            additive = settings.multiFxClassic,
                        )
                        if (!drewDouji) {
                            drawCircle(
                                color = if (settings.multiFxClassic) GameTheme.AmethystLight else GameTheme.DoujiGoldLight,
                                radius = noteDia * 0.7f,
                                center = Offset(nx, chordY),
                                style = Stroke(width = 1.8.dp.toPx()),
                            )
                        }
                        if (skin == null || !drawSkinSprite(skin, localTapRole, nx, chordY, noteDia, noteDia)) {
                            drawGlassNoteFallback(nx, chordY, noteDia / 2f, localLineColor)
                        }
                        if (settings.justCollection) {
                            if (skin == null || !drawSkinSprite(skin, "collection_ring", nx, chordY, noteDia * 1.25f, noteDia * 1.25f, additive = true)) {
                                drawCircle(GameTheme.GoldBright, radius = 2.8.dp.toPx(), center = Offset(nx + noteDia * 0.45f, chordY - noteDia * 0.45f))
                            }
                        }
                    }

                    // ---- Real Wide Slide / Bigbang bar ----
                    val slideProg = (phase * 0.55f) % 1f
                    if (slideProg > 0.25f) {
                        val sp = ((slideProg - 0.25f) / 0.75f).coerceIn(0f, 1f)
                        val slideY = upperJudgeY + (lowerJudgeY - upperJudgeY) * sp
                        val slideRole = if (localIsRed) "wide_small_local" else "wide_small_opponent"
                        val slideW = 68.dp.toPx() * noteScale
                        val slideH = 20.dp.toPx() * noteScale
                        if (skin != null) {
                            drawSkinSprite(skin, slideRole, sw * 0.88f, slideY, slideW, slideH, alpha = 0.96f)
                        }
                    }

                    // ---- Real Rival Note (upper half when visible or in dual play) ----
                    if (rivalVisible) {
                        val rivalProg = (phase * speedCycle * 0.9f + 0.5f) % 1f
                        val rivalY = lowerJudgeY - (lowerJudgeY - upperJudgeY) * rivalProg
                        val rivalTapRole = if (rivalIsRed) "tap_local" else "tap_opponent"
                        if (skin == null || !drawSkinSprite(skin, rivalTapRole, sw * 0.50f, rivalY, noteDia * 0.92f, noteDia * 0.92f, alpha = 0.92f)) {
                            drawGlassNoteFallback(sw * 0.50f, rivalY, noteDia * 0.46f, rivalLineColor)
                        }
                    }

                    // ---- Real TOP Note ----
                    val topY = upperJudgeY + (ringY - upperJudgeY) * topProg
                    val topRole = if (localIsRed) "top_local" else "top_opponent"
                    if (skin == null || !drawSkinSprite(skin, topRole, ringXs[1], topY, noteDia * 1.05f, noteDia * 1.05f)) {
                        val triR = noteDia * 0.5f
                        val tri = Path().apply {
                            moveTo(ringXs[1], topY - triR)
                            lineTo(ringXs[1] + triR * 0.92f, topY + triR * 0.72f)
                            lineTo(ringXs[1] - triR * 0.92f, topY + triR * 0.72f)
                            close()
                        }
                        drawPath(tri, GameTheme.TopEmeraldLight)
                    }

                    // ---- Real Hit Burst Effects (reflects alternateLowerHits / alternateUpperHits) ----
                    if (skin != null) {
                        val sparkCycle = (phase * 1.6f) % 1f
                        if (sparkCycle < 0.55f) {
                            val spFrac = sparkCycle / 0.55f
                            val frameIdx = (spFrac * 29f).toInt().coerceIn(0, 29)
                            val col = frameIdx % 10
                            val row = frameIdx / 10
                            val hitAlpha = (1f - spFrac * 0.65f).coerceIn(0f, 1f)
                            val hitX = chordLeftX
                            if (settings.alternateLowerHits) {
                                drawSkinSprite(skin, "slide_burst_flash", hitX, lowerJudgeY, 64.dp.toPx(), 48.dp.toPx(), alpha = hitAlpha, additive = true)
                                drawSkinSprite(skin, "hold_loop_ring", hitX, lowerJudgeY, 52.dp.toPx(), 52.dp.toPx(), alpha = hitAlpha * 0.8f, additive = true)
                            } else {
                                drawSkinSprite(skin, "hit_column", hitX, lowerJudgeY - 14.dp.toPx(), 26.dp.toPx(), 44.dp.toPx(), alpha = hitAlpha * 0.75f, additive = true)
                                drawSkinSprite(skin, "hit_sparks", hitX, lowerJudgeY, 44.dp.toPx(), 46.dp.toPx(), alpha = hitAlpha, additive = true, cellCols = 10, cellRows = 3, cellCol = col, cellRow = row)
                            }
                            if (rivalVisible && settings.alternateUpperHits) {
                                drawSkinSprite(skin, "slide_burst_flash", sw * 0.50f, upperJudgeY, 56.dp.toPx(), 42.dp.toPx(), alpha = hitAlpha * 0.85f, additive = true)
                            }
                        }
                    }

                    // Optional dashed guideline when tuning caption size/position
                    if (focus == PreviewFocus.NotesAndText) {
                        val cy = sh * captionYFrac
                        drawLine(
                            color = GameTheme.GoldBright.copy(alpha = 0.4f),
                            start = Offset(sw * 0.16f, cy),
                            end = Offset(sw * 0.84f, cy),
                            strokeWidth = 0.8.dp.toPx(),
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(6f, 6f)),
                        )
                    }

                    // Atlas `judge_just_00` when the skin packs it directly inside the atlas
                    if (judgeJustTex == null && skin != null) {
                        val capW = 60.dp.toPx() * (settings.judgeTextSize / 100f).coerceIn(0.5f, 2f)
                        val capH = 20.dp.toPx() * (settings.judgeTextSize / 100f).coerceIn(0.5f, 2f)
                        drawSkinSprite(skin, "judge_just_00", sw * 0.5f, sh * captionYFrac, capW, capH, alpha = 0.94f)
                    }
                }

                // Imported `gmparts/judge_just_00` texture or crisp GameSerif fallback
                val hasAtlasCaption = skin != null &&
                    resolveBundledSprite(skin.primary?.parsed, skin.fallback?.parsed, "judge_just_00") != null
                val captionScale = (settings.judgeTextSize / 100f).coerceIn(0.5f, 2f)
                val captionY = h * captionYFrac - (12.dp * captionScale)
                if (judgeJustTex != null) {
                    Image(
                        bitmap = judgeJustTex,
                        contentDescription = null,
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .offset(y = captionY.coerceIn(18.dp, h - 24.dp))
                            .size(width = 74.dp * captionScale, height = 24.dp * captionScale),
                        contentScale = ContentScale.Fit,
                    )
                } else if (!hasAtlasCaption) {
                    val captionSp = with(density) { (11.5f * captionScale).coerceIn(7f, 22f).sp }
                    Text(
                        text = "JUST",
                        style = MaterialTheme.typography.titleSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                            fontSize = captionSp,
                            lineHeight = captionSp,
                            shadow = Shadow(Color(0xE60B0F1E), Offset(0f, 1.5f), 5f),
                        ),
                        color = GameTheme.GoldBright.copy(alpha = 0.94f),
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .offset(y = captionY.coerceIn(20.dp, h - 22.dp)),
                    )
                }

                // Real imported stage frame overlay, or miniature built-in DESIGN.md v2 frame.
                if (stageFrame != null) {
                    Image(
                        bitmap = stageFrame,
                        contentDescription = null,
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.FillBounds,
                        alpha = 0.72f,
                    )
                } else {
                    val localAccent = when {
                        settings.dualPlay -> GameTheme.OpponentBlue
                        settings.playColor == PlayColor.Blue -> GameTheme.OpponentBlue
                        else -> GameTheme.LocalPink
                    }
                    Canvas(Modifier.fillMaxSize()) {
                        drawDefaultPreviewStageFrame(localAccent)
                    }
                }
            }
        }
    }
}

@Composable
private fun PreviewTag(label: String, accent: Color) {
    val shape = RoundedCornerShape(6.dp)
    Box(
        modifier = Modifier
            .clip(shape)
            .background(accent.copy(alpha = 0.16f), shape)
            .padding(horizontal = 5.dp, vertical = 1.dp),
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = GameSerif,
                fontSize = 9.sp,
                lineHeight = 11.sp,
                fontWeight = FontWeight.Bold,
            ),
            color = accent,
            maxLines = 1,
        )
    }
}

private fun DrawScope.drawDefaultPreviewStageFrame(localAccent: Color) {
    val w = size.width
    val h = size.height
    val railColor = GameTheme.Gold.copy(alpha = 0.56f)
    val railHi = GameTheme.Gold98.copy(alpha = 0.22f)
    val canopyH = 12.dp.toPx()
    val deckH = 12.dp.toPx()

    // Top canopy and bottom console deck trim rails (no left/right side pillars)
    drawRect(Color(0xB80D1224), topLeft = Offset.Zero, size = Size(w, canopyH))
    drawRect(Color(0xC20E1428), topLeft = Offset(0f, h - deckH), size = Size(w, deckH))
    drawLine(railColor, Offset(0f, canopyH), Offset(w, canopyH), strokeWidth = 1.dp.toPx())
    drawLine(railHi, Offset(8.dp.toPx(), canopyH - 1.dp.toPx()), Offset(w - 8.dp.toPx(), canopyH - 1.dp.toPx()), strokeWidth = 0.6.dp.toPx())
    drawLine(GameTheme.GoldBright.copy(alpha = 0.65f), Offset(0f, h - deckH), Offset(w, h - deckH), strokeWidth = 1.1.dp.toPx())
    drawLine(railHi, Offset(8.dp.toPx(), h - deckH + 1.dp.toPx()), Offset(w - 8.dp.toPx(), h - deckH + 1.dp.toPx()), strokeWidth = 0.6.dp.toPx())
    // Player-side breathing console bar
    drawLine(
        localAccent.copy(alpha = 0.45f),
        Offset(w * 0.2f, h - deckH + 3.dp.toPx()),
        Offset(w * 0.8f, h - deckH + 3.dp.toPx()),
        strokeWidth = 1.6.dp.toPx(),
        cap = StrokeCap.Round,
    )
}

private fun DrawScope.drawJudgeLineFallback(width: Float, y: Float, hue: Color, alpha: Float, glow: Float) {
    val bandH = (4.5f + 2.5f * glow).dp.toPx()
    drawRect(
        brush = Brush.verticalGradient(
            listOf(Color.Transparent, hue.copy(alpha = 0.28f * alpha * glow), Color.Transparent),
            startY = y - bandH,
            endY = y + bandH,
        ),
        topLeft = Offset(0f, y - bandH),
        size = Size(width, bandH * 2f),
    )
    drawLine(hue.copy(alpha = 0.95f * alpha), Offset(0f, y), Offset(width, y), strokeWidth = 2.dp.toPx())
}

private fun DrawScope.drawGlassNoteFallback(cx: Float, cy: Float, r: Float, hue: Color) {
    drawCircle(hue.copy(alpha = 0.25f), radius = r * 1.25f, center = Offset(cx, cy))
    drawCircle(hue, radius = r, center = Offset(cx, cy))
    drawCircle(Color.White.copy(alpha = 0.85f), radius = r - 0.8.dp.toPx(), center = Offset(cx, cy), style = Stroke(width = 1.dp.toPx()))
}

private fun DrawScope.drawHitboxBrackets(cx: Float, cy: Float, w: Float, h: Float, color: Color) {
    val halfW = w / 2f
    val halfH = h / 2f
    val arm = minOf(halfW, halfH) * 0.45f
    val strokeW = 1.5.dp.toPx()
    val corners = listOf(
        Offset(cx - halfW, cy - halfH) to (1f to 1f),
        Offset(cx + halfW, cy - halfH) to (-1f to 1f),
        Offset(cx - halfW, cy + halfH) to (1f to -1f),
        Offset(cx + halfW, cy + halfH) to (-1f to -1f),
    )
    corners.forEach { (pt, dir) ->
        drawLine(color, pt, Offset(pt.x + arm * dir.first, pt.y), strokeWidth = strokeW, cap = StrokeCap.Round)
        drawLine(color, pt, Offset(pt.x, pt.y + arm * dir.second), strokeWidth = strokeW, cap = StrokeCap.Round)
    }
}

/**
 * Clean borderless timing diagram for audio offset calibration (-300..+300 ms).
 */
@Composable
fun OffsetSyncDiagram(
    audioOffsetMs: Int,
    modifier: Modifier = Modifier,
) {
    var beatPhase by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(Unit) {
        var lastNs = 0L
        while (true) {
            withFrameNanos { ns ->
                if (lastNs != 0L) {
                    val dt = ((ns - lastNs) / 1_000_000_000f).coerceIn(0f, 0.05f)
                    beatPhase = (beatPhase + dt * 1.1f) % 1f
                }
                lastNs = ns
            }
        }
    }

    val frac = offsetBarFraction(audioOffsetMs)
    val shape = RoundedCornerShape(12.dp)

    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Color(0x78090E1B), shape)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                stringResource(R.string.settings_offset_early_label) + " (−)",
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.OpponentBlueLight,
            )
            Text(
                stringResource(R.string.settings_offset_sync_label) + " · 0 ms",
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                ),
                color = GameTheme.GoldBright,
            )
            Text(
                "(+) " + stringResource(R.string.settings_offset_late_label),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.LocalPinkLight,
            )
        }

        Canvas(Modifier.fillMaxWidth().height(50.dp)) {
            val cy = size.height * 0.48f
            val leftPad = 10.dp.toPx()
            val rightPad = size.width - 10.dp.toPx()
            val trackW = (rightPad - leftPad).coerceAtLeast(1f)
            val centerX = leftPad + trackW * 0.5f
            val markerX = leftPad + trackW * frac

            drawLine(
                color = GameTheme.GoldDim.copy(alpha = 0.35f),
                start = Offset(leftPad, cy),
                end = Offset(rightPad, cy),
                strokeWidth = 3.dp.toPx(),
                cap = StrokeCap.Round,
            )

            listOf(0f, 0.25f, 0.5f, 0.75f, 1f).forEach { t ->
                val tx = leftPad + trackW * t
                val isCenter = t == 0.5f
                val tickH = if (isCenter) 15.dp.toPx() else 6.dp.toPx()
                drawLine(
                    color = if (isCenter) GameTheme.GoldBright else GameTheme.InkMuted.copy(alpha = 0.45f),
                    start = Offset(tx, cy - tickH),
                    end = Offset(tx, cy + tickH),
                    strokeWidth = if (isCenter) 2.dp.toPx() else 1.dp.toPx(),
                    cap = StrokeCap.Round,
                )
            }

            val pulseWave = (1f - beatPhase).coerceIn(0f, 1f)
            drawCircle(
                color = GameTheme.GoldBright.copy(alpha = pulseWave * 0.42f),
                radius = (5f + beatPhase * 18f).dp.toPx(),
                center = Offset(centerX, cy),
                style = Stroke(width = 1.4.dp.toPx()),
            )

            val vectorLeft = minOf(centerX, markerX)
            val vectorSpan = kotlin.math.abs(markerX - centerX)
            val accent = when {
                audioOffsetMs > 0 -> GameTheme.LocalPinkLight
                audioOffsetMs < 0 -> GameTheme.OpponentBlueLight
                else -> GameTheme.GoldBright
            }
            if (vectorSpan > 1f) {
                drawLine(
                    color = accent.copy(alpha = 0.85f),
                    start = Offset(vectorLeft, cy),
                    end = Offset(vectorLeft + vectorSpan, cy),
                    strokeWidth = 4.5.dp.toPx(),
                    cap = StrokeCap.Round,
                )
            }

            drawCircle(color = accent.copy(alpha = 0.30f), radius = 12.dp.toPx(), center = Offset(markerX, cy))
            drawCircle(color = accent, radius = 6.5.dp.toPx(), center = Offset(markerX, cy))
            drawCircle(color = Color.White, radius = 6.5.dp.toPx(), center = Offset(markerX, cy), style = Stroke(width = 1.4.dp.toPx()))
        }

        Row(
            Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            listOf("−300", "−150", "0", "+150", "+300").forEach { tick ->
                Text(
                    tick,
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontFamily = GameSerif,
                        fontSize = 10.sp,
                        fontFeatureSettings = "tnum",
                    ),
                    color = if (tick == "0") GameTheme.GoldBright else GameTheme.InkMuted.copy(alpha = 0.72f),
                )
            }
        }
    }
}
