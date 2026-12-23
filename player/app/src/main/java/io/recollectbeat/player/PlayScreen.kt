package io.recollectbeat.player

import android.util.Log
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.AllInclusive
import androidx.compose.material.icons.rounded.AutoMode
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Equalizer
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.concurrent.CompletableFuture
import kotlin.math.roundToLong

private const val TAG = "RecollectBeat"
private const val DUAL_PLAYER_SIDE = 2
private const val HUD_POLL_MS = 50L
// Native decoding posts the new session before returning. Serialize these
// calls across READY changes and screen recreation so the latest request wins.
private val songLoadDispatcher = Dispatchers.IO.limitedParallelism(1)

/** What `nativeLoadSong` reports; the subject line of the play screen. */
data class SongInfo(
    val title: String,
    val artist: String,
    val difficulty: String,
    val level: Int?,
    val notes: Int,
    val durationS: Double,
    val bpm: String,
)

sealed interface LoadState {
    data object Loading : LoadState

    /** [session] tags this load in `nativeState`; snapshots of any other session are ignored. */
    data class Ready(val song: SongInfo, val session: Long) : LoadState

    data class Failed(val message: UiText) : LoadState
}

enum class Phase { READY, PLAYING, PAUSED, ENDED }

data class JudgementFlash(
    val frame: Int,
    val note: Int,
    val grade: String,
    val x: Int,
    val y: Int,
    val lineY: Int,
    val auxY: Int,
) {
    /** Stable key for deduplication across HUD polls. */
    val key: String get() = "$frame:$note"
}

/** One active hold keep (long or switch-long), re-emitted by the native side on every poll
 *  while the body is held successfully. The caption persists for the keep's whole lifetime
 *  instead of flashing once (user requirement). */
data class KeepCaption(
    val note: Int,
    val x: Int,
    val y: Int,
    val lineY: Int,
    val auxY: Int,
)

/** Latest `nativeState` snapshot; fields default when the native side omits them. */
internal data class HudState(
    /** Load this snapshot belongs to; see [LoadState.Ready.session]. */
    val session: Long,
    val phase: Phase,
    /** AutoPlay run: machine-judged; records and collection are never persisted. */
    val autoplay: Boolean,
    val unranked: Boolean,
    val frame: Int,
    val t: Double,
    val score: Int,
    val combo: Int,
    val maxCombo: Int,
    val judgementUnits: Int,
    val reflecLaunches: Int,
    val reflecLimit: Int,
    val resultRate: Int,
    val resultRank: String,
    val resultRankArt: Boolean,
    val resultSide: Int,
    val collection: ResultCollection?,
    val rival: ResultValues?,
    val resultRecordArt: Boolean,
    val resultTitleArt: Boolean,
    val resultStartNs: Long,
    val entranceFrames: Int,
    val entranceLead: Int,
    val entranceSkipped: Boolean,
    val normalClear: Boolean,
    val countsInField: Boolean,
    val scoreInField: Boolean,
    val comboInField: Boolean,
    val displayScore: Int,
    val just: Int,
    val great: Int,
    val good: Int,
    val keep: Int,
    val miss: Int,
    val objects: Int,
    val total: Int,
    val judgements: List<JudgementFlash> = emptyList(),
    val keeps: List<KeepCaption> = emptyList(),
    /** Effective judgement area scale of this load (percent); the result screen marks any
     *  run away from the arcade 100. */
    val judgeAreaPercent: Int = 100,
) {
    companion object {
        fun parse(json: String): HudState? = runCatching {
            val o = JSONObject(json)
            HudState(
                session = o.optLong("session", 0L),
                phase = runCatching { Phase.valueOf(o.getString("phase").uppercase()) }
                    .getOrDefault(Phase.READY),
                autoplay = o.optBoolean("autoplay", false),
                unranked = o.optBoolean("unranked", o.optBoolean("autoplay", false)),
                judgeAreaPercent = o.optInt("judge_area_percent", 100),
                frame = o.optInt("frame", 0),
                t = o.optDouble("t", 0.0),
                score = o.optInt("score", 0),
                combo = o.optInt("combo", 0),
                maxCombo = o.optInt("max_combo", 0),
                judgementUnits = o.optInt("judgement_units"),
                reflecLaunches = o.optInt("reflec_launches"),
                reflecLimit = o.optInt("reflec_limit"),
                resultRate = o.optInt("result_rate", 0),
                resultRank = o.optString("result_rank", "C"),
                resultSide = o.optInt("result_side"),
                collection = o.optJSONObject("collection")?.let(ResultCollection::parse),
                rival = o.optJSONObject("rival")?.let(ResultValues::parse),
                resultRankArt = o.optBoolean("result_rank_art", false),
                resultRecordArt = o.optBoolean("result_record_art", false),
                resultTitleArt = o.optBoolean("result_title_art", false),
                resultStartNs = o.optLong("result_start_ns", 0L),
                entranceFrames = o.optInt("result_entrance_frames"),
                entranceLead = o.optInt("result_entrance_lead"),
                entranceSkipped = o.optBoolean("result_entrance_skipped"),
                normalClear = o.optBoolean("normal_clear", false),
                countsInField = o.optBoolean("counts_in_field", false),
                scoreInField = o.optBoolean("score_in_field", false),
                comboInField = o.optBoolean("combo_in_field", false),
                displayScore = o.optInt("display_score", o.optInt("score", 0)),
                just = o.optInt("just", 0),
                great = o.optInt("great", 0),
                good = o.optInt("good", 0),
                keep = o.optInt("keep", 0),
                miss = o.optInt("miss", 0),
                objects = o.optInt("objects", 0),
                total = o.optInt("total", 0),
                judgements = runCatching {
                    val array = o.optJSONArray("judgements")
                    if (array == null) emptyList() else (0 until array.length()).map { index ->
                        val entry = array.getJSONObject(index)
                        JudgementFlash(
                            frame = entry.getInt("frame"),
                            note = entry.getInt("note"),
                            grade = entry.getString("grade"),
                            x = entry.getInt("x"),
                            y = entry.optInt("y", 1098),
                            lineY = entry.optInt("line_y", entry.optInt("y", 1098)),
                            auxY = entry.optInt("aux_y", entry.optInt("y", 1098)),
                        )
                    }
                }.getOrDefault(emptyList()),
                keeps = runCatching {
                    val array = o.optJSONArray("keeps")
                    if (array == null) emptyList() else (0 until array.length()).map { index ->
                        val entry = array.getJSONObject(index)
                        KeepCaption(
                            note = entry.getInt("note"),
                            x = entry.getInt("x"),
                            y = entry.optInt("y", 1098),
                            lineY = entry.optInt("line_y", entry.optInt("y", 1098)),
                            auxY = entry.optInt("aux_y", entry.optInt("y", 1098)),
                        )
                    }
                }.getOrDefault(emptyList()),
            )
        }.getOrNull()
    }
}

internal data class ReportCounter(val just: Int, val great: Int, val good: Int, val keep: Int, val miss: Int) {
    val total get() = just + great + good + keep + miss
    companion object {
        fun parse(json: JSONObject) = ReportCounter(json.optInt("just"), json.optInt("great"), json.optInt("good"), json.optInt("keep"), json.optInt("miss"))
    }
}

internal data class ReportSection(val startMs: Int, val endMs: Int, val lostWeight: Int, val accuracy: Double)
internal data class ReportLoss(val arrivalMs: Int, val grade: String)
internal data class RunReport(
    val score: Int, val achievement: Int, val rank: String, val side: Int, val clear: Boolean,
    val chartHash: String, val difficulty: String, val autoplay: Boolean, val unranked: Boolean,
    val chartAxes: Map<String, Double>, val chartTags: List<String>,
    val counters: ReportCounter, val buckets: List<Int>, val byKind: List<ReportCounter>,
    val bySide: List<ReportCounter>, val byPosition: List<ReportCounter>,
    val sections: List<ReportSection>, val lossBySection: List<Int>, val losses: List<ReportLoss>,
    val conversions: List<Int?>, val lengthMs: Int, val gapRank: String?, val gapBasisPoints: Int?, val gapWeight: Int?,
    val timingSamples: Int, val timingMeanMs: Double, val timingMedianMs: Double,
    val timingEarly: Int, val timingOnTime: Int, val timingLate: Int,
    val payload: String,
) {
    companion object {
        fun parse(json: String): RunReport? = runCatching {
            val root = JSONObject(json)
            check(!root.has("error"))
            fun counterArray(name: String) = (0 until root.getJSONArray(name).length()).map {
                ReportCounter.parse(root.getJSONArray(name).getJSONObject(it))
            }
            val timing = root.optJSONObject("timing")
            val gap = root.optJSONObject("rankGap")
            val analysis = root.getJSONObject("chartAnalysis")
            val axes = analysis.getJSONObject("axes")
            val chartAxes = axes.keys().asSequence().associateWith { axes.getDouble(it) }
            val tags = analysis.getJSONArray("tags")
            RunReport(
                root.optInt("score"), root.optInt("achievementBasisPoints"), root.optString("rank"),
                root.optInt("playerSide"), root.optBoolean("clear"), root.optString("chartHash"),
                root.optString("difficulty"), root.optBoolean("autoplay"), root.optBoolean("unranked", root.optBoolean("autoplay")), chartAxes,
                (0 until tags.length()).map { tags.getString(it) }, ReportCounter.parse(root.getJSONObject("counters")),
                (0 until root.getJSONArray("timingBuckets").length()).map { root.getJSONArray("timingBuckets").getInt(it) },
                counterArray("byNoteKind"), counterArray("bySide"),
                (0 until root.getJSONArray("byPosition").length()).map { ReportCounter.parse(root.getJSONArray("byPosition").getJSONObject(it)) },
                (0 until root.getJSONArray("sections").length()).map {
                    val value = root.getJSONArray("sections").getJSONObject(it)
                    ReportSection(value.optInt("startMs"), value.optInt("endMs"), value.optInt("lostWeight"), value.optDouble("accuracy"))
                },
                (0 until root.getJSONArray("lossBySection").length()).map { root.getJSONArray("lossBySection").getInt(it) },
                (0 until root.getJSONArray("losses").length()).map {
                    val value = root.getJSONArray("losses").getJSONObject(it)
                    ReportLoss(value.optInt("arrivalMs"), value.optString("grade"))
                }, listOf("greatToJust", "goodToJust", "missToJust").map { key ->
                    gap?.takeUnless { it.isNull(key) }?.getInt(key)
                }, root.optInt("lengthMs"), gap?.optString("nextRank"), gap?.optInt("nextBasisPoints"), gap?.optInt("weightNeeded"),
                timing?.optInt("samples") ?: 0, timing?.getDouble("mean_ms") ?: 0.0, timing?.getDouble("median_ms") ?: 0.0,
                timing?.optInt("early") ?: 0, timing?.getInt("on_time") ?: 0, timing?.optInt("late") ?: 0,
                json,
            )
        }.getOrNull()
    }
}

/** Debug-overlay clock rounded once per poll so text updates avoid per-frame formatting. */
internal data class HudClock(val frame: Int, val timeMillis: Long) {
    companion object {
        fun from(frame: Int, t: Double): HudClock {
            val millis = if (t.isFinite()) (t * 1000.0).roundToLong() else 0L
            return HudClock(frame, millis)
        }
    }
}

internal fun formatHudTime(timeMillis: Long): String {
    val negative = timeMillis < 0L
    val magnitude = if (negative) -timeMillis else timeMillis
    val seconds = magnitude / 1000L
    val fraction = magnitude % 1000L
    return buildString(9) {
        if (negative) append('-')
        append(seconds)
        append('.')
        if (fraction < 100L) append('0')
        if (fraction < 10L) append('0')
        append(fraction)
    }
}

/** A screen-facing snapshot with polling-only clock and judgement slots cleared. */
internal fun HudState.screenSnapshot(): HudState =
    if (frame == 0 && t == 0.0 && judgements.isEmpty() && keeps.isEmpty()) {
        this
    } else {
        copy(frame = 0, t = 0.0, judgements = emptyList(), keeps = emptyList())
    }

/** Compares every field that drives PlayScreen's layout and result page, ignoring live slots. */
internal fun HudState.hasSameScreenState(other: HudState): Boolean =
    session == other.session &&
        phase == other.phase &&
        autoplay == other.autoplay &&
        unranked == other.unranked &&
        score == other.score &&
        combo == other.combo &&
        maxCombo == other.maxCombo &&
        judgementUnits == other.judgementUnits &&
        reflecLaunches == other.reflecLaunches &&
        reflecLimit == other.reflecLimit &&
        resultRate == other.resultRate &&
        resultRank == other.resultRank &&
        resultRankArt == other.resultRankArt &&
        resultSide == other.resultSide &&
        collection == other.collection &&
        rival == other.rival &&
        resultRecordArt == other.resultRecordArt &&
        resultTitleArt == other.resultTitleArt &&
        resultStartNs == other.resultStartNs &&
        entranceFrames == other.entranceFrames &&
        entranceLead == other.entranceLead &&
        entranceSkipped == other.entranceSkipped &&
        normalClear == other.normalClear &&
        countsInField == other.countsInField &&
        scoreInField == other.scoreInField &&
        comboInField == other.comboInField &&
        displayScore == other.displayScore &&
        just == other.just &&
        great == other.great &&
        good == other.good &&
        keep == other.keep &&
        miss == other.miss &&
        objects == other.objects &&
        total == other.total &&
        judgeAreaPercent == other.judgeAreaPercent

private fun parseLoadReply(json: String): LoadState = runCatching {
    val o = JSONObject(json)
    if (!o.optBoolean("ok", false)) {
        val error = o.optString("error")
        LoadState.Failed(
            if (error.isNotEmpty()) UiText.Raw(error) else UiText.Res(R.string.error_unknown),
        )
    } else {
        LoadState.Ready(
            SongInfo(
                title = o.optString("title", "?"),
                artist = o.optString("artist", ""),
                difficulty = o.optString("difficulty", ""),
                level = if (o.isNull("level")) null else o.optInt("level", 0),
                notes = o.optInt("notes", 0),
                bpm = listOf(o.getInt("min_bpm"), o.getInt("max_bpm")).distinct().joinToString("–"),
                durationS = o.optDouble("duration_s", 0.0),
            ),
            session = o.optLong("session", 0L),
        )
    }
}.getOrElse {
    LoadState.Failed(
        it.message?.let { message -> UiText.Raw(message) }
            ?: UiText.Res(R.string.error_parse_failed),
    )
}

/** Keys the native mixer actually decoded from `nativeInstallHitSfx`'s reply. */
private fun parseInstalledHitSfx(reply: String): Set<String> = runCatching {
    val o = JSONObject(reply)
    if (!o.optBoolean("ok", false)) return@runCatching emptySet()
    val installed = o.optJSONArray("installed") ?: return@runCatching emptySet()
    buildSet {
        for (index in 0 until installed.length()) add(installed.getString(index))
    }
}.getOrDefault(emptySet())

/**
 * Play screen: loads `songDir` at `difficulty`, PLAY overlays the field, a HUD in the bottom
 * band fed by `nativeState`, and a result card. `onExit` returns to song select.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun PlayScreen(
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    entry: SongEntry,
    difficulty: String,
    previewReleased: CompletableFuture<Unit>,
    startImmediately: Boolean = false,
    sfx: SfxPlayer?,
    onExit: () -> Unit,
    replayTrace: String? = null,
) {
    val context = LocalContext.current
    val songDir = entry.dir.absolutePath
    val replaying = replayTrace != null
    var load by remember { mutableStateOf<LoadState>(LoadState.Loading) }
    // Screen-facing snapshot; polling-only clock and judgement slots live in dedicated states so
    // their 20 Hz updates cannot invalidate the whole play screen.
    var hud by remember { mutableStateOf<HudState?>(null) }
    val hudFrame = remember { mutableIntStateOf(0) }
    val hudClock = remember { mutableStateOf(HudClock(0, 0L)) }
    val judgementFlashes = remember { mutableStateOf<List<JudgementFlash>>(emptyList()) }
    val keepCaptions = remember { mutableStateOf<List<KeepCaption>>(emptyList()) }
    val hudTiming = remember { mutableStateOf<TimingState?>(null) }
    var surfaceView by remember { mutableStateOf<RbSurfaceView?>(null) }
    var pausedByLifecycle by remember { mutableStateOf(false) }
    // Retrying from the pause menu reloads the chart and starts it straight away, skipping
    // the READY panel regardless of the "don't remind" setting.
    var retryAutoPlay by remember { mutableStateOf(false) }
    val reportKey = hud?.takeIf { it.phase == Phase.ENDED }?.resultStartNs
    var runReport by remember(reportKey) { mutableStateOf<RunReport?>(null) }
    var reportFailure by remember(reportKey) { mutableStateOf(false) }
    var requestedPlay by remember { mutableStateOf(false) }
    var installedHitSound by remember { mutableStateOf<String?>(null) }
    var hitSfxFailure by remember { mutableStateOf<UiText?>(null) }
    var hitSfxReloadId by remember { mutableIntStateOf(0) }
    // READY is shown once per entry. Changing the "skip next time" preference while the panel
    // is open must affect the next run, not launch the current one.
    val startWithoutReady = remember(songDir, difficulty) {
        startImmediately || replaying || settings.skipReadyPanel
    }

    var reloadId by remember { mutableIntStateOf(0) }
    var loadingSong by remember { mutableStateOf(false) }
    // Owned above ReadyPanel so a song reload never recreates the tab state.
    var readyTab by remember(songDir, difficulty) { mutableStateOf(ReadyTab.Basics) }
    // Read the same settings that Compose displays. A READY button can change
    // them and request another load in the same UI event.
    LaunchedEffect(songDir, difficulty, replayTrace, previewReleased, settings.playColor, settings.hiSpeed, settings.gaugeRule, settings.dualPlay, settings.justCollection, settings.opponentOpacityPercent, settings.autoplay, settings.judgeAreaPercent, settings.verticalFall, settings.infiniteJustReflec, settings.opponentLevel, settings.opponentJustReflec, reloadId) {
        loadingSong = true
        load = LoadState.Loading
        hud = null
        hudFrame.intValue = 0
        hudClock.value = HudClock(0, 0L)
        judgementFlashes.value = emptyList()
        keepCaptions.value = emptyList()
        hudTiming.value = null
        load = withContext(songLoadDispatcher) {
            StartupAssets.awaitReady()
            previewReleased.join()
            runCatching {
                if (replayTrace != null) {
                    RbPlayer.nativeLoadReplay(
                        songDir,
                        difficulty,
                        UserDataStorage.directory(context).resolve("just_collection").path,
                        replayTrace,
                    )
                } else {
                    RbPlayer.nativeLoadSong(
                        songDir,
                        difficulty,
                        if (settings.dualPlay) DUAL_PLAYER_SIDE else settings.playColor.chartSide(),
                        if (settings.dualPlay) 1.0f else settings.hiSpeed,
                        UserDataStorage.directory(context).resolve("just_collection").path,
                        settings.justCollection,
                        settings.gaugeRule.nativeName,
                        settings.opponentOpacityPercent,
                        settings.autoplay,
                        settings.judgeAreaPercent,
                        settings.audioOffsetMs,
                        settings.verticalFall,
                        settings.infiniteJustReflec,
                        settings.opponentLevel,
                        settings.opponentJustReflec,
                    )
                }
            }.fold(
                onSuccess = { reply ->
                    loadingSong = false
                    Log.i(TAG, "loadSong: $reply")
                    if (reply == null) {
                        LoadState.Failed(UiText.Res(R.string.play_native_load_unavailable))
                    } else {
                        parseLoadReply(reply)
                    }
                },
                onFailure = {
                    loadingSong = false
                    Log.w(TAG, "loadSong failed", it)
                    LoadState.Failed(UiText.Raw(it.message ?: it.javaClass.simpleName))
                },
            )
        }
    }

    // Native hit-sound decoding is not free; unpack/install on IO before the chart can start.
    LaunchedEffect(settings.hitSound, hitSfxReloadId, previewReleased) {
        installedHitSound = null
        hitSfxFailure = null
        val result = withContext(songLoadDispatcher) {
            StartupAssets.awaitReady()
            previewReleased.join()
            runCatching { installHitSfx(context, settings.hitSound) }
        }
        result.onSuccess { installed ->
            Log.i(TAG, "installHitSfx: ${installed.reply}")
            val nativeInstalled = parseInstalledHitSfx(installed.reply)
            val missing = REQUIRED_HIT_SFX - (nativeInstalled intersect installed.soundPoolReady)
            if (missing.isEmpty()) {
                installedHitSound = settings.hitSound
            } else {
                val missingList = missing.sorted().joinToString()
                hitSfxFailure = UiText.Res(
                    R.string.play_hit_sfx_load_failed,
                    listOf(UiText.Raw(missingList)),
                )
                Log.w(TAG, "hit sfx load failed: $missingList")
            }
        }.onFailure {
            hitSfxFailure = UiText.Res(
                R.string.play_hit_sfx_install_failed,
                listOf(UiText.Raw(it.message ?: it.javaClass.simpleName)),
            )
            Log.w(TAG, "hit sfx install failed", it)
        }
    }

    // Volumes double as switches: zero mutes. Rust keeps this config for future sessions too.
    LaunchedEffect(
        settings.hitSfxEnabled,
        settings.hitSfxVolume,
        settings.correctSfxEnabled,
        settings.correctSfxVolume,
        settings.rivalSfxEnabled,
    ) {
        applyHitSfxConfig(settings)
    }

    // Renderer/session commands only land once the song is loaded; re-run when values change.
    val songReady = load is LoadState.Ready
    val hitSoundsReady = installedHitSound == settings.hitSound
    // "下次不再提醒" for the READY panel: once the chart is loaded, start playback immediately.
    // `retryAutoPlay` stays set until native reports PLAYING, which keeps the READY panel from
    // flashing during the polls in between.
    LaunchedEffect(
        songReady,
        hitSoundsReady,
        startWithoutReady,
        hud?.phase,
        retryAutoPlay,
    ) {
        if (
            songReady && hitSoundsReady &&
            (startWithoutReady || retryAutoPlay || requestedPlay) &&
            hud?.phase == Phase.READY
        ) {
            requestedPlay = false
            sfx?.play("countdown")
            RbPlayer.nativePlay()
        }
    }
    LaunchedEffect(songReady, settings.noteSizeSteps) {
        if (songReady) RbPlayer.nativeSetObjectScale(settings.noteScale)
    }
    LaunchedEffect(songReady, settings.judgeTextSize, settings.judgeTextPos) {
        if (songReady) RbPlayer.nativeSetCaptionLayout(settings.judgeTextSize / 100f, settings.judgeTextPos / 100f)
    }
    LaunchedEffect(songReady, settings.multiFxClassic) {
        if (songReady) RbPlayer.nativeSetMultiFxClassic(settings.multiFxClassic)
    }
    LaunchedEffect(songReady, settings.alternateLowerHits, settings.alternateUpperHits) {
        if (songReady) RbPlayer.nativeSetHitStyles(settings.alternateLowerHits, settings.alternateUpperHits)
    }
    LaunchedEffect(songReady, settings.backgroundStyle) {
        if (songReady) RbPlayer.nativeSetBackgroundStyle(settings.backgroundStyle)
    }
    LaunchedEffect(songReady, settings.frameStyle) {
        if (songReady) RbPlayer.nativeSetFrameStyle(settings.frameStyle)
    }
    LaunchedEffect(songReady, settings.laneGuide) {
        if (songReady) RbPlayer.nativeSetLaneGuide(settings.laneGuide)
    }
    LaunchedEffect(songReady, settings.judgeAreaOverlay) {
        if (songReady) RbPlayer.nativeSetJudgeAreaOverlay(settings.judgeAreaOverlay)
    }
    LaunchedEffect(songReady, settings.bigbangShake) {
        if (songReady) RbPlayer.nativeSetBigbangShake(settings.bigbangShake)
    }
    LaunchedEffect(songReady, settings.simBeam, settings.simBeamColor) {
        if (songReady) {
            RbPlayer.nativeSetBeam(
                settings.simBeam,
                (settings.simBeamColor shr 16) and 0xFF,
                (settings.simBeamColor shr 8) and 0xFF,
                settings.simBeamColor and 0xFF,
            )
        }
    }

    // Live-apply the user's audio calibration; positive delays the chart against the audio.
    LaunchedEffect(songReady, settings.audioOffsetMs) {
        if (songReady) RbPlayer.nativeSetAudioOffset(settings.audioOffsetMs)
    }

    // Poll the native snapshot while anything is on screen; it is a cached string, so 20 Hz is
    // cheap. Until the render thread adopts a load, `nativeState` still reports the previous
    // session, so only snapshots tagged with the loaded session are applied.
    LaunchedEffect(Unit) {
        var pollFailureLogged = false
        while (true) {
            val outcome = withContext(Dispatchers.Default) {
                runCatching {
                    val snapshot = RbPlayer.nativeState() ?: error("nativeState returned null")
                    HudState.parse(snapshot) to TimingState.parse(snapshot)
                }
            }
            val parsed = outcome.getOrNull()
            val next = parsed?.first
            val nextTiming = parsed?.second
            if (outcome.isFailure) {
                if (!pollFailureLogged) {
                    pollFailureLogged = true
                    Log.w(TAG, "nativeState poll failed", outcome.exceptionOrNull())
                }
            } else {
                pollFailureLogged = false
            }
            if (next != null && !loadingSong && next.session == (load as? LoadState.Ready)?.session) {
                hudFrame.intValue = next.frame
                hudClock.value = HudClock.from(next.frame, next.t)
                judgementFlashes.value = next.judgements
                keepCaptions.value = next.keeps
                hudTiming.value = nextTiming
                val current = hud
                if (current == null || !current.hasSameScreenState(next)) {
                    hud = next.screenSnapshot()
                }
            }
            delay(HUD_POLL_MS)
        }
    }

    LaunchedEffect((load as? LoadState.Ready)?.session, hud?.phase, hud?.resultStartNs) {
        val ended = hud?.takeIf { it.phase == Phase.ENDED } ?: return@LaunchedEffect
        runReport = withContext(Dispatchers.IO) {
            val payload = RbPlayer.nativeRunReport(ended.session, ended.resultStartNs)
            payload?.let(RunReport::parse)
        }
        reportFailure = runReport == null
    }

    // The playfield only takes touches while the chart runs.
    LaunchedEffect(hud?.phase) {
        surfaceView?.acceptTouch = hud?.phase == Phase.PLAYING
        if (hud?.phase == Phase.PLAYING) retryAutoPlay = false
        if (hud?.phase == Phase.ENDED) sfx?.play("result_in")
    }

    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_PAUSE -> if (hud?.phase == Phase.PLAYING) {
                    RbPlayer.nativePause()
                    pausedByLifecycle = true
                }
                // Coming back from the background does NOT resume playback: the pause menu
                // is up (the game stayed paused) and the player taps 继续 explicitly.
                Lifecycle.Event.ON_RESUME -> {
                    pausedByLifecycle = false
                    surfaceView?.requestPeakRefreshRate()
                }
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    // The pause menu is the same in debug and normal mode: the back key pauses mid-song (or
    // resumes when the menu is already up) instead of dropping the run.
    val phase = hud?.phase
    androidx.activity.compose.BackHandler(enabled = phase == Phase.PLAYING) {
        RbPlayer.nativePause()
    }
    androidx.activity.compose.BackHandler(enabled = phase == Phase.PAUSED) {
        RbPlayer.nativeResume()
    }
    androidx.activity.compose.BackHandler(enabled = phase != Phase.PLAYING && phase != Phase.PAUSED) {
        RbPlayer.nativeStop()
        onExit()
    }

    val song = (load as? LoadState.Ready)?.song
    // Layout rule, mirroring the original cabinet: the playfield owns the full width, the
    // header and the judgement counters are thin strips inside its vertical margin rather than
    // heavyweight bars squeezing it. The field is scaled width-first and centred vertically,
    // so on taller phones the dead space splits above and below, and on wider phones the
    // vertical overflow clips — the judgement line keeps the maximum size either way because
    // width is what sizes a 768-wide field.
    val safeV = symmetricVerticalSafePadding()
    Box(Modifier.fillMaxSize().background(GameTheme.NocturneDeep)) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { context -> RbSurfaceView(context) },
            update = { view -> surfaceView = view },
        )
        // Slim Nocturne canopy marquee: song title left, colored difficulty badge + pause right.
        Row(
            Modifier
                .fillMaxWidth()
                .align(Alignment.TopCenter)
                .background(
                    Brush.verticalGradient(
                        listOf(Color(0x880B0F1E), Color(0x280D1224), Color.Transparent),
                    ),
                )
                .padding(top = safeV, start = 18.dp, end = 18.dp, bottom = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                song?.title ?: entry.title,
                style = MaterialTheme.typography.titleMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                    shadow = Shadow(Color(0xCC0B0F1E), androidx.compose.ui.geometry.Offset(0f, 1.5f), 4f),
                ),
                color = GameTheme.GoldBright,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            song?.let {
                val dv = difficultyVisual(it.difficulty)
                Box(
                    Modifier
                        .clip(RoundedCornerShape(7.dp))
                        .background(dv.core.copy(alpha = 0.78f))
                        .padding(horizontal = 7.dp, vertical = 2.dp),
                ) {
                    Text(
                        "${dv.shortTag} ${it.level ?: "?"}",
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                            fontFeatureSettings = "tnum",
                        ),
                        color = GameTheme.Gold98,
                    )
                }
            }
            if (hud?.autoplay == true) {
                Box(
                    Modifier
                        .clip(RoundedCornerShape(7.dp))
                        .background(GameTheme.AmethystCore.copy(alpha = 0.8f))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                ) {
                    Text(
                        stringResource(R.string.play_autoplay_tag),
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = GameTheme.Gold98,
                    )
                }
            }
            if (replaying) {
                Box(
                    Modifier
                        .clip(RoundedCornerShape(7.dp))
                        .background(GameTheme.SapphireCore.copy(alpha = 0.8f))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                ) {
                    Text(
                        stringResource(R.string.play_replay_tag),
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = GameTheme.Gold98,
                    )
                }
            }
            if (hud?.phase == Phase.PLAYING) {
                Surface(
                    modifier = Modifier
                        .size(34.dp)
                        .clickable { RbPlayer.nativePause() },
                    shape = CircleShape,
                    color = Color(0xC20B0F1E),
                ) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Icon(
                            imageVector = Icons.Rounded.Pause,
                            contentDescription = stringResource(R.string.play_paused_title),
                            tint = GameTheme.GoldBright,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }
        if (settings.showTiming && (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED)) {
            TimingHud(
                timingState = hudTiming,
                modifier = Modifier.align(Alignment.TopStart).padding(start = 12.dp, top = safeV + 40.dp),
            )
        }
        if (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED) {
            JudgementLayer(
                frameState = hudFrame,
                flashesState = judgementFlashes,
                keepsState = keepCaptions,
                sizePercent = settings.judgeTextSize,
                posPercent = settings.judgeTextPos,
            )
        }
        if (settings.debugMode && phase != null) {
            DebugOverlay(
                phase = phase,
                clockState = hudClock,
                modifier = Modifier.align(Alignment.TopEnd).padding(top = safeV),
            )
        }
        // Centre score block in the original's position (upper-middle of the field), plus the
        // bottom judgement-counter strip, both translucent so the field reads through.
        if (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED) {
            hud?.let {
                if (!it.scoreInField || !it.comboInField) {
                    ScoreBlock(
                        displayScore = it.displayScore,
                        combo = it.combo,
                        scoreInField = it.scoreInField,
                        comboInField = it.comboInField,
                        modifier = Modifier.align(Alignment.Center).padding(bottom = 260.dp),
                    )
                }
                if (!it.countsInField) {
                    Hud(
                        just = it.just,
                        great = it.great,
                        good = it.good,
                        keep = it.keep,
                        miss = it.miss,
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .padding(horizontal = 20.dp)
                            .padding(bottom = safeV + 4.dp),
                    )
                }
            }
        }
        when (val state = load) {
            is LoadState.Failed -> FailureCard(
                message = state.message,
                onRetry = { reloadId++ },
                onBack = {
                    RbPlayer.nativeStop()
                    onExit()
                },
                modifier = Modifier.align(Alignment.Center).padding(horizontal = 24.dp, vertical = safeV),
            )
            // `hud != null` is the first snapshot of the loaded session: the surface still shows
            // the previous session's last frame until then, so nothing is drawn over it before.
            is LoadState.Ready -> {
                val sfxFailure = hitSfxFailure
                when {
                    sfxFailure != null -> FailureCard(
                        message = sfxFailure,
                        onRetry = { hitSfxReloadId++ },
                        onBack = {
                            RbPlayer.nativeStop()
                            onExit()
                        },
                        modifier = Modifier.align(Alignment.Center).padding(horizontal = 24.dp, vertical = safeV),
                    )
                    hud != null -> when (hud?.phase ?: Phase.READY) {
                        Phase.READY -> if (!startWithoutReady && !retryAutoPlay) {
                            Box(
                                Modifier
                                    .fillMaxSize()
                                    .background(Color(0xA6080B16))
                                    .clickable(
                                        interactionSource = remember { MutableInteractionSource() },
                                        indication = null,
                                        onClick = {},
                                    )
                                    .padding(top = safeV, bottom = safeV),
                                contentAlignment = Alignment.Center,
                            ) {
                                ReadyPanel(
                                    entry = entry,
                                    song = song,
                                    loadingSong = loadingSong,
                                    selectedTab = readyTab,
                                    onSelectTab = { readyTab = it },
                                    settings = settings,
                                    onSettings = onSettings,
                                    onReload = { reloadId++ },
                                    onBack = {
                                        sfx?.play("back")
                                        RbPlayer.nativeStop()
                                        onExit()
                                    },
                                    onPlay = {
                                        if (hitSoundsReady) {
                                            sfx?.play("countdown")
                                            RbPlayer.nativePlay()
                                        } else {
                                            requestedPlay = true
                                        }
                                    },
                                    sfx = sfx,
                                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 20.dp),
                                )
                            }
                        }
                        Phase.ENDED -> hud?.let {
                            ResultEntrance(it) { numberTick ->
                                ResultBoard(
                                    it,
                                    numberTick,
                                    entry,
                                    state.song,
                                    sfx,
                                    onExit,
                                    hudTiming,
                                    settings,
                                    onSettings,
                                    runReport,
                                    reportFailure,
                                    persist = !replaying,
                                )
                            }
                        }
                        Phase.PLAYING, Phase.PAUSED -> Unit
                    }
                }
            }
            LoadState.Loading -> Unit
        }
        // The render thread keeps presenting the previous session while a load decodes and
        // until it adopts the new one: cover the surface with an atmospheric song splash.
        if (load !is LoadState.Failed && hud == null) {
            ChartLoadingSplash(entry = entry, difficulty = difficulty)
        }
        if (hud?.phase == Phase.PAUSED) {
            PauseMenu(
                song = song ?: SongInfo(
                    title = entry.title,
                    artist = entry.artist,
                    difficulty = difficulty,
                    level = entry.levels[difficulty],
                    notes = 0,
                    durationS = 0.0,
                    bpm = entry.bpm?.toInt()?.toString() ?: "—",
                ),
                score = hud?.displayScore ?: 0,
                combo = hud?.combo ?: 0,
                onResume = { RbPlayer.nativeResume() },
                onRetry = {
                    retryAutoPlay = true
                    reloadId++
                },
                onExit = {
                    sfx?.play("back")
                    RbPlayer.nativeStop()
                    onExit()
                },
            )
        }
    }
}

/** Atmospheric song splash displayed while native decoding & session adoption run. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ChartLoadingSplash(entry: SongEntry, difficulty: String) {
    val bgArt = uiBitmap("bg_select")
    val cover = remember(entry.coverFile) { entry.coverFile?.let(::decodeCover) }
    val dv = difficultyVisual(difficulty)
    val safeV = symmetricVerticalSafePadding()
    Box(
        Modifier
            .fillMaxSize()
            .background(GameTheme.NocturneDeep)
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = {},
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (bgArt != null) {
            Image(
                bitmap = bgArt,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Crop,
                alpha = 0.28f,
            )
        }
        Box(
            Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        listOf(Color(0xD90B0F1E), Color(0xF00B0F1E)),
                    ),
                ),
        )
        Column(
            modifier = Modifier.padding(horizontal = 32.dp, vertical = safeV),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                Modifier
                    .size(116.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(GameTheme.NocturneMid)
                    .border(2.dp, dv.light.copy(alpha = 0.85f), RoundedCornerShape(14.dp)),
                contentAlignment = Alignment.Center,
            ) {
                if (cover != null) {
                    Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                } else {
                    uiBitmap("mj_none")?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
                }
            }
            Text(
                entry.title,
                style = MaterialTheme.typography.titleLarge.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                ),
                color = GameTheme.GoldBright,
                maxLines = 2,
                textAlign = TextAlign.Center,
            )
            if (entry.artist.isNotBlank()) {
                Text(
                    entry.artist,
                    style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted,
                    maxLines = 1,
                )
            }
            Box(
                Modifier
                    .clip(RoundedCornerShape(8.dp))
                    .background(dv.core.copy(alpha = 0.8f))
                    .border(0.8.dp, dv.light, RoundedCornerShape(8.dp))
                    .padding(horizontal = 10.dp, vertical = 3.dp),
            ) {
                Text(
                    "${DIFF_NAMES[difficulty] ?: difficulty.uppercase()} Lv.${entry.levels[difficulty] ?: "?"}",
                    style = MaterialTheme.typography.labelMedium.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                    ),
                    color = GameTheme.Gold98,
                )
            }
            Spacer(Modifier.height(6.dp))
            LoadingIndicator(color = GameTheme.GoldBright)
            Text(
                stringResource(R.string.play_loading_chart),
                style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
        }
    }
}

/** Latest timing deviation and run average, isolated so 20 Hz updates only recompose this leaf. */
@Composable
private fun TimingHud(timingState: State<TimingState?>, modifier: Modifier = Modifier) {
    val timing = timingState.value
    if (timing != null && timing.samples > 0) {
        val lastAccent = when {
            timing.lastMs == null -> GameTheme.InkLight
            timing.lastMs > 4.0 -> GameTheme.LocalPinkLight
            timing.lastMs < -4.0 -> GameTheme.OpponentBlueLight
            else -> GameTheme.GoldBright
        }
        val shape = RoundedCornerShape(10.dp)
        Row(
            modifier
                .clip(shape)
                .background(Color(0xC20B0F1E), shape)
                .padding(horizontal = 9.dp, vertical = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Box(Modifier.size(5.dp).background(lastAccent, CircleShape))
            Text(
                stringResource(
                    R.string.play_timing_hud,
                    formatSignedMs(timing.lastMs),
                    formatSignedMs(timing.meanMs),
                    timing.samples,
                ),
                color = GameTheme.InkLight,
                fontFamily = GameSerif,
                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                maxLines = 1,
            )
        }
    }
}

/** Sculpted Nocturne-glass Pause console with live score/combo readout and jewel actions. */
@Composable
private fun PauseMenu(
    song: SongInfo,
    score: Int,
    combo: Int,
    onResume: () -> Unit,
    onRetry: () -> Unit,
    onExit: () -> Unit,
) {
    val dv = difficultyVisual(song.difficulty)
    val safeV = symmetricVerticalSafePadding()
    Box(
        Modifier
            .fillMaxSize()
            .background(Color(0xB8060812))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = {},
            )
            .padding(top = safeV, bottom = safeV),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .fillMaxWidth(0.84f)
                .widthIn(max = 360.dp)
                .goldFrame(corner = 20.dp),
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .fadingVerticalScroll()
                    .padding(horizontal = 24.dp, vertical = 22.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    stringResource(R.string.play_paused_title),
                    style = MaterialTheme.typography.headlineSmall.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                    ),
                    color = GameTheme.GoldBright,
                )
                Text(
                    song.title,
                    style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                    color = GameTheme.InkLight,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        Modifier
                            .clip(RoundedCornerShape(6.dp))
                            .background(dv.core.copy(alpha = 0.78f))
                            .padding(horizontal = 7.dp, vertical = 2.dp),
                    ) {
                        Text(
                            "${dv.shortTag} ${song.level ?: "?"}",
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                            ),
                            color = GameTheme.Gold98,
                        )
                    }
                    GameValuePill(text = "${stringResource(R.string.play_hud_score)} $score", accent = GameTheme.LocalPinkLight)
                    GameValuePill(text = "${stringResource(R.string.play_hud_combo)} $combo", accent = GameTheme.GoldBright)
                }
                OrnamentDivider(Modifier.padding(vertical = 2.dp))
                GameGlassButton(
                    label = stringResource(R.string.common_resume),
                    tone = GlassTone.Amethyst,
                    icon = Icons.Rounded.PlayArrow,
                    onClick = onResume,
                    modifier = Modifier.fillMaxWidth(),
                )
                GameGlassButton(
                    label = stringResource(R.string.common_retry),
                    tone = GlassTone.GoldOutline,
                    icon = Icons.Rounded.Refresh,
                    onClick = onRetry,
                    modifier = Modifier.fillMaxWidth(),
                )
                GameGlassButton(
                    label = stringResource(R.string.common_back),
                    tone = GlassTone.Sapphire,
                    onClick = onExit,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun FailureCard(
    message: UiText,
    onRetry: () -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    Box(
        modifier
            .fillMaxWidth()
            .widthIn(max = 380.dp)
            .goldFrame(corner = 20.dp),
    ) {
        Column(
            Modifier.fillMaxWidth().fadingVerticalScroll().padding(22.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Icon(
                imageVector = Icons.Rounded.ErrorOutline,
                contentDescription = null,
                tint = GameTheme.DangerRed,
                modifier = Modifier.size(34.dp),
            )
            Text(
                stringResource(R.string.play_load_failed),
                style = MaterialTheme.typography.titleMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                ),
                color = GameTheme.GoldBright,
            )
            Text(
                message.resolve(context),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
                textAlign = TextAlign.Center,
            )
            OrnamentDivider()
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                GameGlassButton(
                    label = stringResource(R.string.common_back),
                    tone = GlassTone.Sapphire,
                    onClick = onBack,
                    modifier = Modifier.weight(1f),
                )
                GameGlassButton(
                    label = stringResource(R.string.common_retry),
                    tone = GlassTone.Amethyst,
                    icon = Icons.Rounded.Refresh,
                    onClick = onRetry,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
private fun Hud(
    just: Int,
    great: Int,
    good: Int,
    keep: Int,
    miss: Int,
    modifier: Modifier = Modifier,
) {
    // Both gauges are drawn by the shared renderer at simulation cadence.
    val mono = GameSerif
    val pillShape = RoundedCornerShape(14.dp)
    Row(
        modifier
            .fillMaxWidth()
            .clip(pillShape)
            .background(Color(0x9E0B0F1E), pillShape)
            .padding(horizontal = 14.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("JUST $just", fontFamily = mono, color = GameTheme.GoldBright, style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum"))
        Text("GREAT $great", fontFamily = mono, color = GameTheme.InkLight, style = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum"))
        Text("GOOD $good", fontFamily = mono, color = GameTheme.InkMuted, style = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum"))
        Text("KEEP $keep", fontFamily = mono, color = Color(0xFFB8E36B), style = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum"))
        Text("MISS $miss", fontFamily = mono, color = GameTheme.DangerRed, style = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum"))
    }
}

/** Text rows for skins without the corresponding score or combo artwork. */
@Composable
private fun ScoreBlock(
    displayScore: Int,
    combo: Int,
    scoreInField: Boolean,
    comboInField: Boolean,
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        if (!scoreInField) {
            Text(
                displayScore.toString(),
                style = MaterialTheme.typography.displayMedium,
                fontFamily = GameSerif,
                color = GameTheme.LocalPinkLight,
            )
            Text(
                stringResource(R.string.play_hud_score),
                style = MaterialTheme.typography.labelSmall,
                fontFamily = GameSerif,
                color = GameTheme.GoldBright.copy(alpha = 0.72f),
            )
        }
        if (!comboInField) {
            Text(
                combo.toString(),
                style = MaterialTheme.typography.headlineMedium,
                fontFamily = GameSerif,
                color = GameTheme.InkLight,
            )
            Text(
                stringResource(R.string.play_hud_combo),
                style = MaterialTheme.typography.labelSmall,
                fontFamily = GameSerif,
                color = GameTheme.InkMuted,
            )
        }
    }
}

/**
 * Sculpted arcade Pre-Stage READY console (docs/ui-design.md section D):
 * hero cover & best score header, HI-SPEED stepper + progress bar, Liquid Glass color orbs,
 * visual gauge cards, compact mod chips, and sapphire Back + amethyst Start actions.
 */
internal enum class ReadyTab { Basics, Mods, RivalTiming }

@Composable
internal fun ReadyPanel(
    entry: SongEntry,
    song: SongInfo?,
    loadingSong: Boolean,
    selectedTab: ReadyTab,
    onSelectTab: (ReadyTab) -> Unit,
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    onReload: () -> Unit,
    onBack: () -> Unit,
    onPlay: () -> Unit,
    sfx: SfxPlayer?,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val diff = song?.difficulty ?: entry.preferredDiff() ?: "h"
    val dv = difficultyVisual(diff)
    val cover = remember(entry.coverFile) { entry.coverFile?.let(::decodeCover) }
    val bestScore = remember(entry.id, diff) { Records.bestScore(context, entry.id, diff) }
    val bestRate = remember(entry.id, diff) { Records.bestRate(context, entry.id, diff) }
    val bestRank = bestRate?.let { RANK_LABELS.getOrNull(RbPlayer.nativeRankIndex(it)) }
    val closeBtnArt = uiBitmap("select_close_bt")
    val decideBtnArt = uiBitmap("main_decide_bt_base")

    Box(
        modifier
            .fillMaxWidth()
            .widthIn(max = 430.dp)
            .goldFrame(corner = 20.dp),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .fadingVerticalScroll()
                .padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            // Hero Song Header
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(
                    Modifier
                        .size(74.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(GameTheme.NocturneDeep)
                        .border(2.dp, dv.light.copy(alpha = 0.85f), RoundedCornerShape(12.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    if (cover != null) {
                        Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    } else {
                        uiBitmap("mj_none")?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
                    }
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        song?.title ?: entry.title,
                        style = MaterialTheme.typography.titleMedium.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = GameTheme.GoldBright,
                        maxLines = 1,
                        modifier = Modifier.fadingMarquee(),
                    )
                    Text(
                        song?.artist ?: entry.artist,
                        style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                        color = GameTheme.InkMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            Modifier
                                .clip(RoundedCornerShape(6.dp))
                                .background(Brush.verticalGradient(listOf(dv.light.copy(alpha = 0.9f), dv.core, dv.deep)))
                                .padding(horizontal = 7.dp, vertical = 2.dp),
                        ) {
                            Text(
                                "${dv.shortTag} Lv.${song?.level ?: "?"}",
                                style = MaterialTheme.typography.labelSmall.copy(
                                    fontFamily = GameSerif,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 10.sp,
                                ),
                                color = GameTheme.Gold98,
                            )
                        }
                        song?.bpm?.takeIf { it.isNotBlank() }?.let { bpm ->
                            GameValuePill(text = "BPM $bpm", accent = GameTheme.InkMuted)
                        }
                    }
                    if (bestScore != null) {
                        val bestText = buildString {
                            append(stringResource(R.string.play_ready_best_score, bestScore))
                            if (bestRank != null) append(" · $bestRank")
                        }
                        Text(
                            bestText,
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.SemiBold,
                                fontFeatureSettings = "tnum",
                            ),
                            color = GameTheme.GoldBright,
                            maxLines = 1,
                        )
                    }
                }
            }

            OrnamentDivider()

            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Color(0x66131A2B)), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                ReadyTab.entries.forEach { tab ->
                    val selected = selectedTab == tab
                    val label = when (tab) {
                        ReadyTab.Basics -> R.string.play_ready_tab_overview
                        ReadyTab.Mods -> R.string.play_ready_tab_mods
                        ReadyTab.RivalTiming -> R.string.play_ready_tab_rival_timing
                    }
                    Box(
                        Modifier.weight(1f)
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (selected) Brush.horizontalGradient(listOf(GameTheme.LocalPink, GameTheme.LocalPinkLight)) else Brush.verticalGradient(listOf(Color.Transparent, Color.Transparent)))
                            .clickable(role = Role.Tab) {
                                onSelectTab(tab)
                                sfx?.play("cycle")
                            }
                            .padding(vertical = 11.dp, horizontal = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            stringResource(label),
                            style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                            color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                            maxLines = 1,
                        )
                    }
                }
            }

            if (selectedTab == ReadyTab.Basics && !loadingSong) {
            if (!settings.dualPlay) {
                // HI-SPEED Console
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            stringResource(R.string.play_ready_hi_speed),
                            style = MaterialTheme.typography.labelLarge.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                            ),
                            color = GameTheme.GoldBright,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            stringResource(R.string.play_ready_hi_speed_hint),
                            style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                            color = GameTheme.InkMuted,
                        )
                    }
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        HiSpeedButton(
                            label = "−",
                            onStep = { coarse ->
                                val step = if (coarse) PlayerSettings.HI_SPEED_STEP else PlayerSettings.HI_SPEED_FINE
                                onSettings(settings.copy(hiSpeed = stepHiSpeed(settings.hiSpeed, -step)))
                                onReload()
                            },
                        )
                        Column(
                            modifier = Modifier.weight(1f),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                stringResource(
                                    R.string.play_ready_hi_speed_value,
                                    String.format(java.util.Locale.ROOT, "%.1f", settings.hiSpeed),
                                ),
                                style = MaterialTheme.typography.titleLarge.copy(
                                    fontFamily = GameSerif,
                                    fontWeight = FontWeight.Bold,
                                    fontFeatureSettings = "tnum",
                                ),
                                color = GameTheme.Gold98,
                            )
                            val speedFrac = hiSpeedFraction(settings.hiSpeed, settings.dualPlay)
                            Box(
                                Modifier
                                    .fillMaxWidth()
                                    .height(5.dp)
                                    .clip(RoundedCornerShape(3.dp))
                                    .background(GameTheme.GlassTrack),
                            ) {
                                Box(
                                    Modifier
                                        .fillMaxWidth(speedFrac.coerceAtLeast(0.04f))
                                        .height(5.dp)
                                        .background(
                                            Brush.horizontalGradient(listOf(GameTheme.AmethystLight, GameTheme.GoldBright)),
                                        ),
                                )
                            }
                        }
                        HiSpeedButton(
                            label = "＋",
                            onStep = { coarse ->
                                val step = if (coarse) PlayerSettings.HI_SPEED_STEP else PlayerSettings.HI_SPEED_FINE
                                onSettings(settings.copy(hiSpeed = stepHiSpeed(settings.hiSpeed, step)))
                                onReload()
                            },
                        )
                    }
                }

                // Liquid Glass Color Select Orbs
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        stringResource(R.string.play_ready_player_side),
                        style = MaterialTheme.typography.labelLarge.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = GameTheme.GoldBright,
                        modifier = Modifier.weight(1f),
                    )
                    ColorOrb(
                        label = stringResource(PlayColor.Red.labelRes),
                        light = GameTheme.LocalPinkLight,
                        core = GameTheme.LocalPink,
                        deep = Color(0xFF6B0C3A),
                        selected = settings.playColor == PlayColor.Red,
                    ) {
                        onSettings(settings.copy(playColor = PlayColor.Red)); onReload()
                    }
                    ColorOrb(
                        label = stringResource(PlayColor.Random.labelRes),
                        light = Color(0xFFDAD5E6),
                        core = Color(0xFF8B849E),
                        deep = Color(0xFF3E3A4D),
                        selected = settings.playColor == PlayColor.Random,
                    ) {
                        onSettings(settings.copy(playColor = PlayColor.Random)); onReload()
                    }
                    ColorOrb(
                        label = stringResource(PlayColor.Blue.labelRes),
                        light = GameTheme.OpponentBlueLight,
                        core = GameTheme.OpponentBlue,
                        deep = Color(0xFF07326A),
                        selected = settings.playColor == PlayColor.Blue,
                    ) {
                        onSettings(settings.copy(playColor = PlayColor.Blue)); onReload()
                    }
                }
            }

            // Visual Gauge Rule Cards
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GaugeRule.entries.forEach { rule ->
                    val selected = settings.gaugeRule == rule
                    val isHard = rule == GaugeRule.Hard
                    val accent = if (isHard) GameTheme.DangerRed else GameTheme.OpponentBlueLight
                    val shape = RoundedCornerShape(10.dp)
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .clip(shape)
                            .background(if (selected) accent.copy(alpha = 0.24f) else Color(0x88090D1A), shape)
                            .clickable(role = Role.RadioButton) {
                                onSettings(settings.copy(gaugeRule = rule)); onReload()
                            }
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(
                            stringResource(rule.labelRes),
                            style = MaterialTheme.typography.labelLarge.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                            ),
                            color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                        )
                        Box(
                            Modifier
                                .fillMaxWidth()
                                .height(5.dp)
                                .clip(RoundedCornerShape(3.dp))
                                .background(Color(0x660B0F1E)),
                        ) {
                            Box(
                                Modifier
                                    .fillMaxWidth(if (isHard) 0.42f else 0.72f)
                                    .height(5.dp)
                                    .background(
                                        Brush.horizontalGradient(
                                            if (isHard) listOf(Color(0xFFFF8E8E), GameTheme.DangerRed)
                                            else listOf(GameTheme.OpponentBlueLight, GameTheme.GoldBright),
                                        ),
                                    ),
                            )
                        }
                    }
                }
            }
            Text(
                stringResource(R.string.play_ready_gauge_hard_hint),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
                modifier = Modifier.align(Alignment.End),
            )

            } else if (selectedTab == ReadyTab.RivalTiming) {
                ReadyRivalTimingTab(settings = settings, onSettings = onSettings, onReload = onReload, sfx = sfx)
            } else if (selectedTab == ReadyTab.Mods) {
                ReadyModsTab(settings = settings, onSettings = onSettings, onReload = onReload, sfx = sfx)
            }

            // Bottom Action Row: Back (Sapphire) + Start (Amethyst DECIDE skin)
            Row(
                Modifier.fillMaxWidth().padding(top = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (closeBtnArt != null) {
                    Box(
                        Modifier
                            .width(110.dp)
                            .height(50.dp)
                            .clickable(onClick = onBack),
                        contentAlignment = Alignment.Center,
                    ) {
                        Image(closeBtnArt, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
                        Text(
                            stringResource(R.string.common_back),
                            style = MaterialTheme.typography.labelLarge.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                            ),
                            color = GameTheme.Gold98,
                        )
                    }
                } else {
                    GameGlassButton(
                        label = stringResource(R.string.common_back),
                        tone = GlassTone.Sapphire,
                        onClick = onBack,
                        height = 48.dp,
                        modifier = Modifier.width(108.dp),
                    )
                }
                GameSkinButton(
                    label = stringResource(R.string.play_ready_start),
                    onClick = onPlay,
                    base = decideBtnArt,
                    modifier = Modifier.weight(1f).height(56.dp),
                )
            }

            // Skip READY toggle pill
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Switch) {
                        onSettings(settings.copy(skipReadyPanel = !settings.skipReadyPanel))
                    }
                    .padding(top = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            ) {
                GameToggleSwitch(
                    checked = settings.skipReadyPanel,
                    onCheckedChange = { onSettings(settings.copy(skipReadyPanel = it)) },
                )
                Text(
                    stringResource(R.string.play_ready_start_directly),
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted,
                )
            }
        }
    }
}

@Composable
private fun ReadyModSettingRow(
    icon: ImageVector,
    accent: Color,
    title: String,
    hint: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(Color(0x4413172A))
            .clickable(role = Role.Switch) { onCheckedChange(!checked) }
            .padding(horizontal = 9.dp, vertical = 7.dp),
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
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.SemiBold),
                color = GameTheme.InkLight,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                hint,
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, lineHeight = 14.sp),
                color = GameTheme.InkMuted,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        GameToggleSwitch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun ReadyModCard(
    title: String,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            title,
            style = MaterialTheme.typography.titleMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
            ),
            color = GameTheme.GoldBright,
        )
        SubtleDivider()
        Column(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(Color(0xA6141C34))
                .padding(8.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            content()
        }
    }
}

private data class ReadyModSpec(
    val icon: ImageVector,
    val title: String,
    val hint: String,
    val badge: String? = null,
    val checked: Boolean,
    val onToggle: () -> Unit,
)

@Composable
private fun ReadyModsTab(
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    onReload: () -> Unit,
    sfx: SfxPlayer?,
) {
    var detail by remember { mutableStateOf<ReadyModSpec?>(null) }

    val playMods = listOf(
        ReadyModSpec(
            icon = Icons.Rounded.KeyboardArrowDown,
            title = stringResource(R.string.settings_vertical_fall),
            hint = stringResource(R.string.settings_vertical_fall_hint),
            checked = settings.verticalFall,
            onToggle = {
                onSettings(settings.copy(verticalFall = !settings.verticalFall))
                onReload()
                sfx?.play("cycle")
            },
        ),
        ReadyModSpec(
            icon = Icons.Rounded.AutoMode,
            title = stringResource(R.string.settings_autoplay),
            hint = stringResource(R.string.settings_autoplay_hint),
            badge = stringResource(R.string.play_ready_unranked_tag),
            checked = settings.autoplay,
            onToggle = {
                onSettings(settings.copy(autoplay = !settings.autoplay))
                onReload()
                sfx?.play("cycle")
            },
        ),
    )
    val rivalMods = listOf(
        ReadyModSpec(
            icon = Icons.Rounded.AutoAwesome,
            title = stringResource(R.string.play_ready_opponent_jr),
            hint = stringResource(R.string.play_ready_opponent_jr_hint),
            checked = settings.opponentJustReflec,
            onToggle = {
                onSettings(settings.copy(opponentJustReflec = !settings.opponentJustReflec))
                onReload()
                sfx?.play("cycle")
            },
        ),
        ReadyModSpec(
            icon = Icons.AutoMirrored.Rounded.VolumeUp,
            title = stringResource(R.string.play_ready_rival_sfx),
            hint = stringResource(R.string.play_ready_rival_sfx_hint),
            checked = settings.rivalSfxEnabled,
            onToggle = {
                onSettings(settings.copy(rivalSfxEnabled = !settings.rivalSfxEnabled))
                sfx?.play("cycle")
            },
        ),
        ReadyModSpec(
            icon = Icons.Rounded.Refresh,
            title = stringResource(R.string.play_ready_infinite_jr),
            hint = stringResource(R.string.play_ready_infinite_jr_hint),
            badge = stringResource(R.string.play_ready_practice_tag),
            checked = settings.infiniteJustReflec,
            onToggle = {
                onSettings(settings.copy(infiniteJustReflec = !settings.infiniteJustReflec))
                onReload()
                sfx?.play("cycle")
            },
        ),
    )

    ReadyModGroup(
        title = stringResource(R.string.play_ready_mods_group_play),
        mods = playMods,
        onShowDetail = { detail = it },
    )
    ReadyModGroup(
        title = stringResource(R.string.play_ready_mods_group_rival),
        mods = rivalMods,
        onShowDetail = { detail = it },
    )

    detail?.let { spec ->
        GameModalDialog(
            onDismissRequest = { detail = null },
            title = spec.title,
            subtitle = stringResource(
                if (spec.checked) R.string.play_ready_mod_enabled else R.string.play_ready_mod_disabled,
            ),
            actions = {
                GameGlassButton(
                    label = stringResource(R.string.common_close),
                    tone = GlassTone.Sapphire,
                    height = 38.dp,
                    onClick = { detail = null },
                )
            },
        ) {
            Text(
                spec.hint,
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif, lineHeight = 20.sp),
                color = GameTheme.InkLight,
            )
            if (spec.badge != null) {
                GameValuePill(text = spec.badge, accent = GameTheme.LocalPinkLight)
            }
            Text(
                stringResource(R.string.play_ready_mod_detail_hint),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, lineHeight = 16.sp),
                color = GameTheme.InkMuted,
            )
        }
    }
}

@Composable
private fun ReadyModGroup(
    title: String,
    mods: List<ReadyModSpec>,
    onShowDetail: (ReadyModSpec) -> Unit,
) {
    ReadyModCard(title = title) {
        mods.chunked(3).forEach { rowMods ->
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                rowMods.forEach { spec ->
                    ReadyModTile(
                        spec = spec,
                        modifier = Modifier.weight(1f),
                        onLongClick = { onShowDetail(spec) },
                    )
                }
                repeat(3 - rowMods.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun ReadyModTile(
    spec: ReadyModSpec,
    modifier: Modifier = Modifier,
    onLongClick: () -> Unit,
) {
    val shape = RoundedCornerShape(18.dp)
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .combinedClickable(onClick = spec.onToggle, onLongClick = onLongClick)
            .padding(vertical = 4.dp, horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            Modifier
                .size(70.dp)
                .shadow(
                    elevation = if (spec.checked) 8.dp else 2.dp,
                    shape = shape,
                    ambientColor = GameTheme.LocalPink.copy(alpha = 0.45f),
                    spotColor = GameTheme.AmethystCore,
                )
                .clip(shape)
                .background(
                    brush = if (spec.checked) {
                        Brush.verticalGradient(
                            listOf(
                                GameTheme.LocalPink.copy(alpha = 0.48f),
                                GameTheme.AmethystCore.copy(alpha = 0.72f),
                                GameTheme.AmethystDeep.copy(alpha = 0.92f),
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
                    width = if (spec.checked) 1.4.dp else 0.75.dp,
                    brush = if (spec.checked) {
                        Brush.verticalGradient(
                            listOf(
                                GameTheme.GoldBright.copy(alpha = 0.95f),
                                GameTheme.LocalPinkLight.copy(alpha = 0.6f),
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
            Box(
                Modifier
                    .size(44.dp)
                    .clip(CircleShape)
                    .background(if (spec.checked) GameTheme.Gold98.copy(alpha = 0.16f) else Color(0x66101426)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = spec.icon,
                    contentDescription = null,
                    tint = if (spec.checked) GameTheme.Gold98 else GameTheme.InkMuted,
                    modifier = Modifier.size(24.dp),
                )
            }
        }
        Text(
            spec.title,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = GameSerif,
                fontWeight = if (spec.checked) FontWeight.Bold else FontWeight.Normal,
                lineHeight = 14.sp,
            ),
            color = if (spec.checked) GameTheme.GoldBright else GameTheme.InkMuted,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        if (spec.badge != null) {
            Text(
                spec.badge,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                    fontSize = 9.sp,
                ),
                color = if (spec.checked) GameTheme.LocalPinkLight else GameTheme.InkMuted,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun ReadyRivalTimingTab(
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    onReload: () -> Unit,
    sfx: SfxPlayer?,
) {
    ReadyModCard(title = stringResource(R.string.play_ready_rival_group)) {
        ReadyOpponentLevelRow(settings = settings, sfx = sfx, onSettings = onSettings, onReload = onReload)
    }
    ReadyModCard(title = stringResource(R.string.play_ready_mode_group)) {
        ReadyModSettingRow(
            icon = Icons.Rounded.SportsEsports,
            accent = GameTheme.LocalPinkLight,
            title = stringResource(R.string.settings_dual_play),
            hint = stringResource(R.string.settings_dual_play_hint),
            checked = settings.dualPlay,
            onCheckedChange = { onSettings(settings.copy(dualPlay = it)); sfx?.play("cycle") },
        )
        SubtleDivider()
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(
                stringResource(R.string.settings_opponent_opacity),
                style = MaterialTheme.typography.bodyMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = GameTheme.InkLight,
            )
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PlayerSettings.OPPONENT_OPACITIES.forEach { percent ->
                    val selected = settings.opponentOpacityPercent == percent
                    val shape = RoundedCornerShape(10.dp)
                    Box(
                        Modifier.weight(1f).clip(shape)
                            .background(
                                if (selected) GameTheme.OpponentBlue.copy(alpha = 0.28f) else Color(0x66090D1A),
                                shape,
                            )
                            .clickable(role = Role.RadioButton) {
                                sfx?.play("cycle")
                                onSettings(settings.copy(opponentOpacityPercent = percent))
                            }
                            .padding(vertical = 10.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            "$percent%",
                            style = MaterialTheme.typography.labelLarge.copy(fontFamily = GameSerif),
                            color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                        )
                    }
                }
            }
        }
        SubtleDivider()
        ReadyModSettingRow(
            icon = Icons.Rounded.Equalizer,
            accent = GameTheme.OpponentBlueLight,
            title = stringResource(R.string.settings_show_timing),
            hint = stringResource(R.string.settings_show_timing_hint),
            checked = settings.showTiming,
            onCheckedChange = { onSettings(settings.copy(showTiming = it)); sfx?.play("cycle") },
        )
    }
}

@Composable
private fun ReadyOpponentLevelRow(
    settings: PlayerSettings,
    sfx: SfxPlayer?,
    onSettings: (PlayerSettings) -> Unit,
    onReload: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(Color(0x4413172A))
            .padding(horizontal = 9.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier
                .size(32.dp)
                .clip(RoundedCornerShape(9.dp))
                .background(Brush.linearGradient(listOf(Color(0xFF8E7BE8), Color(0xFF5D4CAC)))),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Rounded.Person, contentDescription = null, tint = GameTheme.Gold98, modifier = Modifier.size(18.dp))
        }
        Text(
            stringResource(R.string.play_ready_opponent_level),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.SemiBold),
            color = GameTheme.InkLight,
            modifier = Modifier.weight(1f),
        )
        GameGlassButton(
            label = "−",
            tone = GlassTone.GoldOutline,
            enabled = settings.opponentLevel > 1,
            height = 34.dp,
            onClick = { onSettings(settings.copy(opponentLevel = settings.opponentLevel - 1)); onReload(); sfx?.play("cycle") },
            modifier = Modifier.width(38.dp),
        )
        Text(
            "LV ${settings.opponentLevel}",
            modifier = Modifier.width(60.dp),
            color = GameTheme.Gold98,
            textAlign = TextAlign.Center,
            fontFamily = GameSerif,
            fontWeight = FontWeight.Bold,
        )
        GameGlassButton(
            label = "+",
            tone = GlassTone.GoldOutline,
            enabled = settings.opponentLevel < 10,
            height = 34.dp,
            onClick = { onSettings(settings.copy(opponentLevel = settings.opponentLevel + 1)); onReload(); sfx?.play("cycle") },
            modifier = Modifier.width(38.dp),
        )
    }
}

/** HI-SPEED stepper button: tap steps ±0.1 (the arcade's granularity), long-press ±0.5. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun HiSpeedButton(label: String, onStep: (coarse: Boolean) -> Unit) {
    Box(
        modifier = Modifier
            .size(width = 48.dp, height = 42.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(Color(0x991A223D))
            .combinedClickable(
                onClick = { onStep(false) },
                onLongClick = { onStep(true) },
            ),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            style = MaterialTheme.typography.titleLarge.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
            ),
            color = GameTheme.GoldBright,
        )
    }
}

/** Small round Liquid Glass colour-select orb in the spirit of the arcade's radio jewels. */
@Composable
private fun ColorOrb(
    label: String,
    light: Color,
    core: Color,
    deep: Color,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 6.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        LiquidGlassOrb(
            colorLight = light,
            colorCore = core,
            colorDeep = deep,
            selected = selected,
            size = 34.dp,
        )
        Text(
            label,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = GameSerif,
                fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
            ),
            color = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
        )
    }
}

// ---- judgement text overlay ----

// The overlay uses the width-first playfield transform from rbviewer-core/layout.rs.
private const val PLAY_W = 768f
private const val PLAY_H = 1360f

@Composable
private fun JudgementLayer(
    frameState: State<Int>,
    flashesState: State<List<JudgementFlash>>,
    keepsState: State<List<KeepCaption>>,
    sizePercent: Int,
    posPercent: Int,
) {
    val flashes = flashesState.value
    val keeps = keepsState.value
    if (flashes.isEmpty() && keeps.isEmpty()) return
    // Persistent KEEP captions do not animate, so only active flashes read the clock.
    JudgementOverlay(
        flashes = flashes,
        keeps = keeps,
        sizePercent = sizePercent,
        posPercent = posPercent,
        frame = if (flashes.isEmpty()) 0 else frameState.value,
    )
}

/**
 * Draws the text fallback for grades missing from the imported animation pack, plus the
 * persistent KEEP captions of active holds. The native snapshot supplies the live slots.
 *
 * User-tuned geometry: captions sit inside the zone between the judgement line and the
 * judgement-point rings, centred at `posPercent` of the way from the line toward the ring line
 * (50 = equal margins, the default) and scaled by `sizePercent` of the hand-authored base size.
 */
@Composable
private fun JudgementOverlay(
    flashes: List<JudgementFlash>,
    keeps: List<KeepCaption>,
    sizePercent: Int,
    posPercent: Int,
    frame: Int,
) {
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = constraints.maxWidth.toFloat()
        val h = constraints.maxHeight.toFloat()
        if (w <= 0f || h <= 0f) return@BoxWithConstraints
        // Must mirror the renderer's Fit::WidthFirst (crates/rbviewer-core/src/layout.rs):
        // width fills exactly; vertical slack centres (tall portrait surfaces) while an
        // overflowing field stays flush with the bottom. Any drift here makes captions float
        // away from the judgement line — e.g. stale bottom-flush math pushes them below it.
        val scale = w / PLAY_W
        val ox = 0f
        val panelH = PLAY_H * scale
        val oy = if (panelH <= h) (h - panelH) * 0.5f else h - panelH
        val density = androidx.compose.ui.platform.LocalDensity.current
        // Base 26 logical px: measured on device, 14 logical renders as ~15px of ink height
        // and reads tiny against the ~370px-tall caption zone (user feedback). The original's
        // captions are far chunkier. `logicalPx * scale` is already in PHYSICAL pixels —
        // feeding it to `.sp` would multiply by the display density a second time, which is
        // exactly why the earlier version ballooned on high-density phones. Convert physical
        // px → dp → sp instead.
        val captionPx = 26f * scale * sizePercent / 100f
        val captionSp = with(density) { captionPx.toDp().toSp() }
        val captionStyle = androidx.compose.ui.text.TextStyle(
            fontFamily = GameSerif,
            fontWeight = androidx.compose.ui.text.font.FontWeight.Bold,
            fontSize = captionSp,
            // CJK fonts pad ascent/descent far beyond the ink; without trimming, centring the
            // line box leaves the visible glyphs pressed against the zone bottom (same lesson
            // as the select-screen frame text, f25807f).
            lineHeight = captionSp,
            lineHeightStyle = androidx.compose.ui.text.style.LineHeightStyle(
                alignment = androidx.compose.ui.text.style.LineHeightStyle.Alignment.Center,
                trim = androidx.compose.ui.text.style.LineHeightStyle.Trim.Both,
            ),
            platformStyle = androidx.compose.ui.text.PlatformTextStyle(
                includeFontPadding = false,
            ),
            textAlign = TextAlign.Center,
        )
        val posFrac = posPercent / 100f

        @Composable
        fun caption(
            text: String,
            color: Color,
            alpha: Float,
            xLogical: Int,
            lineY: Int,
            auxY: Int,
        ) {
            val cx = ox + xLogical * scale
            // Centre of the zone slot; the box below is re-centred on it, so top and bottom
            // margins inside the zone are equal at posFrac 0.5 by construction.
            val zoneMid = lineY + (auxY - lineY) * posFrac
            val cy = oy + zoneMid * scale
            // Box height in physical px: 1.6× the caption size gives the trim enough slack
            // while staying inside the zone at posFrac 0.5 for any reasonable size setting.
            val boxHeight = captionPx * 1.6f
            Box(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .graphicsLayer {
                        translationX = cx - with(density) { 160.dp.toPx() } / 2f
                        translationY = cy - boxHeight / 2f
                    }
                    .width(160.dp)
                    .height(with(density) { boxHeight.toDp() }),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = text,
                    style = captionStyle,
                    color = color.copy(alpha = alpha),
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }

        Box(Modifier.fillMaxSize()) {
            // KEEP captions persist for the whole successful-hold interval (user requirement);
            // duplicated slots collapse visually because the native side emits one per object.
            keeps.forEach { keep ->
                key("keep${keep.note}") {
                    caption(
                        text = "KEEP",
                        color = judgementColor("KEEP"),
                        alpha = 0.92f,
                        xLogical = keep.x,
                        lineY = keep.lineY,
                        auxY = keep.auxY,
                    )
                }
            }
            flashes.forEach { flash ->
                key(flash.key) {
                    val age = (frame - flash.frame).coerceIn(0, 29)
                    val progress = age / 30f
                    val alpha = when {
                        // gmparts/judge_miss reaches full opacity on the fifth displayed frame.
                        flash.grade == "MISS" -> (0.1f + age * 0.225f).coerceAtMost(1f)
                        progress < 0.15f -> progress / 0.15f
                        progress < 0.66f -> 1f
                        else -> (1f - progress) / 0.34f
                    }
                    caption(
                        text = flash.grade,
                        color = judgementColor(flash.grade),
                        alpha = alpha,
                        xLogical = flash.x,
                        lineY = flash.lineY,
                        auxY = flash.auxY,
                    )
                }
            }
        }
    }
}

private fun judgementColor(grade: String): Color = when (grade) {
    "JUST" -> GameTheme.GoldBright
    "GREAT" -> Color(0xFF7FE3C8)
    "GOOD" -> Color(0xFF8FA8D8)
    // Approximation: the arcade's KEEP reads yellow-green on video captures; tuned into the
    // parchment palette here.
    "KEEP" -> Color(0xFFB8E36B)
    "MISS" -> Color(0xFFE5B5FF)
 else -> Color(0xFFE35B5B)
}

/** Debug-mode overlay: exact chart time/frame for capture alignment, pause control, and a
 * snapshot dump button. The dump is the renderer-owner's own JSON (scene + diagnostics);
 * files land in `files/debug-dumps/` and are pulled with adb run-as or the device-files shell. */
@Composable
private fun DebugOverlay(
    phase: Phase,
    clockState: State<HudClock>,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf<UiText?>(null) }
    Column(
        modifier = modifier.padding(8.dp),
        horizontalAlignment = Alignment.End,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        DebugClockText(clockState, phase)
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            OutlinedButton(
                onClick = {
                    if (phase == Phase.PLAYING) RbPlayer.nativePause() else RbPlayer.nativeResume()
                },
            ) {
                Icon(
                    imageVector = if (phase == Phase.PLAYING) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                    contentDescription = stringResource(
                        if (phase == Phase.PLAYING) R.string.common_pause else R.string.common_resume,
                    ),
                    modifier = Modifier.size(14.dp),
                )
            }
            OutlinedButton(
                onClick = {
                    scope.launch {
                        status = UiText.Raw("…")
                        val result = withContext(Dispatchers.IO) {
                            runCatching {
                                val json = RbPlayer.nativeDebugJson()
                                if (json == null) {
                                    UiText.Res(R.string.debug_snapshot_unavailable)
                                } else {
                                    // The dump is in the data root and can be read from the SAF entry.
                                    val dir = java.io.File(UserDataStorage.directory(context), "debug-dumps")
                                        .apply { mkdirs() }
                                    val file = java.io.File(dir, "dump-${System.currentTimeMillis()}.json")
                                    file.writeText(json)
                                    UiText.Raw(file.name)
                                }
                            }.getOrElse {
                                UiText.Res(
                                    R.string.debug_dump_failed,
                                    listOf(UiText.Raw(it.message ?: it.javaClass.simpleName)),
                                )
                            }
                        }
                        status = result
                        Log.i(TAG, "debug dump: $result")
                    }
                },
            ) { Text(stringResource(R.string.debug_dump_button), fontSize = 12.sp) }
        }
        status?.let {
            Text(
                it.resolve(context),
                color = Color(0xFF80FF80),
                fontFamily = FontFamily.Monospace,
                fontSize = 10.sp,
            )
        }
    }
}

@Composable
private fun DebugClockText(clockState: State<HudClock>, phase: Phase) {
    val clock = clockState.value
    Text(
        "t=${formatHudTime(clock.timeMillis)} f=${clock.frame} $phase",
        color = Color(0xFF80FF80),
        fontFamily = FontFamily.Monospace,
        fontSize = 12.sp,
    )
}
