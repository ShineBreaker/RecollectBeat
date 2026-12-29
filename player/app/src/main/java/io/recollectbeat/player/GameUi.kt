package io.recollectbeat.player

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlin.math.roundToInt

/**
 * Shared visual language aligned with DESIGN.md v2 (`scripts/art/tokens.py`):
 * Starlit Nocturne glass chrome, Brushed Champagne Gold filigree, Liquid Glass action jewels,
 * and Smartisan warm cotton parchment for card/detail surfaces.
 */
object GameTheme {
    // Existing core tokens (values harmonized with DESIGN.md v2)
    val GoldBright get() = skinTokens.color("gold_bright", Color(0xFFE8D29B)) // gold_80
    val Gold get() = skinTokens.color("accent_primary", Color(0xFFC7A65E)) // gold_60
    val GoldDim get() = skinTokens.color("gold_dim", Color(0xFF94763B)) // gold_40
    val InkLight get() = skinTokens.color("ink_primary", Color(0xFFFBF8F1)) // surface_low
    val InkMuted get() = skinTokens.color("ink_muted", Color(0xFFB8AD98))
    val PanelDark get() = skinTokens.color("surface_card", Color(0xE6101528)) // NocturneDark @ 90%
    val PanelDarkSolid get() = skinTokens.color("surface_card", Color(0xFF101528)) // NocturneDark
    val LineGold get() = skinTokens.color("accent_primary", Color(0x8CC7A65E)) // gold_60 @ 55%

    /** Ink for text painted on the light parchment textures (cards, detail panel). */
    val ArcadeInk = Color(0xFF262018) // on_surface

    // Nocturne glass surfaces
    val NocturneDeep get() = skinTokens.color("surface_deep", Color(0xFF0B0F1E))
    val NocturneDark get() = skinTokens.color("surface_card", Color(0xFF101528))
    val NocturneMid get() = skinTokens.color("surface_elevated", Color(0xFF151B32))
    val NocturneLight get() = skinTokens.color("surface_elevated", Color(0xFF1D2440))
    val GlassCard get() = skinTokens.color("surface_card", Color(0xCC141B30))
    val GlassCardElevated get() = skinTokens.color("surface_elevated", Color(0xE01A223D))
    val GlassTrack = Color(0x990A0E1B)

    // Cotton parchment
    val PaperLowest = Color(0xFFFFFDF9)
    val PaperLow = Color(0xFFFBF8F1)
    val Paper = Color(0xFFF4EFE3)
    val PaperLine = Color(0xFFDDD3BC)

    // Brushed gold endpoints
    val Gold98 = Color(0xFFFFFBF0)
    val GoldDeep = Color(0xFF4A3A1B)

    // Liquid Glass Jewels
    val AmethystRim = Color(0xFFF5DBFF)
    val AmethystLight = Color(0xFFB866EB)
    val AmethystCore get() = skinTokens.color("accent_primary", Color(0xFF8A34C9))
    val AmethystDeep = Color(0xFF541B87)

    val SapphireRim = Color(0xFFD6EEFF)
    val SapphireLight = Color(0xFF4DA3F5)
    val SapphireCore get() = skinTokens.color("accent_secondary", Color(0xFF2472D4))
    val SapphireDeep = Color(0xFF14438A)

    // Playfield semantic hues
    val LocalPink get() = skinTokens.color("local_color", Color(0xFFED2B84))
    val LocalPinkLight get() = skinTokens.color("local_color", Color(0xFFFF70B0))
    val OpponentBlue get() = skinTokens.color("opponent_color", Color(0xFF1894EC))
    val OpponentBlueLight get() = skinTokens.color("opponent_color", Color(0xFF62C8FF))
    val TopEmerald get() = skinTokens.color("top_color", Color(0xFF27BA50))
    val TopEmeraldLight get() = skinTokens.color("top_color", Color(0xFF6EE87C))
    val DoujiGold = Color(0xFFE8A620)
    val DoujiGoldLight = Color(0xFFFFD65C)
    val SwitchViolet = Color(0xFF8C3CD6)
    val DangerRed get() = skinTokens.color("danger_color", Color(0xFFD93B40))
}

/** Difficulty visual triplet synchronized with DESIGN.md §2.5 and tokens.py. */
data class DifficultyVisual(
    val light: Color,
    val core: Color,
    val deep: Color,
    val shortTag: String,
)

fun difficultyVisual(diff: String): DifficultyVisual = when (diff) {
    "b" -> DifficultyVisual(
        light = Color(0xFF7FE092),
        core = skinTokens.color(diff, Color(0xFF2E9E4C)),
        deep = Color(0xFF18632D),
        shortTag = "BSC",
    )
    "m" -> DifficultyVisual(
        light = Color(0xFFFFD375),
        core = skinTokens.color(diff, Color(0xFFDE8A1F)),
        deep = Color(0xFF8C4E0B),
        shortTag = "MED",
    )
    "h" -> DifficultyVisual(
        light = Color(0xFFFF8E8E),
        core = skinTokens.color(diff, Color(0xFFD93B40)),
        deep = Color(0xFF85191F),
        shortTag = "HRD",
    )
    "s" -> DifficultyVisual(
        light = Color(0xFF4DA3F5),
        core = skinTokens.color(diff, Color(0xFF2472D4)),
        deep = Color(0xFF14438A),
        shortTag = "SPC",
    )
    "w" -> DifficultyVisual(
        light = Color(0xFFDCA8FF),
        core = skinTokens.color(diff, Color(0xFF9342CC)),
        deep = Color(0xFF521B80),
        shortTag = "WH",
    )
    else -> DifficultyVisual(
        light = Color(0xFFFF8E8E),
        core = skinTokens.color(diff, Color(0xFFD93B40)),
        deep = Color(0xFF85191F),
        shortTag = diff.uppercase().take(3),
    )
}

/** Color crest for rank indices 0..6 (C, B, A, AA, AAA, AAA+, S). */
fun rankColor(rankIndex: Int): Color = when (rankIndex) {
    0 -> Color(0xFFA6927A) // C — muted bronze
    1 -> Color(0xFFC98B5E) // B — warm copper
    2 -> Color(0xFF8AC4F2) // A — silver-blue
    3 -> Color(0xFF66D9A3) // AA — emerald-teal
    4 -> Color(0xFFE8C15A) // AAA — champagne gold
    5 -> Color(0xFFFFE599) // AAA+ — radiant gold
    6 -> Color(0xFFF2C2FF) // S — luminous amethyst-gold
    else -> GameTheme.InkMuted
}

/** Serif display face for the whole UI: the bundled LXGW Neo ZhiSong (霞鹜新致宋,
 * IPA Font License — license in assets/fonts/IPA-LXGWNeoZhiSong.txt). The platform serif
 * falls back to a sans design for CJK glyphs, which the arcade look cannot afford. */
val GameSerif: FontFamily get() = skinTokens.serif ?: bundledSerif
val GameNumeric: FontFamily get() = skinTokens.numeric ?: GameSerif

private val bundledSerif by lazy {
    FontFamily(Font(R.font.game_serif))
}

/** Pure symmetric vertical safe margin calculation (unit-tested on JVM). */
internal fun computeSymmetricSafePaddingDp(
    topInsetDp: Float,
    bottomInsetDp: Float,
    minReserveDp: Float = 48f,
): Float = maxOf(minReserveDp, topInsetDp, bottomInsetDp)

/**
 * Symmetric top and bottom safe margin for full-screen / edge-to-edge layouts.
 * Reads `systemBars | displayCutout` ignoring visibility so hidden transient bars
 * (arcade immersive mode) still reserve equal safe space on top and bottom edges.
 */
@Composable
fun symmetricVerticalSafePadding(minReserve: Dp = 48.dp): Dp {
    val density = LocalDensity.current
    val view = LocalView.current
    val cutout = WindowInsets.displayCutout.asPaddingValues()
    val cutoutTop = cutout.calculateTopPadding().value
    val cutoutBottom = cutout.calculateBottomPadding().value
    val rootInsets = view.rootWindowInsets?.getInsetsIgnoringVisibility(
        android.view.WindowInsets.Type.systemBars() or android.view.WindowInsets.Type.displayCutout(),
    )
    val sysTop = rootInsets?.let { with(density) { it.top.toDp().value } } ?: 0f
    val sysBottom = rootInsets?.let { with(density) { it.bottom.toDp().value } } ?: 0f
    return computeSymmetricSafePaddingDp(
        topInsetDp = maxOf(cutoutTop, sysTop),
        bottomInsetDp = maxOf(cutoutBottom, sysBottom),
        minReserveDp = minReserve.value,
    ).dp
}

/** True when the current window is wider than it is tall (landscape / wide freeform window). */
@Composable
fun isLandscapeScreen(): Boolean {
    val windowSize = LocalWindowInfo.current.containerSize
    if (windowSize.width > 0 && windowSize.height > 0) {
        return windowSize.width > windowSize.height
    }
    val cfg = LocalConfiguration.current
    return cfg.screenWidthDp > cfg.screenHeightDp
}

/** Safe-area margins for screen chrome: horizontal-aware in landscape, symmetric in portrait. */
data class ScreenSafePadding(
    val top: Dp,
    val bottom: Dp,
    val start: Dp,
    val end: Dp,
)

/** Pure safe-margin calculation for portrait vs landscape (unit-tested on JVM). */
internal fun computeScreenSafePaddingDp(
    landscape: Boolean,
    topInsetDp: Float,
    bottomInsetDp: Float,
    leftInsetDp: Float,
    rightInsetDp: Float,
    portraitMinReserveDp: Float = 48f,
    landscapeMinVerticalDp: Float = 10f,
    landscapeMinHorizontalDp: Float = 12f,
): ScreenSafePadding {
    val left = leftInsetDp.coerceAtLeast(0f)
    val right = rightInsetDp.coerceAtLeast(0f)
    return if (landscape) {
        val horizontal = maxOf(landscapeMinHorizontalDp, left, right).dp
        ScreenSafePadding(
            top = maxOf(landscapeMinVerticalDp, topInsetDp).dp,
            bottom = maxOf(landscapeMinVerticalDp, bottomInsetDp).dp,
            start = horizontal,
            end = horizontal,
        )
    } else {
        val vertical = maxOf(portraitMinReserveDp, topInsetDp, bottomInsetDp).dp
        ScreenSafePadding(
            top = vertical,
            bottom = vertical,
            start = left.dp,
            end = right.dp,
        )
    }
}

/**
 * Safe margins that read `displayCutout` and `rootWindowInsets` (`systemBars | displayCutout`)
 * ignoring visibility. In landscape, cutout on one side protects both left and right edges
 * symmetrically so neither edge slides under a camera cutout.
 */
@Composable
fun screenSafePadding(): ScreenSafePadding {
    val density = LocalDensity.current
    val view = LocalView.current
    val layoutDirection = LocalLayoutDirection.current
    val cutout = WindowInsets.displayCutout.asPaddingValues()
    val cutoutTop = cutout.calculateTopPadding().value
    val cutoutBottom = cutout.calculateBottomPadding().value
    val cutoutLeft = cutout.calculateLeftPadding(LayoutDirection.Ltr).value
    val cutoutRight = cutout.calculateRightPadding(LayoutDirection.Ltr).value
    val rootInsets = view.rootWindowInsets?.getInsetsIgnoringVisibility(
        android.view.WindowInsets.Type.systemBars() or android.view.WindowInsets.Type.displayCutout(),
    )
    val sysTop = rootInsets?.let { with(density) { it.top.toDp().value } } ?: 0f
    val sysBottom = rootInsets?.let { with(density) { it.bottom.toDp().value } } ?: 0f
    val sysLeft = rootInsets?.let { with(density) { it.left.toDp().value } } ?: 0f
    val sysRight = rootInsets?.let { with(density) { it.right.toDp().value } } ?: 0f
    val physicalLeft = maxOf(cutoutLeft, sysLeft)
    val physicalRight = maxOf(cutoutRight, sysRight)
    val startInset = if (layoutDirection == LayoutDirection.Rtl) physicalRight else physicalLeft
    val endInset = if (layoutDirection == LayoutDirection.Rtl) physicalLeft else physicalRight
    return computeScreenSafePaddingDp(
        landscape = isLandscapeScreen(),
        topInsetDp = maxOf(cutoutTop, sysTop),
        bottomInsetDp = maxOf(cutoutBottom, sysBottom),
        leftInsetDp = startInset,
        rightInsetDp = endInset,
    )
}

private fun edgeGradient(
    end: Offset,
    fraction: Float,
    startFade: Boolean,
    endFade: Boolean,
    color: Color = Color.Black,
) = Brush.linearGradient(
    0f to if (startFade) color.copy(alpha = 0f) else color,
    fraction to color,
    1f - fraction to color,
    1f to if (endFade) color.copy(alpha = 0f) else color,
    end = end,
)

// 遮罩跟随视口，放在滚动修饰符外侧。离屏合成让渐隐露出原背景，避免擦掉下层内容。
internal fun Modifier.fadingEdges(
    state: ScrollableState? = null,
    horizontal: Dp = 0.dp,
    vertical: Dp = 0.dp,
): Modifier = graphicsLayer {
    compositingStrategy = if (state == null || state.canScrollBackward || state.canScrollForward) {
        CompositingStrategy.Offscreen
    } else {
        CompositingStrategy.Auto
    }
}.drawWithCache {
    val before = state?.canScrollBackward ?: true
    val after = state?.canScrollForward ?: true
    val rtl = layoutDirection == LayoutDirection.Rtl
    val xMask = if (horizontal > 0.dp && size.width > 0f && (before || after)) {
        edgeGradient(
            Offset(size.width, 0f), (horizontal.toPx() / size.width).coerceAtMost(0.25f),
            if (rtl) after else before, if (rtl) before else after,
        )
    } else null
    val yMask = if (vertical > 0.dp && size.height > 0f && (before || after)) {
        edgeGradient(Offset(0f, size.height), (vertical.toPx() / size.height).coerceAtMost(0.25f), before, after)
    } else null
    onDrawWithContent {
        drawContent()
        if (xMask != null) drawRect(xMask, blendMode = BlendMode.DstIn)
        if (yMask != null) drawRect(yMask, blendMode = BlendMode.DstIn)
    }
}

@Composable
internal fun Modifier.fadingVerticalScroll(state: ScrollState = rememberScrollState()): Modifier =
    fadingEdges(state, vertical = 28.dp).verticalScroll(state)

@Composable
internal fun Modifier.fadingHorizontalScroll(state: ScrollState = rememberScrollState()): Modifier =
    fadingEdges(state, horizontal = 20.dp).horizontalScroll(state)

internal fun Modifier.fadingMarquee(): Modifier =
    fadingEdges(horizontal = 4.dp).basicMarquee().padding(horizontal = 4.dp)

/** Whisper-thin horizontal separator for calm spacing inside tonal cards. */
@Composable
fun SubtleDivider(modifier: Modifier = Modifier) {
    Box(
        modifier
            .fillMaxWidth()
            .height(0.6.dp)
            .background(Color.White.copy(alpha = 0.08f)),
    )
}

/** Elevated Nocturne glass modal shell with a whisper-thin champagne hairline (reserved for floating dialogs/panels). */
fun Modifier.goldFrame(corner: Dp = 16.dp): Modifier {
    val shape = RoundedCornerShape(skinTokens.cardCorner ?: corner)
    return this
        .clip(shape)
        .background(
            Brush.verticalGradient(
                listOf(
                    GameTheme.NocturneLight.copy(alpha = 0.94f),
                    GameTheme.NocturneDark.copy(alpha = 0.96f),
                ),
            ),
            shape,
        )
        .border(
            width = skinTokens.borderWidth ?: 0.75.dp,
            brush = Brush.verticalGradient(
                listOf(
                    GameTheme.GoldBright.copy(alpha = 0.36f),
                    GameTheme.GoldDim.copy(alpha = 0.22f),
                ),
            ),
            shape = shape,
        )
}

/** Delicate Smartisan book-corner gold foil filigree (mirrors `fine_filigree_corner` in tokens.py). */
@Composable
fun FiligreeCorners(
    modifier: Modifier = Modifier,
    color: Color = GameTheme.Gold.copy(alpha = 0.72f),
    inset: Dp = 6.dp,
) {
    Canvas(modifier) {
        val pad = inset.toPx()
        val s = (minOf(size.width, size.height) * 0.09f).coerceIn(10.dp.toPx(), 20.dp.toPx()) / 24f
        val strokeW = 1.1.dp.toPx()
        val hairline = Stroke(width = strokeW, cap = StrokeCap.Round)
        val accent = GameTheme.GoldBright.copy(alpha = color.alpha)

        fun drawCorner(ox: Float, oy: Float, sx: Float, sy: Float) {
            fun pt(x: Float, y: Float) = Offset(ox + x * sx * s, oy + y * sy * s)
            val scroll = Path().apply {
                moveTo(pt(2f, 2f).x, pt(2f, 2f).y)
                cubicTo(
                    pt(11f, 2f).x, pt(11f, 2f).y,
                    pt(18f, 5f).x, pt(18f, 5f).y,
                    pt(20.5f, 11.5f).x, pt(20.5f, 11.5f).y,
                )
                cubicTo(
                    pt(22.2f, 15.8f).x, pt(22.2f, 15.8f).y,
                    pt(18.8f, 19.2f).x, pt(18.8f, 19.2f).y,
                    pt(15.2f, 17.8f).x, pt(15.2f, 17.8f).y,
                )
                cubicTo(
                    pt(12.6f, 16.8f).x, pt(12.6f, 16.8f).y,
                    pt(12.6f, 13.4f).x, pt(12.6f, 13.4f).y,
                    pt(15f, 12.4f).x, pt(15f, 12.4f).y,
                )
            }
            drawPath(scroll, color = color, style = hairline)
            val topTail = Path().apply {
                moveTo(pt(21f, 9.5f).x, pt(21f, 9.5f).y)
                quadraticTo(
                    pt(28f, 9.5f).x, pt(28f, 9.5f).y,
                    pt(34f, 4.5f).x, pt(34f, 4.5f).y,
                )
            }
            drawPath(topTail, color = color.copy(alpha = color.alpha * 0.78f), style = Stroke(strokeW * 0.85f, cap = StrokeCap.Round))
            val sideTail = Path().apply {
                moveTo(pt(7.5f, 14f).x, pt(7.5f, 14f).y)
                quadraticTo(
                    pt(8f, 22f).x, pt(8f, 22f).y,
                    pt(3.5f, 29f).x, pt(3.5f, 29f).y,
                )
            }
            drawPath(sideTail, color = color.copy(alpha = color.alpha * 0.78f), style = Stroke(strokeW * 0.85f, cap = StrokeCap.Round))
            drawCircle(color = accent, radius = 1.6.dp.toPx(), center = pt(2.5f, 2.5f))
        }

        drawCorner(pad, pad, 1f, 1f)
        drawCorner(size.width - pad, pad, -1f, 1f)
        drawCorner(pad, size.height - pad, 1f, -1f)
        drawCorner(size.width - pad, size.height - pad, -1f, -1f)
    }
}

/** Crisp Canvas horizontal gold ornament: tapering champagne-gold hairlines meeting a diamond. */
@Composable
fun OrnamentDivider(modifier: Modifier = Modifier) {
    Canvas(modifier.fillMaxWidth().height(10.dp)) {
        val cy = size.height / 2f
        val cx = size.width / 2f
        val diamondR = 3.5.dp.toPx()
        val gap = diamondR + 4.dp.toPx()
        val lineH = 1.dp.toPx()

        if (cx > gap) {
            drawRect(
                brush = Brush.horizontalGradient(
                    listOf(Color.Transparent, GameTheme.GoldDim.copy(alpha = 0.75f), GameTheme.Gold),
                    startX = 0f,
                    endX = cx - gap,
                ),
                topLeft = Offset(0f, cy - lineH / 2f),
                size = Size(cx - gap, lineH),
            )
            drawRect(
                brush = Brush.horizontalGradient(
                    listOf(GameTheme.Gold, GameTheme.GoldDim.copy(alpha = 0.75f), Color.Transparent),
                    startX = cx + gap,
                    endX = size.width,
                ),
                topLeft = Offset(cx + gap, cy - lineH / 2f),
                size = Size(size.width - (cx + gap), lineH),
            )
        }

        val diamond = Path().apply {
            moveTo(cx, cy - diamondR)
            lineTo(cx + diamondR, cy)
            lineTo(cx, cy + diamondR)
            lineTo(cx - diamondR, cy)
            close()
        }
        drawPath(diamond, color = GameTheme.GoldBright)
        drawCircle(GameTheme.Gold98, radius = 1.dp.toPx(), center = Offset(cx, cy))
    }
}

const val SKIN_BUTTON_CAP_FRACTION = 0.245f

internal data class HorizontalSliceGeometry(
    val srcCapWidth: Int,
    val srcCenterWidth: Int,
    val dstTop: Int,
    val dstHeight: Int,
    val dstCapWidth: Int,
    val dstCenterWidth: Int,
)

internal fun computeHorizontalSliceGeometry(
    srcWidth: Int,
    srcHeight: Int,
    dstWidth: Int,
    dstHeight: Int,
    capFraction: Float = SKIN_BUTTON_CAP_FRACTION,
): HorizontalSliceGeometry? {
    if (srcWidth <= 0 || srcHeight <= 0 || dstWidth <= 0 || dstHeight <= 0) return null
    val srcCap = (srcWidth * capFraction.coerceIn(0.05f, 0.45f)).roundToInt()
        .coerceIn(1, (srcWidth / 2).coerceAtLeast(1))
    val srcCenter = (srcWidth - 2 * srcCap).coerceAtLeast(0)
    val idealDstCap = (srcCap * (dstHeight.toFloat() / srcHeight)).roundToInt().coerceAtLeast(1)
    return if (dstWidth >= 2 * idealDstCap && srcCenter > 0) {
        HorizontalSliceGeometry(
            srcCapWidth = srcCap,
            srcCenterWidth = srcCenter,
            dstTop = 0,
            dstHeight = dstHeight,
            dstCapWidth = idealDstCap,
            dstCenterWidth = dstWidth - 2 * idealDstCap,
        )
    } else {
        val dstCapWidth = (dstWidth / 2).coerceAtLeast(1)
        val fittedHeight = (dstCapWidth * (srcHeight.toFloat() / srcCap)).roundToInt()
            .coerceIn(1, dstHeight)
        HorizontalSliceGeometry(
            srcCapWidth = srcCap,
            srcCenterWidth = srcCenter,
            dstTop = (dstHeight - fittedHeight) / 2,
            dstHeight = fittedHeight,
            dstCapWidth = dstCapWidth,
            dstCenterWidth = dstWidth - 2 * dstCapWidth,
        )
    }
}

/**
 * Draws [bitmap] as a horizontal 3-slice: the left/right caps keep their 1:1 aspect ratio and
 * only the straight middle strip stretches. Slices meet on integer pixel boundaries so there is
 * no seam or gap.
 */
@Composable
fun HorizontalNinePatchImage(
    bitmap: ImageBitmap,
    modifier: Modifier = Modifier,
    alpha: Float = 1f,
    capFraction: Float = SKIN_BUTTON_CAP_FRACTION,
) {
    Canvas(modifier) {
        val slice = skinSlice(bitmap)
        if (slice != null && drawSkinSlices(bitmap, slice, alpha)) return@Canvas
        val geometry = computeHorizontalSliceGeometry(
            srcWidth = bitmap.width,
            srcHeight = bitmap.height,
            dstWidth = size.width.roundToInt(),
            dstHeight = size.height.roundToInt(),
            capFraction = capFraction,
        ) ?: return@Canvas
        val dstCap = geometry.dstCapWidth
        val dstCenter = geometry.dstCenterWidth
        val dstTop = geometry.dstTop
        val dstSliceHeight = geometry.dstHeight
        drawImage(
            image = bitmap,
            srcOffset = IntOffset(0, 0),
            srcSize = IntSize(geometry.srcCapWidth, bitmap.height),
            dstOffset = IntOffset(0, dstTop),
            dstSize = IntSize(dstCap, dstSliceHeight),
            alpha = alpha,
            filterQuality = FilterQuality.High,
        )
        if (dstCenter > 0 && geometry.srcCenterWidth > 0) {
            drawImage(
                image = bitmap,
                srcOffset = IntOffset(geometry.srcCapWidth, 0),
                srcSize = IntSize(geometry.srcCenterWidth, bitmap.height),
                dstOffset = IntOffset(dstCap, dstTop),
                dstSize = IntSize(dstCenter, dstSliceHeight),
                alpha = alpha,
                filterQuality = FilterQuality.High,
            )
        }
        drawImage(
            image = bitmap,
            srcOffset = IntOffset(geometry.srcCapWidth + geometry.srcCenterWidth, 0),
            srcSize = IntSize(geometry.srcCapWidth, bitmap.height),
            dstOffset = IntOffset(dstCap + dstCenter, dstTop),
            dstSize = IntSize(dstCap, dstSliceHeight),
            alpha = alpha,
            filterQuality = FilterQuality.High,
        )
    }
}

/**
 * Button in the DECIDE skin (`main_decide_bt_base`): purple-gold capsule with text overlay.
 * Falls back to a gold-outlined jewel button when the asset is unavailable.
 */
@Composable
fun GameSkinButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    emphasized: Boolean = true,
    base: ImageBitmap? = null,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && enabled) 0.96f else 1f,
        animationSpec = spring(stiffness = Spring.StiffnessHigh),
        label = "skinButtonScale",
    )
    Box(
        modifier
            .width(210.dp)
            .height(64.dp)
            .scale(scale)
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (base != null) {
            HorizontalNinePatchImage(
                bitmap = base,
                modifier = Modifier.fillMaxSize(),
                alpha = if (enabled) 1f else 0.4f,
            )
        } else {
            val shape = RoundedCornerShape(skinTokens.buttonCorner ?: 32.dp)
            Box(
                Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            if (enabled) {
                                listOf(GameTheme.AmethystLight, GameTheme.AmethystCore, GameTheme.AmethystDeep)
                            } else {
                                listOf(GameTheme.NocturneLight, GameTheme.NocturneDark)
                            },
                        ),
                        shape,
                    )
                    .border(
                        1.dp,
                        if (enabled) GameTheme.GoldBright else GameTheme.GoldDim.copy(alpha = 0.4f),
                        shape,
                    ),
            )
        }
        Text(
            label,
            style = MaterialTheme.typography.titleMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontStyle = if (emphasized) FontStyle.Italic else FontStyle.Normal,
                shadow = if (!skinTokens.shadows) null else Shadow(
                    color = Color(0xCC0B0F1E),
                    offset = Offset(0f, 2f),
                    blurRadius = 6f,
                ),
            ),
            color = if (enabled) GameTheme.Gold98 else GameTheme.InkLight.copy(alpha = 0.45f),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

enum class GlassTone { Amethyst, Sapphire, GoldOutline, Parchment, Danger }

/** Liquid Glass action button with directional specular rim hairline and press spring. */
@Composable
fun GameGlassButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tone: GlassTone = GlassTone.Amethyst,
    enabled: Boolean = true,
    icon: ImageVector? = null,
    iconOnly: Boolean = false,
    iconSize: Dp? = null,
    height: Dp = 44.dp,
    corner: Dp = 22.dp,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && enabled) 0.96f else 1f,
        animationSpec = spring(stiffness = Spring.StiffnessHigh),
        label = "glassButtonScale",
    )
    val shape = RoundedCornerShape(skinTokens.buttonCorner ?: corner)
    val fillBrush = when (tone) {
        GlassTone.Amethyst -> Brush.verticalGradient(
            listOf(GameTheme.AmethystLight.copy(alpha = 0.92f), GameTheme.AmethystCore, GameTheme.AmethystDeep),
        )
        GlassTone.Sapphire -> Brush.verticalGradient(
            listOf(GameTheme.SapphireLight.copy(alpha = 0.92f), GameTheme.SapphireCore, GameTheme.SapphireDeep),
        )
        GlassTone.GoldOutline -> Brush.verticalGradient(
            listOf(GameTheme.NocturneLight.copy(alpha = 0.92f), GameTheme.NocturneDark.copy(alpha = 0.95f)),
        )
        GlassTone.Parchment -> Brush.verticalGradient(
            listOf(Color(0xF7FFF9EA), Color(0xF2E9D5A9)),
        )
        GlassTone.Danger -> Brush.verticalGradient(
            listOf(Color(0xFFE85A5E), Color(0xFFB52B31), Color(0xFF70141A)),
        )
    }
    val rimBrush = when (tone) {
        GlassTone.Amethyst -> Brush.linearGradient(
            listOf(GameTheme.AmethystRim.copy(alpha = 0.52f), GameTheme.GoldBright.copy(alpha = 0.28f)),
        )
        GlassTone.Sapphire -> Brush.linearGradient(
            listOf(GameTheme.SapphireRim.copy(alpha = 0.52f), GameTheme.SapphireLight.copy(alpha = 0.22f)),
        )
        GlassTone.GoldOutline -> Brush.linearGradient(listOf(Color.Transparent, Color.Transparent))
        GlassTone.Parchment -> Brush.linearGradient(
            listOf(GameTheme.GoldBright.copy(alpha = 0.9f), Color(0xFFB88A3A).copy(alpha = 0.55f)),
        )
        GlassTone.Danger -> Brush.linearGradient(
            listOf(Color(0xFFFFC2C4).copy(alpha = 0.45f), Color(0xFFB52B31).copy(alpha = 0.25f)),
        )
    }
    val effectiveFill = when (tone) {
        GlassTone.GoldOutline -> Brush.verticalGradient(
            listOf(Color(0xB81E2744), Color(0xB3161D35)),
        )
        else -> fillBrush
    }
    val fg = when (tone) {
        GlassTone.GoldOutline -> GameTheme.GoldBright
        GlassTone.Parchment -> GameTheme.ArcadeInk
        else -> GameTheme.Gold98
    }

    Box(
        modifier = modifier
            .height(height)
            .scale(scale)
            .alpha(if (enabled) 1f else 0.42f)
            .shadow(
                elevation = when {
                    !enabled || tone == GlassTone.GoldOutline -> 0.dp
                    tone == GlassTone.Parchment -> 2.dp
                    else -> 6.dp
                },
                shape = shape,
                ambientColor = Color.Black,
                spotColor = Color.Black,
            )
            .clip(shape)
            .background(effectiveFill, shape)
            .then(
                if (tone != GlassTone.GoldOutline) Modifier.border(skinTokens.borderWidth ?: 0.75.dp, rimBrush, shape)
                else Modifier,
            )
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(horizontal = if (iconOnly) 0.dp else 16.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (iconOnly) 0.dp else 6.dp),
        ) {
            if (icon != null) {
                Icon(
                    imageVector = icon,
                    contentDescription = if (iconOnly) label else null,
                    tint = fg,
                    modifier = Modifier.size(iconSize ?: if (iconOnly) 20.dp else 18.dp),
                )
            }
            if (!iconOnly) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.labelLarge.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        shadow = if (skinTokens.shadows && tone != GlassTone.GoldOutline && tone != GlassTone.Parchment) {
                            Shadow(Color(0x990B0F1E), Offset(0f, 1.5f), 4f)
                        } else {
                            null
                        },
                    ),
                    color = fg,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** Custom animated capsule toggle switch replacing stock Material Switch. */
@Composable
fun GameToggleSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val thumbOffset by animateDpAsState(
        targetValue = if (checked) 22.dp else 3.dp,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = Spring.StiffnessMediumLow),
        label = "switchThumbOffset",
    )
    val trackColor by animateColorAsState(
        targetValue = if (checked) GameTheme.AmethystCore.copy(alpha = 0.88f) else Color(0x99080C18),
        label = "switchTrackColor",
    )
    val shape = RoundedCornerShape(14.dp)

    Box(
        modifier = modifier
            .width(48.dp)
            .height(27.dp)
            .alpha(if (enabled) 1f else 0.42f)
            .clip(shape)
            .background(trackColor, shape)
            .clickable(enabled = enabled, role = Role.Switch) { onCheckedChange(!checked) },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .offset(x = thumbOffset)
                .size(21.dp)
                .shadow(elevation = if (checked) 4.dp else 1.dp, shape = CircleShape)
                .background(
                    Brush.radialGradient(
                        colors = if (checked) {
                            listOf(GameTheme.Gold98, GameTheme.GoldBright, GameTheme.Gold)
                        } else {
                            listOf(Color(0xFFB3ABA0), Color(0xFF6B6572), Color(0xFF3E3B4A))
                        },
                        center = Offset(7f, 6f),
                        radius = 24f,
                    ),
                    CircleShape,
                ),
        )
    }
}

/**
 * Arcade-styled slider wrapping Material3 [Slider] with a sculpted champagne-gold thumb
 * and recessed Nocturne rail. Optional [bipolarCenter] anchors the active fill from the
 * center (e.g. `0f` for `-300..+300` ms audio offset).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GameSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    valueRange: ClosedFloatingPointRange<Float>,
    modifier: Modifier = Modifier,
    steps: Int = 0,
    enabled: Boolean = true,
    bipolarCenter: Float? = null,
) {
    val coerced = value.coerceIn(valueRange.start, valueRange.endInclusive)
    val sliderState = remember(valueRange, steps) {
        SliderState(
            value = coerced,
            steps = steps,
            trackRange = valueRange,
        )
    }
    if (kotlin.math.abs(sliderState.value - coerced) > 1e-4f) {
        sliderState.value = coerced
    }
    Slider(
        state = sliderState,
        onValueChange = { raw ->
            val clamped = raw.coerceIn(valueRange.start, valueRange.endInclusive)
            onValueChange(clamped)
        },
        enabled = enabled,
        modifier = modifier
            .fillMaxWidth()
            .height(34.dp)
            .alpha(if (enabled) 1f else 0.4f),
        thumb = {
            Box(
                modifier = Modifier
                    .size(22.dp)
                    .shadow(4.dp, CircleShape)
                    .background(
                        Brush.radialGradient(
                            colors = listOf(GameTheme.Gold98, GameTheme.GoldBright, GameTheme.GoldDim),
                            center = Offset(7f, 6f),
                            radius = 26f,
                        ),
                        CircleShape,
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier
                        .size(6.dp)
                        .background(
                            if (enabled) GameTheme.AmethystLight else GameTheme.NocturneMid,
                            CircleShape,
                        ),
                )
            }
        },
        track = { state: SliderState ->
            val rangeSpan = (state.trackRange.endInclusive - state.trackRange.start).takeIf { it > 0f } ?: 1f
            val frac = ((state.value - state.trackRange.start) / rangeSpan).coerceIn(0f, 1f)
            val centerFrac = bipolarCenter?.let {
                ((it - state.trackRange.start) / rangeSpan).coerceIn(0f, 1f)
            }
            Canvas(Modifier.fillMaxWidth().height(16.dp)) {
                val railH = 6.dp.toPx()
                val cy = size.height / 2f
                val corner = CornerRadius(railH / 2f, railH / 2f)
                // Inset rail endpoints by the 22.dp thumb radius so fill, zero-tick, and notches
                // stay aligned dead-center beneath the Material3 thumb across 0f..1f.
                val thumbInset = 11.dp.toPx()
                val trackStart = thumbInset
                val trackEnd = (size.width - thumbInset).coerceAtLeast(trackStart)
                val trackSpan = (trackEnd - trackStart).coerceAtLeast(1f)

                drawRoundRect(
                    color = Color(0x99080C18),
                    topLeft = Offset(trackStart, cy - railH / 2f),
                    size = Size(trackSpan, railH),
                    cornerRadius = corner,
                )

                if (centerFrac != null) {
                    val cX = trackStart + trackSpan * centerFrac
                    val vX = trackStart + trackSpan * frac
                    val left = minOf(cX, vX)
                    val span = kotlin.math.abs(vX - cX)
                    if (span > 1f) {
                        val isPositive = frac >= centerFrac
                        drawRoundRect(
                            brush = Brush.horizontalGradient(
                                colors = if (isPositive) {
                                    listOf(GameTheme.Gold, GameTheme.LocalPinkLight)
                                } else {
                                    listOf(GameTheme.OpponentBlueLight, GameTheme.Gold)
                                },
                                startX = left,
                                endX = left + span,
                            ),
                            topLeft = Offset(left, cy - railH / 2f),
                            size = Size(span, railH),
                            cornerRadius = corner,
                        )
                    }
                    // Center zero-anchor tick
                    drawLine(
                        color = GameTheme.GoldBright,
                        start = Offset(cX, cy - 6.dp.toPx()),
                        end = Offset(cX, cy + 6.dp.toPx()),
                        strokeWidth = 1.6.dp.toPx(),
                        cap = StrokeCap.Round,
                    )
                } else {
                    val activeW = trackSpan * frac
                    if (activeW > 1f) {
                        drawRoundRect(
                            brush = Brush.horizontalGradient(
                                colors = listOf(GameTheme.AmethystLight, GameTheme.GoldBright),
                                startX = trackStart,
                                endX = trackStart + activeW,
                            ),
                            topLeft = Offset(trackStart, cy - railH / 2f),
                            size = Size(activeW, railH),
                            cornerRadius = corner,
                        )
                    }
                }

                // Subtle tick notches for coarse discrete sliders
                if (steps in 1..19) {
                    val totalIntervals = steps + 1
                    for (i in 1 until totalIntervals) {
                        val tx = trackStart + trackSpan * (i.toFloat() / totalIntervals)
                        drawCircle(
                            color = GameTheme.Gold98.copy(alpha = 0.25f),
                            radius = 1.1.dp.toPx(),
                            center = Offset(tx, cy),
                        )
                    }
                }
            }
        },
    )
}

/** Recessed Nocturne pill bar with a raised champagne-gold/amethyst active segment. */
@Composable
fun <T> GameSegmentedControl(
    options: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
) {
    val outerShape = RoundedCornerShape(12.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(outerShape)
            .background(Color(0x8C080C18), outerShape)
            .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        options.forEach { (value, label) ->
            val active = value == selected
            val segShape = RoundedCornerShape(9.dp)
            Box(
                modifier = Modifier
                    .weight(1f)
                    .heightIn(min = 34.dp)
                    .clip(segShape)
                    .then(
                        if (active) {
                            Modifier.background(
                                Brush.verticalGradient(
                                    listOf(
                                        GameTheme.AmethystCore.copy(alpha = 0.86f),
                                        GameTheme.AmethystDeep.copy(alpha = 0.92f),
                                    ),
                                ),
                                segShape,
                            )
                        } else {
                            Modifier
                        },
                    )
                    .clickable(role = Role.RadioButton) { onSelect(value) }
                    .padding(horizontal = 6.dp, vertical = 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.labelMedium.copy(
                        fontFamily = GameSerif,
                        fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                    ),
                    color = if (active) GameTheme.Gold98 else GameTheme.InkMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** Grouped Nocturne glass card with a softly fading background edge. */
@Composable
fun GameSectionCard(
    title: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    trailing: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = RoundedCornerShape(skinTokens.cardCorner ?: 16.dp)
    Box(modifier.fillMaxWidth()) {
        Spacer(
            Modifier
                .matchParentSize()
                .clip(shape)
                .background(skinTokens.color("surface_card", Color(0xA6141C34)).copy(alpha = skinTokens.panelAlpha ?: 0.65f))
                .fadingEdges(horizontal = 12.dp, vertical = 12.dp),
        )
        SkinPanelImage("section_card", Modifier.matchParentSize().clip(shape))
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(shape)
                .padding(horizontal = 14.dp, vertical = 14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (icon != null) {
                    Icon(
                        imageVector = icon,
                        contentDescription = null,
                        tint = GameTheme.GoldBright,
                        modifier = Modifier.size(16.dp),
                    )
                }
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleSmall.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                    ),
                    color = GameTheme.GoldBright,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                trailing?.invoke()
            }
            content()
        }
    }
}

/** Shared accent colour for each play-mod category across READY, HUD, Pause, and Result UI. */
internal fun ModCategory.accentColor(): Color = when (this) {
    ModCategory.DifficultyReduction -> GameTheme.TopEmeraldLight
    ModCategory.DifficultyIncrease -> GameTheme.LocalPinkLight
    ModCategory.Automation -> GameTheme.SapphireLight
    ModCategory.Conversion -> GameTheme.DoujiGoldLight
    ModCategory.Fun -> GameTheme.AmethystLight
}

/**
 * Shared icon-badge setting row scaffold: Nocturne translucent card, 34dp gradient icon badge,
 * title + optional hint column with uniform 9dp spacing, optional trailing control (switch /
 * stepper / readout), and optional bottom content (e.g. segmented options or slider).
 */
@Composable
fun GameSettingRow(
    icon: ImageVector,
    accent: Color,
    title: String,
    modifier: Modifier = Modifier,
    hint: String? = null,
    onClick: (() -> Unit)? = null,
    clickRole: Role? = null,
    trailing: (@Composable RowScope.() -> Unit)? = null,
    bottomContent: (@Composable ColumnScope.() -> Unit)? = null,
) {
    val shape = RoundedCornerShape(12.dp)
    val containerModifier = modifier
        .fillMaxWidth()
        .clip(shape)
        .background(Color(0x4413172A))
        .let { base ->
            if (onClick != null) base.clickable(role = clickRole, onClick = onClick) else base
        }
        .padding(horizontal = 9.dp, vertical = 7.dp)
    Column(containerModifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(9.dp),
        ) {
            Box(
                Modifier
                    .size(34.dp)
                    .clip(RoundedCornerShape(9.dp))
                    .background(Brush.linearGradient(listOf(accent.copy(alpha = 0.92f), accent.copy(alpha = 0.50f)))),
                contentAlignment = Alignment.Center,
            ) {
                Icon(icon, contentDescription = null, tint = GameTheme.Gold98, modifier = Modifier.size(19.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(
                    title,
                    style = MaterialTheme.typography.bodyMedium.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.SemiBold,
                    ),
                    color = GameTheme.InkLight,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (!hint.isNullOrBlank()) {
                    Text(
                        hint,
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            lineHeight = 14.sp,
                        ),
                        color = GameTheme.InkMuted,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            trailing?.invoke(this)
        }
        bottomContent?.invoke(this)
    }
}

/**
 * Shared glass toggle tile scaffold for play-mod cards and stage/rival tweak cards.
 * Keeps tile size, corner radius, elevation, active/inactive gradients and borders, dimmed state,
 * icon centering, corner badges, and caption typography consistent from one base definition.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun GameToggleTile(
    icon: ImageVector,
    title: String,
    active: Boolean,
    accent: Color,
    onToggle: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
    dimmed: Boolean = false,
    topStartBadge: (@Composable BoxScope.() -> Unit)? = null,
    topEndBadge: (@Composable BoxScope.() -> Unit)? = null,
    subLabel: String? = null,
    footerBadge: String? = null,
) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        modifier = modifier
            .alpha(if (dimmed) 0.60f else 1f)
            .clip(RoundedCornerShape(14.dp))
            .combinedClickable(onClick = onToggle, onLongClick = onLongClick)
            .padding(vertical = 4.dp, horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            Modifier
                .size(68.dp)
                .shadow(
                    elevation = if (active) 8.dp else 2.dp,
                    shape = shape,
                    ambientColor = accent.copy(alpha = 0.45f),
                    spotColor = GameTheme.AmethystCore,
                )
                .clip(shape)
                .background(
                    brush = if (active) {
                        Brush.verticalGradient(
                            listOf(
                                accent.copy(alpha = 0.55f),
                                accent.copy(alpha = 0.22f),
                                GameTheme.NocturneLight.copy(alpha = 0.94f),
                            ),
                        )
                    } else {
                        Brush.verticalGradient(
                            listOf(
                                GameTheme.NocturneLight.copy(alpha = 0.94f),
                                GameTheme.NocturneDark.copy(alpha = 0.96f),
                            ),
                        )
                    },
                    shape = shape,
                )
                .border(
                    width = if (active) 1.4.dp else 0.75.dp,
                    brush = if (active) {
                        Brush.verticalGradient(
                            listOf(
                                GameTheme.GoldBright.copy(alpha = 0.95f),
                                accent.copy(alpha = 0.75f),
                            ),
                        )
                    } else {
                        Brush.verticalGradient(
                            listOf(
                                Color.White.copy(alpha = 0.22f),
                                GameTheme.GoldDim.copy(alpha = 0.2f),
                            ),
                        )
                    },
                    shape = shape,
                ),
            contentAlignment = Alignment.Center,
        ) {
            if (topStartBadge != null) {
                Box(Modifier.align(Alignment.TopStart).padding(4.dp), content = topStartBadge)
            }
            if (topEndBadge != null) {
                Box(Modifier.align(Alignment.TopEnd).padding(4.dp), content = topEndBadge)
            }
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(1.dp),
            ) {
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = if (active) GameTheme.Gold98 else GameTheme.InkMuted,
                    modifier = Modifier.size(24.dp),
                )
                if (subLabel != null) {
                    Text(
                        subLabel,
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                            fontSize = 8.sp,
                            fontFeatureSettings = "tnum",
                        ),
                        color = GameTheme.GoldBright,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
        Text(
            title,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = GameSerif,
                fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                lineHeight = 14.sp,
            ),
            color = if (active) GameTheme.GoldBright else GameTheme.InkMuted,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        if (footerBadge != null) {
            Text(
                footerBadge,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                    fontSize = 9.sp,
                ),
                color = if (active) GameTheme.LocalPinkLight else GameTheme.InkMuted,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** Uniform N-column tile grid with equal-weight trailing spacers on partial last rows. */
@Composable
fun <T> GameTileGrid(
    items: List<T>,
    columns: Int = 3,
    horizontalSpacing: Dp = 6.dp,
    verticalSpacing: Dp = 6.dp,
    itemContent: @Composable (item: T, modifier: Modifier) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(verticalSpacing)) {
        items.chunked(columns).forEach { rowItems ->
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(horizontalSpacing),
            ) {
                rowItems.forEach { item ->
                    itemContent(item, Modifier.weight(1f))
                }
                repeat(columns - rowItems.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

/** Clean two-column setting toggle row (title + optional hint on left, custom switch on right). */
@Composable
fun GameSettingToggleRow(
    title: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    hint: String? = null,
    enabled: Boolean = true,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .alpha(if (enabled) 1f else 0.5f)
            .clickable(enabled = enabled, role = Role.Switch) { onCheckedChange(!checked) }
            .padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = title,
                style = MaterialTheme.typography.bodyMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = GameTheme.InkLight,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (!hint.isNullOrBlank()) {
                Text(
                    text = hint,
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted,
                )
            }
        }
        GameToggleSwitch(checked = checked, onCheckedChange = onCheckedChange, enabled = enabled)
    }
}

/** Compact tabular readout pill for values like `×1.5`, `+12 ms`, `100%`, `70`. */
@Composable
fun GameValuePill(
    text: String,
    modifier: Modifier = Modifier,
    accent: Color = GameTheme.GoldBright,
) {
    val shape = RoundedCornerShape(10.dp)
    Box(
        modifier = modifier
            .clip(shape)
            .background(accent.copy(alpha = 0.14f), shape)
            .padding(horizontal = 9.dp, vertical = 3.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.labelMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontFeatureSettings = "tnum",
            ),
            color = accent,
            maxLines = 1,
        )
    }
}

/** Compact 40dp Nocturne glass search field with leading search icon and one-tap clear. */
@Composable
fun GameSearchField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(20.dp)
    Row(
        modifier = modifier
            .height(40.dp)
            .clip(shape)
            .background(
                if (value.isNotEmpty()) Color(0xBF12192E) else Color(0x99090D1A),
                shape,
            )
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(
            imageVector = Icons.Rounded.Search,
            contentDescription = null,
            tint = GameTheme.Gold.copy(alpha = 0.85f),
            modifier = Modifier.size(18.dp),
        )
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (value.isEmpty()) {
                Text(
                    text = placeholder,
                    style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted.copy(alpha = 0.75f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = true,
                textStyle = TextStyle(
                    fontFamily = GameSerif,
                    fontSize = 14.sp,
                    color = GameTheme.InkLight,
                ),
                cursorBrush = SolidColor(GameTheme.GoldBright),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (value.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .size(22.dp)
                    .clip(CircleShape)
                    .background(GameTheme.NocturneLight.copy(alpha = 0.9f))
                    .clickable { onValueChange("") },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Close,
                    contentDescription = null,
                    tint = GameTheme.GoldBright,
                    modifier = Modifier.size(14.dp),
                )
            }
        }
    }
}

/**
 * Reusable Liquid Glass jewel orb mirroring `liquid_glass_orb` in `scripts/art/tokens.py`:
 * chamfered thin gold bezel, gradient glass core, 1px directional specular rim hairline
 * (no plastic white ovals), plus luminous halo when [selected].
 */
@Composable
fun LiquidGlassOrb(
    colorLight: Color,
    colorCore: Color,
    colorDeep: Color,
    selected: Boolean,
    size: Dp = 36.dp,
    modifier: Modifier = Modifier,
    bezel: Boolean = true,
) {
    Canvas(modifier.size(size)) {
        val center = Offset(this.size.width / 2f, this.size.height / 2f)
        val outerR = this.size.minDimension / 2f
        if (selected) {
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(colorLight.copy(alpha = 0.45f), Color.Transparent),
                    center = center,
                    radius = outerR,
                ),
                radius = outerR,
                center = center,
            )
        }
        val ringR = if (selected) outerR * 0.88f else outerR * 0.94f
        if (bezel) {
            drawCircle(
                brush = Brush.linearGradient(
                    listOf(
                        if (selected) GameTheme.Gold98 else GameTheme.GoldBright,
                        GameTheme.Gold,
                        GameTheme.GoldDim,
                    ),
                    start = Offset(center.x - ringR, center.y - ringR),
                    end = Offset(center.x + ringR, center.y + ringR),
                ),
                radius = ringR,
                center = center,
            )
        }
        val ir = if (bezel) ringR * 0.86f else ringR
        drawCircle(
            brush = Brush.linearGradient(
                colors = listOf(colorLight, colorCore, colorDeep),
                start = Offset(center.x - ir * 0.65f, center.y - ir * 0.88f),
                end = Offset(center.x + ir * 0.65f, center.y + ir * 0.92f),
            ),
            radius = ir,
            center = center,
        )
        drawCircle(
            brush = Brush.radialGradient(
                colors = listOf(Color.White.copy(alpha = 0.34f), colorLight.copy(alpha = 0.1f), Color.Transparent),
                center = Offset(center.x - ir * 0.28f, center.y - ir * 0.32f),
                radius = ir * 1.1f,
            ),
            radius = ir,
            center = center,
        )
        // 1px directional specular rim hairline (NO plastic oval!)
        drawCircle(
            brush = Brush.linearGradient(
                colors = listOf(
                    Color.White.copy(alpha = if (selected) 0.92f else 0.72f),
                    colorLight.copy(alpha = 0.32f),
                    Color.Transparent,
                    Color.White.copy(alpha = 0.48f),
                ),
                start = Offset(center.x - ir * 0.75f, center.y - ir * 0.85f),
                end = Offset(center.x + ir * 0.75f, center.y + ir * 0.85f),
            ),
            radius = ir - 1.dp.toPx(),
            center = center,
            style = Stroke(width = 1.1.dp.toPx()),
        )
    }
}

/** Borderless tonal text input replacing heavy Material `OutlinedTextField` boxes. */
@Composable
fun GameTextInput(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    placeholder: String? = null,
    isError: Boolean = false,
    singleLine: Boolean = true,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
) {
    val shape = RoundedCornerShape(12.dp)
    val bg = when {
        isError -> GameTheme.DangerRed.copy(alpha = 0.16f)
        value.isNotEmpty() -> Color(0xC2141C34)
        else -> Color(0x8C0A0F1E)
    }
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (!label.isNullOrBlank()) {
            Text(
                text = label,
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = if (isError) GameTheme.DangerRed else GameTheme.InkMuted,
                maxLines = 1,
                modifier = Modifier.padding(start = 4.dp),
            )
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 42.dp)
                .clip(shape)
                .background(bg, shape)
                .padding(horizontal = 12.dp, vertical = 10.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            if (value.isEmpty() && !placeholder.isNullOrBlank()) {
                Text(
                    text = placeholder,
                    style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted.copy(alpha = 0.6f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = singleLine,
                keyboardOptions = keyboardOptions,
                textStyle = TextStyle(
                    fontFamily = GameSerif,
                    fontSize = 14.sp,
                    color = GameTheme.InkLight,
                ),
                cursorBrush = SolidColor(if (isError) GameTheme.DangerRed else GameTheme.GoldBright),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

/** Compact single-line borderless Nocturne dropdown menu button shared by Select & Customize. */
@Composable
fun <T> SelectMenuButton(
    value: String,
    options: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    /** Runs on every option tap, selection or not — used for hit-sound previews. */
    onPreview: ((T) -> Unit)? = null,
) {
    var expanded by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(10.dp)
    Box(modifier) {
        Row(
            Modifier
                .heightIn(min = 36.dp)
                .clip(shape)
                .background(Color(0x94141C34), shape)
                .clickable { expanded = true }
                .padding(horizontal = 10.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(
                value,
                style = MaterialTheme.typography.labelMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = GameTheme.GoldBright,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Icon(
                imageVector = Icons.Rounded.KeyboardArrowDown,
                contentDescription = null,
                tint = GameTheme.Gold,
                modifier = Modifier.size(16.dp),
            )
        }
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            containerColor = GameTheme.NocturneDark,
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(0.75.dp, GameTheme.Gold.copy(alpha = 0.28f)),
        ) {
            options.forEach { (option, optionLabel) ->
                val active = option == selected
                DropdownMenuItem(
                    text = {
                        Text(
                            optionLabel,
                            fontFamily = GameSerif,
                            fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                            color = if (active) GameTheme.GoldBright else GameTheme.InkLight,
                        )
                    },
                    modifier = if (active) {
                        Modifier.background(GameTheme.AmethystCore.copy(alpha = 0.25f))
                    } else {
                        Modifier
                    },
                    onClick = {
                        expanded = false
                        onPreview?.invoke(option)
                        if (option != selected) onSelect(option)
                    },
                )
            }
        }
    }
}

/**
 * Custom full-styled game modal dialog replacing stock Material `AlertDialog`.
 * Captures [LocalAppLocale] before entering the separate window subcomposition and re-wraps
 * all content in [ProvideLocalized] so dynamic locale switching works inside dialogs.
 */
@Composable
fun GameModalDialog(
    onDismissRequest: () -> Unit,
    title: String,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    headerExtra: (@Composable () -> Unit)? = null,
    contentScrollState: ScrollState? = null,
    actions: @Composable RowScope.() -> Unit = {},
    landscapeMaxWidth: Dp = 680.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    val languageTag = LocalAppLocale.current
    val defaultScrollState = rememberScrollState()
    val scrollState = contentScrollState ?: defaultScrollState
    val landscape = isLandscapeScreen()
    val safeV = symmetricVerticalSafePadding()
    val safe = screenSafePadding()
    val maxDialogHeight = if (landscape) {
        (LocalConfiguration.current.screenHeightDp.dp - safe.top - safe.bottom - 16.dp).coerceAtLeast(240.dp)
    } else {
        (LocalConfiguration.current.screenHeightDp.dp - safeV * 2).coerceAtLeast(240.dp)
    }
    Dialog(
        onDismissRequest = onDismissRequest,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        ProvideLocalized(languageTag) {
            Box(
                modifier = Modifier
                    .then(
                        if (landscape) {
                            Modifier
                                .padding(start = safe.start, end = safe.end)
                                .fillMaxWidth(0.86f)
                                .widthIn(max = landscapeMaxWidth)
                        } else {
                            Modifier.fillMaxWidth(0.92f).widthIn(max = 440.dp)
                        },
                    )
                    .heightIn(max = maxDialogHeight)
                    .shadow(20.dp, RoundedCornerShape(20.dp), ambientColor = Color.Black, spotColor = Color.Black)
                    .goldFrame(corner = 20.dp)
                    .then(modifier),
            ) {
                Column(Modifier.fillMaxWidth()) {
                    // Header
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 10.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        if (headerExtra != null) {
                            headerExtra()
                        } else {
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleLarge.copy(
                                    fontFamily = GameSerif,
                                    fontWeight = FontWeight.Bold,
                                ),
                                color = GameTheme.GoldBright,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (!subtitle.isNullOrBlank()) {
                                Text(
                                    text = subtitle,
                                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                                    color = GameTheme.InkMuted,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        OrnamentDivider(Modifier.padding(top = 6.dp))
                    }

                    // Scrollable body
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .weight(1f, fill = false)
                            .fadingVerticalScroll(scrollState)
                            .padding(horizontal = 18.dp, vertical = 6.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                        content = content,
                    )

                    // Footer actions
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 18.dp, end = 18.dp, top = 10.dp, bottom = 18.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End),
                        verticalAlignment = Alignment.CenterVertically,
                        content = actions,
                    )
                }
            }
        }
    }
}
