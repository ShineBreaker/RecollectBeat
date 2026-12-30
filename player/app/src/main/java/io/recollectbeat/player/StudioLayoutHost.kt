package io.recollectbeat.player

import android.content.Context
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import org.json.JSONObject
import java.io.File

private val LocalLayout = compositionLocalOf<StudioScene?> { null }
private val liveGameplay = mutableStateListOf<StudioScene>()
private var layoutRevision by mutableIntStateOf(0)

internal class StudioSlot(val body: @Composable () -> Unit) {
    var base by mutableStateOf<StudioRect?>(null)
}

internal class StudioScene(val profile: String, val file: File, initial: StudioPlan) {
    val screen = profile.substringBefore('.')
    var plan by mutableStateOf(initial)
    var safe by mutableStateOf(StudioRect(0f, 0f, 360f, 720f))
    var field by mutableStateOf(safe.field())
    var viewport by mutableStateOf(StudioRect(0f, 0f, 1f, 1f))
    var root by mutableStateOf(androidx.compose.ui.geometry.Offset.Zero)
    private val underIds = HashMap<String, Int>()
    private var nextUnderId = 1
    fun underId(id: String): Int = underIds.getOrPut(id) { nextUnderId++ }
    val slots = mutableStateMapOf<String, StudioSlot>()
    var samples by mutableStateOf<Map<String, StudioRect>>(emptyMap())
    var editing by mutableStateOf(false)
    var moving by mutableStateOf<String?>(null)
    var grid by mutableIntStateOf(0)
    val bases by derivedStateOf {
        buildMap {
            putAll(samples)
            for ((id, slot) in slots) slot.base?.let { put(id, it) }
            for ((id, spec) in plan.entries) if (id.startsWith("custom_widget:")) {
                val height = if (JSONObject(spec.props).stickerRef() == null) 32f else 120f
                put(id, StudioRect(safe.cx - 60, safe.cy - height / 2, 120f, height))
            }
        }
    }
    // Keep navigation and action targets in the host hit-test plane when other
    // widgets are raised over them. A pristine page never leaves its native flow.
    fun promoted(id: String): Boolean = id in plan.entries || (plan.entries.isNotEmpty() && when (id) {
        "settings_button", "controls_bar", "command_bar", "difficulty_rail", "folder_breadcrumb" -> true
        "decide_action" -> "detail_panel" !in plan.entries
        "action_buttons" -> screen == "result" || "tab_panel" in plan.entries
        else -> false
    })

    fun defaultBehindNotes(id: String): Boolean = screen == "gameplay" && studioDefaultBehindNotes(id)

    /** Resolved spec for editing: an untouched slot starts from the screen-aware defaults. */
    fun spec(id: String): StudioSpec = plan.entries[id] ?: StudioSpec(behindNotes = defaultBehindNotes(id))

    fun behindNotes(id: String): Boolean = screen == "gameplay" &&
        (plan.entries[id]?.behindNotes ?: studioDefaultBehindNotes(id))

    // Measured positions, not the HUD clock or text, invalidate the solver.
    val placements by derivedStateOf {
        if (!editing && plan.entries.isEmpty()) {
            if (screen == "gameplay") bases.mapValues { (_, base) -> StudioPlacement(base) } else emptyMap()
        } else studioSolve(plan, safe, field.takeIf { screen == "gameplay" }, bases, moving, grid)
    }

    fun save(): Boolean = runCatching {
        // A workshop viewport is fitted inside the current window and may represent
        // the opposite orientation. Persist its offsets proportionally, not as device dp.
        val output = if (samples.isEmpty()) plan else plan.copy(entries = plan.entries.mapValues { (_, spec) ->
            if (spec.anchor == null || spec.field || spec.fractional) spec
            else spec.copy(fractional = true, dx = spec.dx / safe.w, dy = spec.dy / safe.h)
        })
        val document = output.json()
        require(document.toString().toByteArray().size <= 524288)
        file.atomicJson(document)
        layoutRevision++
    }.isSuccess
}

private fun readPlan(context: Context, file: File, ref: String, profile: String): StudioPlan {
    fun parse(source: File) = runCatching {
        if (source.length() !in 1..524288) return@runCatching null
        StudioPlan.read(source.readText(), profile)
    }.getOrNull()
    return parse(file) ?: ref.takeIf { it.isNotBlank() }?.let { SkinStudio.asset(context, it) }?.let(::parse) ?: StudioPlan()
}

@Composable
internal fun rememberStudioScene(profile: String): StudioScene {
    val context = LocalContext.current
    val revision = SkinStudio.revision
    val ref = remember(revision, profile) {
        SkinStudio.active(context).optJSONObject("layouts")?.optString(profile.substringBefore('.')).orEmpty()
    }
    return remember(profile, ref, revision, layoutRevision) {
        val file = studioLayoutFile(UserDataStorage.directory(context), profile, ref)
        StudioScene(profile, file, readPlan(context, file, ref, profile))
    }
}

@Composable
internal fun studioContext(screen: String): String {
    val context = LocalContext.current
    if ('.' in screen) return screen
    val dual = screen == "gameplay" && remember(context) { PlayerSettings.load(context).dualPlay }
    return when {
        dual -> "gameplay.dual"
        isLandscapeScreen() -> "$screen.landscape"
        else -> "$screen.portrait"
    }
}

@Composable
internal fun studioLiveScene(screen: String): StudioScene? = LocalLayout.current?.takeIf { it.screen == screen }
    ?: liveGameplay.lastOrNull()?.takeIf { screen == "gameplay" }

@Composable
internal fun studioMoved(id: String): Boolean = LocalLayout.current?.promoted(id) == true

@Composable
internal fun studioWidgetProps(id: String): JSONObject? {
    val scene = LocalLayout.current ?: return null
    val spec = scene.plan.entries[id] ?: return null
    val caption = id == "judgement_caption_anchor"
    val rect = if (caption) scene.placements[id]?.rect else null
    return remember(spec, rect, scene.field) {
        JSONObject(spec.props).apply {
            if (rect != null) {
                if (spec.anchor != null || spec.dy != 0f) {
                    put("pos_fraction", ((rect.cy - scene.field.y) / scene.field.h).coerceIn(0f, 1f))
                }
                if (spec.sx != 1f || !has("scale")) put("scale", spec.sx)
            }
        }
    }
}

/** A moved widget leaves its slot in the native page flow. Its actual content (including
 * remembered state and pointer handlers) moves above scroll/clip ancestors in the host. */
@Composable
internal fun StudioNode(screen: String, id: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val scene = LocalLayout.current
    if (scene == null || scene.screen != screen.substringBefore('.')) {
        Box(modifier) { content() }
        return
    }
    val latest by rememberUpdatedState(content)
    val slot = remember(scene, id) { StudioSlot(movableContentOf { latest() }) }
    DisposableEffect(scene, id) {
        scene.slots[id] = slot
        onDispose { if (scene.slots[id] === slot) scene.slots.remove(id) }
    }
    val density = LocalDensity.current.density
    val root = scene.root
    val base = slot.base
    val placed = scene.placements[id] != null && base != null
    val promoted = scene.promoted(id) && placed
    val under = scene.screen == "gameplay" && scene.behindNotes(id) && !LocalStudioEditing.current
    // 十二项动态组件在音符后由原生层绘制，Compose 连内容都不组合，彻底省掉测量与重组。
    val native = under && isNativeHudWidget(id)
    val hosted = promoted || (under && placed)
    Box(modifier, propagateMinConstraints = true) {
        Box(Modifier.onGloballyPositioned { coordinates ->
            val p = (coordinates.positionInRoot() - root) / density
            val size = coordinates.size
            if (size.width > 0 && size.height > 0) {
                slot.base = StudioRect(p.x, p.y, size.width / density, size.height / density)
            }
        }.then(if (under) Modifier.drawWithContent {} else Modifier)) {
            if (hosted) Spacer(Modifier.size(base.w.dp, base.h.dp))
            else if (!native) slot.body()
        }
    }
}

internal fun studioPlacedSize(id: String, rect: StudioRect, base: StudioRect): StudioRect = when (id) {
    "tab_panel" -> rect.copy(h = base.h)
    in studioBoxes -> rect
    else -> base
}

@Composable
internal fun StudioPlaced(id: String, p: StudioPlacement, base: StudioRect, body: @Composable () -> Unit) {
    if (!p.visible) return
    val rect = p.rect
    // Reflow grid and dashboard content; the READY strip computes its own intrinsic
    // height from the tab typography, so scale that axis around its center instead.
    val size = studioPlacedSize(id, rect, base)
    val safety = when (id) {
        "settings_button", "action_buttons", "controls_bar", "decide_action" -> 7500f
        "command_bar", "difficulty_rail", "folder_breadcrumb", "tab_panel", "quick_scrollbar" -> 5000f
        "detail_panel" -> 3000f
        "song_grid" -> 1000f
        else -> 0f
    }
    Box(
        Modifier.zIndex(1001f + safety + p.z)
            .absoluteOffset((rect.cx - size.w / 2).dp, (rect.cy - size.h / 2).dp)
            .requiredSize(size.w.dp, size.h.dp)
            .graphicsLayer {
                scaleX = rect.w / size.w
                scaleY = rect.h / size.h
                rotationZ = p.angle
                alpha = p.alpha
            },
    ) { body() }
}

@Composable
internal fun StudioLayoutHost(
    screen: String,
    modifier: Modifier = Modifier,
    editing: Boolean = false,
    underHidden: Set<String> = emptySet(),
    underStyleRevision: Int = 0,
    underDefaultStyle: String = "modern_glass",
    underProps: (String, JSONObject) -> JSONObject = { _, base -> base },
    staticUnder: StudioStaticUnder? = null,
    content: @Composable () -> Unit,
) {
    val scene = rememberStudioScene(studioContext(screen))
    val density = LocalDensity.current.density
    val padding = screenSafePadding()
    val inset = scene.screen != "ready"
    val uploader = remember(scene) { StudioUnderUploader() }
    if (scene.screen == "gameplay") DisposableEffect(scene) {
        liveGameplay.add(scene)
        onDispose { liveGameplay.remove(scene) }
    }
    CompositionLocalProvider(LocalLayout provides scene, LocalStudioEditing provides editing) {
        Box(modifier.onGloballyPositioned { c ->
            scene.root = c.positionInRoot()
            val w = c.size.width / density
            val h = c.size.height / density
            val full = StudioRect(0f, 0f, w, h)
            scene.viewport = full
            scene.field = full.field()
            scene.safe = if (inset) StudioRect(
                padding.start.value, padding.top.value,
                (w - padding.start.value - padding.end.value).coerceAtLeast(1f),
                (h - padding.top.value - padding.bottom.value).coerceAtLeast(1f),
            ) else full
        }) {
            content()
            for ((id, p) in scene.placements) {
                val under = scene.screen == "gameplay" && scene.behindNotes(id) && !editing
                if (!under && !scene.promoted(id)) continue
                val base = scene.bases[id] ?: continue
                key(id) {
                    val slot = scene.slots[id]
                    when {
                        // 十二项动态组件由 rbrender 原生绘制，这里什么都不放。
                        under && isNativeHudWidget(id) -> Unit
                        // 静态与自定义组件：后台软绘一次并上传，不走 toImageBitmap。
                        under && staticUnder != null && staticUnder.supports(id) -> {
                            val painter = staticUnder
                            val baseProps = remember(id, scene.plan[id]?.props) {
                                JSONObject(scene.spec(id).props)
                            }
                            StudioStaticUnderNode(
                                id, p, base, scene, uploader, painter.key(id, baseProps),
                            ) { canvas, w, h -> painter.paint(id, baseProps, canvas, w, h) }
                        }
                        id.startsWith("custom_widget:") ->
                            StudioPlaced(id, p, base) { StudioSticker(scene.plan[id].props) }
                        slot != null -> StudioPlaced(id, p, base, slot.body)
                    }
                }
            }
            StudioUnderQuadsEffect(
                scene, editing, underHidden, underStyleRevision, underDefaultStyle, underProps,
            )
        }
    }
}
