package io.recollectbeat.player

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import org.json.JSONObject
import kotlin.math.roundToInt

private val panel = Color(0xF511192D)
private val tile = Color(0xFF202C43)
private val gold = Color(0xFFFFDA91)
private val shape = RoundedCornerShape(10.dp)
private val widgetIds = studioScreens.values.flatten().distinct() + "custom_widget"

@Composable
private fun profileLabel(profile: String) = stringResource(when (profile.substringAfter('.')) {
    "landscape" -> R.string.bp_landscape
    "dual" -> R.string.bp_dual
    else -> R.string.bp_portrait
})

@Composable
private fun widgetLabels(): Map<String, String> {
    val names = androidx.compose.ui.res.stringArrayResource(R.array.bp_widget_names)
    return remember(names) { widgetIds.zip(names.asList()).toMap() }
}

@Composable
internal fun StudioEntry(modifier: Modifier, open: () -> Unit) {
    val label = stringResource(R.string.bp_edit)
    Box(
        modifier.padding(3.dp).size(32.dp).clip(shape).background(panel.copy(alpha = 0.72f))
            .semantics { contentDescription = label }.clickable(role = Role.Button, onClick = open),
        contentAlignment = Alignment.Center,
    ) { Text("✎", fontSize = 19.sp, color = gold) }
}

@Composable
private fun Tool(label: String, active: Boolean = false, enabled: Boolean = true, action: () -> Unit) {
    Box(
        Modifier.height(40.dp).widthIn(min = 40.dp).clip(shape)
            .background(if (active) gold else tile)
            .clickable(enabled = enabled, role = Role.Button, onClick = action).padding(horizontal = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = if (!enabled) Color(0xFF8995A9) else if (active) panel else Color.White, fontSize = 13.sp, maxLines = 1)
    }
}

@Composable
private fun Picker(label: String, items: List<String>, choose: (Int) -> Unit) {
    var visible by remember { mutableStateOf(false) }
    Box {
        Tool("$label ▾") { visible = true }
        DropdownMenu(expanded = visible, onDismissRequest = { visible = false }, containerColor = panel) {
            for ((i, item) in items.withIndex()) {
                DropdownMenuItem(text = { Text(item, color = Color.White) }, onClick = { visible = false; choose(i) })
            }
        }
    }
}

@Composable
private fun Strip(content: @Composable RowScope.() -> Unit) {
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

@Composable
private fun NineGrid(name: String, index: Int, choose: (Int) -> Unit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(name, fontSize = 12.sp, color = gold)
        repeat(3) { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                repeat(3) { column ->
                    val i = row * 3 + column
                    Box(
                        Modifier.padding(vertical = 1.dp).size(32.dp).clip(RoundedCornerShape(5.dp))
                            .background(if (i == index) gold else tile)
                            .semantics { contentDescription = "$name ${studioAnchors[i]}" }
                            .clickable(role = Role.Button) { choose(i) },
                        contentAlignment = Alignment.Center,
                    ) { Text("•", color = if (i == index) panel else Color.White) }
                }
            }
        }
    }
}

@Composable
private fun NudgeTools(editor: Blueprint) {
    Tool("±${editor.step} dp") { editor.step = if (editor.step == 1) 5 else 1 }
    Tool("←") { editor.nudge(-1, 0) }
    Tool("↑") { editor.nudge(0, -1) }
    Tool("↓") { editor.nudge(0, 1) }
    Tool("→") { editor.nudge(1, 0) }
}

@Composable
private fun BatchInspector(editor: Blueprint) {
    val count = editor.selection.size
    val labels = androidx.compose.ui.res.stringArrayResource(R.array.bp_alignments)
    Strip {
        NudgeTools(editor)
        Tool(stringResource(R.string.bp_clear_selection)) { editor.select(null) }
    }
    Strip {
        for (action in StudioAlignment.entries) {
            Tool(labels[action.ordinal], enabled = count >= action.minimum) {
                editor.apply(editor.batch(editor.scene.plan, editor.scene.placements, action))
            }
        }
    }
}

@Composable
private fun Inspector(editor: Blueprint, id: String) {
    val scene = editor.scene
    val spec = scene.plan[id]
    val rect = scene.placements[id]?.rect
    val props = remember(spec.props) { JSONObject(spec.props) }
    Strip {
        Tool(stringResource(if (spec.locked) R.string.bp_unlock else R.string.bp_lock), spec.locked) {
            editor.apply(scene.plan.changed(id, spec.copy(locked = !spec.locked)))
        }
        Tool(stringResource(if (spec.visible) R.string.bp_hide else R.string.bp_show), enabled = !spec.locked && id !in studioCritical) {
            editor.edit { it.copy(visible = !it.visible) }
        }
        Tool(stringResource(R.string.bp_reset_node), enabled = !spec.locked) { editor.apply(scene.plan.changed(id, null)) }
        if (spec.locked) return@Strip
        if (id.startsWith("custom_widget:")) {
            BasicTextField(
                value = props.optString("text"), singleLine = true,
                onValueChange = { value -> editor.edit { it.copy(props = JSONObject(it.props).put("text", value.take(100)).toString()) } },
                modifier = Modifier.width(164.dp).background(tile, shape).padding(10.dp), textStyle = TextStyle(color = gold, fontSize = 14.sp),
            )
        }
        if (id == "song_grid") Tool(stringResource(R.string.bp_compact), props.optBoolean("compact")) {
            editor.edit { it.copy(props = JSONObject(it.props).put("compact", !props.optBoolean("compact")).toString()) }
        }
        if (scene.screen == "gameplay") {
            val styles = listOf("modern_glass", "arcade_bitmap", "arcade_afp", "minimal")
            Picker(props.optString("style").ifBlank { stringResource(R.string.bp_style) }, styles) { i ->
                editor.edit { it.copy(props = JSONObject(it.props).put("style", styles[i]).toString()) }
            }
            val flag = when (id) {
                "judge_counts" -> "vertical"
                "timing_error_bar", "timing_text", "debug_perf" -> "enabled"
                else -> null
            }
            if (flag != null) Tool(stringResource(if (flag == "vertical") R.string.bp_vertical else R.string.bp_enabled), props.optBoolean(flag)) {
                editor.edit { it.copy(props = JSONObject(it.props).put(flag, !props.optBoolean(flag)).toString()) }
            }
        }
    }
    if (spec.locked) return
    Strip {
        NudgeTools(editor)
        Tool("−15°") { editor.edit { it.copy(angle = (it.angle - 15) % 360) } }
        Tool("${spec.angle.roundToInt()}° +15°") { editor.edit { it.copy(angle = (it.angle + 15) % 360) } }
        if (scene.screen == "gameplay" && rect != null) {
            Tool(stringResource(R.string.bp_field), spec.field) {
                editor.edit { old ->
                    val converted = old.copy(
                        field = !old.field,
                        width = if (old.relativeSize || old.width == null) old.width
                            else rect.w / old.sx * if (old.field) 1f else 768f / scene.field.w,
                        height = if (old.relativeSize || old.height == null) old.height
                            else rect.h / old.sy * if (old.field) 1f else 1360f / scene.field.h,
                    )
                    converted.at(rect, editor.space(converted))
                }
            }
        }
    }
    Strip {
        for (dir in listOf(-1, 1)) {
            val sign = if (dir < 0) "−" else "+"
            Tool("${(spec.sx * 100).roundToInt()}% $sign") {
                editor.edit { it.copy(sx = (it.sx + dir * 0.05f).coerceIn(0.1f, 5f), sy = (it.sy + dir * 0.05f).coerceIn(0.1f, 5f)) }
            }
            Tool("α ${(spec.alpha * 100).roundToInt()} $sign") {
                editor.edit { it.copy(alpha = (it.alpha + dir * 0.05f).coerceIn(if (id in studioCritical) 0.15f else 0f, 1f)) }
            }
            Tool("Z ${spec.z} $sign") { editor.edit { it.copy(z = (it.z + dir).coerceIn(-1000, 1000)) } }
        }
    }
    if (rect != null) Strip {
        NineGrid(stringResource(R.string.bp_anchor), spec.anchor ?: 0) { i -> editor.edit { it.at(rect, editor.space(it), a = i) } }
        NineGrid(stringResource(R.string.bp_origin), spec.origin) { i -> editor.edit { it.at(rect, editor.space(it), o = i) } }
        Text("  ${rect.x.roundToInt()}, ${rect.y.roundToInt()}\n  ${rect.w.roundToInt()} × ${rect.h.roundToInt()} dp", color = gold, fontSize = 13.sp)
    }
}

@Composable
private fun Controls(editor: Blueprint, modifier: Modifier, switch: ((String) -> Unit)?, close: () -> Unit) {
    val scene = editor.scene
    val ids = (studioScreens.getValue(scene.screen) + scene.bases.keys + scene.plan.entries.keys).distinct()
    val plan = scene.plan
    val presets = studioPresetNames(scene.screen)
    val selected = editor.selected?.takeIf { it in ids }
    val labels = widgetLabels()
    fun name(id: String): String {
        labels[id]?.let { return it }
        val props = JSONObject(plan[id].props)
        return props.optString("text").take(20).ifBlank { props.stickerRef()?.takeLast(28) ?: labels["custom_widget"] ?: id }
    }
    fun addSticker(props: JSONObject) {
        val id = "custom_widget:${System.nanoTime()}"
        if (editor.multi) editor.toggleMulti()
        editor.apply(scene.plan.changed(id, StudioSpec(anchor = 4, origin = 4, props = props.toString())))
        editor.selectOnly(id)
        editor.expanded = true
    }
    var pickingImage by remember(editor) { mutableStateOf(false) }
    if (pickingImage) StickerPicker({ pickingImage = false }) { addSticker(JSONObject().put("image", it)) }
    val preview = stringResource(R.string.bp_preview)
    Column(
        modifier.fillMaxWidth().background(if (editor.preview) Color.Transparent else panel, shape)
            .padding(5.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            // Keep the hold target mounted while every other tool is hidden.
            Box(
                Modifier.size(40.dp).clip(shape).background(if (editor.preview) Color.Transparent else tile)
                    .semantics { contentDescription = preview }.pointerInput(editor) {
                        awaitEachGesture {
                            awaitFirstDown().consume()
                            editor.preview = true
                            try {
                                do {
                                    val event = awaitPointerEvent()
                                    event.changes.forEach { it.consume() }
                                } while (event.changes.any { it.pressed })
                            } finally { editor.preview = false }
                        }
                    }, contentAlignment = Alignment.Center,
            ) { if (!editor.preview) Text("◉", color = gold, fontSize = 20.sp) }
            if (editor.preview) return@Row
            Tool(if (editor.expanded) "−" else "+", editor.expanded) { editor.expanded = !editor.expanded }
            Tool("↶", enabled = editor.history.canUndo) { editor.restore(editor.history.undo(plan)) }
            Tool("↷", enabled = editor.history.canRedo) { editor.restore(editor.history.redo(plan)) }
            Spacer(Modifier.weight(1f))
            Tool("⇅") { editor.top = !editor.top }
            Tool(stringResource(R.string.bp_save), true) { if (scene.save()) close() else editor.failed = true }
        }
        if (editor.preview) return@Column
        if (editor.failed) Text(stringResource(R.string.bp_failed), color = gold)
        Strip {
            val multiLabel = stringResource(R.string.bp_multi) + if (editor.multi) " · ${editor.selection.size}" else ""
            Tool(multiLabel, editor.multi) {
                editor.toggleMulti()
                editor.expanded = true
            }
            val choices = if (editor.multi) ids.filter(editor::selectable) else ids
            Picker(selected?.let(::name) ?: stringResource(R.string.bp_nodes), choices.map {
                when {
                    it in editor.selection -> "✓ " + name(it)
                    !plan[it].visible -> "○ " + name(it)
                    else -> name(it)
                }
            }) {
                editor.select(choices[it])
                editor.expanded = true
            }
            Picker(presets.getOrElse(plan.preset) { presets.first() }, presets) {
                editor.apply(studioPreset(scene.profile, it))
                editor.select(null)
            }
            if (switch != null) {
                val profiles = studioProfiles(scene.screen)
                Picker(profileLabel(scene.profile), profiles.map { profileLabel(it) }) { index ->
                    if (profiles[index] != scene.profile) {
                        if (plan == editor.initial || scene.save()) switch(profiles[index]) else editor.failed = true
                    }
                }
            } else Text(profileLabel(scene.profile), color = gold, fontSize = 12.sp)
            Tool(stringResource(R.string.bp_snap), editor.snap && !editor.multi, enabled = !editor.multi) { editor.snap = !editor.snap }
            Tool("${stringResource(R.string.bp_grid)} ${scene.grid}", scene.grid > 0) {
                scene.grid = (scene.grid + 8) % 24
                if (scene.grid > 0) editor.snap = true
            }
            Tool(stringResource(R.string.bp_text), enabled = plan.entries.size < 128) {
                addSticker(JSONObject().put("text", "RecollectBeat"))
            }
            Tool(stringResource(R.string.bp_image), enabled = plan.entries.size < 128) {
                pickingImage = true
            }
            Tool(stringResource(R.string.bp_reset)) { editor.apply(StudioPlan()); editor.select(null) }
            Tool(stringResource(R.string.bp_cancel)) { scene.plan = editor.initial; close() }
        }
        if (editor.expanded && selected != null) {
            Column(Modifier.heightIn(max = 220.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (editor.multi) BatchInspector(editor) else Inspector(editor, selected)
            }
        }
    }
}

@Composable
internal fun StudioEditor(screen: String, onClose: () -> Unit) {
    val name = screen.substringBefore('.')
    val current = studioContext(screen)
    var profile by remember(current) { mutableStateOf(current) }
    val live = studioLiveScene(name)
    val scene = live ?: rememberStudioScene(profile)
    val editor = remember(scene) { Blueprint(scene) }
    DisposableEffect(scene) {
        scene.editing = true
        onDispose { scene.editing = false; scene.moving = null }
    }
    BackHandler { scene.plan = editor.initial; onClose() }
    val padding = screenSafePadding()
    Box(Modifier.fillMaxSize().zIndex(12000f)) {
        if (live != null) BlueprintCanvas(editor) else WorkshopCanvas(editor)
        val margins = if (live != null && name == "ready") Modifier.padding(4.dp) else Modifier.padding(
            start = padding.start, end = padding.end, top = padding.top, bottom = padding.bottom,
        )
        Controls(
            editor, Modifier.align(if (editor.top) Alignment.TopCenter else Alignment.BottomCenter).then(margins),
            if (live == null) ({ next -> profile = next }) else null, onClose,
        )
    }
}

/** A fitted reference viewport allows editing a portrait profile from a landscape workshop. */
@Composable
private fun WorkshopCanvas(editor: Blueprint) {
    val scene = editor.scene
    val wide = scene.profile.endsWith("landscape")
    val viewport = if (wide) StudioRect(0f, 0f, 760f, 360f) else StudioRect(0f, 0f, 360f, 740f)
    val labels = widgetLabels()
    val samples = remember(scene) { studioSamples(scene.screen, viewport) }
    SideEffect {
        scene.safe = viewport
        scene.field = viewport.field()
        scene.samples = samples
    }
    BoxWithConstraints(
        Modifier.fillMaxSize().background(Color(0xFF070C19)).pointerInput(Unit) {
            awaitEachGesture { awaitFirstDown().consume() }
        }, contentAlignment = Alignment.Center,
    ) {
        val factor = minOf(maxWidth.value / viewport.w, maxHeight.value / viewport.h)
        CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density * factor.coerceAtLeast(0.01f))) {
            Box(Modifier.size(viewport.w.dp, viewport.h.dp).clip(shape).background(panel)) {
                val placements = scene.placements.entries.sortedByDescending { it.value.rect.w * it.value.rect.h }
                for ((id, p) in placements) {
                    val base = scene.bases[id] ?: continue
                    if (id.startsWith("custom_widget:")) {
                        key(id) { StudioPlaced(id, p, base) { StudioSticker(scene.plan[id].props) } }
                        continue
                    }
                    StudioPlaced(id, p, base) {
                        Box(Modifier.fillMaxSize().background(tile).border(1.dp, gold.copy(alpha = 0.3f)), contentAlignment = Alignment.Center) {
                            val label = when (id) {
                                "score" -> "012450"
                                "combo" -> "128 ×"
                                "accuracy_rank" -> "98.42%  AAA+"
                                "rank_emblem" -> "AAA+"
                                "timing_text" -> "−2 ms · UR 64"
                                "judge_counts" -> "128 / 6 / 1 / 0 / 0"
                                else -> labels[id] ?: JSONObject(scene.plan[id].props).optString("text")
                            }
                            Text(label, color = gold, fontSize = 11.sp, maxLines = 1)
                        }
                    }
                }
                Box(Modifier.zIndex(11000f)) { BlueprintCanvas(editor) }
            }
        }
    }
}

internal fun studioSamples(screen: String, safe: StudioRect) = buildMap {
    val wide = safe.w > safe.h
    fun slot(id: String, left: Int, top: Int, w: Int, h: Int) {
        put(id, StudioRect(left.toFloat(), top.toFloat(), w.toFloat(), h.toFloat()))
    }
    when (screen) {
        "gameplay" -> {
            val right = safe.w.toInt() - 12
            val bottom = safe.h.toInt() - 12
            val row = if (wide) 10 else 52
            val rival = if (wide) bottom - 50 else bottom - 90
            slot("controls_bar", right - 76, 8, 76, 36)
            slot("song_info", 12, if (wide) 88 else 8, if (wide) 208 else 248, 34)
            slot("accuracy_rank", 12, row, 160, 38)
            slot("score", 12, row + 38, 110, 38)
            slot("combo", right - 138, safe.cy.toInt() - 35, 138, 74)
            slot("rival_score", 12, rival, 92, 32)
            slot("rival_combo", 104, rival, 66, 32)
            slot("clear_life_gauge", right - 148, 48, 148, 30)
            slot("just_reflec_gauge", right - 148, 79, 148, 16)
            slot("rival_jr_gauge", 12, rival + 33, 148, 16)
            slot("timing_text", 12, 130, 248, 18)
            slot("active_mods", right - if (wide) 300 else 156, if (wide) 8 else 104, if (wide) 216 else 156, 28)
            slot("judge_counts", 12, if (wide) 156 else bottom - 28, if (wide) 104 else right - 12, if (wide) 112 else 28)
            slot("judgement_caption_anchor", safe.cx.toInt() - 56, (safe.h * 0.72f).toInt(), 112, 28)
            slot("timing_error_bar", safe.cx.toInt() - 100, bottom - if (wide) 33 else 123, 200, 24)
            slot("debug_perf", right - 170, bottom - 88, 170, 52)
            slot("song_progress", 12, bottom, right - 12, 3)
        }
        "select" -> {
            slot("brand_header", 12, 8, 178, 36)
            slot("settings_button", safe.w.toInt() - 108, 8, 96, 36)
            slot("command_bar", if (wide) 196 else 12, if (wide) 8 else 50, if (wide) 450 else 336, 44)
            val x = if (wide) 310 else 12
            val w = if (wide) 438 else 336
            slot("difficulty_rail", x, if (wide) 58 else 100, w, 38)
            slot("folder_breadcrumb", x, if (wide) 98 else 144, w, 28)
            slot("detail_panel", 12, if (wide) 58 else 180, if (wide) 288 else 336, if (wide) 290 else 122)
            slot("decide_action", if (wide) 18 else 246, if (wide) 300 else 262, if (wide) 276 else 96, 36)
            slot("song_grid", x, if (wide) 130 else 310, w, if (wide) 218 else 418)
            slot("quick_scrollbar", x, safe.h.toInt() - 36, w, 24)
        }
        "ready" -> {
            val dock = if (wide) 242 else 328
            val x = if (wide) 276 else 16
            val y = if (wide) 18 else 186
            val w = if (wide) 466 else 328
            slot("song_hero", 16, 36, dock, 74)
            slot("mod_summary_bar", 16, 120, dock, 52)
            slot("tab_panel", x, y, w, 44)
            slot("hi_speed_console", x, y + 56, w, 88)
            slot("color_selector", x, y + 154, w, 74)
            slot("gauge_selector", x, y + 238, w, 64)
            slot("skip_ready_toggle", 16, if (wide) 188 else 646, dock, 44)
            slot("action_buttons", 16, if (wide) 272 else 566, dock, 56)
        }
        "result" -> {
            slot("result_header", 12, 8, safe.w.toInt() - 24, 42)
            slot("song_banner", 12, 58, if (wide) 290 else 336, 120)
            slot("clear_status_title", if (wide) 158 else 248, if (wide) 136 else 62, 92, 32)
            slot("rank_emblem", if (wide) 164 else 96, if (wide) 62 else 228, 70, 48)
            slot("score_card", 12, 188, if (wide) 290 else 164, if (wide) 103 else 292)
            slot("rival_score_card", if (wide) 332 else 184, 188, if (wide) 186 else 164, if (wide) 140 else 292)
            slot("judge_breakdown", if (wide) 332 else 20, if (wide) 82 else 346, if (wide) 390 else 148, 80)
            slot("skill_collection_card", 12, if (wide) 252 else 488, 164, if (wide) 36 else 114)
            slot("timing_summary_card", if (wide) 526 else 184, if (wide) 188 else 488, if (wide) 196 else 164, if (wide) 140 else 114)
            slot("analysis_dashboard", if (wide) 314 else 12, if (wide) 58 else 614, if (wide) 434 else 336, if (wide) 290 else 112)
            slot("action_buttons", if (wide) 12 else 242, if (wide) 300 else 98, if (wide) 290 else 102, if (wide) 44 else 76)
        }
    }
}
