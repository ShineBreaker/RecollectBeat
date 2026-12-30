package io.recollectbeat.player

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Snapshot-excluded animation transforms: behind-notes bitmaps are recorded at rest and the
 * native quad carries placement angle/alpha and HUD shake instead. */
internal val LocalHudStaticSnapshot = compositionLocalOf { false }

/** True while the gameplay layout editor is open so behind-notes widgets stay in Compose. */
internal val LocalStudioEditing = compositionLocalOf { false }

internal data class EncodedHudUnder(val width: Int, val height: Int, val pixels: ByteArray)

/** Converts a Compose snapshot to the straight RGBA8 byte order shared by the cover upload path. */
internal fun encodeHudUnderBitmap(bitmap: ImageBitmap): EncodedHudUnder? {
    val source = bitmap.asAndroidBitmap()
    val width = source.width
    val height = source.height
    if (width <= 0 || height <= 0) return null
    // GraphicsLayer snapshots can land in a HARDWARE bitmap (no pixel access); copy it into a
    // software ARGB_8888 bitmap before reading the pixels back.
    val readable = if (source.config == android.graphics.Bitmap.Config.HARDWARE) {
        source.copy(android.graphics.Bitmap.Config.ARGB_8888, false)
    } else {
        source
    } ?: return null
    val argb = IntArray(width * height)
    readable.getPixels(argb, 0, width, 0, 0, width, height)
    val rgba = ByteArray(argb.size * 4)
    var offset = 0
    for (color in argb) {
        rgba[offset++] = (color shr 16).toByte()
        rgba[offset++] = (color shr 8).toByte()
        rgba[offset++] = color.toByte()
        rgba[offset++] = (color ushr 24).toByte()
    }
    return EncodedHudUnder(width, height, rgba)
}

/** Deduplicates re-recorded snapshots before they cross JNI into the native render thread. */
internal class StudioUnderUploader {
    private data class Sent(val width: Int, val height: Int, val pixels: ByteArray)
    private val sent = HashMap<Int, Sent>()

    fun offer(id: Int, image: EncodedHudUnder) {
        val previous = sent[id]
        if (previous != null && previous.width == image.width && previous.height == image.height &&
            previous.pixels.contentEquals(image.pixels)
        ) return
        sent[id] = Sent(image.width, image.height, image.pixels)
        RbPlayer.nativeSetHudUnderImage(id, image.pixels, image.width, image.height)
    }
}

/** Renders one gameplay widget offscreen at its placement rect size and uploads the result.
 * The layer is only re-recorded when the supplied state signature, layout/skin props or rect
 * change, plus two short settle passes for asynchronous bitmap loading and pulse animations. */
@Composable
internal fun StudioUnderNode(
    id: String,
    placement: StudioPlacement,
    base: StudioRect,
    scene: StudioScene,
    uploader: StudioUnderUploader,
    underKey: ((String) -> Any?)?,
    body: @Composable () -> Unit,
) {
    if (!placement.visible) return
    val rect = placement.rect
    val size = studioPlacedSize(id, rect, base)
    if (rect.w <= 0f || rect.h <= 0f || size.w <= 0f || size.h <= 0f) return
    val density = LocalDensity.current.density
    val configuration = LocalConfiguration.current
    val layer = rememberGraphicsLayer()
    val channel = remember { Channel<Unit>(Channel.CONFLATED) }
    val recordedNonce = remember { IntArray(1) { -1 } }
    var recordNonce by remember { mutableIntStateOf(0) }
    val textureId = scene.underId(id)
    val props = scene.plan[id].props
    val viewport = scene.viewport
    val revision = SkinStudio.revision
    val atlasRevision = PlayfieldSkinCache.revision
    val stateKey = underKey?.invoke(id)
    val signature = listOf(
        stateKey, props, revision, atlasRevision, viewport.w, viewport.h,
        base.w, base.h, size.w, size.h, rect.w, rect.h,
        configuration.locales[0].toLanguageTag(), density,
    )
    LaunchedEffect(signature) {
        recordNonce++
        delay(180)
        recordNonce++
        delay(420)
        recordNonce++
    }
    LaunchedEffect(layer, textureId) {
        for (ignored in channel) {
            val bitmap = layer.toImageBitmap()
            val encoded = withContext(Dispatchers.Default) { encodeHudUnderBitmap(bitmap) } ?: continue
            uploader.offer(textureId, encoded)
        }
    }
    Box(
        Modifier
            .requiredSize(rect.w.dp, rect.h.dp)
            .drawWithContent {
                val nonce = recordNonce
                if (recordedNonce[0] != nonce) {
                    recordedNonce[0] = nonce
                    layer.record { this@drawWithContent.drawContent() }
                    channel.trySend(Unit)
                }
            },
    ) {
        Box(
            Modifier
                .requiredSize(size.w.dp, size.h.dp)
                .graphicsLayer {
                    transformOrigin = TransformOrigin(0f, 0f)
                    scaleX = rect.w / size.w
                    scaleY = rect.h / size.h
                },
        ) {
            CompositionLocalProvider(LocalHudStaticSnapshot provides true) { body() }
        }
    }
}

/** Builds the native quad JSON for the current behind-notes widgets using the shared scene state. */
internal fun hudUnderQuadsJson(scene: StudioScene, hudShake: Float): String {
    val viewport = scene.viewport
    if (viewport.w <= 1f || viewport.h <= 1f) return "[]"
    val vw = viewport.w.coerceAtLeast(1f)
    val vh = viewport.h.coerceAtLeast(1f)
    val unit = minOf(vw / 768f, vh / 1360f)
    val shiftX = if (hudShake.isFinite()) hudShake * unit / vw else 0f
    val entries = scene.placements.entries
        .filter { (id, placement) ->
            scene.screen == "gameplay" && placement.visible && scene.promoted(id) &&
                scene.plan[id].behindNotes
        }
        .sortedWith(compareBy({ it.value.z }, { it.key }))
    val array = JSONArray()
    for ((id, placement) in entries) {
        val rect = placement.rect
        if (rect.w <= 0f || rect.h <= 0f) continue
        array.put(
            JSONObject()
                .put("id", scene.underId(id))
                .put("x", (rect.x + shiftX) / vw)
                .put("y", rect.y / vh)
                .put("w", rect.w / vw)
                .put("h", rect.h / vh)
                .put("angle", placement.angle)
                .put("alpha", placement.alpha),
        )
    }
    return array.toString()
}

/** Keeps the native behind-notes layer in sync with layout edits, editing mode and HUD shake. */
@Composable
internal fun StudioUnderQuadsEffect(scene: StudioScene, editing: Boolean, hudShake: () -> Float) {
    if (scene.screen != "gameplay") return
    val latestShake by rememberUpdatedState(hudShake)
    DisposableEffect(scene) {
        RbPlayer.nativeClearHudUnder()
        onDispose { RbPlayer.nativeClearHudUnder() }
    }
    LaunchedEffect(scene, editing) {
        if (editing) {
            RbPlayer.nativeSetHudUnderQuads("[]")
            return@LaunchedEffect
        }
        snapshotFlow { hudUnderQuadsJson(scene, latestShake()) }
            .distinctUntilChanged()
            .collect { json -> RbPlayer.nativeSetHudUnderQuads(json) }
    }
}
