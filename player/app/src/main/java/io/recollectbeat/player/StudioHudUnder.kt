package io.recollectbeat.player

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalDensity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** 保留的静态快照标志：静态组件已改为 Canvas 软绘，Compose 侧不再需要它排除动画。 */
internal val LocalHudStaticSnapshot = compositionLocalOf { false }

/** True while the gameplay layout editor is open so behind-notes widgets stay in Compose. */
internal val LocalStudioEditing = compositionLocalOf { false }

/**
 * 十二项高频动态游玩 HUD：游玩期由 `rbrender`（`hud_native`）按 `HudFrame` 用 GPU 实例直接绘制，
 * Compose 侧既不出图也不回读，进入布局编辑或组件设为前景时才回到 Compose 层。
 */
internal val nativeHudWidgets = setOf(
    "score", "rival_score", "combo", "rival_combo", "clear_life_gauge", "just_reflec_gauge",
    "rival_jr_gauge", "judge_counts", "accuracy_rank", "song_progress", "timing_error_bar",
    "timing_text",
)

internal fun isNativeHudWidget(id: String) = id in nativeHudWidgets

internal data class EncodedHudUnder(val width: Int, val height: Int, val pixels: ByteArray)

/** 把软件位图转成与曲绘上传路径一致的直通 RGBA8 字节序。 */
internal fun encodeHudUnderBitmap(bitmap: Bitmap): EncodedHudUnder? {
    val width = bitmap.width
    val height = bitmap.height
    if (width <= 0 || height <= 0) return null
    val argb = IntArray(width * height)
    bitmap.getPixels(argb, 0, width, 0, 0, width, height)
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

/** 上传前按内容去重，避免同一张静态快照重复跨 JNI。 */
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

/**
 * 静态/自定义组件的 behind-notes 通道：后台 `android.graphics.Canvas` 软绘一次并上传，
 * 只有输入签名变化才重画。这里不再使用 `GraphicsLayer.toImageBitmap()`，也没有任何盲拍延时。
 */
@Composable
internal fun StudioStaticUnderNode(
    id: String,
    placement: StudioPlacement,
    base: StudioRect,
    scene: StudioScene,
    uploader: StudioUnderUploader,
    key: Any?,
    paint: (Canvas, Float, Float) -> Unit,
) {
    if (!placement.visible) return
    val rect = placement.rect
    val size = studioPlacedSize(id, rect, base)
    if (rect.w <= 0f || rect.h <= 0f || size.w <= 0f || size.h <= 0f) return
    val density = LocalDensity.current.density
    val textureId = scene.underId(id)
    val viewport = scene.viewport
    val signature = listOf(key, SkinStudio.revision, viewport.w, viewport.h, rect.w, rect.h, density)
    LaunchedEffect(signature) {
        val pixelsWide = staticUnderPixelSize(rect.w, density)
        val pixelsTall = staticUnderPixelSize(rect.h, density)
        val encoded = withContext(Dispatchers.Default) {
            val bitmap = Bitmap.createBitmap(pixelsWide, pixelsTall, Bitmap.Config.ARGB_8888)
            try {
                val canvas = Canvas(bitmap)
                paint(canvas, pixelsWide.toFloat(), pixelsTall.toFloat())
                encodeHudUnderBitmap(bitmap)
            } finally {
                bitmap.recycle()
            }
        } ?: return@LaunchedEffect
        uploader.offer(textureId, encoded)
    }
}

/**
 * 组装 behind-notes 层的四边形 JSON（按 z、再按 id 排序，数组顺序即绘制顺序）。
 *
 * - 十二项动态组件写成 `{"widget": id, ...}`，由 `rbrender` 每帧按 `HudFrame` 展开；
 * - 静态/自定义组件写成 `{"id": 纹理编号, ...}`，沿用已上传的软绘快照；
 * - 震屏位移由原生层从 `HudFrame` 读取，这里不再逐帧改 x，也不再逐帧序列化。
 */
internal fun hudUnderQuadsJson(
    scene: StudioScene,
    hidden: Set<String> = emptySet(),
    defaultStyle: String = "modern_glass",
    widgetProps: (String, JSONObject) -> JSONObject = { _, base -> base },
): String {
    val viewport = scene.viewport
    if (viewport.w <= 1f || viewport.h <= 1f) return "[]"
    val vw = viewport.w.coerceAtLeast(1f)
    val vh = viewport.h.coerceAtLeast(1f)
    val entries = scene.placements.entries
        .filter { (id, placement) ->
            scene.screen == "gameplay" && placement.visible && scene.behindNotes(id) && id !in hidden
        }
        .sortedWith(compareBy({ it.value.z }, { it.key }))
    val array = JSONArray()
    for ((id, placement) in entries) {
        val rect = placement.rect
        if (rect.w <= 0f || rect.h <= 0f) continue
        val entry = JSONObject()
            .put("x", rect.x / vw)
            .put("y", rect.y / vh)
            .put("w", rect.w / vw)
            .put("h", rect.h / vh)
            .put("angle", placement.angle)
            .put("alpha", placement.alpha.coerceIn(0f, 1f))
        if (isNativeHudWidget(id)) {
            val base = JSONObject(scene.spec(id).props)
            val props = widgetProps(id, JSONObject(base.toString()))
            // 组件属性里显式关掉（或宿主按设置关掉）时不进原生层。
            if (!props.optBoolean("enabled", true)) continue
            entry.put("widget", id).put("style", base.styleOr(defaultStyle))
            if (props.length() > 0) entry.put("props", props)
        } else {
            entry.put("id", scene.underId(id))
        }
        array.put(entry)
    }
    return array.toString()
}

/** 布局编辑、皮肤或组件参数变化时才重发 JSON；游玩期间完全不碰这里。 */
@Composable
internal fun StudioUnderQuadsEffect(
    scene: StudioScene,
    editing: Boolean,
    hidden: Set<String>,
    styleRevision: Int,
    defaultStyle: String,
    widgetProps: (String, JSONObject) -> JSONObject,
) {
    if (scene.screen != "gameplay") return
    val latestStyle by rememberUpdatedState(defaultStyle)
    val latestProps by rememberUpdatedState(widgetProps)
    DisposableEffect(scene) {
        RbPlayer.nativeClearHudUnder()
        onDispose { RbPlayer.nativeClearHudUnder() }
    }
    val json = remember(scene.viewport, scene.safe, scene.field, scene.plan, scene.placements, hidden, styleRevision, editing) {
        if (editing) {
            "[]"
        } else {
            hudUnderQuadsJson(scene, hidden, latestStyle, { id, base -> latestProps(id, base) })
        }
    }
    LaunchedEffect(json) { RbPlayer.nativeSetHudUnderQuads(json) }
}

/**
 * 补全原生层读取的组件参数：把宿主才知道的运行时事实（本侧是否红色、是否横屏、是否显示时序、
 * 当前应用语言）写进组件 props。已显式写过的键保持原值。
 *
 * [locale] 决定原生层内置点阵字体的本地化标签（早/晚/对手/偏差…），必须与 `stringResource`
 * 使用的应用语言一致，而不是系统语言。
 */
internal fun hudNativeProps(
    id: String,
    base: JSONObject,
    red: Boolean,
    wide: Boolean,
    showTiming: Boolean,
    locale: String = DEFAULT_LANGUAGE_TAG,
): JSONObject {
    // 只下发原生层认识的键并统一类型：原生解析对类型严格，脏键会让整批 quads 被拒绝。
    val props = JSONObject()
    for (key in NATIVE_BOOL_PROPS) if (base.has(key)) props.put(key, base.optBoolean(key, true))
    base.optString("shape").takeIf { it.isNotBlank() }?.let { props.put("shape", it) }
    if (base.has("range_ms")) props.put("range_ms", base.optInt("range_ms", 100))
    if (isNativeHudWidget(id)) props.put("locale", locale)
    when (id) {
        "score", "combo", "just_reflec_gauge" -> if (!props.has("red")) props.put("red", red)
        "judge_counts" -> if (!props.has("vertical")) props.put("vertical", wide)
        "timing_text", "timing_error_bar" -> if (!props.has("enabled")) props.put("enabled", showTiming)
    }
    return props
}

private val NATIVE_BOOL_PROPS = listOf(
    "red", "vertical", "show_rank", "show_accuracy", "show_bar", "show_ur", "enabled",
)

/** 静态 behind-notes 组件的软绘接口；`supports` 为 false 时宿主回退到 Compose 前景层。 */
internal interface StudioStaticUnder {
    /** 输入签名：变化才重绘。`props` 是该组件在布局计划里的参数。 */
    fun key(id: String, props: JSONObject): Any?

    /** 是否实现了该 widget 的软绘。 */
    fun supports(id: String): Boolean

    /** 在 dp 坐标画布上绘制 `id`。 */
    fun paint(id: String, props: JSONObject, canvas: Canvas, width: Float, height: Float): Boolean
}
