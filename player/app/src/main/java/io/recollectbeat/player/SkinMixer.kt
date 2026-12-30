package io.recollectbeat.player

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.util.Locale
import kotlin.math.roundToInt

@Composable
internal fun SkinChoices(
    values: List<String>,
    current: String,
    labelOf: (String) -> String = { it },
    onSelect: (String) -> Unit,
) {
    Row(Modifier.fillMaxWidth().fadingHorizontalScroll(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        values.distinct().forEach { ref ->
            val label = when (ref) {
                "", DEFAULT_SKIN -> stringResource(R.string.skin_builtin)
                "builtin#none" -> stringResource(R.string.skin_off)
                else -> labelOf(ref)
            }
            FilterChip(ref == current, { if (ref != current) onSelect(ref) }, { Text(label, maxLines = 1) })
        }
    }
}

@Composable
internal fun SkinMixer(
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
    val builtinBarLabel = stringResource(R.string.skin_builtin_bar)
    val builtinLabel = stringResource(R.string.skin_builtin)
    val slots = profile.skinMap("slots")
    if (packs.none { !isBundledSkinPack(it.getString("id")) }) Text(stringResource(R.string.skin_empty), color = GameTheme.InkMuted)
    skinGroups.forEachIndexed { index, group ->
        val sources = group.map {
            val packId = slots.optString(it, DEFAULT_SKIN).substringBefore('#')
            when (packId) {
                "builtin" -> builtinLabel
                BUILTIN_BAR_PACK -> builtinBarLabel
                else -> packId
            }
        }.distinct()
        GameSectionCard(groups[index], trailing = {
            TextButton({ expanded = if (index == expanded) -1 else index }) { Text("${group.size}  ${if (index == expanded) "−" else "+"}") }
        }) {
            Text(sources.joinToString(" · "), color = GameTheme.InkMuted, style = MaterialTheme.typography.labelMedium)
            if (expanded == index) {
                val candidates = presets.filter { preset ->
                    val body = preset.skinMap("profile")
                    group.any { body.skinMap("slots").has(it) } || (index == 7 && (body.has("theme") || body.skinMap("layouts").length() > 0))
                }
                Text(stringResource(R.string.skin_group), color = GameTheme.GoldBright)
                Row(Modifier.fillMaxWidth().fadingHorizontalScroll(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    AssistChip({ apply(applySkinScope(profile, JSONObject(), group.toSet())) }, { Text(stringResource(R.string.skin_builtin)) })
                    candidates.forEach { preset ->
                        AssistChip({ apply(applySkinScope(profile, preset.getJSONObject("profile"), group.toSet())) }, { Text(preset.getString("name")) })
                    }
                }
                group.forEach { slot ->
                    SubtleDivider()
                    val options = parts[slot].orEmpty()
                    val current = slots.optString(slot, DEFAULT_SKIN)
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
                    val optionLabels = options.associate { (ref, part) ->
                        ref to if (ref.startsWith("$BUILTIN_BAR_PACK#")) builtinBarLabel else part.optString("name").ifBlank { ref }
                    }
                    if (slot != "hud.layout" || options.isNotEmpty()) SkinChoices(values, current, { optionLabels[it] ?: it }) { ref ->
                        val next = profile.skinCopy()
                        next.put("slots", next.skinMap("slots").put(slot, ref))
                        next.skinMap("params").remove(slot)
                        apply(next)
                    }
                    if (slot == "ui.chrome") {
                        Text(stringResource(R.string.skin_theme), color = GameTheme.InkLight)
                        val themes = presets.mapNotNull { it.skinMap("profile").opt("theme") as? String }
                        SkinChoices(listOf("") + themes, profile.optString("theme", "")) { ref ->
                            apply(profile.skinCopy().also { if (ref.isEmpty()) it.remove("theme") else it.put("theme", ref) })
                        }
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
                var value by remember(values, saved) { mutableFloatStateOf(saved) }
                Row(Modifier.fillMaxWidth()) {
                    Text(label, Modifier.weight(1f), color = GameTheme.InkLight)
                    Text("%.2f".format(Locale.ROOT, value), color = GameTheme.GoldBright, fontFamily = GameNumeric)
                }
                Slider(value, { value = it }, valueRange = range, onValueChangeFinished = {
                    if (field == "offset_ms") change(field, value.roundToInt()) else change(field, (value * 100).roundToInt() / 100.0)
                })
            }
        }
    }
    TextButton({ change(null, null) }) { Text(stringResource(R.string.skin_reset)) }
}
