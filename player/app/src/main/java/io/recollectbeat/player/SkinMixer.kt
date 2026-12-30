package io.recollectbeat.player

import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.util.Locale
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

@Composable
internal fun SkinChoices(
    values: List<String>,
    current: String,
    labelOf: (String) -> String = { it },
    onSelect: (String) -> Unit,
) {
    val builtinLabel = stringResource(R.string.skin_builtin)
    val offLabel = stringResource(R.string.skin_off)
    SkinPillChoices(values, current, { ref ->
        when (ref) {
            "", DEFAULT_SKIN -> builtinLabel
            "builtin#none" -> offLabel
            else -> labelOf(ref)
        }
    }, onSelect)
}

@Composable
internal fun SkinMixer(
    settings: PlayerSettings,
    onChangeSettings: (PlayerSettings) -> Unit,
    profile: JSONObject,
    packs: List<JSONObject>,
    presets: List<JSONObject>,
    apply: (JSONObject) -> Unit,
    layouts: () -> Unit,
) {
    val groups = stringArrayResource(R.array.skin_groups)
    val labels = stringArrayResource(R.array.skin_slots)
    var expanded by remember { mutableIntStateOf(-1) }
    var tuning by remember { mutableStateOf("") }
    val parts = remember(packs) {
        packs.flatMap { pack -> pack.skinItems("components").map { part -> "${pack.getString("id")}#${part.getString("id")}" to part } }
            .groupBy { it.second.getString("slot") }
    }
    val builtinLabel = stringResource(R.string.skin_builtin)
    val offLabel = stringResource(R.string.skin_off)
    val slots = profile.skinMap("slots")
    val previewSkin = rememberPlayfieldSkin()
    if (packs.isEmpty()) Text(stringResource(R.string.skin_empty), color = GameTheme.InkMuted)
    val barPreset = presets.firstOrNull {
        it.skinMap("profile").skinMap("slots").optString("note.tap").startsWith("$BUILTIN_BAR_PACK#")
    }?.skinMap("profile")
    if (barPreset != null) {
        val isRoundNotes = noteSkinSlots.all { slots.optString(it, DEFAULT_SKIN).let { r -> r.isEmpty() || r == DEFAULT_SKIN } }
        val isBarNotes = noteSkinSlots.all { slots.optString(it, "").startsWith("$BUILTIN_BAR_PACK#") }
        val barRef = barPreset.skinMap("slots").optString("note.tap")
        val barComponent = parts["note.tap"]?.firstOrNull { it.first == barRef }?.second
        GameSectionCard(stringResource(R.string.skin_note_shape)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(
                    Triple(true, isRoundNotes, stringResource(R.string.skin_note_shape_round)),
                    Triple(false, isBarNotes, stringResource(R.string.skin_note_shape_bar)),
                ).forEach { (round, selected, label) ->
                    val shape = RoundedCornerShape(12.dp)
                    Box(
                        Modifier
                            .weight(1f)
                            .clip(shape)
                            .background(
                                if (selected) GameTheme.AmethystCore.copy(alpha = 0.44f) else Color(0xFF13192E),
                                shape,
                            )
                            .clickable(enabled = !selected) {
                                apply(
                                    if (round) applySkinScope(profile, JSONObject(), noteSkinSlots)
                                    else applySkinScope(profile, barPreset, noteSkinSlots),
                                )
                            },
                    ) {
                        Column(
                            Modifier.fillMaxWidth().padding(vertical = 10.dp, horizontal = 8.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            SkinSpriteTile(
                                slot = "note.tap",
                                ref = if (round) DEFAULT_SKIN else barRef,
                                component = if (round) null else barComponent,
                                selected = selected,
                                showBadge = false,
                                width = 72.dp,
                                height = 40.dp,
                                containerColor = Color.Transparent,
                            )
                            Text(
                                label,
                                style = MaterialTheme.typography.labelMedium.copy(
                                    fontFamily = GameSerif,
                                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                                ),
                                color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                                maxLines = 1,
                            )
                        }
                        if (selected) {
                            Box(
                                Modifier
                                    .align(Alignment.TopEnd)
                                    .padding(4.dp)
                                    .size(14.dp)
                                    .background(GameTheme.GoldBright, CircleShape),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Check,
                                    contentDescription = null,
                                    tint = GameTheme.NocturneDeep,
                                    modifier = Modifier.size(10.dp),
                                )
                            }
                        }
                    }
                }
            }
            if (!isRoundNotes && !isBarNotes) {
                Text(
                    stringResource(R.string.skin_note_shape_custom),
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted,
                )
            }
        }
    }
    skinGroups.forEachIndexed { index, group ->
        val visualSlots = group.filter { isVisualSkinSlot(it) }
        val toggleGroup = { expanded = if (index == expanded) -1 else index }
        GameSectionCard(groups[index], trailing = {
            TextButton(toggleGroup) { Text("${group.size}  ${if (index == expanded) "−" else "+"}") }
        }) {
            if (visualSlots.isEmpty()) {
                val audioNames = group.mapNotNull { slot ->
                    val ref = slots.optString(slot, DEFAULT_SKIN)
                    val component = parts[slot]?.firstOrNull { it.first == ref }?.second
                    humanSkinName(ref, component, builtinLabel, offLabel)
                }.distinct()
                Text(
                    audioNames.joinToString(" · "),
                    modifier = Modifier.fillMaxWidth().clickable(onClick = toggleGroup),
                    color = GameTheme.InkMuted,
                    style = MaterialTheme.typography.labelMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            } else {
                Row(Modifier.fillMaxWidth().clickable(onClick = toggleGroup), horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    visualSlots.take(4).forEach { slot ->
                        val ref = slots.optString(slot, DEFAULT_SKIN)
                        val component = parts[slot]?.firstOrNull { it.first == ref }?.second
                        SkinSpriteTile(
                            slot = slot,
                            ref = ref,
                            component = component,
                            width = 36.dp,
                            height = 28.dp,
                            showBadge = false,
                            contentPadding = 3.dp,
                        )
                    }
                }
            }
            if (expanded == index) {
                val candidates = presets.filter { preset ->
                    val body = preset.skinMap("profile")
                    group.any { body.skinMap("slots").has(it) } || (index == 7 && (body.has("theme") || body.skinMap("layouts").length() > 0))
                }
                Text(stringResource(R.string.skin_group), color = GameTheme.GoldBright)
                if (visualSlots.isEmpty()) {
                    Row(Modifier.fillMaxWidth().fadingHorizontalScroll(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        GroupCapsule(stringResource(R.string.skin_builtin)) {
                            apply(applySkinScope(profile, JSONObject(), group.toSet()))
                        }
                        candidates.forEach { preset ->
                            GroupCapsule(preset.getString("name")) {
                                apply(applySkinScope(profile, preset.getJSONObject("profile"), group.toSet()))
                            }
                        }
                    }
                } else {
                    val coreSlots = visualSlots.take(3)
                    val defaultSelected = group.all { slot ->
                        slots.optString(slot, DEFAULT_SKIN).let { it.isEmpty() || it == DEFAULT_SKIN }
                    }
                    Row(Modifier.fillMaxWidth().fadingHorizontalScroll(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        GroupVisualCard(
                            items = coreSlots.map { slot -> slot to DEFAULT_SKIN },
                            componentOf = { _, _ -> null },
                            selected = defaultSelected,
                            onClick = { apply(applySkinScope(profile, JSONObject(), group.toSet())) },
                        )
                        candidates.forEach { preset ->
                            val body = preset.getJSONObject("profile")
                            val overrideSlots = body.skinMap("slots")
                            val presetSlots = group.filter { overrideSlots.has(it) }
                            val presetSelected = presetSlots.isNotEmpty() && presetSlots.all { slot ->
                                slots.optString(slot, DEFAULT_SKIN).ifEmpty { DEFAULT_SKIN } ==
                                    overrideSlots.optString(slot, "").ifEmpty { DEFAULT_SKIN }
                            }
                            val previewSlots = (visualSlots.filter { overrideSlots.has(it) } + coreSlots).distinct().take(3)
                            val items = previewSlots.map { slot ->
                                slot to overrideSlots.optString(slot, DEFAULT_SKIN)
                            }
                            GroupVisualCard(
                                items = items,
                                componentOf = { slot, ref -> parts[slot]?.firstOrNull { it.first == ref }?.second },
                                selected = presetSelected,
                                onClick = { apply(applySkinScope(profile, body, group.toSet())) },
                            )
                        }
                    }
                }
                group.forEach { slot ->
                    SubtleDivider()
                    val options = parts[slot].orEmpty()
                    val current = slots.optString(slot, DEFAULT_SKIN)
                    val componentOfRef: (String) -> JSONObject? = { ref ->
                        options.firstOrNull { it.first == ref }?.second
                    }
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(labels[skinSlots.indexOf(slot)], Modifier.weight(1f), color = GameTheme.InkLight)
                        if (slot == "hud.layout") TextButton(layouts) { Text(stringResource(R.string.skin_edit)) }
                        else TextButton({ tuning = if (tuning == slot) "" else slot }) { Text(stringResource(R.string.skin_parameters)) }
                    }
                    val values = buildList {
                        add(DEFAULT_SKIN)
                        if (slot.startsWith("fx.") || slot in listOf("stage.guides", "stage.frame")) add("builtin#none")
                        addAll(options.map { it.first })
                    }
                    val select: (String) -> Unit = { ref ->
                        val next = profile.skinCopy()
                        next.put("slots", next.skinMap("slots").put(slot, ref))
                        next.skinMap("params").remove(slot)
                        apply(next)
                    }
                    if (slot != "hud.layout" || options.isNotEmpty()) {
                        if (isVisualSkinSlot(slot)) {
                            SkinVisualChoices(slot, values, current, componentOfRef, select)
                        } else {
                            val optionLabels = options.associate { (ref, part) ->
                                ref to humanSkinName(ref, part, builtinLabel, offLabel)
                            }
                            SkinPillChoices(values, current, { ref ->
                                when (ref) {
                                    "", DEFAULT_SKIN -> builtinLabel
                                    "builtin#none" -> offLabel
                                    else -> optionLabels[ref] ?: shortSkinLabel(ref)
                                }
                            }, select)
                        }
                    }
                    if (slot == "ui.chrome") {
                        Text(stringResource(R.string.skin_theme), color = GameTheme.InkLight)
                        val themes = presets.mapNotNull { it.skinMap("profile").opt("theme") as? String }.distinct()
                        SkinPillChoices(listOf("") + themes, profile.optString("theme", ""), { ref ->
                            if (ref.isEmpty()) builtinLabel else shortSkinLabel(ref)
                        }, { ref ->
                            apply(profile.skinCopy().also { if (ref.isEmpty()) it.remove("theme") else it.put("theme", ref) })
                        })
                    }
                    if (slot == "note.modifiers") {
                        MultiFxSelector(settings, onChangeSettings, previewSkin)
                    }
                    if (slot == tuning) key(slot, current) {
                        val params = profile.skinMap("params").skinMap(slot)
                        val opponent = if (slot == "fx.hit") options.filter {
                            it.second.skinMap("effect").optString("engine") == "spritesheet"
                        }.map { it.first } else emptyList()
                        SkinParameters(slot, params, opponent.takeIf { current in it }.orEmpty()) { field, value ->
                            val next = profile.skinCopy()
                            val overrides = next.skinMap("params")
                            if (field == null) overrides.remove(slot) else {
                                val p = overrides.skinMap(slot)
                                if (value == null) p.remove(field) else p.put(field, value)
                                overrides.put(slot, p)
                            }
                            apply(next.put("params", overrides))
                        }
                    }
                }
            }
        }
    }
}

private fun humanSkinName(ref: String, component: JSONObject?, builtinLabel: String, offLabel: String): String = when (ref) {
    "", DEFAULT_SKIN -> builtinLabel
    "builtin#none" -> offLabel
    else -> component?.optString("name")?.takeIf { it.isNotBlank() } ?: shortSkinLabel(ref)
}

private fun shortSkinLabel(ref: String): String =
    ref.substringAfter('#').substringAfterLast('/').substringBeforeLast('.').ifBlank { ref }

@Composable
private fun GroupCapsule(label: String, onClick: () -> Unit) {
    val shape = RoundedCornerShape(50)
    Box(
        Modifier
            .clip(shape)
            .background(Color(0xFF13192E), shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 7.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = GameTheme.InkMuted, style = MaterialTheme.typography.labelMedium, maxLines = 1)
    }
}

@Composable
private fun GroupVisualCard(
    items: List<Pair<String, String>>,
    componentOf: (String, String) -> JSONObject?,
    onClick: () -> Unit,
    selected: Boolean = false,
) {
    val shape = RoundedCornerShape(12.dp)
    Box(
        Modifier
            .clip(shape)
            .background(if (selected) GameTheme.AmethystCore.copy(alpha = 0.44f) else Color(0xFF13192E), shape)
            .clickable(onClick = onClick),
    ) {
        Row(
            Modifier.padding(6.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            items.take(3).forEach { (slot, ref) ->
                SkinSpriteTile(
                    slot = slot,
                    ref = ref,
                    component = if (ref == DEFAULT_SKIN || ref == "builtin#none") null else componentOf(slot, ref),
                    width = 36.dp,
                    height = 28.dp,
                    showBadge = false,
                    contentPadding = 3.dp,
                )
            }
        }
        if (selected) {
            Box(
                Modifier
                    .align(Alignment.TopEnd)
                    .padding(4.dp)
                    .size(14.dp)
                    .background(GameTheme.GoldBright, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Check, null, tint = GameTheme.NocturneDeep, modifier = Modifier.size(10.dp))
            }
        }
    }
}

@Composable
private fun MultiFxSelector(
    settings: PlayerSettings,
    onChangeSettings: (PlayerSettings) -> Unit,
    skin: PlayfieldSkinBundle?,
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            stringResource(R.string.settings_multi_fx),
            color = GameTheme.GoldBright,
            style = MaterialTheme.typography.labelMedium,
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            MultiFxCard(
                label = stringResource(R.string.settings_multi_fx_standard),
                classic = false,
                selected = !settings.multiFxClassic,
                skin = skin,
                onClick = { if (settings.multiFxClassic) onChangeSettings(settings.copy(multiFxClassic = false)) },
                modifier = Modifier.weight(1f),
            )
            MultiFxCard(
                label = stringResource(R.string.settings_multi_fx_classic),
                classic = true,
                selected = settings.multiFxClassic,
                skin = skin,
                onClick = { if (!settings.multiFxClassic) onChangeSettings(settings.copy(multiFxClassic = true)) },
                modifier = Modifier.weight(1f),
            )
        }
    }
}

@Composable
private fun MultiFxCard(
    label: String,
    classic: Boolean,
    selected: Boolean,
    skin: PlayfieldSkinBundle?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(12.dp)
    Box(
        modifier
            .clip(shape)
            .background(if (selected) GameTheme.AmethystCore.copy(alpha = 0.44f) else Color(0xFF13192E), shape)
            .clickable(role = Role.RadioButton, onClick = onClick),
    ) {
        Column(
            Modifier.fillMaxWidth().padding(vertical = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Canvas(Modifier.size(46.dp)) {
                val c = Offset(size.width / 2f, size.height / 2f)
                val noteDia = size.minDimension * 0.48f
                val doujiRole = if (classic) "douji_ring_classic" else "douji_ring"
                val doujiDia = noteDia * (if (classic) 1.95f else 1.48f)
                val drewRing = skin != null && drawSkinSprite(
                    skin,
                    doujiRole,
                    c.x,
                    c.y,
                    doujiDia,
                    doujiDia,
                    alpha = if (classic) 0.9f else 0.96f,
                    additive = classic,
                    fitBounds = true,
                )
                if (!drewRing) {
                    val r = noteDia / 2f
                    if (classic) {
                        for (i in 0 until 8) {
                            val ang = i * (Math.PI / 4.0)
                            drawLine(
                                color = GameTheme.AmethystLight.copy(alpha = 0.85f),
                                start = Offset(c.x + (r * 0.9f * cos(ang)).toFloat(), c.y + (r * 0.9f * sin(ang)).toFloat()),
                                end = Offset(c.x + (r * 1.9f * cos(ang)).toFloat(), c.y + (r * 1.9f * sin(ang)).toFloat()),
                                strokeWidth = 1.6.dp.toPx(),
                            )
                        }
                    } else {
                        drawCircle(GameTheme.DoujiGoldLight, radius = r * 1.55f, center = c, style = Stroke(width = 2.dp.toPx()))
                    }
                }
                if (skin == null || !drawSkinSprite(skin, "tap_local", c.x, c.y, noteDia, noteDia, fitBounds = true)) {
                    drawCircle(GameTheme.LocalPinkLight, radius = noteDia / 2f, center = c)
                }
            }
            Text(
                label,
                style = MaterialTheme.typography.labelMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                ),
                color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
            )
        }
        if (selected) {
            Box(
                Modifier.align(Alignment.TopEnd).padding(6.dp).size(14.dp).background(GameTheme.GoldBright, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Check, null, tint = GameTheme.NocturneDeep, modifier = Modifier.size(10.dp))
            }
        }
    }
}

private val parameterKeys = listOf(
    "scale", "dpi_override", "body_width_scale", "body_blend", "line_height_scale", "filter", "alpha", "proj_mode",
    "gain", "align", "offset_ms", "brightness", "panel_opacity", "pos_fraction", "hide_procedural_decor", "exclusive",
    "rotate_with_angle", "beam_enabled", "bigbang_shake", "reduce_flash", "anim_style",
    "style", "glow_intensity", "ring_spin_speed", "skip_ready", "backdrop_scrim_alpha", "panel_alpha",
)

private fun parameterNames(slot: String) = when (slot) {
    "note.tap", "note.top", "note.vo" -> listOf("scale", "dpi_override", "filter", "rotate_with_angle")
    "note.modifiers" -> listOf("scale", "filter")
    "stage.judge_line" -> listOf("line_height_scale", "glow_intensity", "filter")
    "stage.backdrop" -> listOf("brightness", "hide_procedural_decor")
    "stage.panel" -> listOf("panel_opacity")
    "stage.top_rings" -> listOf("ring_spin_speed", "scale", "filter", "proj_mode")
    "stage.frame", "stage.guides" -> listOf("scale", "filter", "proj_mode")
    "fx.judgement_caption" -> listOf("scale", "pos_fraction", "anim_style", "proj_mode")
    "fx.milestone" -> listOf("skip_ready", "proj_mode")
    "fx.miss_damage" -> listOf("reduce_flash", "alpha", "scale", "proj_mode")
    "audio.voice_cues" -> listOf("gain", "align", "offset_ms")
    "hud.style" -> listOf("style")
    "ui.chrome" -> listOf("panel_alpha", "backdrop_scrim_alpha")
    else -> when {
        slot.startsWith("audio.") -> listOf("gain")
        slot.startsWith("fx.") -> listOf("scale", "alpha", "proj_mode", "exclusive")
        else -> listOf("body_width_scale", "body_blend", "filter")
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SkinParameters(slot: String, values: JSONObject, opponent: List<String>, change: (String?, Any?) -> Unit) {
    val names = stringArrayResource(R.array.skin_params)
    val keys = (parameterNames(slot) + values.skinKeys()).distinct()
    if (opponent.isNotEmpty()) {
        Text(stringResource(R.string.skin_side), color = GameTheme.GoldBright)
        val same = stringResource(R.string.skin_same)
        SkinChoices(listOf(same) + opponent, values.optString("opponent_ref", same)) { change("opponent_ref", it.takeUnless { it == same }) }
    }
    for (field in keys) key(field) {
        val label = names.getOrNull(parameterKeys.indexOf(field)) ?: field
        val options = when (field) {
            "style" -> listOf("modern_glass", "arcade_bitmap", "arcade_afp", "minimal")
            "body_blend" -> listOf("alpha", "add")
            "filter" -> listOf("linear", "nearest")
            "proj_mode" -> listOf("upright", "planar", "screen", "upright_text")
            "align" -> listOf("immediate", "end_at_song_start")
            "anim_style" -> listOf("arcade_word", "ring_pop", "bounce", "fade", "none")
            else -> null
        }
        when {
            options != null -> {
                Text(label, color = GameTheme.InkLight)
                SkinChoices(options, values.optString(field, "")) { change(field, it) }
            }
            field in listOf("hide_procedural_decor", "exclusive", "reduce_flash", "skip_ready", "rotate_with_angle") || values.opt(field) is Boolean -> {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(values.optBoolean(field, field == "exclusive" || field == "rotate_with_angle"), { change(field, it) })
                    Text(label, color = GameTheme.InkLight)
                }
            }
            field in parameterKeys || values.opt(field) is Number -> {
                val range = when (field) {
                    "offset_ms" -> -3000f..3000f
                    "alpha", "pos_fraction", "brightness", "panel_opacity", "panel_alpha", "backdrop_scrim_alpha" -> 0f..1f
                    "gain" -> 0f..4f
                    "dpi_override" -> 0.25f..4f
                    else -> 0.25f..2.5f
                }
                val default = when (field) {
                    "pos_fraction", "panel_opacity" -> 0.5
                    "panel_alpha" -> 0.65
                    "backdrop_scrim_alpha" -> 0.9
                    "offset_ms" -> 0.0
                    else -> 1.0
                }
                val saved = values.optDouble(field, default).toFloat().coerceIn(range)
                val slider = remember(values, saved, range) { SliderState(value = saved, trackRange = range) }
                Row(Modifier.fillMaxWidth()) {
                    Text(label, Modifier.weight(1f), color = GameTheme.InkLight)
                    Text("%.2f".format(Locale.ROOT, slider.value), color = GameTheme.GoldBright, fontFamily = GameNumeric)
                }
                Slider(
                    state = slider,
                    onValueChange = { slider.value = it },
                    onValueChangeFinished = {
                        val current = slider.value
                        if (field == "offset_ms") change(field, current.roundToInt())
                        else change(field, (current * 100).roundToInt() / 100.0)
                    },
                )
            }
        }
    }
    TextButton({ change(null, null) }) { Text(stringResource(R.string.skin_reset)) }
}
