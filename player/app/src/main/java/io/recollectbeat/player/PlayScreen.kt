package io.recollectbeat.player

import android.util.Log
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.TrendingDown
import androidx.compose.material.icons.automirrored.rounded.TrendingUp
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.AllInclusive
import androidx.compose.material.icons.rounded.AutoMode
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.AspectRatio
import androidx.compose.material.icons.rounded.Equalizer
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.BlurOn
import androidx.compose.material.icons.rounded.Opacity
import androidx.compose.material.icons.rounded.ClearAll
import androidx.compose.material.icons.rounded.FastForward
import androidx.compose.material.icons.rounded.FitnessCenter
import androidx.compose.material.icons.rounded.FlashlightOn
import androidx.compose.material.icons.rounded.Mood
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.SelfImprovement
import androidx.compose.material.icons.rounded.SlowMotionVideo
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Verified
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material.icons.rounded.WbSunny
import androidx.compose.material.icons.rounded.Warning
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
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlin.coroutines.coroutineContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.Locale
import java.util.concurrent.CompletableFuture
import kotlin.math.roundToLong
import kotlin.math.roundToInt

private const val TAG = "RecollectBeat"
private const val DUAL_PLAYER_SIDE = 2
private const val HUD_POLL_MS = 50L
private val HudTextShadow = Shadow(Color(0xEB050812), Offset(0f, 1.8f), 7f)
// Native decoding posts the new session before returning. Serialize these
// calls across READY changes and screen recreation so the latest request wins.
private val songLoadDispatcher = Dispatchers.IO.limitedParallelism(1)
// CPU cover decode/blur runs serially on its own pool so it never delays song loading;
// cancelled slider steps abort between passes so only the latest blur level is uploaded.
private val coverProcessDispatcher = Dispatchers.Default.limitedParallelism(1)
private class CoverUploadHolder(var uploaded: CoverRgba? = null)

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
    /** Wire ids reported by the native session for the active play mods. */
    val mods: List<String> = emptyList(),
    /** Formatted rate summary from the session's active mod snapshot (accurate even in replays). */
    val modsRateLabel: String? = null,
    /** Set when Sudden Death or Perfect ended the run. */
    val failureReason: String? = null,
    /** Live playback rate (Wind Up / Wind Down); transient and not part of screen state. */
    /** Standard gauge fill (0..[gaugeMax]) and hard-mode life (0..[lifeMax]) from the live session. */
    val gauge: Int = 0,
    val gaugeMax: Int = 1,
    /** Live achievement ratio (0.0..1.0) for the Clean-Wings rank badge and progress bar. */
    val achievement: Double = 0.0,
    val life: Int = 0,
    val lifeMax: Int = 0,
    val gaugeMode: String = "standard",
    val rate: Double = 1.0,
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
                mods = runCatching {
                    val array = o.optJSONArray("mods")
                    if (array == null) emptyList() else (0 until array.length()).mapNotNull { index ->
                        array.optString(index, "").takeIf { it.isNotBlank() }
                    }
                }.getOrDefault(emptyList()),
                modsRateLabel = o.optJSONObject("mods_snapshot")
                    ?.optJSONObject("rate")
                    ?.let(::formatReportRateSummary),
                failureReason = if (o.isNull("failure_reason")) {
                    null
                } else {
                    o.optString("failure_reason", "").takeIf { it.isNotBlank() && it != "null" }
                },
                rate = o.optDouble("rate", 1.0).takeIf { it.isFinite() } ?: 1.0,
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
                gauge = o.optInt("gauge", 0),
                gaugeMax = o.optInt("gauge_max", 1).coerceAtLeast(1),
                achievement = o.optDouble("achievement", 0.0).takeIf { it.isFinite() } ?: 0.0,
                life = o.optInt("life", 0),
                lifeMax = o.optInt("life_max", 0),
                gaugeMode = o.optString("gauge_mode", "standard"),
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
    val mods: List<String> = emptyList(),
    val modsRateLabel: String? = null,
    val failureReason: String? = null,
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
            val modsObject = root.optJSONObject("mods")
            val reportMods = modsObject?.optJSONArray("enabled")?.let { array ->
                (0 until array.length()).mapNotNull { index ->
                    array.optString(index, "").takeIf { it.isNotBlank() }
                }
            } ?: emptyList()
            val reportRateLabel = modsObject?.optJSONObject("rate")?.let(::formatReportRateSummary)
            val failureReason = root.optString("failureReason", "")
                .takeIf { it.isNotBlank() && it != "null" }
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
                payload = json,
                mods = reportMods,
                modsRateLabel = reportRateLabel,
                failureReason = failureReason,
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

private fun formatReportRateSummary(rate: JSONObject): String? {
    val kind = rate.optString("kind", "")
    fun finiteOrNull(key: String): Double? =
        if (rate.has(key) && !rate.isNull(key)) rate.optDouble(key, Double.NaN).takeIf { it.isFinite() } else null
    val rateValue = finiteOrNull("rate")
    val initial = finiteOrNull("initial")
    val finalRate = finiteOrNull("final_rate")
    return when (kind) {
        "half_time", "double_time", "nightcore", "custom_speed" -> {
            val value = rateValue ?: finalRate ?: initial ?: return null
            String.format(Locale.ROOT, "%.2f×", value)
        }
        "wind_up", "wind_down" -> {
            val start = initial ?: rateValue ?: return null
            val end = finalRate ?: rateValue ?: return null
            String.format(Locale.ROOT, "%.2f→%.2f×", start, end)
        }
        else -> null
    }
}

/** Achievement in basis points (0..10000), matching [RbPlayer.nativeRankIndex] input. */
internal fun HudState.achievementBasisPoints(): Int =
    (achievement.coerceIn(0.0, 1.0) * 10_000.0).toInt()

/** Gauge fill in 0.1% steps so sub-display gauge jitter does not recompose the HUD. */
internal fun HudState.gaugePermille(): Int {
    val max = gaugeMax.coerceAtLeast(1)
    val clamped = gauge.coerceIn(0, max)
    return (clamped * 1000.0 / max).roundToInt().coerceIn(0, 1000)
}


/** A screen-facing snapshot with polling-only clock and judgement slots cleared. */
internal fun HudState.screenSnapshot(): HudState =
    if (frame == 0 && t == 0.0 && judgements.isEmpty() && keeps.isEmpty() && rate == 1.0) {
        this
    } else {
        copy(frame = 0, t = 0.0, judgements = emptyList(), keeps = emptyList(), rate = 1.0)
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
        gaugePermille() == other.gaugePermille() &&
        gaugeMax == other.gaugeMax &&
        gaugeMode == other.gaugeMode &&
        life == other.life &&
        lifeMax == other.lifeMax &&
        achievementBasisPoints() == other.achievementBasisPoints() &&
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
        judgeAreaPercent == other.judgeAreaPercent &&
        mods == other.mods &&
        modsRateLabel == other.modsRateLabel &&
        failureReason == other.failureReason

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
    sfx: SfxPlayer?,
    onExit: () -> Unit,
    replayTrace: String? = null,
) {
    val context = LocalContext.current
    val isPhone = PlayerSettings.isPhoneDevice(LocalConfiguration.current.smallestScreenWidthDp)
    val songDir = entry.dir.absolutePath
    val replaying = replayTrace != null
    val landscape = isLandscapeScreen()
    val useCleanWingsHud = landscape && settings.playHudLayout == PlayHudLayout.CleanWings && !settings.dualPlay
    var load by remember { mutableStateOf<LoadState>(LoadState.Loading) }
    // Screen-facing snapshot; polling-only clock and judgement slots live in dedicated states so
    // their 20 Hz updates cannot invalidate the whole play screen.
    var hud by remember { mutableStateOf<HudState?>(null) }
    val hudFrame = remember { mutableIntStateOf(0) }
    val hudClock = remember { mutableStateOf(HudClock(0, 0L)) }
    val hudRate = remember { mutableStateOf(1.0) }
    val judgementFlashes = remember { mutableStateOf<List<JudgementFlash>>(emptyList()) }
    val keepCaptions = remember { mutableStateOf<List<KeepCaption>>(emptyList()) }
    val hudTiming = remember { mutableStateOf<TimingState?>(null) }
    var surfaceView by remember { mutableStateOf<RbSurfaceView?>(null) }
    var pausedByLifecycle by remember { mutableStateOf(false) }
    val reportKey = hud?.takeIf { it.phase == Phase.ENDED }?.resultStartNs
    var runReport by remember(reportKey) { mutableStateOf<RunReport?>(null) }
    var reportFailure by remember(reportKey) { mutableStateOf(false) }
    var installedHitSound by remember { mutableStateOf<String?>(null) }
    var hitSfxFailure by remember { mutableStateOf<UiText?>(null) }
    var hitSfxReloadId by remember { mutableIntStateOf(0) }
    var showTrackDrawer by remember { mutableStateOf(false) }

    var reloadId by remember { mutableIntStateOf(0) }
    var loadingSong by remember { mutableStateOf(false) }
    // Read the same settings that Compose displays. A READY button can change
    // them and request another load in the same UI event.
    LaunchedEffect(songDir, difficulty, replayTrace, previewReleased, settings.playColor, settings.hiSpeed, settings.gaugeRule, settings.dualPlay, settings.justCollection, settings.opponentOpacityPercent, settings.mods, settings.judgeAreaPercent, settings.verticalFall, settings.infiniteJustReflec, settings.opponentLevel, settings.opponentJustReflec, reloadId) {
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
                        settings.mods.autoplay,
                        settings.judgeAreaPercent,
                        settings.audioOffsetMs,
                        settings.verticalFall,
                        settings.infiniteJustReflec,
                        settings.opponentLevel,
                        settings.opponentJustReflec,
                        settings.mods.toNativeJson(),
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
    // READY settings are confirmed before entering this screen, so start playback as soon as
    // the chart and hit sounds are loaded.
    LaunchedEffect(songReady, hitSoundsReady, hud?.phase) {
        if (songReady && hitSoundsReady && hud?.phase == Phase.READY) {
            sfx?.play("countdown")
            RbPlayer.nativePlay()
        }
    }
    LaunchedEffect(songReady, settings.noteSizeSteps, isPhone) {
        if (songReady) {
            RbPlayer.nativeSetObjectScale(
                settings.noteScale(isPhone),
                PlayerSettings.noteSizeBase(isPhone),
            )
        }
    }
    LaunchedEffect(songReady, settings.judgeTextSize, settings.judgeTextPos) {
        if (songReady) RbPlayer.nativeSetCaptionLayout(settings.judgeTextSize / 100f, settings.judgeTextPos / 100f)
    }
    LaunchedEffect(songReady, settings.tiltTrack, settings.trackTiltDeg, settings.laneCoverPercent, settings.sceneScale) {
        if (songReady) {
            RbPlayer.nativeSetPerspective(
                settings.tiltTrack,
                settings.trackTiltDeg.toFloat(),
                settings.laneCoverPercent.toFloat(),
                settings.sceneScale,
            )
        }
    }
    LaunchedEffect(songReady, settings.multiFxClassic) {
        if (songReady) RbPlayer.nativeSetMultiFxClassic(settings.multiFxClassic)
    }
    LaunchedEffect(songReady, settings.alternateLowerHits, settings.alternateUpperHits) {
        if (songReady) RbPlayer.nativeSetHitStyles(settings.alternateLowerHits, settings.alternateUpperHits)
    }
    LaunchedEffect(songReady, useCleanWingsHud) {
        if (songReady) RbPlayer.nativeSetHideFieldHud(useCleanWingsHud)
    }
    val coverArtCache = remember { CoverArtCache() }
    val coverUploadHolder = remember { CoverUploadHolder() }
    val currentBackgroundStyle by rememberUpdatedState(settings.backgroundStyle)
    LaunchedEffect(songReady, settings.coverBackgroundEnabled, entry.coverFile, settings.bgBlur, settings.backgroundStyle) {
        val file = if (settings.coverBackgroundEnabled) entry.coverFile else null
        if (!songReady || file == null) {
            coverUploadHolder.uploaded = null
            RbPlayer.nativeSetCoverBackground(null, 0, 0)
            if (songReady) RbPlayer.nativeSetBackgroundStyle(settings.backgroundStyle)
            return@LaunchedEffect
        }
        val processed = try {
            val job = coroutineContext.job
            withContext(coverProcessDispatcher) {
                coverArtCache.load(file, settings.bgBlur) { job.ensureActive() }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            Log.w(TAG, "cover background decode failed; falling back to stage background style", failure)
            null
        }
        if (!isActive) return@LaunchedEffect
        if (processed == null) {
            coverUploadHolder.uploaded = null
            RbPlayer.nativeSetCoverBackground(null, 0, 0)
            RbPlayer.nativeSetBackgroundStyle(settings.backgroundStyle)
            return@LaunchedEffect
        }
        // Pixel upload only when the cached RGBA instance changed; parameter sliders skip it.
        if (coverUploadHolder.uploaded !== processed) {
            RbPlayer.nativeSetCoverBackground(processed.pixels, processed.width, processed.height)
            coverUploadHolder.uploaded = processed
        }
        RbPlayer.nativeSetBackgroundStyle(COVER_BACKGROUND_STYLE_INT)
    }
    LaunchedEffect(songReady, settings.bgBrightness) {
        if (songReady) RbPlayer.nativeSetBackgroundBrightness(settings.bgBrightness)
    }
    LaunchedEffect(songReady, settings.stageOpacity) {
        if (songReady) RbPlayer.nativeSetStageOpacity(settings.stageOpacity)
    }
    DisposableEffect(Unit) {
        onDispose {
            coverUploadHolder.uploaded = null
            RbPlayer.nativeSetCoverBackground(null, 0, 0)
            RbPlayer.nativeSetBackgroundStyle(currentBackgroundStyle)
            RbPlayer.nativeSetHideFieldHud(false)
        }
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
                hudRate.value = next.rate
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
    androidx.activity.compose.BackHandler(enabled = phase == Phase.PLAYING && !showTrackDrawer) {
        RbPlayer.nativePause()
    }
    androidx.activity.compose.BackHandler(enabled = phase == Phase.PAUSED && !showTrackDrawer) {
        RbPlayer.nativeResume()
    }
    androidx.activity.compose.BackHandler(enabled = phase != Phase.PLAYING && phase != Phase.PAUSED && !showTrackDrawer) {
        RbPlayer.nativeStop()
        onExit()
    }
    androidx.activity.compose.BackHandler(enabled = showTrackDrawer) {
        showTrackDrawer = false
    }
    LaunchedEffect(phase) {
        if (phase != Phase.PLAYING && phase != Phase.PAUSED) {
            showTrackDrawer = false
        }
    }

    val song = (load as? LoadState.Ready)?.song
    // Layout rule, mirroring the original cabinet: the playfield owns the full width, the
    // header and the judgement counters are thin strips inside its vertical margin rather than
    // heavyweight bars squeezing it. The field is scaled width-first and centred vertically,
    // so on taller phones the dead space splits above and below, and on wider phones the
    // vertical overflow clips — the judgement line keeps the maximum size either way because
    // width is what sizes a 768-wide field.
    val safeV = symmetricVerticalSafePadding()
    val safe = screenSafePadding()
    val marqueeMods = if (hud == null) {
        settings.mods.orderedEnabled()
    } else {
        hud?.mods.orEmpty().mapNotNull { ModId.fromWireId(it) }
    }
    val currentHud = hud
    val cleanWingsHud = currentHud?.takeIf {
        useCleanWingsHud && (it.phase == Phase.PLAYING || it.phase == Phase.PAUSED)
    }
    val cleanWingsPlaying = cleanWingsHud != null
    Box(Modifier.fillMaxSize().background(GameTheme.NocturneDeep)) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { context -> RbSurfaceView(context) },
            update = { view -> surfaceView = view },
        )
        // Slim Nocturne canopy marquee: song title left, colored difficulty badge + pause right.
        if (!cleanWingsPlaying) Row(
            Modifier
                .fillMaxWidth()
                .align(Alignment.TopCenter)
                .padding(
                    top = if (landscape) safe.top else safeV,
                    bottom = if (landscape) 4.dp else 8.dp,
                    start = if (landscape) safe.start + 10.dp else 18.dp,
                    end = if (landscape) safe.end + 10.dp else 18.dp,
                ),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedHudText(
                text = song?.title ?: entry.title,
                style = MaterialTheme.typography.titleMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                ),
                color = GameTheme.GoldBright,
                strokeWidth = 1.8.dp,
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
            if (marqueeMods.isNotEmpty()) {
                val hasRampRate = ModId.WIND_UP in marqueeMods || ModId.WIND_DOWN in marqueeMods
                ActiveModBadges(
                    mods = marqueeMods,
                    config = if (hud == null) settings.mods else null,
                    rateLabel = if (hasRampRate) null else (hud?.modsRateLabel ?: settings.mods.rateSummary()),
                    maxVisible = if (hasRampRate) 2 else 3,
                    compact = true,
                )
                if (hasRampRate && hud != null) {
                    LiveRatePill(rateState = hudRate, accent = GameTheme.AmethystLight)
                }
            }
            if (hud?.autoplay == true && ModId.AUTOPLAY !in marqueeMods) {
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
            if (landscape && (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED)) {
                Surface(
                    modifier = Modifier
                        .size(34.dp)
                        .clickable {
                            if (hud?.phase == Phase.PLAYING) RbPlayer.nativePause()
                            showTrackDrawer = true
                        },
                    shape = CircleShape,
                    color = Color(0x94080C18),
                ) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Icon(
                            imageVector = Icons.Rounded.Tune,
                            contentDescription = stringResource(R.string.play_track_drawer_open),
                            tint = GameTheme.GoldBright,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
            if (hud?.phase == Phase.PLAYING) {
                Surface(
                    modifier = Modifier
                        .size(34.dp)
                        .clickable { RbPlayer.nativePause() },
                    shape = CircleShape,
                    color = Color(0x94080C18),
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
        if (cleanWingsHud != null) {
            CleanWingsHud(
                hud = cleanWingsHud,
                settings = settings,
                song = song,
                entry = entry,
                difficulty = difficulty,
                timingState = hudTiming,
                marqueeMods = marqueeMods,
                hudRate = hudRate,
                replaying = replaying,
                showTrackDrawer = showTrackDrawer,
                safe = safe,
                onOpenTrack = {
                    if (cleanWingsHud.phase == Phase.PLAYING) RbPlayer.nativePause()
                    showTrackDrawer = true
                },
                onPause = { RbPlayer.nativePause() },
            )
        }
        if (settings.showTiming && !cleanWingsPlaying && (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED)) {
            TimingHud(
                timingState = hudTiming,
                modifier = if (landscape) {
                    Modifier.align(Alignment.TopStart).padding(start = safe.start + 12.dp, top = safe.top + 42.dp)
                } else {
                    Modifier.align(Alignment.TopStart).padding(start = 12.dp, top = safeV + 40.dp)
                },
            )
        }
        if (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED) {
            JudgementLayer(
                frameState = hudFrame,
                flashesState = judgementFlashes,
                keepsState = keepCaptions,
                sizePercent = settings.judgeTextSize,
                posPercent = settings.judgeTextPos,
                tiltTrack = settings.tiltTrack,
                trackTiltDeg = settings.trackTiltDeg,
                laneCoverPercent = settings.laneCoverPercent,
                sceneScale = settings.sceneScale,
                dualPlay = settings.dualPlay,
            )
        }
        if (settings.debugMode && phase != null) {
            DebugOverlay(
                phase = phase,
                clockState = hudClock,
                modifier = if (landscape) {
                    Modifier.align(Alignment.TopEnd).padding(top = safe.top + 42.dp, end = safe.end + 12.dp)
                } else {
                    Modifier.align(Alignment.TopEnd).padding(top = safeV)
                },
            )
        }
        // Centre score block in the original's position (upper-middle of the field), plus the
        // bottom judgement-counter strip, both translucent so the field reads through.
        if (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED) {
            hud?.let {
                if (!useCleanWingsHud && (!it.scoreInField || !it.comboInField)) {
                    ScoreBlock(
                        displayScore = it.displayScore,
                        combo = it.combo,
                        scoreInField = it.scoreInField,
                        comboInField = it.comboInField,
                        compact = landscape,
                        horizontalAlignment = if (landscape) Alignment.Start else Alignment.CenterHorizontally,
                        modifier = if (landscape) {
                            Modifier
                                .align(Alignment.TopStart)
                                .padding(
                                    start = safe.start + 14.dp,
                                    top = safe.top + if (settings.showTiming) 72.dp else 44.dp,
                                )
                        } else {
                            Modifier.align(Alignment.Center).padding(bottom = 260.dp)
                        },
                    )
                }
                if (!it.countsInField) {
                    if (landscape) {
                        LandscapeCountsCard(
                            just = it.just,
                            great = it.great,
                            good = it.good,
                            keep = it.keep,
                            miss = it.miss,
                            modifier = Modifier
                                .align(Alignment.CenterStart)
                                .padding(
                                    start = if (useCleanWingsHud) safe.start + 14.dp else safe.start + 12.dp,
                                    top = if (useCleanWingsHud) 74.dp else 0.dp,
                                ),
                        )
                    } else {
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
                        Phase.READY -> Unit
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
            ChartLoadingSplash(entry = entry, difficulty = difficulty, mods = settings.mods)
        }
        if (hud?.phase == Phase.PAUSED && !showTrackDrawer) {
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
                mods = marqueeMods,
                rateLabel = hud?.modsRateLabel ?: settings.mods.rateSummary(),
                unranked = hud?.unranked ?: (settings.mods.anyEnabled || settings.infiniteJustReflec),
                onResume = { RbPlayer.nativeResume() },
                onRetry = {
                    reloadId++
                },
                onExit = {
                    sfx?.play("back")
                    RbPlayer.nativeStop()
                    onExit()
                },
                onTrackSettings = { showTrackDrawer = true },
            )
        }
        PlayTrackSettingsDrawer(
            visible = showTrackDrawer && (hud?.phase == Phase.PAUSED || hud?.phase == Phase.PLAYING),
            settings = settings,
            onSettings = onSettings,
            onClose = { showTrackDrawer = false },
            onResumePlay = {
                showTrackDrawer = false
                RbPlayer.nativeResume()
            },
        )
    }
}

/** Atmospheric song splash displayed while native decoding & session adoption run. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ChartLoadingSplash(entry: SongEntry, difficulty: String, mods: ModConfig) {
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
            if (mods.anyEnabled) {
                ActiveModBadges(
                    mods = mods.orderedEnabled(),
                    config = mods,
                    maxVisible = 5,
                    compact = true,
                )
                GameValuePill(
                    text = stringResource(R.string.play_ready_unranked_tag),
                    accent = GameTheme.LocalPinkLight,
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

/**
 * Floating HUD text with a dark outline stroke so it stays legible over pure-white cover art
 * without a background card. The bottom layer draws the stroke and soft shadow; the top layer
 * draws the normal fill colour.
 */
@Composable
private fun OutlinedHudText(
    text: String,
    style: TextStyle,
    color: Color,
    strokeWidth: Dp,
    modifier: Modifier = Modifier,
    maxLines: Int = Int.MAX_VALUE,
    overflow: TextOverflow = TextOverflow.Clip,
    textAlign: TextAlign? = null,
) {
    val strokePx = with(LocalDensity.current) { strokeWidth.toPx() }
    Box(modifier) {
        Text(
            text = text,
            style = style.copy(
                color = Color(0xCC050812),
                drawStyle = Stroke(width = strokePx, join = StrokeJoin.Round),
                shadow = HudTextShadow,
            ),
            maxLines = maxLines,
            overflow = overflow,
            textAlign = textAlign,
        )
        Text(
            text = text,
            style = style.copy(color = color, shadow = null),
            maxLines = maxLines,
            overflow = overflow,
            textAlign = textAlign,
        )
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
        Row(
            modifier
                .padding(horizontal = 9.dp, vertical = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Box(
                Modifier.size(8.dp).background(Color(0x99050812), CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.size(6.dp).background(lastAccent, CircleShape))
            }
            OutlinedHudText(
                text = stringResource(
                    R.string.play_timing_hud,
                    formatSignedMs(timing.lastMs),
                    formatSignedMs(timing.meanMs),
                    timing.samples,
                ),
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontSize = 11.sp,
                    fontFeatureSettings = "tnum",
                ),
                color = GameTheme.InkLight,
                strokeWidth = 1.6.dp,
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
    mods: List<ModId>,
    rateLabel: String?,
    unranked: Boolean,
    onResume: () -> Unit,
    onRetry: () -> Unit,
    onExit: () -> Unit,
    onTrackSettings: () -> Unit = {},
) {
    val dv = difficultyVisual(song.difficulty)
    val landscape = isLandscapeScreen()
    val safe = screenSafePadding()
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
            .padding(
                top = if (landscape) safe.top else safeV,
                bottom = if (landscape) safe.bottom else safeV,
                start = if (landscape) safe.start else 0.dp,
                end = if (landscape) safe.end else 0.dp,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .then(
                    if (landscape) {
                        Modifier.fillMaxWidth(0.58f).widthIn(max = 460.dp)
                    } else {
                        Modifier.fillMaxWidth(0.84f).widthIn(max = 360.dp)
                    },
                )
                .goldFrame(corner = 20.dp),
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .fadingVerticalScroll()
                    .padding(
                        horizontal = if (landscape) 18.dp else 24.dp,
                        vertical = if (landscape) 10.dp else 22.dp,
                    ),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(if (landscape) 6.dp else 10.dp),
            ) {
                Text(
                    stringResource(R.string.play_paused_title),
                    style = (if (landscape) MaterialTheme.typography.titleLarge else MaterialTheme.typography.headlineSmall).copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                    ),
                    color = GameTheme.GoldBright,
                )
                Text(
                    song.title,
                    style = (if (landscape) MaterialTheme.typography.labelLarge else MaterialTheme.typography.bodyMedium).copy(fontFamily = GameSerif),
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
                if (mods.isNotEmpty() || unranked) {
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(Color(0x66131A2B))
                            .border(0.75.dp, GameTheme.GoldDim.copy(alpha = 0.4f), RoundedCornerShape(12.dp))
                            .padding(horizontal = if (landscape) 8.dp else 10.dp, vertical = if (landscape) 4.dp else 8.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        if (mods.isNotEmpty()) {
                            ActiveModBadges(
                                mods = mods,
                                config = null,
                                rateLabel = rateLabel,
                                maxVisible = if (landscape) 4 else 5,
                                compact = true,
                            )
                        }
                        if (unranked) {
                            GameValuePill(
                                text = stringResource(R.string.play_ready_unranked_tag),
                                accent = GameTheme.LocalPinkLight,
                            )
                        }
                    }
                }
                OrnamentDivider(Modifier.padding(vertical = if (landscape) 0.dp else 2.dp))
                if (landscape) {
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        GameGlassButton(
                            label = stringResource(R.string.common_resume),
                            tone = GlassTone.Amethyst,
                            icon = Icons.Rounded.PlayArrow,
                            onClick = onResume,
                            modifier = Modifier.weight(1f),
                            height = 38.dp,
                            corner = 19.dp,
                        )
                        GameGlassButton(
                            label = stringResource(R.string.play_track_drawer_open),
                            tone = GlassTone.GoldOutline,
                            icon = Icons.Rounded.Tune,
                            onClick = onTrackSettings,
                            modifier = Modifier.weight(1f),
                            height = 38.dp,
                            corner = 19.dp,
                        )
                    }
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        GameGlassButton(
                            label = stringResource(R.string.common_retry),
                            tone = GlassTone.GoldOutline,
                            icon = Icons.Rounded.Refresh,
                            onClick = onRetry,
                            modifier = Modifier.weight(1f),
                            height = 38.dp,
                            corner = 19.dp,
                        )
                        GameGlassButton(
                            label = stringResource(R.string.common_back),
                            tone = GlassTone.Sapphire,
                            onClick = onExit,
                            modifier = Modifier.weight(1f),
                            height = 38.dp,
                            corner = 19.dp,
                        )
                    }
                } else {
                    GameGlassButton(
                        label = stringResource(R.string.common_resume),
                        tone = GlassTone.Amethyst,
                        icon = Icons.Rounded.PlayArrow,
                        onClick = onResume,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    GameGlassButton(
                        label = stringResource(R.string.play_track_drawer_open),
                        tone = GlassTone.GoldOutline,
                        icon = Icons.Rounded.Tune,
                        onClick = onTrackSettings,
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
    Row(
        modifier
            .fillMaxWidth()
            .padding(horizontal = 14.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        OutlinedHudText("JUST $just", style = MaterialTheme.typography.bodySmall.copy(fontFamily = mono, fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum"), color = GameTheme.GoldBright, strokeWidth = 1.6.dp, maxLines = 1)
        OutlinedHudText("GREAT $great", style = MaterialTheme.typography.bodySmall.copy(fontFamily = mono, fontFeatureSettings = "tnum"), color = GameTheme.InkLight, strokeWidth = 1.6.dp, maxLines = 1)
        OutlinedHudText("GOOD $good", style = MaterialTheme.typography.bodySmall.copy(fontFamily = mono, fontFeatureSettings = "tnum"), color = GameTheme.InkMuted, strokeWidth = 1.6.dp, maxLines = 1)
        OutlinedHudText("KEEP $keep", style = MaterialTheme.typography.bodySmall.copy(fontFamily = mono, fontFeatureSettings = "tnum"), color = Color(0xFFB8E36B), strokeWidth = 1.6.dp, maxLines = 1)
        OutlinedHudText("MISS $miss", style = MaterialTheme.typography.bodySmall.copy(fontFamily = mono, fontFeatureSettings = "tnum"), color = GameTheme.DangerRed, strokeWidth = 1.6.dp, maxLines = 1)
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
    compact: Boolean = false,
    horizontalAlignment: Alignment.Horizontal = Alignment.CenterHorizontally,
) {
    Column(modifier = modifier, horizontalAlignment = horizontalAlignment) {
        if (!scoreInField) {
            Text(
                displayScore.toString(),
                style = if (compact) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.displayMedium,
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
                style = if (compact) MaterialTheme.typography.titleLarge else MaterialTheme.typography.headlineMedium,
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

/** Slim left-wing judgement readout for landscape dark zones (kept clear of the judge line). */
@Composable
private fun LandscapeCountsCard(
    just: Int,
    great: Int,
    good: Int,
    keep: Int,
    miss: Int,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .width(104.dp)
            .padding(horizontal = 10.dp, vertical = 7.dp),
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        LandscapeCountRow("JUST", just, GameTheme.GoldBright, bold = true)
        LandscapeCountRow("GREAT", great, GameTheme.InkLight)
        LandscapeCountRow("GOOD", good, GameTheme.InkMuted)
        LandscapeCountRow("KEEP", keep, Color(0xFFB8E36B))
        LandscapeCountRow("MISS", miss, Color(0xFFFF6E7E))
    }
}

@Composable
private fun LandscapeCountRow(label: String, value: Int, color: Color, bold: Boolean = false) {
    val style = MaterialTheme.typography.labelSmall.copy(
        fontFamily = GameSerif,
        fontFeatureSettings = "tnum",
        fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal,
    )
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        OutlinedHudText(
            text = label,
            style = style,
            color = color,
            strokeWidth = 1.6.dp,
            maxLines = 1,
        )
        OutlinedHudText(
            text = value.toString(),
            style = style.copy(fontWeight = FontWeight.Bold),
            color = color,
            strokeWidth = 1.6.dp,
            textAlign = TextAlign.End,
            maxLines = 1,
        )
    }
}

/** Project Sekai-inspired outer HUD for landscape Clean-Wings mode; the playfield stays clear. */
@Composable
private fun BoxScope.CleanWingsHud(
    hud: HudState,
    settings: PlayerSettings,
    song: SongInfo?,
    entry: SongEntry,
    difficulty: String,
    timingState: State<TimingState?>,
    marqueeMods: List<ModId>,
    hudRate: State<Double>,
    replaying: Boolean,
    showTrackDrawer: Boolean,
    safe: ScreenSafePadding,
    onOpenTrack: () -> Unit,
    onPause: () -> Unit,
) {
    val achievementBp = hud.achievementBasisPoints()
    val rankIndex = remember(achievementBp) { RbPlayer.nativeRankIndex(achievementBp) }
    val rankLabel = RANK_LABELS.getOrNull(rankIndex) ?: "C"
    val rankTint = when (rankIndex) {
        6, 5, 4 -> GameTheme.GoldBright
        3, 2 -> GameTheme.LocalPinkLight
        else -> GameTheme.InkLight
    }
    val achievementFraction = hud.achievement.toFloat().coerceIn(0f, 1f)
    Column(
        modifier = Modifier
            .align(Alignment.TopStart)
            .padding(start = safe.start + 14.dp, top = safe.top + 6.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                modifier = Modifier.widthIn(min = 38.dp),
                contentAlignment = Alignment.Center,
            ) {
                OutlinedHudText(
                    text = rankLabel,
                    style = MaterialTheme.typography.headlineSmall.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        fontStyle = FontStyle.Italic,
                        fontSize = 30.sp,
                    ),
                    color = rankTint,
                    strokeWidth = 2.6.dp,
                    maxLines = 1,
                )
            }
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    OutlinedHudText(
                        text = "SCORE",
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                            fontSize = 10.sp,
                            letterSpacing = 1.sp,
                        ),
                        color = GameTheme.GoldBright.copy(alpha = 0.88f),
                        strokeWidth = 1.6.dp,
                        maxLines = 1,
                    )
                    Canvas(
                        Modifier
                            .width(114.dp)
                            .height(6.dp)
                            .clip(RoundedCornerShape(3.dp))
                            .background(Color(0xA8060A16), RoundedCornerShape(3.dp)),
                    ) {
                        if (achievementFraction > 0f) {
                            drawRoundRect(
                                brush = Brush.horizontalGradient(
                                    listOf(GameTheme.LocalPinkLight, GameTheme.GoldBright),
                                ),
                                size = Size(size.width * achievementFraction, size.height),
                                cornerRadius = CornerRadius(size.height / 2f),
                            )
                        }
                        listOf(0.55f, 0.65f, 0.80f, 0.90f, 0.95f, 0.98f).forEach { tick ->
                            val x = size.width * tick
                            drawLine(
                                color = GameTheme.Gold98.copy(alpha = 0.55f),
                                start = Offset(x, 0f),
                                end = Offset(x, size.height),
                                strokeWidth = 1.dp.toPx(),
                            )
                        }
                    }
                }
                OutlinedHudText(
                    text = String.format(Locale.ROOT, "%07d", hud.displayScore),
                    style = MaterialTheme.typography.titleLarge.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        fontSize = 20.sp,
                        fontFeatureSettings = "tnum",
                    ),
                    color = GameTheme.Gold98,
                    strokeWidth = 2.dp,
                    maxLines = 1,
                )
            }
        }
        OutlinedHudText(
            text = song?.title ?: entry.title,
            style = MaterialTheme.typography.labelMedium.copy(
                fontFamily = GameSerif,
                fontSize = 12.sp,
            ),
            color = GameTheme.GoldBright.copy(alpha = 0.94f),
            strokeWidth = 1.6.dp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.widthIn(max = 188.dp),
        )
        if (settings.showTiming) {
            TimingHud(timingState = timingState)
        }
    }

    Column(
        modifier = Modifier
            .align(Alignment.TopEnd)
            .padding(end = safe.end + 14.dp, top = safe.top + 6.dp),
        horizontalAlignment = Alignment.End,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            val diffKey = song?.difficulty ?: difficulty
            val dv = difficultyVisual(diffKey)
            val level = song?.level ?: entry.levels[difficulty]
            Box(
                Modifier
                    .clip(RoundedCornerShape(7.dp))
                    .background(dv.core.copy(alpha = 0.78f))
                    .padding(horizontal = 7.dp, vertical = 2.dp),
            ) {
                Text(
                    "${dv.shortTag} ${level ?: "?"}",
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        fontFeatureSettings = "tnum",
                    ),
                    color = GameTheme.Gold98,
                    maxLines = 1,
                )
            }
            if (marqueeMods.isNotEmpty()) {
                val hasRampRate = ModId.WIND_UP in marqueeMods || ModId.WIND_DOWN in marqueeMods
                ActiveModBadges(
                    mods = marqueeMods,
                    config = null,
                    rateLabel = if (hasRampRate) null else (hud.modsRateLabel ?: settings.mods.rateSummary()),
                    maxVisible = if (hasRampRate) 2 else 3,
                    compact = true,
                )
                if (hasRampRate) {
                    LiveRatePill(rateState = hudRate, accent = GameTheme.AmethystLight)
                }
            }
            if (hud.autoplay && ModId.AUTOPLAY !in marqueeMods) {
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
            HudCircleButton(
                icon = Icons.Rounded.Tune,
                contentDescription = stringResource(R.string.play_track_drawer_open),
                onClick = onOpenTrack,
            )
            if (hud.phase == Phase.PLAYING) {
                HudCircleButton(
                    icon = Icons.Rounded.Pause,
                    contentDescription = stringResource(R.string.play_paused_title),
                    onClick = onPause,
                )
            }
        }
        CleanWingsGaugeBar(hud = hud, settings = settings)
    }

    if (!showTrackDrawer && hud.combo > 0) {
        CleanWingsCombo(
            combo = hud.combo,
            modifier = Modifier
                .align(Alignment.CenterEnd)
                .padding(end = safe.end + 28.dp),
        )
    }
}

@Composable
private fun CleanWingsGaugeBar(hud: HudState, settings: PlayerSettings, modifier: Modifier = Modifier) {
    val isHard = hud.gaugeMode == "hard" || settings.gaugeRule == GaugeRule.Hard
    val fraction = if (isHard) {
        if (hud.lifeMax > 0) (hud.life.toFloat() / hud.lifeMax).coerceIn(0f, 1f) else 1f
    } else {
        (hud.gauge.toFloat() / hud.gaugeMax.coerceAtLeast(1)).coerceIn(0f, 1f)
    }
    val fillColor = if (isHard) {
        when {
            fraction > 0.40f -> Color(0xFF4BE08B)
            fraction >= 0.20f -> Color(0xFFF5B942)
            else -> GameTheme.DangerRed
        }
    } else if (hud.normalClear || fraction >= 0.70f) {
        GameTheme.GoldBright
    } else {
        GameTheme.LocalPinkLight
    }
    Column(
        modifier = modifier.width(136.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedHudText(
                text = stringResource(if (isHard) R.string.play_hud_life else R.string.play_hud_clear_gauge),
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                    fontSize = 10.sp,
                    letterSpacing = 1.sp,
                ),
                color = GameTheme.GoldBright.copy(alpha = 0.88f),
                strokeWidth = 1.6.dp,
                maxLines = 1,
            )
            OutlinedHudText(
                text = if (isHard) "${hud.life}" else "${(fraction * 100f).roundToInt()}%",
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                    fontSize = 10.sp,
                    fontFeatureSettings = "tnum",
                ),
                color = if (isHard) fillColor else GameTheme.Gold98,
                strokeWidth = 1.6.dp,
                maxLines = 1,
            )
        }
        Canvas(
            Modifier
                .fillMaxWidth()
                .height(7.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(Color(0xB8060A16), RoundedCornerShape(4.dp)),
        ) {
            if (fraction > 0f) {
                drawRoundRect(
                    color = fillColor,
                    size = Size(size.width * fraction, size.height),
                    cornerRadius = CornerRadius(size.height / 2f),
                )
            }
            if (!isHard) {
                val x = size.width * 0.70f
                drawLine(
                    color = GameTheme.Gold98.copy(alpha = 0.85f),
                    start = Offset(x, 0f),
                    end = Offset(x, size.height),
                    strokeWidth = 1.5.dp.toPx(),
                )
            }
        }
    }
}

@Composable
private fun CleanWingsCombo(combo: Int, modifier: Modifier = Modifier) {
    val scale = remember { Animatable(1f) }
    LaunchedEffect(combo) {
        if (combo > 0) {
            scale.snapTo(1.12f)
            scale.animateTo(1f, animationSpec = tween(durationMillis = 160))
        }
    }
    Column(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
            }
            .padding(horizontal = 14.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        OutlinedHudText(
            text = "COMBO",
            style = MaterialTheme.typography.labelMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontSize = 12.sp,
                letterSpacing = 2.sp,
            ),
            color = GameTheme.GoldBright,
            strokeWidth = 1.8.dp,
            maxLines = 1,
        )
        OutlinedHudText(
            text = combo.toString(),
            style = MaterialTheme.typography.headlineLarge.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontSize = 46.sp,
                fontFeatureSettings = "tnum",
            ),
            color = GameTheme.Gold98,
            strokeWidth = 3.dp,
            maxLines = 1,
        )
    }
}

@Composable
private fun HudCircleButton(icon: ImageVector, contentDescription: String, onClick: () -> Unit) {
    Surface(
        modifier = Modifier
            .size(34.dp)
            .clickable(onClick = onClick),
        shape = CircleShape,
        color = Color(0x94080C18),
    ) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Icon(
                imageVector = icon,
                contentDescription = contentDescription,
                tint = GameTheme.GoldBright,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}

/**
 * Live track-perspective drawer (Starlit Nocturne + champagne gold). Dragging sliders pushes
 * nativeSetPerspective immediately so the track behind the translucent scrim re-renders in real time.
 */
@Composable
private fun PlayTrackSettingsDrawer(
    visible: Boolean,
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    onClose: () -> Unit,
    onResumePlay: () -> Unit,
) {
    val landscape = isLandscapeScreen()
    val safe = screenSafePadding()
    Box(Modifier.fillMaxSize()) {
        AnimatedVisibility(
            visible = visible,
            enter = fadeIn(),
            exit = fadeOut(),
        ) {
            Box(
                Modifier
                    .fillMaxSize()
                    .background(Color(0x14060812))
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = onClose,
                    ),
            )
        }
        AnimatedVisibility(
            visible = visible,
            enter = slideInHorizontally { it } + fadeIn(),
            exit = slideOutHorizontally { it } + fadeOut(),
            modifier = Modifier.align(Alignment.CenterEnd),
        ) {
            val panelModifier = if (landscape) {
                Modifier.fillMaxWidth(0.42f).widthIn(min = 300.dp, max = 440.dp)
            } else {
                Modifier.fillMaxWidth(0.86f).widthIn(max = 380.dp)
            }
            Box(modifier = panelModifier.fillMaxHeight()) {
                val panelShape = RoundedCornerShape(topStart = 20.dp, bottomStart = 20.dp)
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(start = 16.dp)
                        .clip(panelShape)
                        .background(Brush.verticalGradient(listOf(Color(0xF5141B30), Color(0xFA0B0F1E))))
                        .border(0.75.dp, GameTheme.GoldDim.copy(alpha = 0.35f), panelShape),
                ) {
                    // Left champagne-gold vertical glow rail
                    Box(
                        Modifier
                            .fillMaxHeight()
                            .width(1.5.dp)
                            .background(
                                Brush.verticalGradient(
                                    listOf(
                                        GameTheme.Gold.copy(alpha = 0.15f),
                                        GameTheme.GoldBright,
                                        GameTheme.Gold,
                                        GameTheme.GoldBright,
                                        GameTheme.Gold.copy(alpha = 0.15f),
                                    ),
                                ),
                            ),
                    )
                    DrawerBody(
                        settings = settings,
                        onSettings = onSettings,
                        onClose = onClose,
                        onResumePlay = onResumePlay,
                        landscape = landscape,
                        safe = safe,
                        modifier = Modifier.weight(1f).fillMaxHeight(),
                    )
                }
                // Rounded pull handle on the left edge (mirrors a side grip).
                Box(
                    modifier = Modifier
                        .align(Alignment.CenterStart)
                        .width(24.dp)
                        .height(68.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFA141B30))
                        .border(1.dp, GameTheme.Gold, RoundedCornerShape(10.dp))
                        .clickable(onClick = onClose),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                        contentDescription = stringResource(R.string.common_close),
                        tint = GameTheme.GoldBright,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun DrawerBody(
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    onClose: () -> Unit,
    onResumePlay: () -> Unit,
    landscape: Boolean,
    safe: ScreenSafePadding,
    modifier: Modifier = Modifier,
) {
    val is3d = landscape && settings.tiltTrack && !settings.dualPlay && settings.trackTiltDeg > 0
    val tiltEnabled = settings.tiltTrack && !settings.dualPlay
    val tiltHint = when {
        settings.dualPlay -> stringResource(R.string.play_track_tilt_hint_dual)
        !landscape -> stringResource(R.string.play_track_tilt_hint_portrait)
        else -> null
    }
    Column(modifier = modifier.padding(end = safe.end)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 12.dp, end = if (landscape) 10.dp else 12.dp, top = safe.top + if (landscape) 4.dp else 8.dp, bottom = if (landscape) 4.dp else 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = stringResource(R.string.play_track_drawer_title),
                modifier = Modifier.weight(1f),
                style = MaterialTheme.typography.titleSmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                color = GameTheme.GoldBright,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            GameValuePill(
                text = if (is3d) "3D · ${settings.trackTiltDeg}°" else "2D",
                accent = GameTheme.GoldBright,
            )
            val resetShape = RoundedCornerShape(10.dp)
            Box(
                modifier = Modifier
                    .clip(resetShape)
                    .background(GameTheme.Gold.copy(alpha = 0.16f))
                    .clickable { onSettings(settings.resetTrackPerspective()) }
                    .padding(horizontal = 9.dp, vertical = 5.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = stringResource(R.string.play_track_reset),
                    color = GameTheme.GoldBright,
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                    maxLines = 1,
                )
            }
        }
        OrnamentDivider(Modifier.padding(horizontal = 12.dp))

        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 12.dp, vertical = if (landscape) 4.dp else 8.dp),
            verticalArrangement = Arrangement.spacedBy(if (landscape) 4.dp else 8.dp),
        ) {
            if (landscape) {
                if (!settings.dualPlay) {
                    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(
                            text = stringResource(R.string.settings_hud_layout_label),
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.SemiBold,
                            ),
                            color = GameTheme.InkLight,
                            maxLines = 1,
                        )
                        GameSegmentedControl(
                            options = PlayHudLayout.entries.map { layout ->
                                layout to stringResource(layout.labelRes)
                            },
                            selected = settings.playHudLayout,
                            onSelect = { layout -> onSettings(settings.copy(playHudLayout = layout)) },
                        )
                    }
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color(0x4413172A))
                        .clickable(enabled = !settings.dualPlay, role = Role.Switch) { onSettings(settings.copy(tiltTrack = !settings.tiltTrack)) }
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.play_track_tilt_toggle),
                        style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.SemiBold),
                        color = GameTheme.InkLight,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    tiltHint?.let { hint ->
                        Text(
                            text = hint,
                            style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                            color = GameTheme.OpponentBlueLight,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    GameToggleSwitch(
                        checked = settings.tiltTrack,
                        onCheckedChange = { next -> onSettings(settings.copy(tiltTrack = next)) },
                        enabled = !settings.dualPlay,
                    )
                }
                DrawerCompactSliderRow(
                    icon = Icons.AutoMirrored.Rounded.TrendingUp,
                    title = stringResource(R.string.play_track_tilt_angle),
                    valueText = "${settings.trackTiltDeg}°",
                    value = settings.trackTiltDeg.toFloat(),
                    onValueChange = { raw ->
                        val next = raw.roundToInt().coerceIn(PlayerSettings.TRACK_TILT_MIN, PlayerSettings.TRACK_TILT_MAX)
                        onSettings(settings.copy(trackTiltDeg = next))
                    },
                    valueRange = PlayerSettings.TRACK_TILT_MIN.toFloat()..PlayerSettings.TRACK_TILT_MAX.toFloat(),
                    steps = PlayerSettings.TRACK_TILT_MAX - PlayerSettings.TRACK_TILT_MIN - 1,
                    enabled = tiltEnabled,
                )
                DrawerCompactSliderRow(
                    icon = Icons.Rounded.ClearAll,
                    title = stringResource(R.string.play_track_lane_cover),
                    valueText = "${settings.laneCoverPercent}%",
                    value = settings.laneCoverPercent.toFloat(),
                    onValueChange = { raw ->
                        val next = raw.roundToInt().coerceIn(PlayerSettings.LANE_COVER_MIN, PlayerSettings.LANE_COVER_MAX)
                        onSettings(settings.copy(laneCoverPercent = next))
                    },
                    valueRange = PlayerSettings.LANE_COVER_MIN.toFloat()..PlayerSettings.LANE_COVER_MAX.toFloat(),
                    steps = PlayerSettings.LANE_COVER_MAX - PlayerSettings.LANE_COVER_MIN - 1,
                )
                DrawerCompactSliderRow(
                    icon = Icons.Rounded.AspectRatio,
                    title = stringResource(R.string.play_track_scene_scale),
                    valueText = String.format(Locale.ROOT, "%.2f×", settings.sceneScale),
                    value = settings.sceneScale,
                    onValueChange = { raw ->
                        val next = (raw * 100f).roundToInt() / 100f
                        onSettings(
                            settings.copy(
                                sceneScale = next.coerceIn(PlayerSettings.SCENE_SCALE_MIN, PlayerSettings.SCENE_SCALE_MAX),
                            ),
                        )
                    },
                    valueRange = PlayerSettings.SCENE_SCALE_MIN..PlayerSettings.SCENE_SCALE_MAX,
                    steps = 74,
                )
            } else {
                GameSettingToggleRow(
                    title = stringResource(R.string.play_track_tilt_toggle),
                    checked = settings.tiltTrack,
                    onCheckedChange = { next -> onSettings(settings.copy(tiltTrack = next)) },
                    hint = tiltHint,
                    modifier = Modifier
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color(0x4413172A))
                        .padding(horizontal = 9.dp, vertical = 7.dp),
                )
                GameSettingRow(
                    icon = Icons.AutoMirrored.Rounded.TrendingUp,
                    accent = GameTheme.Gold,
                    title = stringResource(R.string.play_track_tilt_angle),
                    trailing = {
                        GameValuePill(text = "${settings.trackTiltDeg}°", accent = GameTheme.GoldBright)
                    },
                    bottomContent = {
                        GameSlider(
                            value = settings.trackTiltDeg.toFloat(),
                            onValueChange = { raw ->
                                val next = raw.roundToInt().coerceIn(PlayerSettings.TRACK_TILT_MIN, PlayerSettings.TRACK_TILT_MAX)
                                onSettings(settings.copy(trackTiltDeg = next))
                            },
                            valueRange = PlayerSettings.TRACK_TILT_MIN.toFloat()..PlayerSettings.TRACK_TILT_MAX.toFloat(),
                            steps = PlayerSettings.TRACK_TILT_MAX - PlayerSettings.TRACK_TILT_MIN - 1,
                            enabled = tiltEnabled,
                        )
                    },
                )
                GameSettingRow(
                    icon = Icons.Rounded.ClearAll,
                    accent = GameTheme.Gold,
                    title = stringResource(R.string.play_track_lane_cover),
                    trailing = {
                        GameValuePill(text = "${settings.laneCoverPercent}%", accent = GameTheme.GoldBright)
                    },
                    bottomContent = {
                        GameSlider(
                            value = settings.laneCoverPercent.toFloat(),
                            onValueChange = { raw ->
                                val next = raw.roundToInt().coerceIn(PlayerSettings.LANE_COVER_MIN, PlayerSettings.LANE_COVER_MAX)
                                onSettings(settings.copy(laneCoverPercent = next))
                            },
                            valueRange = PlayerSettings.LANE_COVER_MIN.toFloat()..PlayerSettings.LANE_COVER_MAX.toFloat(),
                            steps = PlayerSettings.LANE_COVER_MAX - PlayerSettings.LANE_COVER_MIN - 1,
                        )
                    },
                )
                GameSettingRow(
                    icon = Icons.Rounded.AspectRatio,
                    accent = GameTheme.Gold,
                    title = stringResource(R.string.play_track_scene_scale),
                    trailing = {
                        GameValuePill(
                            text = String.format(Locale.ROOT, "%.2f×", settings.sceneScale),
                            accent = GameTheme.GoldBright,
                        )
                    },
                    bottomContent = {
                        GameSlider(
                            value = settings.sceneScale,
                            onValueChange = { raw ->
                                val next = (raw * 100f).roundToInt() / 100f
                                onSettings(
                                    settings.copy(
                                        sceneScale = next.coerceIn(PlayerSettings.SCENE_SCALE_MIN, PlayerSettings.SCENE_SCALE_MAX),
                                    ),
                                )
                            },
                            valueRange = PlayerSettings.SCENE_SCALE_MIN..PlayerSettings.SCENE_SCALE_MAX,
                            steps = 74,
                        )
                    },
                )
            }
            DrawerBackgroundSection(settings = settings, onSettings = onSettings)
        }

        OrnamentDivider(Modifier.padding(horizontal = 12.dp))
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 12.dp, end = 12.dp, top = if (landscape) 5.dp else 8.dp, bottom = safe.bottom + if (landscape) 5.dp else 8.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            GameGlassButton(
                label = stringResource(R.string.play_track_pause_menu),
                onClick = onClose,
                modifier = Modifier.weight(1f),
                tone = GlassTone.GoldOutline,
                height = if (landscape) 34.dp else 38.dp,
                corner = if (landscape) 17.dp else 19.dp,
            )
            GameGlassButton(
                label = stringResource(R.string.play_track_resume_play),
                onClick = onResumePlay,
                modifier = Modifier.weight(1f),
                tone = GlassTone.Amethyst,
                icon = Icons.Rounded.PlayArrow,
                height = if (landscape) 34.dp else 38.dp,
                corner = if (landscape) 17.dp else 19.dp,
            )
        }
    }
}

@Composable
private fun DrawerBackgroundSection(
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
 ) {
    GameSettingToggleRow(
        title = stringResource(R.string.settings_cover_background),
        checked = settings.coverBackgroundEnabled,
        onCheckedChange = { next -> onSettings(settings.copy(coverBackgroundEnabled = next)) },
        modifier = Modifier
            .clip(RoundedCornerShape(12.dp))
            .background(Color(0x4413172A))
            .padding(horizontal = 9.dp, vertical = 4.dp),
    )
    DrawerCompactSliderRow(
        icon = Icons.Rounded.WbSunny,
        title = stringResource(R.string.settings_bg_brightness),
        valueText = "${(settings.bgBrightness * 100f).roundToInt()}%",
        value = settings.bgBrightness,
        onValueChange = { raw ->
            val next = raw.coerceIn(PlayerSettings.BG_BRIGHTNESS_MIN, PlayerSettings.BG_BRIGHTNESS_MAX)
            onSettings(settings.copy(bgBrightness = next))
        },
        valueRange = PlayerSettings.BG_BRIGHTNESS_MIN..PlayerSettings.BG_BRIGHTNESS_MAX,
    )
    DrawerCompactSliderRow(
        icon = Icons.Rounded.BlurOn,
        title = stringResource(R.string.settings_bg_blur),
        valueText = "${settings.bgBlur}",
        value = settings.bgBlur.toFloat(),
        onValueChange = { raw ->
            val next = raw.roundToInt().coerceIn(PlayerSettings.BG_BLUR_MIN, PlayerSettings.BG_BLUR_MAX)
            if (next != settings.bgBlur) onSettings(settings.copy(bgBlur = next))
        },
        valueRange = PlayerSettings.BG_BLUR_MIN.toFloat()..PlayerSettings.BG_BLUR_MAX.toFloat(),
        steps = PlayerSettings.BG_BLUR_MAX - PlayerSettings.BG_BLUR_MIN - 1,
        enabled = settings.coverBackgroundEnabled,
    )
    DrawerCompactSliderRow(
        icon = Icons.Rounded.Opacity,
        title = stringResource(R.string.settings_stage_opacity),
        valueText = "${(settings.stageOpacity * 100f).roundToInt()}%",
        value = settings.stageOpacity,
        onValueChange = { raw ->
            val next = raw.coerceIn(PlayerSettings.STAGE_OPACITY_MIN, PlayerSettings.STAGE_OPACITY_MAX)
            onSettings(settings.copy(stageOpacity = next))
        },
        valueRange = PlayerSettings.STAGE_OPACITY_MIN..PlayerSettings.STAGE_OPACITY_MAX,
    )
}
@Composable
private fun DrawerCompactSliderRow(
    icon: ImageVector,
    title: String,
    valueText: String,
    value: Float,
    onValueChange: (Float) -> Unit,
    valueRange: ClosedFloatingPointRange<Float>,
    steps: Int = 0,
    enabled: Boolean = true,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(Color(0x4413172A))
            .padding(horizontal = 8.dp, vertical = 2.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = GameTheme.GoldBright,
                modifier = Modifier.size(15.dp),
            )
            Text(
                text = title,
                style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.SemiBold),
                color = GameTheme.InkLight,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(start = 6.dp),
            )
            GameValuePill(text = valueText, accent = GameTheme.GoldBright)
        }
        GameSlider(
            value = value,
            onValueChange = onValueChange,
            valueRange = valueRange,
            steps = steps,
            enabled = enabled,
            modifier = Modifier.height(26.dp),
        )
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

    val heroHeader: @Composable () -> Unit = {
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
    }

    val modSummary: @Composable () -> Unit = {
        if (settings.mods.anyEnabled || settings.infiniteJustReflec) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color(0x73131A2B))
                    .border(0.75.dp, GameTheme.GoldDim.copy(alpha = 0.45f), RoundedCornerShape(12.dp))
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .clickable {
                            onSelectTab(ReadyTab.Mods)
                            sfx?.play("cycle")
                        }
                        .horizontalScroll(rememberScrollState()),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    if (settings.mods.anyEnabled) {
                        ActiveModBadges(
                            mods = settings.mods.orderedEnabled(),
                            config = settings.mods,
                            maxVisible = 8,
                            compact = true,
                        )
                    }
                    if (settings.infiniteJustReflec) {
                        ModBadgePill(text = "∞ JR", accent = GameTheme.AmethystLight, compact = true)
                    }
                }
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    GameValuePill(
                        text = stringResource(R.string.play_ready_unranked_tag),
                        accent = GameTheme.LocalPinkLight,
                    )
                    Spacer(Modifier.weight(1f))
                    if (settings.mods.anyEnabled) {
                        GameGlassButton(
                            label = stringResource(R.string.mod_clear_all),
                            tone = GlassTone.GoldOutline,
                            height = 28.dp,
                            corner = 14.dp,
                            icon = Icons.Rounded.ClearAll,
                            iconSize = 12.dp,
                            onClick = {
                                onSettings(settings.withMods(settings.mods.clearAll()))
                                onReload()
                                sfx?.play("cycle")
                            },
                        )
                    }
                }
            }
        }
    }

    val tabBar: @Composable (Dp) -> Unit = { vPad ->
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Color(0x66131A2B)), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            ReadyTab.entries.forEach { tab ->
                val selected = selectedTab == tab
                val label = when (tab) {
                    ReadyTab.Basics -> stringResource(R.string.play_ready_tab_overview)
                    ReadyTab.Mods -> if (settings.mods.anyEnabled) {
                        stringResource(R.string.play_ready_tab_mods_count, settings.mods.enabled.size)
                    } else {
                        stringResource(R.string.play_ready_tab_mods)
                    }
                    ReadyTab.RivalTiming -> stringResource(R.string.play_ready_tab_rival_timing)
                }
                Box(
                    Modifier.weight(1f)
                        .clip(RoundedCornerShape(10.dp))
                        .background(if (selected) Brush.horizontalGradient(listOf(GameTheme.LocalPink, GameTheme.LocalPinkLight)) else Brush.verticalGradient(listOf(Color.Transparent, Color.Transparent)))
                        .clickable(role = Role.Tab) {
                            onSelectTab(tab)
                            sfx?.play("cycle")
                        }
                        .padding(vertical = vPad, horizontal = 4.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        label,
                        style = MaterialTheme.typography.labelMedium.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                        color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                        maxLines = 1,
                    )
                }
            }
        }
    }

    val tabContent: @Composable ColumnScope.() -> Unit = {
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
    }

    val bottomActions: @Composable (Boolean) -> Unit = { compact ->
        // Bottom Action Row: Back (Sapphire) + Start (Amethyst DECIDE skin)
        Row(
            Modifier.fillMaxWidth().padding(top = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (closeBtnArt != null) {
                Box(
                    Modifier
                        .then(if (compact) Modifier.width(78.dp) else Modifier.width(110.dp))
                        .height(if (compact) 44.dp else 50.dp)
                        .clickable(onClick = onBack),
                    contentAlignment = Alignment.Center,
                ) {
                    HorizontalNinePatchImage(
                        bitmap = closeBtnArt,
                        modifier = Modifier.fillMaxSize(),
                    )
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
                    height = if (compact) 44.dp else 48.dp,
                    modifier = Modifier.width(if (compact) 78.dp else 108.dp),
                )
            }
            if (compact) {
                val decideShape = RoundedCornerShape(14.dp)
                Box(
                    Modifier
                        .weight(1f)
                        .height(44.dp)
                        .then(if (decideBtnArt != null) Modifier else Modifier.clip(decideShape))
                        .clickable(onClick = onPlay),
                    contentAlignment = Alignment.Center,
                ) {
                    if (decideBtnArt != null) {
                        HorizontalNinePatchImage(
                            bitmap = decideBtnArt,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Box(
                            Modifier
                                .fillMaxSize()
                                .clip(decideShape)
                                .background(
                                    Brush.verticalGradient(
                                        listOf(GameTheme.AmethystLight, GameTheme.AmethystCore, GameTheme.AmethystDeep),
                                    ),
                                ),
                        )
                    }
                    Text(
                        stringResource(R.string.play_ready_start),
                        style = MaterialTheme.typography.titleMedium.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                            fontStyle = FontStyle.Italic,
                            shadow = Shadow(color = Color(0xCC0B0F1E), offset = androidx.compose.ui.geometry.Offset(0f, 2f), blurRadius = 6f),
                        ),
                        color = GameTheme.Gold98,
                        maxLines = 1,
                    )
                }
            } else {
                GameSkinButton(
                    label = stringResource(R.string.play_ready_start),
                    onClick = onPlay,
                    base = decideBtnArt,
                    modifier = Modifier.weight(1f).height(56.dp),
                )
            }
        }
    }

    val skipToggle: @Composable () -> Unit = {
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

    if (!isLandscapeScreen()) {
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
                heroHeader()
                modSummary()
                OrnamentDivider()
                tabBar(11.dp)
                tabContent()
                bottomActions(false)
                skipToggle()
            }
        }
        return
    }

    val safe = screenSafePadding()
    val maxPanelH = (LocalConfiguration.current.screenHeightDp.dp - safe.top - safe.bottom - 16.dp)
        .coerceAtLeast(260.dp)
    Box(
        modifier
            .fillMaxWidth(0.94f)
            .widthIn(max = 820.dp)
            .heightIn(max = maxPanelH)
            .goldFrame(corner = 20.dp),
    ) {
        Row(Modifier.fillMaxWidth().fillMaxHeight()) {
            // Left dock: hero + mod summary scroll, skip toggle, fixed back + DECIDE footer.
            Column(
                Modifier
                    .weight(0.36f)
                    .fillMaxHeight()
                    .padding(start = 14.dp, end = 12.dp, top = 12.dp, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .fadingVerticalScroll(),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    heroHeader()
                    modSummary()
                    skipToggle()
                }
                bottomActions(true)
            }

            Box(
                Modifier
                    .width(1.dp)
                    .fillMaxHeight()
                    .background(
                        Brush.verticalGradient(
                            listOf(
                                Color.Transparent,
                                GameTheme.GoldDim.copy(alpha = 0.65f),
                                Color.Transparent,
                            ),
                        ),
                    ),
            )

            // Right pane: fixed 3-tab strip above an independent scrolling tab body.
            Column(Modifier.weight(0.64f).fillMaxHeight()) {
                Box(Modifier.padding(start = 14.dp, end = 14.dp, top = 12.dp)) {
                    tabBar(7.dp)
                }
                Column(
                    Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .fadingVerticalScroll()
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    tabContent()
                }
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
    GameSettingRow(
        icon = icon,
        accent = accent,
        title = title,
        hint = hint,
        onClick = { onCheckedChange(!checked) },
        clickRole = Role.Switch,
        trailing = { GameToggleSwitch(checked = checked, onCheckedChange = onCheckedChange) },
    )
}

@Composable
private fun ReadyModCard(
    title: String,
    accent: Color? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            if (accent != null) {
                Box(
                    Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(accent),
                )
            }
            Text(
                title,
                style = MaterialTheme.typography.titleMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                ),
                color = GameTheme.GoldBright,
            )
        }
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
    columns: Int = 3,
) {
    var detailSpec by remember { mutableStateOf<ReadyModSpec?>(null) }
    var detailMod by remember { mutableStateOf<ModId?>(null) }
    var lastRemoved by remember { mutableStateOf<List<ModId>>(emptyList()) }

    fun applyMods(next: ModConfig, removed: List<ModId> = emptyList()) {
        lastRemoved = removed
        onSettings(settings.withMods(next))
    }

    fun toggleMod(mod: ModId) {
        val (next, removed) = settings.mods.toggle(mod)
        applyMods(next, removed.toList())
        onReload()
        sfx?.play("cycle")
    }

    val statusText = when {
        lastRemoved.isNotEmpty() -> stringResource(R.string.mod_conflict_replaced, joinModNames(lastRemoved))
        settings.mods.anyEnabled -> stringResource(R.string.mod_unranked_notice)
        else -> stringResource(R.string.play_ready_mod_detail_hint)
    }
    val statusColor = when {
        lastRemoved.isNotEmpty() -> GameTheme.GoldBright
        settings.mods.anyEnabled -> GameTheme.LocalPinkLight
        else -> GameTheme.InkMuted
    }
    Box(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(Color(0x66141C34))
            .border(
                width = 0.75.dp,
                color = if (lastRemoved.isNotEmpty()) GameTheme.GoldBright.copy(alpha = 0.55f) else GameTheme.GoldDim.copy(alpha = 0.35f),
                shape = RoundedCornerShape(10.dp),
            )
            .padding(horizontal = 10.dp, vertical = 7.dp),
    ) {
        Text(
            statusText,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = GameSerif,
                fontWeight = if (lastRemoved.isNotEmpty()) FontWeight.SemiBold else FontWeight.Normal,
                lineHeight = 15.sp,
            ),
            color = statusColor,
        )
    }

    if (settings.mods.activeRateMod != null) {
        ReadyRateConsole(
            mods = settings.mods,
            onModsChange = { next ->
                applyMods(next)
                onReload()
            },
            sfx = sfx,
        )
    }

    ModCategory.entries.forEach { category ->
        val categoryMods = ModId.entries.filter { it.category == category }
        if (categoryMods.isNotEmpty()) {
            ReadyModCard(title = stringResource(category.labelRes), accent = category.accentColor()) {
                GameTileGrid(items = categoryMods, columns = columns) { mod, tileModifier ->
                    ModIdTile(
                        mod = mod,
                        config = settings.mods,
                        onToggle = { toggleMod(mod) },
                        onLongClick = { detailMod = mod },
                        modifier = tileModifier,
                    )
                }
            }
        }
    }

    val tweaks = listOf(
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
        title = stringResource(R.string.play_ready_mods_group_tweaks),
        mods = tweaks,
        columns = columns,
        onShowDetail = { detailSpec = it },
    )

    detailSpec?.let { spec ->
        GameModalDialog(
            onDismissRequest = { detailSpec = null },
            title = spec.title,
            subtitle = stringResource(
                if (spec.checked) R.string.play_ready_mod_enabled else R.string.play_ready_mod_disabled,
            ),
            actions = {
                GameGlassButton(
                    label = stringResource(R.string.common_close),
                    tone = GlassTone.Sapphire,
                    height = 38.dp,
                    onClick = { detailSpec = null },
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

    detailMod?.let { mod ->
        val enabled = mod in settings.mods.enabled
        val conflicts = ModId.entries.filter { it in mod.conflictsWith() }
        GameModalDialog(
            onDismissRequest = { detailMod = null },
            title = stringResource(mod.nameRes),
            subtitle = stringResource(mod.category.labelRes) + " · " + stringResource(
                if (enabled) R.string.play_ready_mod_enabled else R.string.play_ready_mod_disabled,
            ),
            actions = {
                GameGlassButton(
                    label = stringResource(R.string.common_close),
                    tone = GlassTone.Sapphire,
                    height = 38.dp,
                    onClick = { detailMod = null },
                )
                GameGlassButton(
                    label = stringResource(if (enabled) R.string.mod_toggle_disable else R.string.mod_toggle_enable),
                    tone = if (enabled) GlassTone.GoldOutline else GlassTone.Amethyst,
                    height = 38.dp,
                    onClick = { toggleMod(mod) },
                )
            },
        ) {
            Text(
                stringResource(mod.descRes),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif, lineHeight = 20.sp),
                color = GameTheme.InkLight,
            )
            if (conflicts.isNotEmpty()) {
                Text(
                    stringResource(R.string.mod_conflict_list, joinModNames(conflicts)),
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif, lineHeight = 18.sp),
                    color = GameTheme.LocalPinkLight,
                )
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                GameValuePill(
                    text = stringResource(R.string.play_ready_unranked_tag),
                    accent = GameTheme.LocalPinkLight,
                )
                GameValuePill(
                    text = stringResource(if (enabled) R.string.play_ready_mod_enabled else R.string.play_ready_mod_disabled),
                    accent = if (enabled) GameTheme.GoldBright else GameTheme.InkMuted,
                )
                if (mod.isRate) {
                    GameValuePill(
                        text = stringResource(
                            if (settings.mods.isPitchPreserved(mod)) R.string.mod_pitch_preserve else R.string.mod_pitch_follow,
                        ),
                        accent = GameTheme.SapphireLight,
                    )
                }
            }
            if (mod.isRate) {
                val summary = settings.mods.rateSummary(mod)
                if (summary != null) {
                    Text(
                        stringResource(R.string.mod_rate_value, summary.removeSuffix("×")),
                        style = MaterialTheme.typography.labelMedium.copy(
                            fontFamily = GameSerif,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = GameTheme.GoldBright,
                    )
                }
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
    columns: Int = 3,
    onShowDetail: (ReadyModSpec) -> Unit,
) {
    ReadyModCard(title = title) {
        GameTileGrid(items = mods, columns = columns) { spec, tileModifier ->
            ReadyModTile(
                spec = spec,
                modifier = tileModifier,
                onLongClick = { onShowDetail(spec) },
            )
        }
    }
}

@Composable
private fun ReadyModTile(
    spec: ReadyModSpec,
    modifier: Modifier = Modifier,
    onLongClick: () -> Unit,
) {
    GameToggleTile(
        icon = spec.icon,
        title = spec.title,
        active = spec.checked,
        accent = GameTheme.LocalPinkLight,
        onToggle = spec.onToggle,
        onLongClick = onLongClick,
        modifier = modifier,
        footerBadge = spec.badge,
    )
}

@Composable
internal fun ActiveModBadges(
    mods: List<ModId>,
    config: ModConfig? = null,
    rateLabel: String? = null,
    maxVisible: Int = 4,
    compact: Boolean = true,
    modifier: Modifier = Modifier,
) {
    if (mods.isEmpty()) return
    val visible = mods.take(maxVisible.coerceAtLeast(0))
    val overflow = mods.size - visible.size
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(if (compact) 3.dp else 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        visible.forEach { mod ->
            val label = when {
                mod.isRate && rateLabel != null -> "${mod.code} $rateLabel"
                mod.isRate && config != null -> config.rateSummary(mod)?.let { "${mod.code} $it" } ?: mod.code
                config != null -> config.badgeLabel(mod)
                else -> mod.code
            }
            ModBadgePill(text = label, accent = modAccent(mod), compact = compact)
        }
        if (overflow > 0) {
            ModBadgePill(text = "+$overflow", accent = GameTheme.Gold, compact = compact)
        }
    }
}

@Composable
private fun LiveRatePill(rateState: androidx.compose.runtime.State<Double>, accent: Color) {
    val rate = rateState.value
    ModBadgePill(
        text = String.format(Locale.ROOT, "%.2f×", rate),
        accent = accent,
        compact = true,
    )
}

@Composable
private fun ModBadgePill(text: String, accent: Color, compact: Boolean) {
    val shape = RoundedCornerShape(if (compact) 6.dp else 8.dp)
    Box(
        Modifier
            .clip(shape)
            .background(Color(0xCC0B0F1E), shape)
            .border(if (compact) 0.7.dp else 0.9.dp, accent.copy(alpha = 0.85f), shape)
            .padding(
                horizontal = if (compact) 5.dp else 7.dp,
                vertical = if (compact) 1.5.dp else 2.5.dp,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            style = MaterialTheme.typography.labelSmall.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontSize = if (compact) 9.sp else 10.sp,
                fontFeatureSettings = "tnum",
            ),
            color = GameTheme.Gold98,
            maxLines = 1,
        )
    }
}

private fun modAccent(mod: ModId): Color = mod.category.accentColor()

private fun modIcon(mod: ModId): ImageVector = when (mod) {
    ModId.EASY -> Icons.Rounded.Mood
    ModId.HALF_TIME -> Icons.Rounded.SlowMotionVideo
    ModId.DOUBLE_TIME -> Icons.Rounded.FastForward
    ModId.NIGHTCORE -> Icons.Rounded.AutoAwesome
    ModId.HARD_ROCK -> Icons.Rounded.FitnessCenter
    ModId.SUDDEN_DEATH -> Icons.Rounded.Warning
    ModId.PERFECT -> Icons.Rounded.Verified
    ModId.HIDDEN -> Icons.Rounded.VisibilityOff
    ModId.INVISIBLE -> Icons.Rounded.BlurOn
    ModId.FLASHLIGHT -> Icons.Rounded.FlashlightOn
    ModId.AUTOPLAY -> Icons.Rounded.AutoMode
    ModId.RELAX -> Icons.Rounded.SelfImprovement
    ModId.CUSTOM_SPEED -> Icons.Rounded.Speed
    ModId.MUTED -> Icons.AutoMirrored.Rounded.VolumeOff
    ModId.SYNESTHESIA -> Icons.Rounded.Palette
    ModId.WIND_UP -> Icons.AutoMirrored.Rounded.TrendingUp
    ModId.WIND_DOWN -> Icons.AutoMirrored.Rounded.TrendingDown
}

@Composable
private fun joinModNames(mods: List<ModId>): String {
    var result = ""
    for (mod in mods) {
        if (result.isNotEmpty()) result += ", "
        result += stringResource(mod.nameRes)
    }
    return result
}

@Composable
private fun ModIdTile(
    mod: ModId,
    config: ModConfig,
    onToggle: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val active = mod in config.enabled
    val conflict = !active && config.conflictsFor(mod).isNotEmpty()
    val accent = modAccent(mod)
    GameToggleTile(
        icon = modIcon(mod),
        title = stringResource(mod.nameRes),
        active = active,
        accent = accent,
        onToggle = onToggle,
        onLongClick = onLongClick,
        modifier = modifier,
        dimmed = conflict,
        topStartBadge = if (conflict) {
            {
                Box(
                    Modifier
                        .clip(RoundedCornerShape(5.dp))
                        .background(Color(0xCC3A1520))
                        .border(0.6.dp, GameTheme.LocalPinkLight.copy(alpha = 0.7f), RoundedCornerShape(5.dp))
                        .padding(2.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.SwapHoriz,
                        contentDescription = stringResource(R.string.mod_conflict_label),
                        tint = GameTheme.LocalPinkLight,
                        modifier = Modifier.size(11.dp),
                    )
                }
            }
        } else {
            null
        },
        topEndBadge = {
            Box(
                Modifier
                    .clip(RoundedCornerShape(5.dp))
                    .background(accent.copy(alpha = if (active) 0.85f else 0.45f))
                    .padding(horizontal = 4.dp, vertical = 1.dp),
            ) {
                Text(
                    mod.code,
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontFamily = GameSerif,
                        fontWeight = FontWeight.Bold,
                        fontSize = 8.sp,
                    ),
                    color = if (active) GameTheme.Gold98 else GameTheme.InkMuted,
                )
            }
        },
        subLabel = if (active && mod.isRate) config.compactRateSummary(mod) else null,
    )
}

@Composable
private fun ReadyRateConsole(
    mods: ModConfig,
    onModsChange: (ModConfig) -> Unit,
    sfx: SfxPlayer?,
) {
    val mod = mods.activeRateMod ?: return
    val accent = modAccent(mod)
    ReadyModCard(title = stringResource(R.string.mod_rate_console_title), accent = accent) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .background(accent.copy(alpha = 0.35f))
                    .border(0.75.dp, accent.copy(alpha = 0.8f), RoundedCornerShape(6.dp))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            ) {
                Text(
                    mod.code,
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                    color = GameTheme.Gold98,
                )
            }
            Text(
                stringResource(mod.nameRes),
                style = MaterialTheme.typography.titleSmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                color = GameTheme.GoldBright,
                modifier = Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            GameGlassButton(
                label = stringResource(R.string.mod_rate_reset),
                tone = GlassTone.GoldOutline,
                height = 30.dp,
                corner = 15.dp,
                onClick = {
                    onModsChange(mods.resetRateDefaults(mod))
                    sfx?.play("cycle")
                },
            )
        }
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            GameValuePill(
                text = stringResource(if (mods.isPitchPreserved(mod)) R.string.mod_pitch_preserve else R.string.mod_pitch_follow),
                accent = if (mods.isPitchPreserved(mod)) GameTheme.SapphireLight else GameTheme.AmethystLight,
            )
            if (mod == ModId.WIND_UP || mod == ModId.WIND_DOWN) {
                val rangeText = if (mod == ModId.WIND_UP) {
                    String.format(Locale.ROOT, "%.2f× → %.2f×", mods.windUpInitial, mods.windUpFinal)
                } else {
                    String.format(Locale.ROOT, "%.2f× → %.2f×", mods.windDownInitial, mods.windDownFinal)
                }
                GameValuePill(text = rangeText, accent = accent)
            }
        }
        when (mod) {
            ModId.HALF_TIME -> RateAdjusterRow(
                value = mods.halfTimeRate,
                valueText = stringResource(R.string.mod_rate_value, String.format(Locale.ROOT, "%.2f", mods.halfTimeRate)),
                range = ModConfig.HALF_TIME_MIN..ModConfig.HALF_TIME_MAX,
                onValue = { onModsChange(mods.withHalfTimeRate(it)) },
                onStep = { delta -> onModsChange(mods.withHalfTimeRate(mods.halfTimeRate + delta)) },
                sfx = sfx,
            )
            ModId.DOUBLE_TIME -> RateAdjusterRow(
                value = mods.doubleTimeRate,
                valueText = stringResource(R.string.mod_rate_value, String.format(Locale.ROOT, "%.2f", mods.doubleTimeRate)),
                range = ModConfig.SPEED_MIN..ModConfig.SPEED_MAX,
                onValue = { onModsChange(mods.withDoubleTimeRate(it)) },
                onStep = { delta -> onModsChange(mods.withDoubleTimeRate(mods.doubleTimeRate + delta)) },
                sfx = sfx,
            )
            ModId.NIGHTCORE -> RateAdjusterRow(
                value = mods.nightcoreRate,
                valueText = stringResource(R.string.mod_rate_value, String.format(Locale.ROOT, "%.2f", mods.nightcoreRate)),
                range = ModConfig.SPEED_MIN..ModConfig.SPEED_MAX,
                onValue = { onModsChange(mods.withNightcoreRate(it)) },
                onStep = { delta -> onModsChange(mods.withNightcoreRate(mods.nightcoreRate + delta)) },
                sfx = sfx,
            )
            ModId.CUSTOM_SPEED -> RateAdjusterRow(
                value = mods.customSpeedRate,
                valueText = stringResource(R.string.mod_rate_value, String.format(Locale.ROOT, "%.2f", mods.customSpeedRate)),
                range = ModConfig.RATE_MIN..ModConfig.RATE_MAX,
                onValue = { onModsChange(mods.withCustomSpeedRate(it)) },
                onStep = { delta -> onModsChange(mods.withCustomSpeedRate(mods.customSpeedRate + delta)) },
                sfx = sfx,
            )
            ModId.WIND_UP -> {
                RateAdjusterRow(
                    label = stringResource(R.string.mod_rate_initial),
                    value = mods.windUpInitial,
                    valueText = String.format(Locale.ROOT, "%.2f×", mods.windUpInitial),
                    range = 0.50f..((mods.windUpFinal - 0.01f).coerceAtLeast(0.50f)),
                    onValue = { onModsChange(mods.withWindUp(it, mods.windUpFinal)) },
                    onStep = { delta -> onModsChange(mods.withWindUp(mods.windUpInitial + delta, mods.windUpFinal)) },
                    sfx = sfx,
                )
                RateAdjusterRow(
                    label = stringResource(R.string.mod_rate_final),
                    value = mods.windUpFinal,
                    valueText = String.format(Locale.ROOT, "%.2f×", mods.windUpFinal),
                    range = ((mods.windUpInitial + 0.01f).coerceAtMost(2.00f))..2.00f,
                    onValue = { onModsChange(mods.withWindUp(mods.windUpInitial, it)) },
                    onStep = { delta -> onModsChange(mods.withWindUp(mods.windUpInitial, mods.windUpFinal + delta)) },
                    sfx = sfx,
                )
            }
            ModId.WIND_DOWN -> {
                RateAdjusterRow(
                    label = stringResource(R.string.mod_rate_initial),
                    value = mods.windDownInitial,
                    valueText = String.format(Locale.ROOT, "%.2f×", mods.windDownInitial),
                    range = ((mods.windDownFinal + 0.01f).coerceAtMost(2.00f))..2.00f,
                    onValue = { onModsChange(mods.withWindDown(it, mods.windDownFinal)) },
                    onStep = { delta -> onModsChange(mods.withWindDown(mods.windDownInitial + delta, mods.windDownFinal)) },
                    sfx = sfx,
                )
                RateAdjusterRow(
                    label = stringResource(R.string.mod_rate_final),
                    value = mods.windDownFinal,
                    valueText = String.format(Locale.ROOT, "%.2f×", mods.windDownFinal),
                    range = 0.50f..((mods.windDownInitial - 0.01f).coerceAtLeast(0.50f)),
                    onValue = { onModsChange(mods.withWindDown(mods.windDownInitial, it)) },
                    onStep = { delta -> onModsChange(mods.withWindDown(mods.windDownInitial, mods.windDownFinal + delta)) },
                    sfx = sfx,
                )
            }
            else -> Unit
        }
    }
}

/** Shared rate stepper + readout + slider scaffold used by both constant and ramp rate mods. */
@Composable
private fun RateAdjusterRow(
    value: Float,
    valueText: String,
    range: ClosedFloatingPointRange<Float>,
    onValue: (Float) -> Unit,
    onStep: (Float) -> Unit,
    sfx: SfxPlayer?,
    label: String? = null,
) {
    val buttonHeight = if (label == null) 36.dp else 34.dp
    val buttonWidth = if (label == null) 44.dp else 42.dp
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (label != null) {
                Text(
                    label,
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.SemiBold),
                    color = GameTheme.InkLight,
                    modifier = Modifier.weight(1f),
                )
            }
            GameGlassButton(
                label = "−",
                tone = GlassTone.GoldOutline,
                height = buttonHeight,
                corner = buttonHeight / 2,
                onClick = {
                    onStep(-0.05f)
                    sfx?.play("cycle")
                },
                modifier = Modifier.width(buttonWidth),
            )
            Text(
                valueText,
                modifier = if (label == null) Modifier.weight(1f) else Modifier.width(58.dp),
                textAlign = TextAlign.Center,
                color = GameTheme.GoldBright,
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                style = (if (label == null) MaterialTheme.typography.titleMedium else MaterialTheme.typography.labelMedium)
                    .copy(fontFeatureSettings = "tnum"),
            )
            GameGlassButton(
                label = "+",
                tone = GlassTone.GoldOutline,
                height = buttonHeight,
                corner = buttonHeight / 2,
                onClick = {
                    onStep(0.05f)
                    sfx?.play("cycle")
                },
                modifier = Modifier.width(buttonWidth),
            )
        }
        val sliderEnabled = range.endInclusive > range.start + 0.001f
        val safeRange = if (sliderEnabled) range else range.start..(range.start + 0.01f)
        GameSlider(
            value = value.coerceIn(safeRange.start, safeRange.endInclusive),
            onValueChange = { if (sliderEnabled) onValue(it) },
            valueRange = safeRange,
        )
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
        GameSettingRow(
            icon = Icons.Rounded.Visibility,
            accent = GameTheme.OpponentBlueLight,
            title = stringResource(R.string.settings_opponent_opacity),
            bottomContent = {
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
            },
        )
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
    GameSettingRow(
        icon = Icons.Rounded.Person,
        accent = GameTheme.AmethystLight,
        title = stringResource(R.string.play_ready_opponent_level),
        trailing = {
            Row(verticalAlignment = Alignment.CenterVertically) {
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
                    modifier = Modifier.width(56.dp),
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
        },
    )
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

// Judgement text overlay positioned with PlayfieldProjection (crates/rbviewer-core/src/layout.rs).

@Composable
private fun JudgementLayer(
    frameState: State<Int>,
    flashesState: State<List<JudgementFlash>>,
    keepsState: State<List<KeepCaption>>,
    sizePercent: Int,
    posPercent: Int,
    tiltTrack: Boolean = true,
    trackTiltDeg: Int = 45,
    laneCoverPercent: Int = 0,
    sceneScale: Float = 1.0f,
    dualPlay: Boolean = false,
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
        tiltTrack = tiltTrack,
        trackTiltDeg = trackTiltDeg,
        laneCoverPercent = laneCoverPercent,
        sceneScale = sceneScale,
        dualPlay = dualPlay,
    )
}

/**
 * Draws the text fallback for grades missing from the imported animation pack, plus the
 * persistent KEEP captions of active holds. Positions come from the shared perspective
 * homography (`logicalToPixel`) and glyph size follows `logicalScaleAt` on that row.
 */
@Composable
private fun JudgementOverlay(
    flashes: List<JudgementFlash>,
    keeps: List<KeepCaption>,
    sizePercent: Int,
    posPercent: Int,
    frame: Int,
    tiltTrack: Boolean,
    trackTiltDeg: Int,
    laneCoverPercent: Int,
    sceneScale: Float,
    dualPlay: Boolean,
) {
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = constraints.maxWidth.toFloat()
        val h = constraints.maxHeight.toFloat()
        if (w <= 0f || h <= 0f) return@BoxWithConstraints
        val projection = remember(w, h, tiltTrack, trackTiltDeg, laneCoverPercent, sceneScale, dualPlay) {
            PlayfieldProjection.fromView(
                width = w,
                height = h,
                tiltEnabled = tiltTrack,
                tiltDeg = trackTiltDeg.toFloat(),
                laneCoverPercent = laneCoverPercent.toFloat(),
                sceneScale = sceneScale,
                dualPlay = dualPlay,
                widthFirstInPortrait = true,
            )
        }
        val density = androidx.compose.ui.platform.LocalDensity.current
        val captionTemplate = androidx.compose.ui.text.TextStyle(
            fontFamily = GameSerif,
            fontWeight = androidx.compose.ui.text.font.FontWeight.Bold,
            fontSize = 16.sp,
            lineHeight = 16.sp,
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
            // Centre of the zone slot; the box below is re-centred on it, so top and bottom
            // margins inside the zone are equal at posFrac 0.5 by construction.
            val zoneMid = lineY + (auxY - lineY) * posFrac
            val projected = projection.logicalToPixel(xLogical.toFloat(), zoneMid) ?: return
            val cx = projected.first
            val cy = projected.second
            // `logicalPx * scale` is physical px; convert physical px -> dp -> sp without
            // applying display density twice. Skip degenerate captions far past the horizon.
            val captionPx = 26f * projection.logicalScaleAt(zoneMid) * sizePercent / 100f
            if (captionPx <= 1f) return
            val captionSp = with(density) { captionPx.toDp().toSp() }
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
                    style = captionTemplate.copy(fontSize = captionSp, lineHeight = captionSp),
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
