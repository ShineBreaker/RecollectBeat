package io.recollectbeat.player

import android.app.Activity
import android.content.res.Configuration
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalConfiguration
import io.recollectbeat.player.ui.RecollectBeatTheme
import java.util.concurrent.CompletableFuture
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Two screens for now: song select owns the library, play is entered via DECIDE. */
private sealed interface Screen {
    data object Select : Screen

    data class Play(
        val song: SongEntry,
        val difficulty: String,
        val previewReleased: CompletableFuture<Unit>,
    ) : Screen
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // Arcade cabinet behaviour: no status or navigation bar, swipe from an edge peeks them in
        // temporarily. The playfields rely on the full screen, so no layout pads for the bars.
        applyImmersiveSystemBars()
        setContent {
            RecollectBeatTheme {
                RecollectBeatApp()
            }
        }
    }

    private var resumedOnce = false

    override fun onResume() {
        super.onResume()
        // Catch out-of-process edits. Play → Select is not an Activity transition.
        if (resumedOnce) songIndex.invalidate()
        resumedOnce = true
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        applyImmersiveSystemBars()
    }

    private fun applyImmersiveSystemBars() {
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
    }
}

@Composable
fun RecollectBeatApp() {
    val base = LocalContext.current
    var screen by remember { mutableStateOf<Screen>(Screen.Select) }
    var settings by remember { mutableStateOf(PlayerSettings.load(base)) }
    LaunchedEffect(settings.screenOrientation) {
        (base as? Activity)?.requestedOrientation = settings.screenOrientation.activityOrientation()
    }
    // Held here, above the screen switch, so the song-select browse state survives a round
    // trip through the play screen (the select tree itself is disposed on navigation).
    val selectState = remember { SelectUiState() }
    LaunchedEffect(selectState) {
        withContext(Dispatchers.IO) {
            selectState.index.watch(songsDir(base), base.cacheDir) { verified ->
                ChartAnalysisCache.prewarm(base, verified.allSongs)
            }
        }
    }
    val sfx = remember(SkinStudio.revision) { SfxPlayer(base) { settings.uiSounds } }
    val systemTag = LocalConfiguration.current.locales.takeIf { !it.isEmpty }?.get(0)?.toLanguageTag()
    val languageTag = resolveLanguageTag(settings.language, systemTag)

    ProvideLocalized(languageTag) {
        when (val current = screen) {
            Screen.Select -> SelectScreen(
                state = selectState,
                settings = settings,
                onSettings = { next ->
                    settings = next
                    next.save(base)
                },
                sfx = sfx,
                onStartPlay = { song, diff, previewReleased ->
                    screen = Screen.Play(song, diff, previewReleased)
                },
            )

            is Screen.Play -> {
                // Back handling lives inside PlayScreen: mid-song it opens the pause menu,
                // elsewhere it exits to select.
                PlayScreen(
                    settings = settings,
                    onSettings = { next ->
                        settings = next
                        next.save(base)
                    },
                    entry = current.song,
                    difficulty = current.difficulty,
                    previewReleased = current.previewReleased,
                    sfx = sfx,
                    onExit = { screen = Screen.Select },
                )
            }
        }
    }
}
