package io.recollectbeat.player

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import io.recollectbeat.player.ui.RecollectBeatTheme

/** Two screens for now: song select owns the library, play is entered via DECIDE. */
private sealed interface Screen {
    data object Select : Screen

    data class Play(val songDir: String, val difficulty: String, val title: String) : Screen
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            RecollectBeatTheme {
                RecollectBeatApp()
            }
        }
    }
}

@Composable
fun RecollectBeatApp() {
    var screen by remember { mutableStateOf<Screen>(Screen.Select) }

    when (val current = screen) {
        Screen.Select -> SelectScreen(
            onDecide = { song, diff ->
                screen = Screen.Play(song.dir.absolutePath, diff, song.title)
            },
        )

        is Screen.Play -> {
            // Hardware back stops playback and returns to select.
            BackHandler {
                RbPlayer.nativeStop()
                screen = Screen.Select
            }
            PlayScreen(
                songDir = current.songDir,
                difficulty = current.difficulty,
                onExit = { screen = Screen.Select },
            )
        }
    }
}
