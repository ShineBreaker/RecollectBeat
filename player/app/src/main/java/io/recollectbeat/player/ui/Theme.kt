package io.recollectbeat.player.ui

import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import io.recollectbeat.player.GameSerif

/**
 * DESIGN.md v2 color scheme: Starlit Nocturne surfaces, Brushed Champagne Gold primary,
 * Liquid Glass Royal Amethyst / Clear Sapphire accents, and warm cotton-paper ink.
 */
private val ChampagneGold = Color(0xFFE8D29B)
private val BrushedGold = Color(0xFFC7A65E)
private val AmethystCore = Color(0xFF8A34C9)
private val SapphireLight = Color(0xFF4DA3F5)
private val HardCrimson = Color(0xFFD93B40)

private val NocturneDeep = Color(0xFF0B0F1E)
private val NocturneDark = Color(0xFF101528)
private val NocturneMid = Color(0xFF151B32)
private val NocturneLight = Color(0xFF1D2440)
private val NocturneElevated = Color(0xFF273052)

private val PaperInk = Color(0xFFFBF8F1)
private val MutedInk = Color(0xFFC5B99F)
private val Gold98 = Color(0xFFFFFBF0)

private val RecollectBeatDarkScheme =
    darkColorScheme(
        primary = ChampagneGold,
        onPrimary = NocturneDeep,
        primaryContainer = AmethystCore,
        onPrimaryContainer = Gold98,
        secondary = BrushedGold,
        onSecondary = NocturneDeep,
        tertiary = SapphireLight,
        onTertiary = NocturneDeep,
        error = HardCrimson,
        onError = Gold98,
        background = NocturneDeep,
        onBackground = PaperInk,
        surface = NocturneDark,
        onSurface = PaperInk,
        surfaceVariant = NocturneMid,
        onSurfaceVariant = MutedInk,
        surfaceContainer = NocturneMid,
        surfaceContainerHigh = NocturneLight,
        surfaceContainerHighest = NocturneElevated,
        outline = Color(0x66C7A65E),
        outlineVariant = Color(0x33C7A65E),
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
        colorScheme = io.recollectbeat.player.skinTokens.let { tokens ->
            RecollectBeatDarkScheme.copy(
                primary = tokens.color("accent_primary", ChampagneGold),
                secondary = tokens.color("accent_secondary", BrushedGold),
                background = tokens.color("surface_deep", NocturneDeep),
                surface = tokens.color("surface_card", NocturneDark),
                surfaceContainer = tokens.color("surface_elevated", NocturneMid),
                onSurface = tokens.color("ink_primary", PaperInk),
                onBackground = tokens.color("ink_primary", PaperInk),
                onSurfaceVariant = tokens.color("ink_muted", MutedInk),
                error = tokens.color("danger_color", HardCrimson),
            )
        },
        motionScheme = MotionScheme.expressive(),
        shapes = Shapes(),
        content = content,
    )
}
