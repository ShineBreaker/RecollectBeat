package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**result, music_main and result_score_00 place children by their centre
 * in cabinet pixels. Keep this aspect ratio on short displays as well. */
private fun frame(unit: Dp, x: Int, y: Int, w: Int, h: Int) =
    Modifier.offset(unit * (x - w / 2f), unit * (y - h / 2f)).size(unit * w, unit * h)

@Composable
private fun ResultImage(name: String, modifier: Modifier, archive: String = "result") {
    uiBitmap(name, archive)?.let { Image(it, null, modifier, contentScale = ContentScale.FillBounds) }
}

@Composable
private fun BoardText(text: String, height: Dp, color: Color, modifier: Modifier, centered: Boolean = false) {
    val font = with(LocalDensity.current) { height.toSp() }
    Box(modifier, contentAlignment = if (centered) Alignment.Center else Alignment.CenterStart) {
        Text(text, color = color, fontSize = font, lineHeight = font, fontFamily = GameSerif,
            fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
internal fun ResultBoard(
    state: HudState,
    numberTick: Int,
    entry: SongEntry,
    song: SongInfo,
    sfx: SfxPlayer?,
    onExit: () -> Unit,
    timingState: State<TimingState?>,
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
) {
    val context = LocalContext.current
    val timing = timingState.value
    var applied by remember(state.resultStartNs) { mutableStateOf(false) }
    var dismissed by remember(state.resultStartNs) { mutableStateOf(false) }
    var pendingTarget by remember(state.resultStartNs) { mutableStateOf<Int?>(null) }
    val panel = timingPanelState(
        timing = timing,
        showTiming = settings.showTiming,
        autoplay = state.autoplay,
        currentOffsetMs = settings.audioOffsetMs,
        applied = applied,
        dismissed = dismissed,
    )
    // AutoPlay is machine play: the result screen still plays, but nothing is written to the
    // score or skill records.
    val newRecord = remember(entry.id, song.difficulty, state.resultStartNs) {
        !state.autoplay && Records.submit(context, entry.id, song.difficulty, state.score, state.resultRate, state.judgeAreaPercent)
    }
    val skill = remember(entry.id, song.difficulty, state.resultStartNs) {
        Records.skill(context, entry, song.difficulty, state)
    }
    val local = remember(state) { ResultValues.local(state) }
    val button = uiBitmap("main_decide_bt_base", "result")
    val backButton = uiBitmap("select_close_bt", "result") ?: button
    val bgArt = uiBitmap("bg_select")
    BoxWithConstraints(
        Modifier.fillMaxSize().background(GameTheme.NocturneDeep),
        contentAlignment = Alignment.Center,
    ) {
        val unit = minOf(maxWidth / 768, maxHeight / 1360)
        val boardH = unit * 1360
        val slackV = (maxHeight - boardH).coerceAtLeast(0.dp)
        // Full-bleed backdrop spanning edge-to-edge on tall full-screen phones (eliminating dark
        // top/bottom letterbox bars) while keeping the 768x1360 interactive layout pixel-exact.
        if (bgArt != null) {
            Image(
                bgArt,
                null,
                Modifier.fillMaxSize(),
                contentScale = ContentScale.Crop,
                alpha = 0.86f,
            )
        }
        Box(
            Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color(0xCC0B0F1E),
                        0.16f to Color(0x4D0D1224),
                        0.50f to Color(0x140E1428),
                        0.84f to Color(0x520D1224),
                        1.0f to Color(0xD40B0F1E),
                    ),
                ),
        )
        // Delicate Champagne Gold architectural framing rails when vertical slack exists.
        if (slackV > 16.dp) {
            ResultFramingTrim(
                slack = slackV * 0.5f,
                modifier = Modifier.align(Alignment.TopCenter).fillMaxWidth(),
                bottom = false,
            )
            ResultFramingTrim(
                slack = slackV * 0.5f,
                modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth(),
                bottom = true,
            )
        }
        val layout = MenuMovies.resultLayouts["result"]
        val music = MenuMovies.resultLayouts["music_main"]
        val pose by rememberPanelFrame(layout, state.resultStartNs)
        val details by rememberPanelFrame(music, state.resultStartNs)
        val back = {
            sfx?.play("back")
            RbPlayer.nativeStop()
            onExit()
        }
        val retry: () -> Unit = {
            sfx?.play("confirm")
            RbPlayer.nativeStop()
            RbPlayer.nativePlay()
        }
        val buttons = rememberResultButtons(layout, pose, back, retry)
        Box(Modifier.size(unit * 768, boardH).then(buttons)) {
            BoardText(stringResource(R.string.result_title), unit * 28, GameTheme.GoldBright, frame(unit, 116, 35, 162, 46))
            if (state.autoplay) {
                BoardText(
                    stringResource(R.string.result_autoplay_note),
                    unit * 18,
                    GameTheme.Gold,
                    frame(unit, 384, 35, 260, 46),
                    true,
                )
            }
            if (state.judgeAreaPercent != 100) {
                BoardText(
                    stringResource(R.string.result_judge_area, state.judgeAreaPercent),
                    unit * 18,
                    GameTheme.Gold,
                    frame(unit, 650, 35, 220, 46),
                    true,
                )
            }
            ResultPlacement(layout, pose, "music", unit, 384, 247, 752, 270) {
                @Composable fun At(key: String, x: Int, y: Int, w: Int, h: Int, body: @Composable () -> Unit) =
                    ResultPlacement(music, details, key, unit, x, y, w, h, body)
                ResultImage("main_base", Modifier.fillMaxSize())
                val family = difficultyFamily(song.difficulty)
                At("main_mj_base", 145, 135, 218, 218) { ResultImage("main_mj_base_$family", Modifier.fillMaxSize()) }
                val cover = remember(entry.coverFile) { entry.coverFile?.let(::decodeCover) } ?: uiBitmap("mj_none")
                if (cover != null) At("mj", 145, 135, 212, 212) {
                    Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                }
                At("bpm", 364, 36, 172, 20) { BoardText(song.bpm, unit * 16, GameTheme.ArcadeInk, Modifier.fillMaxSize(), true) }
                At("main_music_name", 375, 80, 204, 27) { BoardText(song.title, unit * 19, GameTheme.ArcadeInk, Modifier.fillMaxSize()) }
                At("main_art_name", 375, 128, 204, 23) { BoardText(song.artist, unit * 16, GameTheme.ArcadeInk, Modifier.fillMaxSize()) }
                val difficultyX = when (family) { "b" -> 306; "m" -> 375; "wh" -> 453; else -> 444 }
                At("main_dif_$family", difficultyX, 215, 80, 80) {
                    DifficultySlot(entry, song.difficulty, true, state.resultStartNs, "result", unit)
                }
                val title = if (state.normalClear) "CLEAR" else "FAILED"
                // Status, retry and back share one right-hand column with equal gaps and
                // equal top/bottom panel margins (10 units each inside the 270-unit panel).
                Box(frame(unit, 616, 47, 181, 74)) {
                    if (state.resultTitleArt) ResultMovieSurface(ResultSlot.Title, Modifier.fillMaxSize(), title)
                    else ResultTitle(state.normalClear, title, state.resultStartNs, Modifier.fillMaxSize())
                }
                Box(frame(unit, 616, 133, 224, 78)) {
                    GameSkinButton(stringResource(R.string.common_retry), retry, Modifier.fillMaxSize(), base = button)
                }
                Box(frame(unit, 616, 221, 224, 78)) {
                    GameSkinButton(stringResource(R.string.common_back), back, Modifier.fillMaxSize(), base = backButton)
                }
            }
            ResultPlacement(layout, pose, "score_you_00", unit, 198, 717, 376, 636) {
                ScoreBoard(local, state.resultStartNs, numberTick, state.resultSide != 1, false,
                    newRecord, state.resultRecordArt, unit)
            }
            state.rival?.let { rival ->
                ResultPlacement(layout, pose, "score_rival", unit, 570, 717, 376, 636) {
                    ScoreBoard(rival, state.resultStartNs, numberTick, state.resultSide == 1, true,
                        false, false, unit)
                }
            }
            state.collection?.let { totals ->
                ResultPlacement(layout, pose, "score_you_01", unit, 198, 1145, 376, 248) {
                    CollectionNumbers(totals, state.resultSide, skill, state.resultStartNs, numberTick)
                }
            }
            if (timing != null && panel != TimingPanelState.Hidden) {
                ResultTimingOverlay(
                    timing = timing,
                    panel = panel,
                    unit = unit,
                    currentOffsetMs = settings.audioOffsetMs,
                    onApply = { target -> pendingTarget = target },
                    onDismiss = { dismissed = true },
                )
            }
        }
    }
    val dialogTarget = pendingTarget
    if (dialogTarget != null) {
        val currentOffset = settings.audioOffsetMs
        GameModalDialog(
            onDismissRequest = { pendingTarget = null },
            title = stringResource(R.string.result_timing_apply_title),
            actions = {
                GameGlassButton(
                    label = stringResource(R.string.common_cancel),
                    tone = GlassTone.Sapphire,
                    height = 38.dp,
                    onClick = { pendingTarget = null },
                )
                GameGlassButton(
                    label = stringResource(R.string.result_timing_apply),
                    tone = GlassTone.Amethyst,
                    height = 38.dp,
                    onClick = {
                        pendingTarget = null
                        applied = true
                        dismissed = false
                        onSettings(settings.copy(audioOffsetMs = dialogTarget))
                    },
                )
            },
        ) {
            Text(
                stringResource(R.string.result_timing_apply_body, currentOffset, dialogTarget),
                fontFamily = GameSerif,
                color = GameTheme.InkLight,
            )
        }
    }
}

@Composable
private fun ResultTimingOverlay(
    timing: TimingState,
    panel: TimingPanelState,
    unit: Dp,
    currentOffsetMs: Int,
    onApply: (Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val density = LocalDensity.current
    val titleFont = with(density) { (unit * 19f).toSp() }
    val bodyFont = with(density) { (unit * 11.5f).toSp() }
    val smallFont = with(density) { (unit * 9.5f).toSp() }
    val smallLine = with(density) { (unit * 10.5f).toSp() }
    val labelFont = with(density) { (unit * 10f).toSp() }
    val sampleFont = with(density) { (unit * 16f).toSp() }
    val base = uiBitmap("result_base_01", "result")
    val paper = Color(0xFFFFFDF9)
    val frameLine = Color(0xFFE0D7C2)
    val ink = Color(0xFF6C583F)
    val onBar = Color(0xFFFFFBF0)
    val barBrush = Brush.verticalGradient(listOf(Color(0xFF766246), Color(0xFF574631)))
    val barShape = RoundedCornerShape(unit * 5f)
    val frameShape = RoundedCornerShape(unit * 5f)
    fun at(x: Float, y: Float, w: Float, h: Float) =
        Modifier.offset(unit * x, unit * y).size(unit * w, unit * h)
    val status = when (panel) {
        TimingPanelState.Hidden, TimingPanelState.SummaryOnly ->
            stringResource(R.string.result_timing_summary_only)
        TimingPanelState.Dismissed -> stringResource(R.string.result_timing_dismissed)
        TimingPanelState.NoAudio -> stringResource(R.string.result_timing_no_audio)
        TimingPanelState.MixedOffset -> stringResource(R.string.result_timing_mixed_offset)
        TimingPanelState.Insufficient ->
            stringResource(R.string.result_timing_insufficient, timing.samples, timing.minSamples)
        is TimingPanelState.Applied -> stringResource(R.string.result_timing_applied, panel.offsetMs)
        is TimingPanelState.Limited -> stringResource(R.string.result_timing_limited, panel.rawOffsetMs)
        is TimingPanelState.Ok -> stringResource(R.string.result_timing_ok)
        is TimingPanelState.Ready ->
            stringResource(R.string.result_timing_suggestion, panel.targetOffsetMs, panel.currentOffsetMs, timing.samples)
    }
    // Same card footprint and base art as JUST COLLECTION, directly beside it.
    Box(frame(unit, 570, 1145, 376, 248)) {
        if (base != null) Image(base, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
        // Cover the collection template's baked labels and cells before drawing timing data.
        Box(at(22f, 21.5f, 332f, 25f).background(barBrush, barShape))
        Box(at(22f, 52f, 332f, 22f).background(barBrush, barShape))
        Box(at(30f, 78f, 318f, 72f).background(paper))
        Box(at(22f, 159f, 332f, 29f).background(barBrush, barShape))
        Box(at(22f, 192f, 332f, 28.5f).background(barBrush, barShape))
        Box(at(32f, 81f, 163f, 65f).border(unit * 1f, frameLine, frameShape))
        Box(at(199f, 101f, 146f, 45f).border(unit * 1f, frameLine, frameShape))
        Box(at(38f, 113f, 151f, 1f).background(frameLine))

        Box(at(22f, 21.5f, 332f, 25f), contentAlignment = Alignment.Center) {
            Text(
                stringResource(R.string.result_timing_title),
                color = onBar,
                fontSize = titleFont,
                lineHeight = titleFont,
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Box(at(22f, 52f, 332f, 22f).padding(horizontal = unit * 5f), contentAlignment = Alignment.Center) {
            Text(
                status,
                color = onBar,
                fontSize = smallFont,
                lineHeight = smallLine,
                fontFamily = GameSerif,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Box(at(32f, 81f, 163f, 32.5f), contentAlignment = Alignment.Center) {
            Text(
                stringResource(R.string.result_timing_avg, formatSignedMs(timing.meanMs)),
                color = ink,
                fontSize = bodyFont,
                lineHeight = bodyFont,
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Box(at(32f, 113.5f, 163f, 32.5f), contentAlignment = Alignment.Center) {
            Text(
                stringResource(R.string.result_timing_median, formatSignedMs(timing.medianMs)),
                color = ink,
                fontSize = bodyFont,
                lineHeight = bodyFont,
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Box(at(204f, 82f, 141f, 15f), contentAlignment = Alignment.CenterStart) {
            Text(
                stringResource(R.string.result_timing_samples),
                color = ink,
                fontSize = labelFont,
                lineHeight = labelFont,
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Box(at(199f, 101f, 146f, 45f), contentAlignment = Alignment.Center) {
            Text(
                timing.samples.toString(),
                color = ink,
                fontSize = sampleFont,
                lineHeight = sampleFont,
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
        }
        Box(at(22f, 159f, 332f, 29f), contentAlignment = Alignment.Center) {
            Text(
                stringResource(R.string.result_timing_counts, timing.early, timing.onTime, timing.late),
                color = onBar,
                fontSize = bodyFont,
                lineHeight = bodyFont,
                fontFamily = GameSerif,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (panel is TimingPanelState.Ready) {
            Row(at(22f, 192f, 332f, 28.5f)) {
                Box(
                    Modifier.weight(1f).height(unit * 28.5f).clickable { onApply(panel.targetOffsetMs) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        stringResource(R.string.result_timing_apply),
                        color = GameTheme.GoldBright,
                        fontSize = bodyFont,
                        lineHeight = bodyFont,
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                    )
                }
                Box(
                    Modifier.weight(1f).height(unit * 28.5f).clickable(onClick = onDismiss),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        stringResource(R.string.result_timing_dismiss),
                        color = onBar,
                        fontSize = bodyFont,
                        lineHeight = bodyFont,
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                    )
                }
            }
        } else {
            Box(at(22f, 192f, 332f, 28.5f), contentAlignment = Alignment.Center) {
                Text(
                    stringResource(R.string.result_timing_current, currentOffsetMs),
                    color = onBar,
                    fontSize = bodyFont,
                    lineHeight = bodyFont,
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun ScoreBoard(
    values: ResultValues, startNs: Long, tick: Int, red: Boolean, rival: Boolean,
    newRecord: Boolean, recordArt: Boolean, unit: Dp,
) {
    val name = if (rival) "rival" else "you"
    val palette = if (red) "red" else "blue"
    Box(Modifier.fillMaxSize()) {
        ResultNumbers(values, startNs, tick)
        val banner = uiBitmap("result_${name}_$palette", "result")
        val card = MenuMovies.resultLayouts["result_score_00"]
        val pose by rememberPanelFrame(card, startNs)
        @Composable fun At(key: String, x: Int, y: Int, w: Int, h: Int, body: @Composable () -> Unit) =
            ResultPlacement(card, pose, key, unit, x, y, w, h, body)
        At("you", 188, 39, 350, 39) {
            if (banner != null) Image(banner, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
            else BoardText(
                stringResource(if (rival) R.string.result_rival else R.string.result_you),
                unit * 21,
                Color.White,
                Modifier.fillMaxSize().background(
 if (red) Color(0xFF94354B) else Color(0xFF355C85)), centered = true)
        }
        val portrait = if (rival) "characard_s_008" else "characard_s_000"
        At("characard_s", 100, 182, 160, 230) { ResultImage(portrait, Modifier.fillMaxSize(), "characard_s_00") }
        At("friend_card_waku", 100, 183, 178, 258) { ResultImage("friend_card_waku_00", Modifier.fillMaxSize()) }
        At("result_rank", 274, 163, 140, 70) {
            if (values.rankArt) {
                ResultMovieSurface(if (rival) ResultSlot.RivalRank else ResultSlot.Rank, Modifier.fillMaxSize(), values.rank)
            } else ResultRank(values.rank, startNs, Modifier.fillMaxSize())
        }
        At("name", 271, 287, 155, 20) {
            BoardText(
                stringResource(if (rival) R.string.result_rival else R.string.result_player),
                unit * 15,
                GameTheme.ArcadeInk,
                Modifier.fillMaxSize(),
            )
        }
        if (newRecord) At("newrecord", 93, 326, 132, 24) {
            if (recordArt) ResultMovieSurface(ResultSlot.Record, Modifier.fillMaxSize(), "NEW RECORD")
            else RecordBadge(startNs, Modifier.fillMaxSize())
        }
    }
}

/**
 * Delicate Champagne Gold architectural rail placed in the vertical slack outside the 768x1360
 * result board on tall full-screen phones, echoing the built-in stage frame's finial motif.
 */
@Composable
private fun ResultFramingTrim(slack: Dp, modifier: Modifier, bottom: Boolean) {
    val railColor = GameTheme.Gold.copy(alpha = 0.45f)
    val finialColor = GameTheme.GoldBright
    val haloColor = GameTheme.Gold.copy(alpha = 0.22f)
    Canvas(modifier.height(slack)) {
        val h = size.height
        val w = size.width
        val insetY = 8.dp.toPx().coerceAtMost(h * 0.45f)
        val railY = if (bottom) insetY else h - insetY
        val inset = w * 0.08f
        val cx = w * 0.5f
        val gap = 12.dp.toPx()
        val stroke = 1.dp.toPx()
        val sideEnd = (cx - gap).coerceAtLeast(inset)
        val rightStart = (cx + gap).coerceAtMost(w - inset)

        if (sideEnd > inset) {
            drawLine(
                color = railColor,
                start = Offset(inset, railY),
                end = Offset(sideEnd, railY),
                strokeWidth = stroke,
                cap = StrokeCap.Round,
            )
            drawLine(
                color = railColor,
                start = Offset(rightStart, railY),
                end = Offset(w - inset, railY),
                strokeWidth = stroke,
                cap = StrokeCap.Round,
            )
        }
        val r = 4.dp.toPx()
        drawCircle(color = haloColor, radius = r * 2.1f, center = Offset(cx, railY))
        val diamond = Path().apply {
            moveTo(cx, railY - r)
            lineTo(cx + r, railY)
            lineTo(cx, railY + r)
            lineTo(cx - r, railY)
            close()
        }
        drawPath(diamond, color = finialColor, style = Fill)
    }
}
