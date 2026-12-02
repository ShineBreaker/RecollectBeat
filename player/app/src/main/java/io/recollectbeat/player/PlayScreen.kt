package io.recollectbeat.player

import android.util.Log
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MediumFlexibleTopAppBar
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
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
private const val PLAYER_SIDE = 1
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

/** Latest `nativeState` snapshot; fields default when the native side omits them. */
data class HudState(
    val phase: Phase,
    val t: Double,
    val score: Int,
    val combo: Int,
    val maxCombo: Int,
    val gauge: Int,
    val gaugeMax: Int,
    val just: Int,
    val great: Int,
    val good: Int,
    val miss: Int,
    val objects: Int,
    val total: Int,
) {
    companion object {
        fun parse(json: String): HudState? = runCatching {
            val o = JSONObject(json)
            HudState(
                phase = runCatching { Phase.valueOf(o.getString("phase").uppercase()) }
                    .getOrDefault(Phase.READY),
                t = o.optDouble("t", 0.0),
                score = o.optInt("score", 0),
                combo = o.optInt("combo", 0),
                maxCombo = o.optInt("max_combo", 0),
                gauge = o.optInt("gauge", 0),
                gaugeMax = o.optInt("gauge_max", 1).coerceAtLeast(1),
                just = o.optInt("just", 0),
                great = o.optInt("great", 0),
                good = o.optInt("good", 0),
                miss = o.optInt("miss", 0),
                objects = o.optInt("objects", 0),
                total = o.optInt("total", 0),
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
fun PlayScreen(songDir: String, difficulty: String, hiSpeed: Float, audioOffsetMs: Int, songId: String, sfx: SfxPlayer?, onExit: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var load by remember { mutableStateOf<LoadState>(LoadState.Loading) }
    var hud by remember { mutableStateOf<HudState?>(null) }
    var surfaceView by remember { mutableStateOf<RbSurfaceView?>(null) }
    var pausedByLifecycle by remember { mutableStateOf(false) }

    fun loadSong() {
        load = LoadState.Loading
        scope.launch {
            val reply = withContext(Dispatchers.IO) {
                runCatching { RbPlayer.nativeLoadSong(songDir, difficulty, PLAYER_SIDE, hiSpeed) }
                    .getOrElse { "{\"ok\":false,\"error\":\"${it.message}\"}" }
            }
            Log.i(TAG, "loadSong: $reply")
            load = parseLoadReply(reply)
        }
    }

    LaunchedEffect(songDir, difficulty) { loadSong() }

    // Live-apply the user's audio calibration; positive delays the chart against the audio.
    LaunchedEffect(audioOffsetMs) { RbPlayer.nativeSetAudioOffset(audioOffsetMs) }

    // Poll the native snapshot while anything is on screen; it is a cached string, so 20 Hz is cheap.
    LaunchedEffect(Unit) {
        while (true) {
            val next = withContext(Dispatchers.Default) { HudState.parse(RbPlayer.nativeState()) }
            if (next != null) hud = next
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
                Lifecycle.Event.ON_RESUME -> if (pausedByLifecycle) {
                    pausedByLifecycle = false
                    RbPlayer.nativeResume()
                }
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    val song = (load as? LoadState.Ready)?.song
    Scaffold(
        modifier = Modifier.fillMaxSize(),
        topBar = {
            MediumFlexibleTopAppBar(
                title = {
                    Text(
                        song?.title ?: "RecollectBeat",
                        fontFamily = FontFamily.Serif,
                        color = GameTheme.GoldBright,
                    )
                },
                subtitle = {
                    Text(
                        fontFamily = FontFamily.Serif,
                        color = GameTheme.InkMuted,
                        text = listOfNotNull(
                            song?.artist?.takeIf { it.isNotBlank() },
                            song?.difficulty?.uppercase()?.takeIf { it.isNotBlank() }?.let { "${song.difficulty} ${song.level ?: "?"}" },
                        ).joinToString(" · "),
                    )
                },
            )
        },
        bottomBar = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .windowInsetsPadding(WindowInsets.navigationBars)
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                when (val state = load) {
                    is LoadState.Loading -> LoadingIndicator()
                    is LoadState.Failed -> Text(state.message, style = MaterialTheme.typography.bodyMedium)
                    is LoadState.Ready -> if (hud?.phase == Phase.PLAYING || hud?.phase == Phase.PAUSED) {
                        hud?.let { Hud(it) }
                    }
                }
            }
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
            contentAlignment = Alignment.Center,
        ) {
            // The native renderer sizes itself from the surface every frame; this box only reserves
            // the area. Start and result states overlay the field, the HUD lives in the bottom bar.
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { context -> RbSurfaceView(context) },
                update = { view -> surfaceView = view },
            )
            when (val state = load) {
                is LoadState.Loading -> LoadingIndicator()
                is LoadState.Failed -> FailureCard(state.message, Modifier.padding(24.dp), onRetry = { loadSong() })
                is LoadState.Ready -> when (hud?.phase ?: Phase.READY) {
                    Phase.READY -> GameSkinButton(
                        label = "PLAY",
                        onClick = { sfx?.play("countdown"); RbPlayer.nativePlay() },
                        base = uiBitmap("main_decide_bt_base"),
                    )
                    Phase.ENDED -> hud?.let { ResultCard(it, Modifier.padding(24.dp), songId, difficulty, sfx, onExit) }
                    Phase.PLAYING, Phase.PAUSED -> Unit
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

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Hud(state: HudState) {
    val mono = FontFamily.Monospace
    Column(
        Modifier
            .fillMaxWidth()
            .goldFrame()
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(
                "%08d".format(state.score),
                style = MaterialTheme.typography.headlineSmall,
                fontFamily = mono,
                color = GameTheme.GoldBright,
            )
            Text(
                "${state.combo}",
                style = MaterialTheme.typography.headlineSmall,
                fontFamily = mono,
                color = GameTheme.InkLight,
            )
            Text(
                "%.1f".format(state.t),
                style = MaterialTheme.typography.headlineSmall,
                fontFamily = mono,
                color = GameTheme.InkMuted,
            )
        }
        LinearProgressIndicator(
            progress = { state.gauge.toFloat() / state.gaugeMax },
            modifier = Modifier.fillMaxWidth(),
            color = GameTheme.Gold,
            trackColor = GameTheme.PanelDarkSolid,
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text("JUST ${state.just}", fontFamily = mono, color = GameTheme.GoldBright, style = MaterialTheme.typography.bodySmall)
            Text("GREAT ${state.great}", fontFamily = mono, color = GameTheme.InkLight, style = MaterialTheme.typography.bodySmall)
            Text("GOOD ${state.good}", fontFamily = mono, color = GameTheme.InkMuted, style = MaterialTheme.typography.bodySmall)
            Text("MISS ${state.miss}", fontFamily = mono, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }
    }
}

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
    Column(
        modifier
            .fillMaxWidth()
            .goldFrame(corner = 14.dp)
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                "Result",
                style = MaterialTheme.typography.titleLarge,
                fontFamily = FontFamily.Serif,
                color = GameTheme.GoldBright,
            )
            if (newRecord) {
                Text(
                    "  NEW RECORD",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
        OrnamentDivider()
        Text(
            "%08d".format(state.score),
            style = MaterialTheme.typography.headlineMedium,
            fontFamily = FontFamily.Monospace,
            color = GameTheme.InkLight,
        )
        Text(
            "MAX COMBO ${state.maxCombo}",
            style = MaterialTheme.typography.bodyMedium,
            fontFamily = FontFamily.Monospace,
            color = GameTheme.InkMuted,
        )
        // Judgement distribution: counts plus a proportional bar (empty when the count is zero).
        val counts = listOf(
            "JUST" to state.just,
            "GREAT" to state.great,
            "GOOD" to state.good,
            "MISS" to state.miss,
        )
        val total = counts.sumOf { it.second }.coerceAtLeast(1)
        counts.forEach { (label, count) ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "%-5s %4d".format(label, count),
                    fontFamily = FontFamily.Monospace,
                    style = MaterialTheme.typography.bodySmall,
                    color = if (label == "MISS") MaterialTheme.colorScheme.error else GameTheme.InkLight,
                    modifier = Modifier.width(110.dp),
                )
                if (count > 0) {
                    LinearProgressIndicator(
                        progress = { count.toFloat() / total },
                        modifier = Modifier.weight(1f).height(6.dp),
                        color = if (label == "MISS") MaterialTheme.colorScheme.error else GameTheme.Gold,
                        trackColor = GameTheme.PanelDarkSolid,
                    )
                } else {
                    Box(Modifier.weight(1f).height(6.dp))
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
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


