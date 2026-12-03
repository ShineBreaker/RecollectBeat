package io.recollectbeat.player.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import io.recollectbeat.player.GameSerif

/**
 * Placeholder palette in the parchment / gold register of the web skin. A tonal palette seeded
 * from the real skin colours replaces these constants with the Material 3 Expressive colour
 * system in milestone A5.
 */
private val ParchmentGold = Color(0xFFE8C46A)
private val ParchmentGoldDim = Color(0xFFC9A227)
private val DeepBrown = Color(0xFF1A1612)
private val Walnut = Color(0xFF26201A)
private val Ink = Color(0xFFF3EAD6)
private val MutedInk = Color(0xFFB8AB92)
private val Ruby = Color(0xFFE4573D)
private val Sapphire = Color(0xFF4C8DE0)

private val RecollectBeatDarkScheme =
    darkColorScheme(
        primary = ParchmentGold,
        onPrimary = DeepBrown,
        primaryContainer = ParchmentGoldDim,
        onPrimaryContainer = DeepBrown,
        secondary = MutedInk,
        onSecondary = DeepBrown,
        tertiary = Sapphire,
        error = Ruby,
        background = DeepBrown,
        onBackground = Ink,
        surface = DeepBrown,
        onSurface = Ink,
        surfaceVariant = Walnut,
        onSurfaceVariant = MutedInk,
        surfaceContainer = Walnut,
        surfaceContainerHigh = Color(0xFF312922),
        surfaceContainerHighest = Color(0xFF3C332B),
    )

/**
 * The bundled serif face replaces the platform family in every text style. Without this the
 * Material defaults keep the system sans face, so any Text that does not name [GameSerif]
 * explicitly renders as black-body sans — CJK included.
 */
private fun Typography.withFamily(family: FontFamily): Typography = Typography(
    displayLarge = displayLarge.copy(fontFamily = family),
    displayMedium = displayMedium.copy(fontFamily = family),
    displaySmall = displaySmall.copy(fontFamily = family),
    headlineLarge = headlineLarge.copy(fontFamily = family),
    headlineMedium = headlineMedium.copy(fontFamily = family),
    headlineSmall = headlineSmall.copy(fontFamily = family),
    titleLarge = titleLarge.copy(fontFamily = family),
    titleMedium = titleMedium.copy(fontFamily = family),
    titleSmall = titleSmall.copy(fontFamily = family),
    bodyLarge = bodyLarge.copy(fontFamily = family),
    bodyMedium = bodyMedium.copy(fontFamily = family),
    bodySmall = bodySmall.copy(fontFamily = family),
    labelLarge = labelLarge.copy(fontFamily = family),
    labelMedium = labelMedium.copy(fontFamily = family),
    labelSmall = labelSmall.copy(fontFamily = family),
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun RecollectBeatTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        typography = Typography().withFamily(GameSerif),
        colorScheme = RecollectBeatDarkScheme,
        motionScheme = MotionScheme.expressive(),
        shapes = Shapes(),
        content = content,
    )
}
