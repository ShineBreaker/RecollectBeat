package io.recollectbeat.player

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Shared visual language: parchment-gold ornament over deep brown, serif display type.
 * The playfield stays dark for note readability; everything chrome-side (select, HUD, result,
 * settings) speaks this one language so the app reads as a single game rather than stock
 * Material screens around a game view.
 */
object GameTheme {
    val GoldBright = Color(0xFFF0D089)
    val Gold = Color(0xFFD9B45C)
    val GoldDim = Color(0xFF8F7434)
    val InkLight = Color(0xFFF6EED8)
    val InkMuted = Color(0xFFC9B998)
    val PanelDark = Color(0xE614100C)
    val PanelDarkSolid = Color(0xFF14100C)
    val LineGold = Color(0x99D9B45C)

    /** Ink for text painted on the light parchment textures (cards, detail panel). */
    val ArcadeInk = Color(0xFF2A231A)
}

/** Serif display face for the whole UI: a bundled subset of LXGW Neo ZhiSong (霞鹜新致宋,
 * IPA Font License — license in assets/fonts/IPA-LXGWNeoZhiSong.txt). The platform serif
 * falls back to a sans design for CJK glyphs, which the arcade look cannot afford. */
val GameSerif: FontFamily by lazy {
    FontFamily(
        androidx.compose.ui.text.font.Font(R.font.game_serif),
        androidx.compose.ui.text.font.Font(R.font.game_serif_bold, weight = androidx.compose.ui.text.font.FontWeight.Bold),
    )
}

/** Translucent dark panel with a thin gold frame — the HUD/result container language. */
fun Modifier.goldFrame(corner: Dp = 10.dp): Modifier =
    this
        .clip(RoundedCornerShape(corner))
        .background(GameTheme.PanelDark)
        .border(1.dp, GameTheme.LineGold, RoundedCornerShape(corner))

/** Horizontal gold ornament: a fading line with a diamond center, in the skin's register. */
@Composable
fun OrnamentDivider(modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().height(9.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier.weight(1f).height(1.dp).background(
                Brush.horizontalGradient(
                    listOf(Color.Transparent, GameTheme.GoldDim),
                ),
            ),
        )
        Box(
            Modifier.width(7.dp).height(7.dp).padding(1.dp),
        ) {
            Image(
                bitmap = diamondPlaceholder(),
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
            )
        }
        Box(
            Modifier.weight(1f).height(1.dp).background(
                Brush.horizontalGradient(
                    listOf(GameTheme.GoldDim, Color.Transparent),
                ),
            ),
        )
    }
}

/** Tiny gold diamond generated once; avoids a texture dependency for a 7px ornament. */
private fun diamondPlaceholder(): androidx.compose.ui.graphics.ImageBitmap {
    val size = 7
    val bitmap = android.graphics.Bitmap.createBitmap(size, size, android.graphics.Bitmap.Config.ARGB_8888)
    val gold = android.graphics.Color.rgb(0xD9, 0xB4, 0x5C)
    val mid = size / 2
    for (y in 0 until size) {
        for (x in 0 until size) {
            if (kotlin.math.abs(x - mid) + kotlin.math.abs(y - mid) <= mid) {
                bitmap.setPixel(x, y, gold)
            }
        }
    }
    return bitmap.asImageBitmap()
}

/**
 * Button in the DECIDE skin (`main_decide_bt_base`): purple-gold capsule with text overlay.
 * Falls back to a gold-outlined text button when the asset is unavailable. The skin bitmap is
 * passed in by the caller (screens already hold the shared `uiBitmap` loader).
 */
@Composable
fun GameSkinButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    emphasized: Boolean = true,
    base: androidx.compose.ui.graphics.ImageBitmap? = null,
) {
    Box(
        modifier
            .width(210.dp)
            .height(64.dp)
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (base != null) {
            Image(
                bitmap = base,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Fit,
                alpha = if (enabled) 1f else 0.4f,
            )
        } else {
            Box(
                Modifier
                    .fillMaxSize()
                    .border(
                        1.dp,
                        if (enabled) GameTheme.Gold else GameTheme.GoldDim.copy(alpha = 0.4f),
                        RoundedCornerShape(32.dp),
                    ),
            )
        }
        Text(
            label,
            style = MaterialTheme.typography.titleMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontStyle = if (emphasized) FontStyle.Italic else FontStyle.Normal,
            ),
            color = if (enabled) GameTheme.InkLight else GameTheme.InkLight.copy(alpha = 0.4f),
            maxLines = 1,
        )
    }
}


