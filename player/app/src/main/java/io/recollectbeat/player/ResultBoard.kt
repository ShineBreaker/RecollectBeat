package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.runtime.State
import androidx.activity.compose.BackHandler
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.util.Locale
import kotlin.math.roundToInt

private sealed interface ReplayCheck {
    data object Idle : ReplayCheck
    data object Running : ReplayCheck
    data class Verified(val events: Int) : ReplayCheck
    data object Mismatch : ReplayCheck
    data class Failed(val message: String) : ReplayCheck
}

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
    report: RunReport?,
    reportFailed: Boolean,
    persist: Boolean = true,
) {
    val context = LocalContext.current
    val timing = timingState.value
    var applied by remember(state.resultStartNs) { mutableStateOf(false) }
    var dismissed by remember(state.resultStartNs) { mutableStateOf(false) }
    var pendingTarget by remember(state.resultStartNs) { mutableStateOf<Int?>(null) }
    var runHistory by remember(state.resultStartNs) { mutableStateOf<RunHistory?>(null) }
    var historyFailed by remember(state.resultStartNs) { mutableStateOf(false) }
    val resultScroll = rememberScrollState()
    LaunchedEffect(state.resultStartNs, report?.chartHash) {
        if (!persist) return@LaunchedEffect
        val currentReport = report ?: return@LaunchedEffect
        val result = runCatching {
            withContext(Dispatchers.IO) {
                val store = RunStore(context.filesDir, entry.dir.absolutePath, song.difficulty)
                store.append(state.resultStartNs, currentReport)
                ChartAnalysisCache.updateBest(
                    context,
                    entry.dir.absolutePath,
                    song.difficulty,
                    currentReport.chartHash,
                    store.best(currentReport.chartHash) ?: currentReport.achievement,
                )
                store.read(currentReport.chartHash)
            }
        }
        runHistory = result.getOrNull()
        historyFailed = result.isFailure
    }
    val panel = timingPanelState(
        timing = timing,
        showTiming = settings.showTiming,
        autoplay = state.unranked,
        currentOffsetMs = settings.audioOffsetMs,
        applied = applied,
        dismissed = dismissed,
    )
    // AutoPlay is machine play: the result screen still plays, but nothing is written to the
    // score or skill records.
    val newRecord = remember(entry.id, song.difficulty, state.resultStartNs) {
        persist && !state.unranked && Records.submit(context, entry.id, song.difficulty, state.score, state.resultRate, state.judgeAreaPercent)
    }
    val bgArt = uiBitmap("bg_select")
    BoxWithConstraints(
        Modifier.fillMaxSize().background(GameTheme.NocturneDeep),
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
        val landscape = isLandscapeScreen()
        if (!landscape && slackV > 16.dp) {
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
        if (landscape) {
            val safe = screenSafePadding()
            val availW = (maxWidth - safe.start - safe.end).coerceAtLeast(1.dp)
            val availH = (maxHeight - safe.top - safe.bottom).coerceAtLeast(1.dp)
            val hasLowerPanel = state.collection != null || (timing != null && panel != TimingPanelState.Hidden)
            val logicalBoardH = if (hasLowerPanel) 1360f else 1055f
            val unitL = minOf((availW * 0.48f) / 768, availH / logicalBoardH)
            Row(
                Modifier
                    .fillMaxSize()
                    .padding(start = safe.start, end = safe.end, top = safe.top, bottom = safe.bottom),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ResultBoardCanvas(
                    unit = unitL,
                    showScrollHint = false,
                    modifier = Modifier.weight(0.48f).fillMaxHeight(),
                    logicalBoardH = logicalBoardH,
                    state = state,
                    entry = entry,
                    song = song,
                    sfx = sfx,
                    onExit = onExit,
                    settings = settings,
                    numberTick = numberTick,
                    newRecord = newRecord,
                    timing = timing,
                    panel = panel,
                    onPendingTarget = { pendingTarget = it },
                    onDismissPanel = { dismissed = true },
                )
                Column(
                    Modifier
                        .weight(0.52f)
                        .fillMaxHeight()
                        .fadingVerticalScroll(),
                ) {
        ResultDetailPage(
            modifier = Modifier,
            report = report,
            failed = reportFailed,
            title = song.title,
            difficulty = song.difficulty,
            history = runHistory,
            historyFailed = historyFailed,
            compact = true,
        )
                }
            }
        } else {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(resultScroll),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                ResultBoardCanvas(
                    unit = unit,
                    showScrollHint = true,
                    modifier = Modifier.fillMaxWidth().height(this@BoxWithConstraints.maxHeight),
                    state = state,
                    entry = entry,
                    song = song,
                    sfx = sfx,
                    onExit = onExit,
                    settings = settings,
                    numberTick = numberTick,
                    newRecord = newRecord,
                    timing = timing,
                    panel = panel,
                    onPendingTarget = { pendingTarget = it },
                    onDismissPanel = { dismissed = true },
                )

        ResultDetailPage(
            report = report,
            failed = reportFailed,
            title = song.title,
            difficulty = song.difficulty,
            history = runHistory,
            historyFailed = historyFailed,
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
private fun ResultBoardCanvas(
    unit: Dp,
    showScrollHint: Boolean,
    modifier: Modifier = Modifier,
    state: HudState,
    entry: SongEntry,
    song: SongInfo,
    sfx: SfxPlayer?,
    onExit: () -> Unit,
    settings: PlayerSettings,
    numberTick: Int,
    newRecord: Boolean,
    timing: TimingState?,
    panel: TimingPanelState,
    onPendingTarget: (Int?) -> Unit,
    onDismissPanel: () -> Unit,
    logicalBoardH: Float = 1360f,
) {
    val context = LocalContext.current
    val skill = remember(entry.id, song.difficulty, state.resultStartNs) {
        Records.skill(context, entry, song.difficulty, state)
    }
    val local = remember(state) { ResultValues.local(state) }
    val activeMods = state.mods.mapNotNull { ModId.fromWireId(it) }
    val button = uiBitmap("main_decide_bt_base", "result")
    val backButton = uiBitmap("select_close_bt", "result") ?: button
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
    val boardH = unit * 1360
    Box(modifier, contentAlignment = Alignment.Center) {
        Box(
            Modifier
                .size(unit * 768, unit * logicalBoardH)
                .clipToBounds(),
            contentAlignment = Alignment.TopCenter,
        ) {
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
                if (state.unranked && !state.autoplay) {
                    BoardText(
                        stringResource(R.string.result_unranked_note),
                        unit * 18,
                        GameTheme.Gold,
                        frame(unit, 384, 35, 280, 46),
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
                if (activeMods.isNotEmpty() || state.failureReason != null) {
                    ResultBoardModRow(
                        activeMods = activeMods,
                        rateLabel = state.modsRateLabel,
                        mods = settings.mods,
                        failureReason = state.failureReason,
                        unit = unit,
                    )
                }
                if (showScrollHint) {
                    BoardText(
                        stringResource(R.string.result_scroll_hint),
                        unit * 12,
                        GameTheme.Gold,
                        frame(unit, 384, 97, 600, 22),
                        true,
                    )
                }
                ResultPlacement(layout, pose, "music", unit, 384, 247, 752, 270) {
                    @Composable fun At(key: String, x: Int, y: Int, w: Int, h: Int, body: @Composable () -> Unit) =
                        ResultPlacement(music, details, key, unit, x, y, w, h, body)
                    ResultImage("main_base", Modifier.fillMaxSize())
                    val family = difficultyFamily(song.difficulty)
                    At("main_mj_base", 145, 135, 218, 218) {
                        if (song.difficulty == "s") SpecialJacketPlate(Modifier.fillMaxSize())
                        else ResultImage("main_mj_base_$family", Modifier.fillMaxSize())
                    }
                    val cover = remember(entry.coverFile) { entry.coverFile?.let(::decodeCover) } ?: uiBitmap("mj_none")
                    if (cover != null) At("mj", 145, 135, 212, 212) {
                        Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    }
                    At("bpm", 364, 36, 172, 20) { BoardText(song.bpm, unit * 16, GameTheme.ArcadeInk, Modifier.fillMaxSize(), true) }
                    At("main_music_name", 375, 80, 204, 27) { BoardText(song.title, unit * 19, GameTheme.ArcadeInk, Modifier.fillMaxSize()) }
                    At("main_art_name", 375, 128, 204, 23) { BoardText(song.artist, unit * 16, GameTheme.ArcadeInk, Modifier.fillMaxSize()) }
                    val difficultyX = when (song.difficulty) { "b" -> 306; "m" -> 375; "h" -> 444; else -> 453 }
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
                        onApply = { target -> onPendingTarget(target) },
                        onDismiss = { onDismissPanel() },
                    )
                }
            }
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

@Composable
private fun ResultDetailPage(
    report: RunReport?,
    failed: Boolean,
    title: String,
    difficulty: String,
    history: RunHistory?,
    historyFailed: Boolean,
    chartPath: String? = null,
    onReplay: ((String) -> Unit)? = null,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var sharing by remember { mutableStateOf(false) }
    var replayCheck by remember(report, chartPath) { mutableStateOf<ReplayCheck>(ReplayCheck.Idle) }
    val trace = remember(report) {
        report?.let { current ->
            runCatching { JSONObject(current.payload).optJSONObject("inputTrace") }.getOrNull()
        }
    }
    fun share(image: Boolean) {
        val current = report ?: return
        sharing = true
        scope.launch {
            try {
                shareReport(context, title, current, image)
            } finally {
                sharing = false
            }
        }
    }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .then(
                if (compact) Modifier.padding(horizontal = 4.dp, vertical = 2.dp)
                else Modifier.padding(horizontal = 18.dp, vertical = 18.dp),
            )
            .goldFrame(if (compact) 16.dp else 18.dp)
            .padding(if (compact) 10.dp else 16.dp),
        verticalArrangement = Arrangement.spacedBy(if (compact) 6.dp else 10.dp),
    ) {
        if (compact) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        stringResource(R.string.analysis_title),
                        color = GameTheme.GoldBright,
                        style = MaterialTheme.typography.titleMedium,
                        fontFamily = GameSerif,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        "$title · $difficulty",
                        color = GameTheme.InkMuted,
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = GameSerif,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                if (report != null) {
                    GameGlassButton(
                        stringResource(R.string.analysis_share_png),
                        { share(true) },
                        enabled = !sharing,
                        height = 30.dp,
                        corner = 15.dp,
                        iconSize = 14.dp,
                    )
                    GameGlassButton(
                        stringResource(R.string.analysis_share_json),
                        { share(false) },
                        enabled = !sharing,
                        height = 30.dp,
                        corner = 15.dp,
                        iconSize = 14.dp,
                    )
                }
            }
        } else {
            Text(
                stringResource(R.string.analysis_title),
                color = GameTheme.GoldBright,
                style = MaterialTheme.typography.titleLarge,
                fontFamily = GameSerif,
            )
            Text("$title · $difficulty", color = GameTheme.InkMuted, fontFamily = GameSerif)
            if (report != null) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GameGlassButton(
                    stringResource(R.string.analysis_share_png),
                    { share(true) },
                    Modifier.weight(1f),
                    enabled = !sharing,
                    height = 38.dp,
                )
                GameGlassButton(
                    stringResource(R.string.analysis_share_json),
                    { share(false) },
                    Modifier.weight(1f),
                    enabled = !sharing,
                    height = 38.dp,
                )
            }
            }
        }
        if (report != null) {
            if (chartPath != null && trace != null) {
                GameGlassButton(
                    stringResource(R.string.analysis_verify_replay),
                    onClick = {
                        if (replayCheck is ReplayCheck.Running) return@GameGlassButton
                        replayCheck = ReplayCheck.Running
                        scope.launch {
                            replayCheck = try {
                                val line = withContext(Dispatchers.IO) {
                                    val chart = File(chartPath).readText()
                                    RbPlayer.nativeVerifyReplay(chart, difficulty, trace.toString(), report.payload)
                                }
                                val result = JSONObject(line)
                                if (!result.optBoolean("ok", false)) {
                                    ReplayCheck.Failed(result.optString("error").ifBlank { "replay failed" })
                                } else if (result.optString("status") == "verified") {
                                    ReplayCheck.Verified(result.optInt("eventCount", 0))
                                } else {
                                    ReplayCheck.Mismatch
                                }
                            } catch (error: Exception) {
                                ReplayCheck.Failed(error.localizedMessage ?: "")
                            }
                        }
                    },
                    enabled = replayCheck !is ReplayCheck.Running,
                    height = 38.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (onReplay != null) {
                    GameGlassButton(
                        stringResource(R.string.analysis_watch_replay),
                        onClick = { onReplay(trace.toString()) },
                        height = 38.dp,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                when (val state = replayCheck) {
                    ReplayCheck.Idle -> Unit
                    ReplayCheck.Running -> Text(stringResource(R.string.analysis_replay_running), color = GameTheme.InkMuted)
                    is ReplayCheck.Verified -> Text(
                        stringResource(R.string.analysis_replay_verified, state.events),
                        color = Color(0xFF70D6A4),
                    )
                    ReplayCheck.Mismatch -> Text(stringResource(R.string.analysis_replay_mismatch), color = Color(0xFFEF7886))
                    is ReplayCheck.Failed -> Text(
                        stringResource(R.string.analysis_replay_failed) + (state.message.takeIf(String::isNotBlank)?.let { " · $it" } ?: ""),
                        color = Color(0xFFEF7886),
                    )
                }
            } else if (chartPath != null) {
                Text(stringResource(R.string.analysis_replay_unavailable), color = GameTheme.InkMuted)
            }
        }
        if (!compact) OrnamentDivider()
        ResultAnalysisBody(
            report = report,
            failed = failed,
            history = history,
            historyFailed = historyFailed,
            compact = compact,
        )
    }
}

@Composable
internal fun SavedRunResultScreen(
    report: RunReport?,
    failed: Boolean,
    title: String,
    difficulty: String,
    history: RunHistory?,
    historyFailed: Boolean,
    chartPath: String? = null,
    onReplay: ((String) -> Unit)? = null,
    onDismiss: () -> Unit,
) {
    BackHandler(onBack = onDismiss)
    val landscape = isLandscapeScreen()
    val safe = screenSafePadding()
    Column(
        Modifier
            .fillMaxSize()
            .background(GameTheme.NocturneDeep)
            .then(
                if (landscape) {
                    Modifier.padding(start = safe.start, end = safe.end, top = safe.top, bottom = safe.bottom)
                } else {
                    Modifier
                },
            ),
    ) {
        Row(
            Modifier.fillMaxWidth().background(Color(0xF20D1324)).padding(horizontal = 18.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.select_scores_title), color = GameTheme.GoldBright, style = MaterialTheme.typography.titleLarge, fontFamily = GameSerif)
                Text("$title · $difficulty", color = GameTheme.InkMuted, style = MaterialTheme.typography.bodySmall)
            }
            GameGlassButton(stringResource(R.string.common_back), onDismiss, tone = GlassTone.Sapphire, height = 40.dp)
        }
        Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier
                    .then(if (landscape) Modifier.widthIn(max = 760.dp) else Modifier)
                    .fillMaxWidth()
                    .fillMaxHeight()
                    .verticalScroll(rememberScrollState()),
            ) {
                ResultDetailPage(
                    report = report,
                    failed = failed,
                    title = title,
                    difficulty = difficulty,
                    history = history,
                    historyFailed = historyFailed,
                    chartPath = chartPath,
                    onReplay = onReplay,
                    modifier = if (landscape) Modifier.padding(horizontal = 8.dp, vertical = 6.dp) else Modifier,
                )
            }
        }
    }
}

@Composable
private fun ResultAnalysisBody(
    report: RunReport?,
    failed: Boolean,
    history: RunHistory?,
    historyFailed: Boolean,
    compact: Boolean = false,
) {
    val context = LocalContext.current
    Column(
        Modifier.fillMaxWidth()
            .padding(horizontal = if (compact) 0.dp else 18.dp, vertical = if (compact) 0.dp else 8.dp),
        verticalArrangement = Arrangement.spacedBy(if (compact) 6.dp else 12.dp),
    ) {
        if (report == null) {
            Text(
                stringResource(if (failed) R.string.analysis_unavailable else R.string.analysis_loading),
                color = GameTheme.InkLight,
                fontFamily = GameSerif,
            )
        } else {
            Column(
                Modifier.fillMaxWidth().goldFrame(if (compact) 12.dp else 14.dp).padding(if (compact) 10.dp else 14.dp),
                verticalArrangement = Arrangement.spacedBy(if (compact) 4.dp else 8.dp),
            ) {
                if (compact) {
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            stringResource(R.string.analysis_rank_summary, report.rank, formatDecimal(report.achievement / 100.0)),
                            color = GameTheme.GoldBright,
                            style = MaterialTheme.typography.titleMedium,
                            fontFamily = GameSerif,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        GameValuePill(
                            text = stringResource(if (report.clear) R.string.analysis_clear else R.string.analysis_failed),
                            accent = if (report.clear) GameTheme.GoldBright else GameTheme.DangerRed,
                        )
                    }
                    Text(
                        "SCORE  ${report.score}",
                        color = GameTheme.InkLight,
                        style = MaterialTheme.typography.titleSmall,
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                    )
                    if (report.mods.isNotEmpty() || report.failureReason != null || report.unranked) {
                        ResultAnalysisModStrip(report, compact = true)
                    }
                } else {
                    Text(
                        stringResource(R.string.analysis_rank_summary, report.rank, formatDecimal(report.achievement / 100.0)),
                        color = GameTheme.GoldBright,
                        style = MaterialTheme.typography.titleLarge,
                        fontFamily = GameSerif,
                    )
                    Text(
                        stringResource(if (report.clear) R.string.analysis_clear else R.string.analysis_failed),
                        color = GameTheme.InkLight,
                    )
                    if (report.mods.isNotEmpty() || report.failureReason != null || report.unranked) {
                        ResultAnalysisModStrip(report)
                    }
                    Text("SCORE  "+report.score, color = GameTheme.InkLight)
                }
                report.gapRank?.let { target ->
                    var expanded by remember { mutableStateOf(false) }
                    Canvas(Modifier.fillMaxWidth().height(6.dp)) {
                        drawRect(GameTheme.InkMuted.copy(alpha = 0.2f))
                        drawRect(GameTheme.Gold, size = size.copy(width = size.width * report.achievement / (report.gapBasisPoints ?: 10000).coerceAtLeast(1)))
                    }
                    val gap = ((report.gapBasisPoints ?: 0) - report.achievement) / 100.0
                    Text(
                        stringResource(R.string.analysis_rank_gap, target, report.gapWeight ?: 0) + " · +${formatDecimal(gap)}%  " + if (expanded) "▴" else "▾",
                        modifier = Modifier.clickable { expanded = !expanded }.padding(vertical = if (compact) 2.dp else 6.dp),
                        color = GameTheme.GoldBright,
                    )
                    if (expanded) {
                        val labels = listOf("GREAT", "GOOD", "MISS")
                        report.conversions.forEachIndexed { index, count ->
                            Text("${labels[index]} → JUST  × ${count ?: "—"}", color = GameTheme.InkLight)
                        }
                    }
                }
            }
            AnalysisSectionTitle(stringResource(R.string.analysis_distribution), compact = compact)
            ReportCounterBars(report.counters, compact = compact)
            AnalysisSectionTitle(stringResource(R.string.analysis_timing))
            if (report.timingSamples > 0) ReportTimingBars(report.buckets)
            else Text(stringResource(R.string.analysis_timing_none), color = GameTheme.InkMuted)
            if (report.timingSamples > 0) {
                Canvas(Modifier.fillMaxWidth().height(8.dp)) {
                    val unit = size.width / report.timingSamples
                    drawRect(Color(0xFF67B9ED))
                    drawRect(Color(0xFF70D6A4), Offset(unit * report.timingEarly, 0f), size.copy(width = unit * report.timingOnTime))
                    drawRect(Color(0xFFEF7886), Offset(size.width - unit * report.timingLate, 0f), size.copy(width = unit * report.timingLate))
                }
            }
            if (report.timingSamples > 0) Text(
                stringResource(
                    R.string.analysis_timing_summary,
                    report.timingSamples,
                    formatDecimal(report.timingMeanMs),
                    formatDecimal(report.timingMedianMs),
                    report.timingEarly,
                    report.timingOnTime,
                    report.timingLate,
                ),
                color = GameTheme.InkLight,
                style = MaterialTheme.typography.bodyMedium,
            )
            AnalysisSectionTitle(stringResource(R.string.analysis_miss_map))
            var selected by remember(report) { mutableStateOf(report.lossBySection.firstOrNull()) }
            ReportLossTimeline(report, selected) { selected = it }
            AnalysisSectionTitle(stringResource(R.string.analysis_sections))
            (listOfNotNull(selected) + report.lossBySection).distinct().forEach { index ->
                report.sections.getOrNull(index)?.let { section ->
                    Text(
                        stringResource(R.string.analysis_section_row, section.startMs / 8000 + 1, section.startMs / 1000, section.lostWeight, (section.accuracy * 100).roundToInt()),
                        modifier = Modifier.clickable { selected = index }.padding(vertical = 6.dp),
                        color = if (index == selected) GameTheme.GoldBright else GameTheme.InkLight,
                    )
                }
            }
            AnalysisSectionTitle(stringResource(R.string.analysis_chart_profile))
            Text(stringResource(R.string.analysis_chart_profile_note), color = GameTheme.InkMuted)
            ChartProfileBars(report.chartAxes, context)
            if (report.chartTags.isNotEmpty()) {
                Text(report.chartTags.joinToString(" · ") { tag -> context.getString(chartTagLabel(tag)) }, color = GameTheme.GoldBright)
            }
            AnalysisSectionTitle(stringResource(R.string.analysis_kinds))
            ReportBreakdownBars(
                labels = listOf(
                    R.string.analysis_tap,
                    R.string.analysis_long,
                    R.string.analysis_slide,
                    R.string.analysis_switch_long,
                ),
                counters = report.byKind,
            )
            AnalysisSectionTitle(stringResource(R.string.analysis_sides))
            ReportBreakdownBars(
                labels = listOf(R.string.analysis_side_zero, R.string.analysis_side_one),
                counters = report.bySide,
            )
            ReportBreakdownBars(
                labels = listOf(R.string.analysis_bottom, R.string.analysis_top),
                counters = report.byPosition,
            )
            AnalysisSectionTitle(stringResource(R.string.analysis_history))
            when {
                historyFailed -> Text(stringResource(R.string.analysis_history_error), color = Color(0xFFEF7886))
                history == null -> Text(stringResource(R.string.analysis_history_loading), color = GameTheme.InkMuted)
                history.matching.isEmpty() -> Text(stringResource(R.string.analysis_history_empty), color = GameTheme.InkMuted)
                else -> {
                    val bestScore = history.matching.maxOf(SavedRun::score)
                    val bestRate = history.matching.maxOf(SavedRun::achievement)
                    Text(
                        stringResource(R.string.analysis_history_best, history.matching.size, bestScore, formatDecimal(bestRate / 100.0)),
                        color = GameTheme.GoldBright,
                    )
                    Text(
                        stringResource(R.string.analysis_history_delta, report.score - bestScore, formatSignedDecimal((report.achievement - bestRate) / 100.0)),
                        color = GameTheme.InkLight,
                    )
                    ReportHistoryLine(history.matching)
                    if (history.changedChartRuns > 0) {
                        Text(stringResource(R.string.analysis_history_changed, history.changedChartRuns), color = GameTheme.InkMuted)
                    }
                }
            }
        }
    }
}

@Composable
private fun AnalysisSectionTitle(label: String, compact: Boolean = false) {
    Text(label, color = GameTheme.GoldBright, style = if (compact) MaterialTheme.typography.titleSmall else MaterialTheme.typography.titleMedium, fontFamily = GameSerif)
    if (!compact) OrnamentDivider()
}

internal fun chartAxisLabel(axis: String) = when (axis) {
    "volume" -> R.string.analysis_axis_volume
    "peak" -> R.string.analysis_axis_peak
    "chord" -> R.string.analysis_axis_chord
    "sameSideStream" -> R.string.analysis_axis_stream
    "longSwitch" -> R.string.analysis_axis_long
    "movement" -> R.string.analysis_axis_movement
    "rhythmChanges" -> R.string.analysis_axis_rhythm
    else -> R.string.analysis_axis_visual
}

internal fun chartTagLabel(tag: String) = when (tag) {
    "peak_density" -> R.string.analysis_tag_peak
    "same_side_stream" -> R.string.analysis_tag_stream
    "dense_chords" -> R.string.analysis_tag_chords
    "long_segments" -> R.string.analysis_tag_long
    "bpm_changes" -> R.string.analysis_tag_bpm
    "top_majority" -> R.string.analysis_top_majority
    else -> R.string.analysis_tag_unknown
}

private fun formatDecimal(value: Double) = String.format(Locale.ROOT, "%.2f", value)

private fun formatSignedDecimal(value: Double) = String.format(Locale.ROOT, "%+.2f", value)

@Composable
private fun ReportCounterBars(summary: ReportCounter, compact: Boolean = false) {
    val counts = listOf(summary.just, summary.great, summary.good, summary.keep, summary.miss)
    val names = listOf(R.string.analysis_just, R.string.analysis_great, R.string.analysis_good, R.string.analysis_keep, R.string.analysis_miss)
    val colors = listOf(Color(0xFF70D6A4), Color(0xFF67B9ED), Color(0xFFE8C55A), Color(0xFFA899DB), Color(0xFFEF7886))
    Column(verticalArrangement = Arrangement.spacedBy(if (compact) 3.dp else 5.dp)) {
        counts.forEachIndexed { index, count ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(if (compact) 6.dp else 9.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(names[index]), color = GameTheme.InkLight, modifier = Modifier.width(if (compact) 64.dp else 72.dp), style = if (compact) MaterialTheme.typography.labelSmall else MaterialTheme.typography.bodyMedium)
                Canvas(Modifier.weight(1f).height(if (compact) 12.dp else 15.dp)) {
                    val max = summary.total.coerceAtLeast(1)
                    drawRoundRect(Color(0xFF354052), cornerRadius = androidx.compose.ui.geometry.CornerRadius(8.dp.toPx()))
                    drawRoundRect(colors[index], size = size.copy(width = size.width * count / max), cornerRadius = androidx.compose.ui.geometry.CornerRadius(8.dp.toPx()))
                }
                Text("$count · ${formatDecimal(count * 100.0 / summary.total.coerceAtLeast(1))}%", color = GameTheme.InkLight, style = MaterialTheme.typography.labelSmall)
            }
        }
    }
}

private val reportGradeColors = listOf(
    Color(0xFF70D6A4),
    Color(0xFF67B9ED),
    Color(0xFFE8C55A),
    Color(0xFFA899DB),
    Color(0xFFEF7886),
)

@Composable
private fun ReportBreakdownBars(labels: List<Int>, counters: List<ReportCounter>) {
    val maximum = counters.maxOfOrNull(ReportCounter::total)?.coerceAtLeast(1) ?: 1
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        labels.forEachIndexed { index, label ->
            val counter = counters.getOrNull(index) ?: return@forEachIndexed
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(label, counter.total, counter.miss), color = GameTheme.InkLight, style = MaterialTheme.typography.labelMedium, modifier = Modifier.weight(1f))
                    Text(
                        "${counter.miss * 100 / counter.total.coerceAtLeast(1)}%",
                        color = GameTheme.InkMuted,
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
                Canvas(Modifier.fillMaxWidth().height(14.dp)) {
                    drawRoundRect(Color(0xFF354052), cornerRadius = androidx.compose.ui.geometry.CornerRadius(7.dp.toPx()))
                    val values = listOf(counter.just, counter.great, counter.good, counter.keep, counter.miss)
                    var x = 0f
                    values.forEachIndexed { grade, count ->
                        val width = size.width * count / maximum
                        if (width > 0f) {
                            drawRect(reportGradeColors[grade], Offset(x, 0f), androidx.compose.ui.geometry.Size(width, size.height))
                            x += width
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ChartProfileBars(axes: Map<String, Double>, context: android.content.Context) {
    if (axes.isEmpty()) return
    val maximum = axes.values.maxOrNull()?.takeIf { it > 0.0 } ?: 1.0
    Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
        axes.toSortedMap().forEach { (axis, value) ->
            val label = context.getString(chartAxisLabel(axis), formatDecimal(value))
            Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(label, color = GameTheme.InkLight, style = MaterialTheme.typography.labelSmall)
                Canvas(Modifier.fillMaxWidth().height(11.dp)) {
                    drawRoundRect(Color(0xFF354052), cornerRadius = androidx.compose.ui.geometry.CornerRadius(6.dp.toPx()))
                    drawRoundRect(
                        GameTheme.Gold,
                        size = size.copy(width = size.width * (value.coerceAtLeast(0.0) / maximum).toFloat()),
                        cornerRadius = androidx.compose.ui.geometry.CornerRadius(6.dp.toPx()),
                    )
                }
            }
        }
    }
}

@Composable
private fun ReportTimingBars(buckets: List<Int>) {
    val max = buckets.maxOrNull()?.coerceAtLeast(1) ?: 1
    Row(Modifier.fillMaxWidth().height(92.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.Bottom) {
        buckets.forEachIndexed { index, value ->
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Bottom) {
                Text(value.toString(), color = GameTheme.InkLight, style = MaterialTheme.typography.labelSmall)
                Canvas(Modifier.fillMaxWidth().height((52f * value / max).coerceAtLeast(3f).dp)) {
                    drawRoundRect(if (index == 0) Color(0xFFEF7886) else GameTheme.Gold, cornerRadius = androidx.compose.ui.geometry.CornerRadius(4.dp.toPx()))
                }
                Text(if (index == 0) stringResource(R.string.analysis_miss_short) else (index - 4).toString(), color = GameTheme.InkMuted, style = MaterialTheme.typography.labelSmall)
            }
        }
    }
}

@Composable
private fun ReportLossTimeline(report: RunReport, selected: Int?, onSelect: (Int) -> Unit) {
    Canvas(Modifier.fillMaxWidth().height(52.dp).pointerInput(report) {
        detectTapGestures { point ->
            val time = point.x / size.width * report.lengthMs
            report.sections.indices.minByOrNull { kotlin.math.abs(report.sections[it].startMs + 4000 - time) }?.let(onSelect)
        }
    }) {
        drawLine(GameTheme.LineGold, Offset(0f, size.height / 2), Offset(size.width, size.height / 2), 2.dp.toPx())
        val duration = report.lengthMs.coerceAtLeast(1)
        selected?.let { report.sections.getOrNull(it) }?.let { segment ->
            val start = size.width * segment.startMs / duration
            val end = size.width * segment.endMs.coerceAtMost(duration) / duration
            drawRect(GameTheme.Gold.copy(alpha = 0.22f), Offset(start, 0f), size.copy(width = end - start))
            drawLine(GameTheme.Gold, Offset(start, 0f), Offset(start, size.height), 2.dp.toPx())
        }
        report.losses.forEach { loss ->
            val x = size.width * loss.arrivalMs.coerceIn(0, duration) / duration
            drawLine(when (loss.grade) { "MISS" -> Color(0xFFEF7886); "GOOD" -> Color(0xFFE89C53); else -> Color(0xFFE8C55A) }, Offset(x, 6f), Offset(x, size.height - 6f), 2.dp.toPx())
        }
    }
}

@Composable
internal fun ReportHistoryLine(history: List<SavedRun>, score: Boolean = false) {
    val oldestFirst = history.take(12).reversed()
    fun value(run: SavedRun) = if (score) run.score else run.achievement
    val low = oldestFirst.minOf(::value).toFloat()
    val high = oldestFirst.maxOf(::value).toFloat().coerceAtLeast(low + 1f)
    Canvas(Modifier.fillMaxWidth().height(62.dp)) {
        val lastIndex = (oldestFirst.size - 1).coerceAtLeast(1)
        val points = oldestFirst.mapIndexed { index, run ->
            Offset(size.width * index / lastIndex, size.height - size.height * (value(run) - low) / (high - low))
        }
        points.zipWithNext().forEach { (a, b) -> drawLine(GameTheme.GoldBright, a, b, 2.dp.toPx()) }
        points.forEachIndexed { index, point ->
            val best = value(oldestFirst[index]) == history.maxOf(::value)
            drawCircle(if (best) GameTheme.GoldBright else Color(0xFF70D6A4), (if (best) 5.dp else 3.dp).toPx(), point)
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

@Composable
private fun ResultBoardModRow(
    activeMods: List<ModId>,
    rateLabel: String?,
    mods: ModConfig,
    failureReason: String?,
    unit: Dp,
) {
    val density = LocalDensity.current
    val font = with(density) { (unit * 10.5f).toSp() }
    val failureLabel = when (failureReason) {
        "sudden_death" -> stringResource(R.string.mod_failure_sudden_death)
        "perfect" -> stringResource(R.string.mod_failure_perfect)
        else -> null
    }
    val maxMods = if (failureLabel != null) 4 else 6
    val visibleMods = activeMods.take(maxMods)
    val overflow = activeMods.size - visibleMods.size
    Box(frame(unit, 384, 70, 720, 26), contentAlignment = Alignment.Center) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(unit * 4f),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            visibleMods.forEach { mod ->
                val label = if (mod.isRate) {
                    (rateLabel ?: mods.rateSummary(mod))?.let { "${mod.code} $it" } ?: mod.code
                } else {
                    mod.code
                }
                BoardPill(text = label, accent = mod.category.accentColor(), font = font, unit = unit)
            }
            if (overflow > 0) {
                BoardPill(text = "+$overflow", accent = GameTheme.Gold, font = font, unit = unit)
            }
            if (failureLabel != null) {
                BoardPill(text = failureLabel, accent = GameTheme.GoldBright, font = font, unit = unit, danger = true)
            }
        }
    }
}

@Composable
private fun BoardPill(text: String, accent: Color, font: TextUnit, unit: Dp, danger: Boolean = false) {
    val shape = RoundedCornerShape(unit * 8f)
    Box(
        Modifier
            .clip(shape)
            .background(
                if (danger) {
                    Brush.horizontalGradient(listOf(Color(0xFF8E1F2A), Color(0xFFB33A2E)))
                } else {
                    Brush.verticalGradient(listOf(Color(0xCC0B0F1E), Color(0xCC0B0F1E)))
                },
                shape,
            )
            .border(unit * 0.8f, accent.copy(alpha = if (danger) 0.95f else 0.8f), shape)
            .padding(horizontal = unit * 6f, vertical = unit * 2f),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            color = GameTheme.Gold98,
            fontSize = font,
            lineHeight = font,
            fontFamily = GameSerif,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ResultAnalysisModStrip(report: RunReport, compact: Boolean = false) {
    val activeMods = report.mods.mapNotNull { ModId.fromWireId(it) }
    val failureLabel = when (report.failureReason) {
        "sudden_death" -> stringResource(R.string.mod_failure_sudden_death)
        "perfect" -> stringResource(R.string.mod_failure_perfect)
        else -> null
    }
    if (compact) {
        Row(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(8.dp))
                .background(Color(0x33E8D29B))
                .padding(horizontal = 8.dp, vertical = 4.dp)
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(5.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            activeMods.forEach { mod ->
                val label = if (mod.isRate && report.modsRateLabel != null) {
                    "${mod.code} ${report.modsRateLabel}"
                } else {
                    mod.code
                }
                GameValuePill(text = label, accent = mod.category.accentColor())
            }
            report.modsRateLabel?.let { label ->
                GameValuePill(
                    text = stringResource(R.string.mod_rate_value, label.removeSuffix("×")),
                    accent = GameTheme.DoujiGoldLight,
                )
            }
            if (failureLabel != null) {
                GameValuePill(text = failureLabel, accent = GameTheme.DangerRed)
            }
            if (report.unranked) {
                GameValuePill(
                    text = stringResource(R.string.play_ready_unranked_tag),
                    accent = GameTheme.LocalPinkLight,
                )
            }
        }
        return
    }
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(Color(0x33E8D29B))
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (activeMods.isNotEmpty()) {
            FlowRow(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                activeMods.forEach { mod ->
                    val label = if (mod.isRate && report.modsRateLabel != null) {
                        "${mod.code} ${report.modsRateLabel}"
                    } else {
                        mod.code
                    }
                    GameValuePill(text = label, accent = mod.category.accentColor())
                }
            }
        }
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            report.modsRateLabel?.let { label ->
                GameValuePill(
                    text = stringResource(R.string.mod_rate_value, label.removeSuffix("×")),
                    accent = GameTheme.DoujiGoldLight,
                )
            }
            if (failureLabel != null) {
                GameValuePill(text = failureLabel, accent = GameTheme.DangerRed)
            }
            if (report.unranked) {
                GameValuePill(
                    text = stringResource(R.string.play_ready_unranked_tag),
                    accent = GameTheme.LocalPinkLight,
                )
            }
        }
    }
}
