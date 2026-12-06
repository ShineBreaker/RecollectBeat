package io.recollectbeat.player

import android.util.Log
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.runtime.key
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import io.recollectbeat.player.ui.RecollectBeatTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

private const val TAG = "RecollectBeat"
private const val DUAL_PLAYER_SIDE = 2
private const val SIDE_RED = 1
private const val SIDE_BLUE = 0
private const val SIDE_RANDOM = 3

/** Player-side preference -> the chart half passed to the core. Red is side 1 (bottom default),
 *  blue is side 0; random picks once per song load. */
private fun resolvePlayerSide(preference: Int): Int = when (preference) {
    SIDE_BLUE -> SIDE_BLUE
    SIDE_RANDOM -> if (java.util.Random().nextBoolean()) SIDE_RED else SIDE_BLUE
    else -> SIDE_RED
}
private const val HUD_POLL_MS = 50L

/** What `nativeLoadSong` reports; the subject line of the play screen. */
data class SongInfo(
    val title: String,
    val artist: String,
    val difficulty: String,
    val level: Int?,
    val notes: Int,
    val durationS: Double,
)

sealed interface LoadState {
    data object Loading : LoadState
    data class Ready(val song: SongInfo) : LoadState
    data class Failed(val message: String) : LoadState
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
data class HudState(
    val phase: Phase,
    val frame: Int,
    val t: Double,
    val score: Int,
    val combo: Int,
    val maxCombo: Int,
    val gauge: Int,
    val gaugeMax: Int,
    val just: Int,
    val great: Int,
    val good: Int,
    val keep: Int,
    val miss: Int,
    val objects: Int,
    val total: Int,
    val judgements: List<JudgementFlash> = emptyList(),
    val keeps: List<KeepCaption> = emptyList(),
) {
    companion object {
        fun parse(json: String): HudState? = runCatching {
            val o = JSONObject(json)
            HudState(
                phase = runCatching { Phase.valueOf(o.getString("phase").uppercase()) }
                    .getOrDefault(Phase.READY),
                frame = o.optInt("frame", 0),
                t = o.optDouble("t", 0.0),
                score = o.optInt("score", 0),
                combo = o.optInt("combo", 0),
                maxCombo = o.optInt("max_combo", 0),
                gauge = o.optInt("gauge", 0),
                gaugeMax = o.optInt("gauge_max", 1).coerceAtLeast(1),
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

private fun parseLoadReply(json: String): LoadState = runCatching {
    val o = JSONObject(json)
    if (!o.optBoolean("ok", false)) {
        LoadState.Failed(o.optString("error", "unknown error"))
    } else {
        LoadState.Ready(
            SongInfo(
                title = o.optString("title", "?"),
                artist = o.optString("artist", ""),
                difficulty = o.optString("difficulty", ""),
                level = if (o.isNull("level")) null else o.optInt("level", 0),
                notes = o.optInt("notes", 0),
                durationS = o.optDouble("duration_s", 0.0),
            ),
        )
    }
}.getOrElse { LoadState.Failed(it.message ?: "parse error") }

/**
 * Play screen: loads `songDir` at `difficulty`, PLAY overlays the field, a HUD in the bottom
 * band fed by `nativeState`, and a result card. `onExit` returns to song select.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun PlayScreen(
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    songDir: String,
    difficulty: String,
    songId: String,
    sfx: SfxPlayer?,
    onExit: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var load by remember { mutableStateOf<LoadState>(LoadState.Loading) }
    var hud by remember { mutableStateOf<HudState?>(null) }
    var surfaceView by remember { mutableStateOf<RbSurfaceView?>(null) }
    // Judgement-text flashes (JUST/GREAT/GOOD/MISS at the three judgement-line slots). The HUD
    // JSON replays a 30-frame window of events, so a consumed-key set deduplicates across polls.
    val consumedFlashes = remember { mutableSetOf<String>() }
    var flashes by remember { mutableStateOf<List<JudgementFlash>>(emptyList()) }
    var pausedByLifecycle by remember { mutableStateOf(false) }
    // Retrying from the pause menu reloads the chart and starts it straight away, skipping
    // the READY panel regardless of the "don't remind" setting.
    var retryAutoPlay by remember { mutableStateOf(false) }

    fun loadSong() {
        load = LoadState.Loading
        // A fresh chart restarts the frame counter at zero, so flash keys from the previous
        // song would shadow real events; drop them together with any on-screen leftovers.
        consumedFlashes.clear()
        flashes = emptyList()
        scope.launch {
            val reply = withContext(Dispatchers.IO) {
                runCatching {
                    // Dual play: both halves are touch-driven (side 2) and HI-SPEED is locked
                    // to 1x by the arcade rule; the Rust side re-enforces both.
                    RbPlayer.nativeLoadSong(
                        songDir,
                        difficulty,
                        if (settings.dualPlay) DUAL_PLAYER_SIDE else resolvePlayerSide(settings.playerSide),
                        if (settings.dualPlay) 1.0f else settings.hiSpeed,
                        context.filesDir.resolve("just_collection").path,
                        false,
                    )
                }
                    .getOrElse { "{\"ok\":false,\"error\":\"${it.message}\"}" }
            }
            Log.i(TAG, "loadSong: $reply")
            load = parseLoadReply(reply)
        }
    }

    LaunchedEffect(songDir, difficulty) { loadSong() }

    // Native hit-sound decoding is not free; unpack/install on IO before the chart can start.
    LaunchedEffect(settings.hitSound) {
        val reply = withContext(Dispatchers.IO) {
            runCatching { installHitSfx(context, settings.hitSound) }
                .getOrElse { "{\"ok\":false,\"error\":\"${it.message}\"}" }
        }
        Log.i(TAG, "installHitSfx: $reply")
    }

    // Volumes double as switches: zero mutes. Rust keeps this config for future sessions too.
    LaunchedEffect(
        settings.hitSfxEnabled,
        settings.hitSfxVolume,
        settings.correctSfxEnabled,
        settings.correctSfxVolume,
    ) {
        applyHitSfxConfig(settings)
    }

    // Renderer/session commands only land once the song is loaded; re-run when values change.
    val songReady = load is LoadState.Ready
    // "下次不再提醒" for the READY panel: once the chart is loaded, start playback immediately.
    LaunchedEffect(songReady, settings.skipReadyPanel, hud?.phase, retryAutoPlay) {
        if (songReady && (settings.skipReadyPanel || retryAutoPlay) && hud?.phase == Phase.READY) {
            retryAutoPlay = false
            sfx?.play("countdown")
            RbPlayer.nativePlay()
        }
    }
    LaunchedEffect(songReady, settings.noteSizeSteps) {
        if (songReady) RbPlayer.nativeSetObjectScale(settings.noteScale)
    }
    LaunchedEffect(songReady, settings.multiFxClassic) {
        if (songReady) RbPlayer.nativeSetMultiFxClassic(settings.multiFxClassic)
    }
    LaunchedEffect(songReady, settings.laneGuide) {
        if (songReady) RbPlayer.nativeSetLaneGuide(settings.laneGuide)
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

    // Poll the native snapshot while anything is on screen; it is a cached string, so 20 Hz is cheap.
    LaunchedEffect(Unit) {
        while (true) {
            val next = withContext(Dispatchers.Default) { HudState.parse(RbPlayer.nativeState()) }
            if (next != null) {
                hud = next
                val fresh = next.judgements.filter { it.key !in consumedFlashes }
                if (fresh.isNotEmpty()) {
                    consumedFlashes += fresh.map { it.key }
                    // A new song resets the frame counter; keys from an earlier song could
                    // shadow real events. Pruning the trailing end is cheaper than tracking
                    // song identity and correct in practice: flashes older than 60 frames
                    // (one second) are long gone from the screen.
                    if (consumedFlashes.size > 400) {
                        val cutoff = next.frame - 60
                        consumedFlashes.removeAll { key ->
                            key.substringBefore(':').toIntOrNull()?.let { it < cutoff } == true
                        }
                    }
                    flashes = flashes + fresh
                }
            }
            delay(HUD_POLL_MS)
        }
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
                Lifecycle.Event.ON_RESUME -> pausedByLifecycle = false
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
    Box(Modifier.fillMaxSize().background(GameTheme.PanelDarkSolid)) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { context -> RbSurfaceView(context) },
            update = { view -> surfaceView = view },
        )
        // Slim marquee: song title left, difficulty right — one line, translucent, overlays the
        // field's own top margin instead of consuming layout height.
        Row(
            Modifier
                .fillMaxWidth()
                .align(Alignment.TopCenter)
                .padding(horizontal = 12.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                song?.title ?: "RecollectBeat",
                fontFamily = GameSerif,
                color = GameTheme.GoldBright,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                modifier = Modifier.weight(1f),
            )
            song?.let {
                Text(
                    "${it.difficulty.uppercase()} ${it.level ?: "?"}",
                    fontFamily = GameSerif,
                    color = GameTheme.InkMuted,
                    style = MaterialTheme.typography.titleSmall,
                    modifier = Modifier.padding(start = 8.dp),
                )
            }
            if (hud?.phase == Phase.PLAYING) {
                // Circled pause button — a bare glyph in the marquee was too easy to miss.
                Surface(
                    modifier = Modifier
                        .padding(start = 10.dp)
                        .size(34.dp)
                        .clickable { RbPlayer.nativePause() },
                    shape = androidx.compose.foundation.shape.CircleShape,
                    color = Color(0xB01A1410),
                    border = androidx.compose.foundation.BorderStroke(1.5.dp, GameTheme.Gold),
                ) {
                    // Two hand-drawn pause bars — never an emoji on UI chrome.
                    Row(
                        modifier = Modifier.fillMaxSize(),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            Modifier
                                .width(3.dp)
                                .height(13.dp)
                                .background(GameTheme.GoldBright),
                        )
                        Box(Modifier.width(5.dp))
                        Box(
                            Modifier
                                .width(3.dp)
                                .height(13.dp)
                                .background(GameTheme.GoldBright),
                        )
                    }
                }
            }
        }
        if (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED) {
            JudgementOverlay(
                flashes = flashes,
                keeps = hud?.keeps.orEmpty(),
                sizePercent = settings.judgeTextSize,
                posPercent = settings.judgeTextPos,
                onDone = { done -> flashes = flashes.filterNot { it.key == done.key } },
            )
        }
        if (settings.debugMode && hud != null) {
            hud?.let { DebugOverlay(it, Modifier.align(Alignment.TopEnd)) }
        }
        // Centre score block in the original's position (upper-middle of the field), plus the
        // bottom judgement-counter strip, both translucent so the field reads through.
        if (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED) {
            hud?.let {
                ScoreBlock(it, Modifier.align(Alignment.Center).padding(bottom = 260.dp))
                Hud(it, Modifier.align(Alignment.BottomCenter))
            }
        }
        when (val state = load) {
            is LoadState.Loading -> LoadingIndicator(Modifier.align(Alignment.Center))
            is LoadState.Failed -> FailureCard(state.message, Modifier.align(Alignment.Center).padding(24.dp), onRetry = { loadSong() })
            is LoadState.Ready -> when (hud?.phase ?: Phase.READY) {
                Phase.READY -> ReadyPanel(
                    song = song,
                    settings = settings,
                    onSettings = onSettings,
                    onReload = { loadSong() },
                    onPlay = { sfx?.play("countdown"); RbPlayer.nativePlay() },
                    modifier = Modifier.align(Alignment.Center).padding(horizontal = 24.dp),
                )
                Phase.ENDED -> hud?.let {
                    ResultCard(it, Modifier.align(Alignment.Center).padding(24.dp), songId, difficulty, sfx, onExit)
                }
                Phase.PLAYING, Phase.PAUSED -> Unit
            }
        }
        if (hud?.phase == Phase.PAUSED) {
            PauseMenu(
                onResume = { RbPlayer.nativeResume() },
                onRetry = {
                    retryAutoPlay = true
                    loadSong()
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

/** Pause menu shared by normal and debug mode: the field dims and a centred card offers
 * continue / retry / exit. The game itself is already paused natively when this shows. */
@Composable
private fun PauseMenu(onResume: () -> Unit, onRetry: () -> Unit, onExit: () -> Unit) {
    Box(
        Modifier
            .fillMaxSize()
            .background(Color(0xA0000000)),
        contentAlignment = Alignment.Center,
    ) {
        Card {
            Column(
                Modifier.padding(horizontal = 36.dp, vertical = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Text(
                    "PAUSED",
                    fontFamily = GameSerif,
                    color = GameTheme.GoldBright,
                    style = MaterialTheme.typography.headlineSmall,
                )
                Button(onClick = onResume, modifier = Modifier.fillMaxWidth()) {
                    Text("继续")
                }
                OutlinedButton(onClick = onRetry, modifier = Modifier.fillMaxWidth()) {
                    Text("重试")
                }
                OutlinedButton(onClick = onExit, modifier = Modifier.fillMaxWidth()) {
                    Text("返回")
                }
            }
        }
    }
}

@Composable
private fun FailureCard(message: String, modifier: Modifier = Modifier, onRetry: () -> Unit) {
    Card(modifier = modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Load failed", style = MaterialTheme.typography.titleMedium)
            Text(message, style = MaterialTheme.typography.bodyMedium)
            Button(onClick = onRetry) { Text("Retry") }
        }
    }
}

@Composable
private fun Hud(state: HudState, modifier: Modifier = Modifier) {
    // Bottom strip mirroring the original's HUD band (docs/ui-design.md section C): the CLEAR
    // GAUGE bar with its percentage and the five judgement counters, compact and translucent.
    val mono = GameSerif
    Column(
        modifier
            .fillMaxWidth()
            .background(Color(0xB01A1410))
            .padding(horizontal = 12.dp, vertical = 4.dp),
    ) {
        val fraction = (state.gauge.toFloat() / state.gaugeMax.coerceAtLeast(1)).coerceIn(0f, 1f)
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                "CLEAR GAUGE",
                fontFamily = GameSerif,
                color = GameTheme.InkMuted,
                style = MaterialTheme.typography.labelSmall,
            )
            Box(
                Modifier
                    .padding(start = 8.dp)
                    .weight(1f)
                    .height(6.dp)
                    .background(Color(0xFF2A2118), androidx.compose.foundation.shape.RoundedCornerShape(3.dp)),
            ) {
                Box(
                    Modifier
                        .fillMaxWidth(fraction)
                        .height(6.dp)
                        .background(GameTheme.Gold, androidx.compose.foundation.shape.RoundedCornerShape(3.dp)),
                )
            }
            Text(
                "  %.1f%%".format(fraction * 100f),
                fontFamily = mono,
                color = GameTheme.GoldBright,
                style = MaterialTheme.typography.labelSmall,
            )
        }
        Row(
            Modifier.fillMaxWidth().padding(top = 2.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text("SCORE %08d".format(state.score), fontFamily = mono, color = GameTheme.GoldBright, style = MaterialTheme.typography.bodySmall)
            Text("JUST ${state.just}", fontFamily = mono, color = GameTheme.GoldBright, style = MaterialTheme.typography.bodySmall)
            Text("GREAT ${state.great}", fontFamily = mono, color = GameTheme.InkLight, style = MaterialTheme.typography.bodySmall)
            Text("GOOD ${state.good}", fontFamily = mono, color = GameTheme.InkMuted, style = MaterialTheme.typography.bodySmall)
            Text("MISS ${state.miss}", fontFamily = mono, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** Centre-of-field score block in the original's layout (section C): YOUR SCORE large in pink
 *  with the combo beneath it. The rival line only exists in dual play, where the upper half's
 *  judgements merge into the same score — so it is omitted entirely (documented simplification). */
@Composable
private fun ScoreBlock(state: HudState, modifier: Modifier = Modifier) {
    Column(modifier = modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            "%d".format(state.score),
            style = MaterialTheme.typography.displayMedium,
            fontFamily = GameSerif,
            color = Color(0xFFFF6FA8),
        )
        Text(
            "YOUR SCORE",
            style = MaterialTheme.typography.labelSmall,
            fontFamily = GameSerif,
            color = Color(0xCCA04070),
        )
        Text(
            "${state.combo}",
            style = MaterialTheme.typography.headlineMedium,
            fontFamily = GameSerif,
            color = GameTheme.InkLight,
        )
        Text(
            "COMBO",
            style = MaterialTheme.typography.labelSmall,
            fontFamily = GameSerif,
            color = GameTheme.InkMuted,
        )
    }
}

/**
 * READY panel in the original's layout (docs/ui-design.md section D): song info plus the
 * per-song options — HI-SPEED stepper and the カラーセレクト (red / random / blue) — with the
 * start button below. Changing an option rewrites the preference and reloads the chart, exactly
 * like the arcade's per-round choice; random resolves once per load inside `resolvePlayerSide`.
 */
@Composable
private fun ReadyPanel(
    song: SongInfo?,
    settings: PlayerSettings,
    onSettings: (PlayerSettings) -> Unit,
    onReload: () -> Unit,
    onPlay: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier
            .fillMaxWidth()
            .goldFrame(corner = 14.dp)
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            song?.title ?: "",
            style = MaterialTheme.typography.titleLarge,
            fontFamily = GameSerif,
            color = GameTheme.GoldBright,
            maxLines = 1,
        )
        Text(
            listOfNotNull(
                song?.artist,
                song?.difficulty?.uppercase(),
                song?.level?.let { "Lv$it" },
            ).joinToString("  "),
            style = MaterialTheme.typography.bodySmall,
            color = GameTheme.InkMuted,
        )
        OrnamentDivider(Modifier.padding(vertical = 2.dp))
        if (!settings.dualPlay) {
            // HI-SPEED stepper in 0.5 steps, the arcade's − ×N.N ＋ row.
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "HI-SPEED",
                    fontFamily = GameSerif,
                    color = GameTheme.InkMuted,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.weight(1f),
                )
                // The arcade adjusts in ±0.1 steps (user requirement); 0.5 stays available
                // as a long-press coarse step. Rounding kills float drift after ±0.1 chains.
                HiSpeedButton(
                    label = "−",
                    onStep = { coarse ->
                        val step = if (coarse) PlayerSettings.HI_SPEED_STEP else PlayerSettings.HI_SPEED_FINE
                        // Round to one decimal first, clamp second — chaining .coerceAtLeast
                        // off the `10f` literal instead of the quotient compiles fine and is
                        // wrong, so keep the two steps in separate statements.
                        val stepped = ((settings.hiSpeed - step) * 10).toInt() / 10f
                        onSettings(settings.copy(hiSpeed = stepped.coerceAtLeast(PlayerSettings.HI_SPEED_MIN)))
                        onReload()
                    },
                )
                Text(
                    " ×%.1f ".format(settings.hiSpeed),
                    fontFamily = GameSerif,
                    color = GameTheme.GoldBright,
                    style = MaterialTheme.typography.titleMedium,
                )
                HiSpeedButton(
                    label = "＋",
                    onStep = { coarse ->
                        val step = if (coarse) PlayerSettings.HI_SPEED_STEP else PlayerSettings.HI_SPEED_FINE
                        val stepped = ((settings.hiSpeed + step) * 10).toInt() / 10f
                        onSettings(settings.copy(hiSpeed = stepped.coerceAtMost(PlayerSettings.HI_SPEED_MAX)))
                        onReload()
                    },
                )
            }
            Text(
                "点按 ±0.1，长按 ±0.5",
                fontFamily = GameSerif,
                color = GameTheme.InkMuted,
                style = MaterialTheme.typography.labelSmall,
                modifier = Modifier.align(Alignment.End),
            )
            // カラーセレクト: pink / RANDOM / blue orb buttons.
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "カラーセレクト",
                    fontFamily = GameSerif,
                    color = GameTheme.InkMuted,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.weight(1f),
                )
                ColorOrb("粉", Color(0xFFFF5FA2), settings.playerSide == SIDE_RED) {
                    onSettings(settings.copy(playerSide = SIDE_RED)); onReload()
                }
                ColorOrb("RND", Color(0xFF9A9A9A), settings.playerSide == SIDE_RANDOM) {
                    onSettings(settings.copy(playerSide = SIDE_RANDOM)); onReload()
                }
                ColorOrb("蓝", Color(0xFF53A8FF), settings.playerSide == SIDE_BLUE) {
                    onSettings(settings.copy(playerSide = SIDE_BLUE)); onReload()
                }
            }
        }
        Box(Modifier.fillMaxWidth().padding(top = 4.dp), contentAlignment = Alignment.Center) {
            GameSkinButton(
                label = "PLAY",
                onClick = onPlay,
                base = uiBitmap("main_decide_bt_base"),
            )
        }
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.Center,
        ) {
            androidx.compose.material3.Checkbox(
                checked = settings.skipReadyPanel,
                onCheckedChange = { onSettings(settings.copy(skipReadyPanel = it)) },
            )
            Text(
                "下次不再提醒（进曲直接开始）",
                style = MaterialTheme.typography.bodySmall,
                color = GameTheme.InkMuted,
            )
        }
    }
}

/** HI-SPEED stepper button: tap steps ±0.1 (the arcade's granularity), long-press ±0.5. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun HiSpeedButton(label: String, onStep: (coarse: Boolean) -> Unit) {
    Box(
        modifier = Modifier
            .goldFrame(8.dp)
            .combinedClickable(
                onClick = { onStep(false) },
                onLongClick = { onStep(true) },
            )
            .padding(horizontal = 14.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            fontFamily = GameSerif,
            color = GameTheme.GoldBright,
            style = MaterialTheme.typography.titleMedium,
        )
    }
}

/** Small round colour-select button in the spirit of the arcade's orb radio buttons. */
@Composable
private fun ColorOrb(label: String, color: Color, selected: Boolean, onClick: () -> Unit) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier.padding(horizontal = 8.dp),
    ) {
        Box(
            Modifier
                .width(34.dp)
                .height(34.dp)
                .background(
                    brush = androidx.compose.ui.graphics.Brush.radialGradient(
                        listOf(color.copy(alpha = 1f), color.copy(alpha = 0.55f)),
                    ),
                    shape = androidx.compose.foundation.shape.CircleShape,
                )
                .then(
                    if (selected) {
                        Modifier.border(
                            2.dp,
                            GameTheme.GoldBright,
                            androidx.compose.foundation.shape.CircleShape,
                        )
                    } else {
                        Modifier.border(
                            1.dp,
                            Color(0x66FFFFFF),
                            androidx.compose.foundation.shape.CircleShape,
                        )
                    }
                )
                .clickableOnce(onClick),
        )
        Text(
            label,
            style = MaterialTheme.typography.labelSmall,
            color = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
        )
    }
}

/** Plain clickable without extra ripple config. */
private fun Modifier.clickableOnce(onClick: () -> Unit): Modifier =
    this.clickable(onClick = onClick)

@Composable
private fun ResultCard(
    state: HudState,
    modifier: Modifier = Modifier,
    songId: String = "",
    difficulty: String = "",
    sfx: SfxPlayer? = null,
    onExit: () -> Unit = {},
) {
    val context = LocalContext.current
    // Submit once per card display; `remember` keeps it stable across recomposition.
    val newRecord = remember(state.score) {
        if (songId.isNotBlank()) Records.submit(context, songId, difficulty, state.score) else false
    }
    val total = state.total.coerceAtLeast(0)
    // Self-devised approximation: the arcade achievement formula is unknown. Weight successful
    // judgements as JUST=3, GREAT=2, GOOD=1, MISS=0 over every object's maximum of 3.
    val achievement = if (total > 0) {
        (state.just * 3 + state.great * 2 + state.good).toDouble() / (total * 3) * 100.0
    } else {
        0.0
    }
    // Self-devised RANK thresholds; the arcade mapping is unknown.
    val rank = when {
        achievement >= 95.0 -> "S"
        achievement >= 80.0 -> "A"
        achievement >= 60.0 -> "B"
        else -> "C"
    }
    Column(
        modifier
            .fillMaxWidth()
            .goldFrame(corner = 14.dp)
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                // The current gauge never empties, so every run shows CLEAR. FAILED would need
                // the arcade hard-gauge mode, which is not implemented.
                Text(
                    "CLEAR",
                    style = MaterialTheme.typography.headlineSmall,
                    fontFamily = GameSerif,
                    color = GameTheme.GoldBright,
                )
                if (newRecord) {
                    Text(
                        "NEW RECORD",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
            Text(
                rank,
                style = MaterialTheme.typography.displayMedium,
                fontFamily = GameSerif,
                color = GameTheme.GoldBright,
            )
        }
        OrnamentDivider(Modifier.padding(vertical = 6.dp))
        ResultRow("SCORE", "%08d".format(state.score))
        ResultRow("JUST", "${state.just}")
        ResultRow("GREAT", "${state.great}")
        ResultRow("GOOD", "${state.good}")
        ResultRow("KEEP", "${state.keep}")
        ResultRow("MISS", "${state.miss}", valueColor = MaterialTheme.colorScheme.error)
        ResultRow("JUST REFLEC", "${state.just}/$total")
        ResultRow("MAX COMBO", "${state.maxCombo}/$total")
        ResultRow("ACHIEVEMENT RATE", "%.1f%%".format(achievement))
        Row(
            Modifier.padding(top = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            GameSkinButton(
                label = "Retry",
                onClick = { sfx?.play("confirm"); RbPlayer.nativeStop(); RbPlayer.nativePlay() },
                base = uiBitmap("main_decide_bt_base"),
            )
            GameSkinButton(
                label = "Back",
                onClick = { sfx?.play("back"); RbPlayer.nativeStop(); onExit() },
                base = uiBitmap("main_decide_bt_base"),
                emphasized = false,
            )
        }
    }
}

/** One arcade-style result row: label left, monospace value right, thin gold rule below. */
@Composable
private fun ResultRow(label: String, value: String, valueColor: Color = GameTheme.InkLight) {
    Column {
        Row(
            Modifier.fillMaxWidth().padding(vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                label,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = GameSerif,
                color = GameTheme.InkMuted,
            )
            Text(
                value,
                modifier = Modifier.weight(1f),
                textAlign = TextAlign.End,
                style = MaterialTheme.typography.bodyMedium,
                fontFamily = GameSerif,
                color = valueColor,
            )
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(GameTheme.LineGold.copy(alpha = 0.45f)))
    }
}



// ---- judgement text overlay ----

// Playfield logical geometry mirrored from rbviewer-core (`layout.rs` PLAY_W/PLAY_H, arcade
// judgement line at scene constants). The overlay repeats the renderer's letterbox transform
// (scale = min(w/PLAY_W, h/PLAY_H), centred) so text lands exactly on the judgement slots.
private const val PLAY_W = 768f
private const val PLAY_H = 1360f
private const val LINE_LOCAL_Y = 1098f
private const val FLASH_MS = 460

/**
 * Flashes the judgement grade text at the three slots of the local judgement line, plus the
 * persistent KEEP captions of active holds. Colours/animation are hand-authored approximations
 * in the parchment-gold visual language — the original's exact text sprites are not reproduced.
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
    onDone: (JudgementFlash) -> Unit,
) {
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = constraints.maxWidth.toFloat()
        val h = constraints.maxHeight.toFloat()
        if (w <= 0f || h <= 0f) return@BoxWithConstraints
        // Must mirror the renderer's Fit::WidthFirst (crates/rbviewer-core/src/layout.rs):
        // width fills exactly, the logical bottom row is flush with the surface bottom.
        val scale = w / PLAY_W
        val ox = 0f
        val oy = h - PLAY_H * scale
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
                    val anim = remember { androidx.compose.animation.core.Animatable(0f) }
                    LaunchedEffect(Unit) {
                        anim.animateTo(
                            targetValue = 1f,
                            animationSpec = androidx.compose.animation.core.tween(
                                durationMillis = FLASH_MS,
                                easing = androidx.compose.animation.core.LinearOutSlowInEasing,
                            ),
                        )
                        onDone(flash)
                    }
                    val progress = anim.value
                    // Pop alpha in fast, hold, fade out in the last third. No upward drift:
                    // a moving caption cannot keep equal margins inside the zone.
                    val alpha = when {
                        progress < 0.15f -> progress / 0.15f
                        progress < 0.66f -> 1f
                        else -> 1f - (progress - 0.66f) / 0.34f
                    }.coerceIn(0f, 1f)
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
    else -> Color(0xFFE35B5B)
}

/** Debug-mode overlay: exact chart time/frame for capture alignment, pause control, and a
 * snapshot dump button. The dump is the renderer-owner's own JSON (scene + diagnostics);
 * files land in `files/debug-dumps/` and are pulled with adb run-as or the device-files shell. */
@Composable
private fun DebugOverlay(state: HudState, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    Column(
        modifier = modifier.padding(8.dp),
        horizontalAlignment = Alignment.End,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(
            "t=${"%.3f".format(state.t)} f=${state.frame} ${state.phase}",
            color = Color(0xFF80FF80),
            fontFamily = FontFamily.Monospace,
            fontSize = 12.sp,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            OutlinedButton(
                onClick = {
                    if (state.phase == Phase.PLAYING) RbPlayer.nativePause() else RbPlayer.nativeResume()
                },
            ) { Text(if (state.phase == Phase.PLAYING) "⏸" else "▶", fontSize = 12.sp) }
            OutlinedButton(
                onClick = {
                    scope.launch {
                        status = "…"
                        val result = withContext(Dispatchers.IO) {
                            runCatching {
                                val json = RbPlayer.nativeDebugJson()
                                // Private dir: the app-specific external dir is unwritable on
                                // HyperOS 3. Pull the file with `adb shell run-as` (debug builds).
                                val dir = java.io.File(context.filesDir, "debug-dumps").apply { mkdirs() }
                                val file = java.io.File(dir, "dump-${System.currentTimeMillis()}.json")
                                file.writeText(json)
                                file.name
                            }.getOrElse { "failed: ${it.message}" }
                        }
                        status = result
                        Log.i(TAG, "debug dump: $result")
                    }
                },
            ) { Text("DUMP", fontSize = 12.sp) }
        }
        if (status.isNotEmpty()) {
            Text(status, color = Color(0xFF80FF80), fontFamily = FontFamily.Monospace, fontSize = 10.sp)
        }
    }
}
