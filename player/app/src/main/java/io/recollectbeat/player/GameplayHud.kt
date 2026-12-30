package io.recollectbeat.player

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.util.Locale
import kotlin.math.roundToInt

private const val GAMEPLAY = "gameplay"

internal fun JSONObject?.styleOr(fallback: String) = this?.optString("style")?.takeIf { it.isNotBlank() } ?: fallback

internal fun gameplayStyle(component: JSONObject?, classic: Boolean): String {
    val fallback = when {
        component?.optString("legacy_archive") == "gmparts" || component?.has("animations") == true -> "arcade_afp"
        classic || component?.has("sprites") == true -> "arcade_bitmap"
        else -> "modern_glass"
    }
    return component.styleOr(fallback)
}

/** Base rectangles are actual widget bounds, never a screen-sized input surface. StudioLayoutHost
 * also renders all custom_widget instances. Keep frame reads inside individual node lambdas. */
@Composable
internal fun GameplayHud(
    frame: GameplayFrame,
    settings: PlayerSettings,
    song: SongInfo,
    entry: SongEntry,
    metadata: HudState,
    mods: List<ModId>,
    replaying: Boolean,
    editing: Boolean,
    drawerOpen: Boolean,
    onOpenTrack: () -> Unit,
    onPause: () -> Unit,
    captions: @Composable (Int, Int) -> Unit,
) {
    val context = LocalContext.current
    val density = LocalDensity.current.density
    val revision = SkinStudio.revision
    val component = remember(revision, context) {
        SkinStudio.active(context).optJSONObject("components")?.optJSONObject("hud.style")
    }
    val safe = screenSafePadding()
    // 原生 HUD 的内置字形按应用语言出标签（早/晚/对手…），必须跟着 stringResource 的语言走。
    val localeTag = LocalAppLocale.current
    // 变速 Mod（WIND_UP/WIND_DOWN）才需要实时速率文字；4 Hz 采样，避免每帧重组。
    val ramp = ModId.WIND_UP in mods || ModId.WIND_DOWN in mods
    val liveRate by produceState("", ramp) {
        if (!ramp) {
            value = ""
            return@produceState
        }
        while (true) {
            value = String.format(Locale.ROOT, "%.2f×", frame.rate)
            delay(250)
        }
    }
    val portraitReserve = symmetricVerticalSafePadding()
    val red = metadata.resultSide != 1
    key(frame, revision) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth > maxHeight
            val left = safe.start + 14.dp
            val right = maxWidth - safe.end - 14.dp
            val top = if (wide) safe.top + 6.dp else portraitReserve
            val bottom = maxHeight - if (wide) safe.bottom + 5.dp else portraitReserve
            val centerX = maxWidth / 2
            val centerY = maxHeight / 2
            val unit = minOf(maxWidth.value / 768f, maxHeight.value / 1360f)
            // Portrait keeps the arcade layout, landscape uses the redesigned wings layout.
            val classic = !wide
            val defaultStyle = gameplayStyle(component, classic)
            val gaugeWidth = minOf(148.dp, (right - left) * .46f)
            val rankWidth = minOf(174.dp, right - left - gaugeWidth - 8.dp)
            val rowY = top + if (wide) 0.dp else 38.dp
            val localGaugeY = top + if (wide) 39.dp else 42.dp
            val rivalY = if (wide) bottom - 50.dp else bottom - 90.dp
            fun bounds(x: Dp, y: Dp, w: Dp, h: Dp) = Modifier.offset(x, y).size(w, h)
            fun field(y: Int, w: Int, h: Int) = bounds(centerX - (w * unit / 2).dp,
                centerY + ((y - 680 - h / 2) * unit).dp, (w * unit).dp, (h * unit).dp)
            // Shake the content, never its measured base: promoted nodes must shake too, and
            // animated translations must not trigger the editor's coordinate solver.
            @Composable
            fun MovingNode(id: String, modifier: Modifier, content: @Composable () -> Unit) {
                StudioNode(GAMEPLAY, id, modifier) {
                    val staticSnapshot = LocalHudStaticSnapshot.current
                    Box(Modifier.fillMaxSize().graphicsLayer {
                        translationX = if (staticSnapshot) 0f else frame.hudShake * unit * density
                    }) {
                        content()
                    }
                }
            }

            // 播放器布局只在布局编辑/皮肤/参数变化时重发；游玩期由原生层按 HudFrame 绘制。
            val staticUnder = remember(context, song, entry, mods, metadata, replaying, liveRate) {
                GameplayStaticUnder(context, song, entry, mods, metadata, replaying, liveRate)
            }
            StudioLayoutHost(
                GAMEPLAY,
                Modifier.fillMaxSize(),
                editing = editing,
                underHidden = if (drawerOpen) setOf("combo") else emptySet(),
                underStyleRevision = revision * 31 + PlayfieldSkinCache.revision + localeTag.hashCode(),
                underDefaultStyle = defaultStyle,
                underProps = { id, base ->
                    hudNativeProps(id, base, red, wide, settings.showTiming, localeTag)
                },
                staticUnder = staticUnder,
            ) {
                val anchor = studioWidgetProps("judgement_caption_anchor")
                val position = anchor?.optDouble("pos_fraction")?.takeIf { it.isFinite() }
                    ?.let { (it.coerceIn(.2, .8) * 100).roundToInt() } ?: settings.judgeTextPos
                val scale = anchor?.optDouble("scale")?.takeIf { it.isFinite() } ?: 1.0
                val captionSize = (settings.judgeTextSize * scale).roundToInt()
                    .coerceIn(PlayerSettings.JUDGE_TEXT_SIZE_MIN, PlayerSettings.JUDGE_TEXT_SIZE_MAX)
                LaunchedEffect(captionSize, position) {
                    RbPlayer.nativeSetCaptionLayout(captionSize / 100f, position / 100f)
                }
                captions(captionSize, position)
                StudioNode(GAMEPLAY, "judgement_caption_anchor", bounds(centerX - 56.dp, maxHeight * .72f, 112.dp, 28.dp)) {
                    if (editing) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        HudLabel(stringResource(R.string.hud_caption_position), GameTheme.GoldBright, 13)
                    }
                }
                MovingNode("accuracy_rank", bounds(left, rowY, rankWidth, 38.dp)) {
                    AccuracyRank(frame, studioWidgetProps("accuracy_rank"))
                }
                MovingNode("score", if (classic) field(613, 320, 80)
                    else bounds(left, rowY + 38.dp, 110.dp, 38.dp)) {
                    PlayNumber(frame, false, false, red, studioWidgetProps("score").styleOr(defaultStyle))
                }
                MovingNode("rival_score", if (classic) field(526, 320, 80)
                    else bounds(left, rivalY, 92.dp, 32.dp)) {
                    PlayNumber(frame, false, true, !red, studioWidgetProps("rival_score").styleOr(defaultStyle))
                }
                MovingNode("combo", if (classic) field(751, 340, 140)
                    else bounds(right - 138.dp, centerY - 35.dp, 138.dp, 74.dp)) {
                    if (!drawerOpen) PlayNumber(frame, true, false, red, studioWidgetProps("combo").styleOr(defaultStyle))
                }
                MovingNode("rival_combo", if (classic) field(290, 160, 60)
                    else bounds(left + 92.dp, rivalY, 66.dp, 32.dp)) {
                    PlayNumber(frame, true, true, !red, studioWidgetProps("rival_combo").styleOr(defaultStyle))
                }
                StudioNode(GAMEPLAY, "clear_life_gauge", if (classic) field(973, 500, 60)
                    else bounds(right - gaugeWidth, localGaugeY, gaugeWidth, 30.dp)) {
                    ClearLifeGauge(frame, studioWidgetProps("clear_life_gauge").styleOr(defaultStyle), unit)
                }
                MovingNode("just_reflec_gauge", if (classic) field(919, 500, 36)
                    else bounds(right - gaugeWidth, localGaugeY + 31.dp, gaugeWidth, 16.dp)) {
                    ReflecGauge(frame, false, red, studioWidgetProps("just_reflec_gauge").styleOr(defaultStyle))
                }
                MovingNode("rival_jr_gauge", if (classic) field(360, 500, 36)
                    else bounds(left, rivalY + 33.dp, gaugeWidth, 16.dp)) {
                    ReflecGauge(frame, true, !red, studioWidgetProps("rival_jr_gauge").styleOr(defaultStyle))
                }
                val vertical = studioWidgetProps("judge_counts")?.optBoolean("vertical", wide) ?: wide
                MovingNode("judge_counts", if (vertical) bounds(left, centerY - 24.dp, 104.dp, 112.dp)
                    else bounds(left, bottom - 28.dp, right - left, 28.dp)) {
                    JudgementCounts(frame, vertical, studioWidgetProps("judge_counts").styleOr(defaultStyle))
                }
                StudioNode(GAMEPLAY, "timing_text", bounds(left, rowY + if (wide) 100.dp else 78.dp, 248.dp, 18.dp)) {
                    if (studioWidgetProps("timing_text")?.optBoolean("enabled", settings.showTiming) ?: settings.showTiming) TimingText(frame)
                }
                StudioNode(GAMEPLAY, "timing_error_bar", bounds(centerX - 100.dp, bottom - if (wide) 33.dp else 123.dp, 200.dp, 24.dp)) {
                    val props = studioWidgetProps("timing_error_bar")
                    if (props?.optBoolean("enabled", settings.showTiming) ?: settings.showTiming) TimingBar(frame, props)
                }
                StudioNode(GAMEPLAY, "song_info", if (wide) bounds(left, rowY + 76.dp, 208.dp, 24.dp)
                    else bounds(left, top, right - left - 83.dp, 34.dp)) {
                    SongBadge(song, entry, studioWidgetProps("song_info"))
                }
                val progress = studioWidgetProps("song_progress")
                val progressBounds = when (progress?.optString("shape")) {
                    "ring" -> bounds(right - 28.dp, bottom - 30.dp, 28.dp, 28.dp)
                    "remaining" -> bounds(right - 50.dp, bottom - 24.dp, 50.dp, 18.dp)
                    else -> bounds(left, bottom, right - left, 3.dp)
                }
                StudioNode(GAMEPLAY, "song_progress", progressBounds) {
                    SongProgress(frame, progress)
                }
                StudioNode(GAMEPLAY, "active_mods", if (wide) bounds(right - 300.dp, top, 216.dp, 34.dp)
                    else bounds(right - 156.dp, rowY + 52.dp, 156.dp, 28.dp)) {
                    ModStrip(mods, metadata, replaying, frame)
                }
                StudioNode(GAMEPLAY, "debug_perf", bounds(right - 218.dp, bottom - 85.dp, 218.dp, 78.dp)) {
                    if (settings.debugMode || studioWidgetProps("debug_perf")?.optBoolean("enabled") == true) {
                        DebugOverlay(metadata.phase, frame, allowDump = settings.debugMode && !editing)
                    }
                }
                StudioNode(GAMEPLAY, "controls_bar", bounds(right - 76.dp, top, 76.dp, 36.dp)) {
                    Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                        HudCircleButton(Icons.Rounded.Tune, stringResource(R.string.play_track_drawer_open)) {
                            if (!editing) onOpenTrack()
                        }
                        HudCircleButton(Icons.Rounded.Pause, stringResource(R.string.play_paused_title)) {
                            if (!editing) onPause()
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SongBadge(song: SongInfo, entry: SongEntry, props: JSONObject?) {
    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        if (props?.optBoolean("cover") == true) {
            val cover = remember(entry.coverFile) { entry.coverFile?.let(::decodeCover) }
            if (cover != null) Image(cover, null, Modifier.size(24.dp).clip(RoundedCornerShape(4.dp)))
        }
        if (props?.optBoolean("difficulty", true) != false) {
            val dv = difficultyVisual(song.difficulty)
            HudLabel("${dv.shortTag} ${song.level ?: "?"}", GameTheme.Gold98, 11,
                Modifier.background(dv.core.copy(.78f), RoundedCornerShape(7.dp)).padding(horizontal = 6.dp, vertical = 2.dp))
        }
        Column(Modifier.weight(1f)) {
            if (props?.optBoolean("title", true) != false) HudLabel(song.title, GameTheme.GoldBright, 12)
            if (props?.optBoolean("artist") == true) HudLabel(song.artist, GameTheme.InkLight)
        }
    }
}

@Composable
private fun ModStrip(mods: List<ModId>, metadata: HudState, replaying: Boolean, frame: GameplayFrame) {
    val ramp = ModId.WIND_UP in mods || ModId.WIND_DOWN in mods
    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.End)) {
        if (replaying) HudLabel(stringResource(R.string.play_replay_tag), GameTheme.OpponentBlueLight)
        if (metadata.unranked) {
            HudLabel(stringResource(R.string.play_ready_unranked_tag), GameTheme.LocalPinkLight)
        } else if (mods.any { it != ModId.AUTOPLAY }) {
            HudLabel(metadata.scoreMultiplierLabel, GameTheme.GoldBright)
        }
        if (ramp) LiveRatePill(frame, GameTheme.AmethystLight)
        ActiveModBadges(mods, rateLabel = metadata.modsRateLabel.takeUnless { ramp }, maxVisible = if (ramp) 2 else 3)
    }
}
