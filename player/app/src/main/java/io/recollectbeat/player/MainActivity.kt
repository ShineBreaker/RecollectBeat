package io.recollectbeat.player

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import io.recollectbeat.player.ui.RecollectBeatTheme

/** Two screens for now: song select owns the library, play is entered via DECIDE. */
private sealed interface Screen {
    data object Select : Screen

    data class Play(val song: SongEntry, val difficulty: String) : Screen
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // Arcade cabinet behaviour: no status or navigation bar, swipe from an edge peeks them in
        // temporarily. The playfields rely on the full screen, so no layout pads for the bars.
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
        setContent {
            RecollectBeatTheme {
                RecollectBeatApp()
            }
        }
    }
}

@Composable
fun RecollectBeatApp() {
    val context = LocalContext.current
    var screen by remember { mutableStateOf<Screen>(Screen.Select) }
    var settings by remember { mutableStateOf(PlayerSettings.load(context)) }
    // Held here, above the screen switch, so the song-select browse state survives a round
    // trip through the play screen (the select tree itself is disposed on navigation).
    val selectState = remember { SelectUiState() }
    val sfx = remember { SfxPlayer(context) { settings.uiSounds } }
    DisposableEffect(Unit) {
        onDispose { sfx.release() }
    }

    when (val current = screen) {
        Screen.Select -> SelectScreen(
            state = selectState,
            settings = settings,
            onSettings = { next ->
                settings = next
                next.save(context)
            },
            sfx = sfx,
            onDecide = { song, diff ->
                screen = Screen.Play(song, diff)
            },
        )

        is Screen.Play -> {
            // Back handling lives inside PlayScreen: mid-song it opens the pause menu,
            // elsewhere it exits to select.
            PlayScreen(
                settings = settings,
                onSettings = { next ->
                    settings = next
                    next.save(context)
                },
                entry = current.song,
                difficulty = current.difficulty,
                sfx = sfx,
                onExit = { screen = Screen.Select },
            )
        }
    }
}
