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
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.util.Locale
import kotlin.math.roundToInt

private const val GAMEPLAY = "gameplay"

private fun JSONObject?.styleOr(fallback: String) = this?.optString("style")?.takeIf { it.isNotBlank() } ?: fallback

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
    val layoutDensity = LocalDensity.current.density
    val locale = LocalConfiguration.current.locales[0].toLanguageTag()
    val revision = SkinStudio.revision
    val component = remember(revision, context) {
        SkinStudio.active(context).optJSONObject("components")?.optJSONObject("hud.style")
    }
    val safe = screenSafePadding()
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

            StudioLayoutHost(
                GAMEPLAY,
                Modifier.fillMaxSize(),
                editing = editing,
                hudShake = { frame.hudShake },
                underKey = { id ->
                    hudUnderKey(
                        id, frame, metadata, mods, replaying, drawerOpen, settings, entry, song,
                        red, classic, maxWidth.value, layoutDensity, locale,
                        debugEnabled = id == "debug_perf" &&
                            (settings.debugMode || studioWidgetProps(id)?.optBoolean("enabled") == true),
                    )
                },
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


/** Per-widget snapshot state key: only values the widget's pixels read belong here, so
 * unrelated frame/time updates never re-record or re-upload an offscreen HUD bitmap. */
private fun hudUnderKey(
    id: String,
    frame: GameplayFrame,
    metadata: HudState,
    mods: List<ModId>,
    replaying: Boolean,
    drawerOpen: Boolean,
    settings: PlayerSettings,
    entry: SongEntry,
    song: SongInfo,
    red: Boolean,
    classic: Boolean,
    widthDp: Float,
    density: Float,
    locale: String,
    debugEnabled: Boolean,
): List<Any?> {
    val common = listOf(
        classic, settings.showTiming, settings.debugMode, SkinStudio.revision, locale,
    )
    if (id.startsWith("custom_widget:")) return common
    return when (id) {
        "score" -> common + listOf(frame.score, red)
        "rival_score" -> common + listOf(frame.rivalScore, frame.showRival, red)
        "combo" -> common + listOf(frame.combo, frame.unbroken(false), drawerOpen, red)
        "rival_combo" -> common + listOf(frame.rivalCombo, frame.unbroken(true), frame.showRival, red)
        "accuracy_rank" -> common + listOf(frame.rankIndex, frame.achievementBp)
        "clear_life_gauge" -> common + listOf(
            frame.hard, frame.showRival, frame.danger, frame.normalClear, frame.clear,
            frame.life(false), frame.life(true), frame.lifeMax(false), frame.lifeMax(true),
        )
        "just_reflec_gauge" -> common + listOf(frame.charge(false), red)
        "rival_jr_gauge" -> common + listOf(frame.charge(true), frame.showRival, red)
        "judge_counts" -> common + listOf(
            frame.count(0), frame.count(1), frame.count(2), frame.count(3), frame.count(4),
        )
        "timing_text" -> common + listOf(
            frame.samples, frame.errorCount, frame.meanX10,
            if (frame.errorCount > 0) frame.errorX10(frame.errorCount - 1) else 0,
        )
        "timing_error_bar" -> common + listOf(
            frame.samples, frame.meanX10, frame.urX10, frame.errorCount,
            (0 until frame.errorCount.coerceAtMost(16)).joinToString(",") {
                frame.errorX10(it).toString()
            },
        )
        "song_info" -> common + listOf(
            entry.dir.absolutePath, entry.coverFile?.absolutePath ?: "",
            song.title, song.artist, song.difficulty, song.level,
        )
        "song_progress" -> {
            val pixels = (widthDp * density).coerceAtLeast(1f)
            common + listOf(
                frame.durationMs,
                (progressFraction(frame.timeMs, frame.durationMs) * pixels).toInt(),
                (frame.durationMs - frame.timeMs.coerceAtLeast(0)).coerceAtLeast(0) / 1000,
            )
        }
        "active_mods" -> common + listOf(
            mods, replaying, metadata.autoplay, metadata.unranked, metadata.modsRateLabel ?: "",
            metadata.scoreMultiplier, metadata.scoreMultiplierRange,
            String.format(Locale.ROOT, "%.2f", frame.rate),
        )
        "debug_perf" -> if (!debugEnabled) common else common + listOf(
            metadata.phase, frame.timeMs / 100, frame.frame / 8, frame.refreshHz,
        )
        else -> common
    }
}
