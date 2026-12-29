package io.recollectbeat.player

import android.content.Context
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

private object LocalStickerDocument : ActivityResultContracts.OpenDocument() {
    override fun createIntent(context: Context, input: Array<String>): Intent =
        super.createIntent(context, input).putExtra(Intent.EXTRA_LOCAL_ONLY, true)
}

@Composable
internal fun StickerPicker(dismiss: () -> Unit, add: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }
    val choices by produceState<List<String>?>(null) {
        value = withContext(Dispatchers.IO) { SkinFiles(UserDataStorage.directory(context)).stickerChoices() }
    }
    fun choose(load: () -> String) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                add(withContext(Dispatchers.IO) { load() })
                dismiss()
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                failed = true
            } finally {
                busy = false
            }
        }
    }
    val picker = rememberLauncherForActivityResult(LocalStickerDocument) { uri ->
        if (uri != null) choose { SkinStudio.importSticker(context, uri) }
    }
    AlertDialog(
        onDismissRequest = { if (!busy) dismiss() },
        title = { Text(stringResource(R.string.bp_image)) },
        text = {
            Column {
                if (failed) Text(stringResource(R.string.bp_image_failed))
                if (busy || choices == null) LinearProgressIndicator()
                if (choices?.isEmpty() == true) Text(stringResource(R.string.bp_images_empty))
                LazyColumn(Modifier.heightIn(max = 320.dp)) {
                    items(choices.orEmpty(), key = { it }) { ref ->
                        TextButton(enabled = !busy, onClick = {
                            choose {
                                SkinStudio.sticker(context, ref).recycle()
                                ref
                            }
                        }) { Text(ref) }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(enabled = !busy, onClick = { picker.launch(arrayOf("image/png", "image/webp")) }) {
                Text(stringResource(R.string.bp_image_local))
            }
        },
        dismissButton = {
            TextButton(enabled = !busy, onClick = dismiss) { Text(stringResource(R.string.bp_cancel)) }
        },
    )
}

/** Shared by the fitted workshop and live hosts. Neither layer participates in hit testing. */
@Composable
internal fun StudioSticker(props: String) {
    val data = remember(props) { JSONObject(props) }
    val ref = data.stickerRef()
    if (ref != null) key(ref) {
        val context = LocalContext.current
        val bitmap by produceState<ImageBitmap?>(null, SkinStudio.revision) {
            value = withContext(Dispatchers.IO) {
                runCatching { SkinStudio.sticker(context, ref).asImageBitmap() }.getOrNull()
            }
        }
        bitmap?.let { Image(it, contentDescription = null, modifier = Modifier.fillMaxSize()) }
    }
    val text = data.optString("text")
    if (text.isNotEmpty()) Text(text, color = GameTheme.GoldBright, maxLines = 1)
}
