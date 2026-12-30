package io.recollectbeat.player

import org.json.JSONArray
import org.json.JSONObject

internal val skinGroups = listOf(
    listOf("note.tap", "note.top", "note.vo"),
    listOf("note.hold", "note.switch_long", "note.slider", "note.slide_wide", "note.modifiers"),
    listOf("stage.judge_line", "stage.top_rings", "stage.guides"),
    listOf("stage.backdrop", "stage.panel", "stage.frame"),
    listOf("fx.judgement_caption"),
    listOf("fx.hit", "fx.keep", "fx.slide_hit", "fx.miss_damage", "fx.reflec_flight", "fx.milestone"),
    listOf("audio.hit_tap", "audio.hit_special", "audio.voice_cues", "audio.ui"),
    listOf("hud.style", "ui.chrome", "hud.layout"),
)
internal val skinSlots = skinGroups.flatten().toSet()
internal val noteSkinSlots = (skinGroups[0] + skinGroups[1]).toSet()
internal val skinScreens = listOf("gameplay", "select", "ready", "result")
internal const val DEFAULT_SKIN = "builtin#default"
internal const val BUILTIN_BAR_PACK = "builtin-bar"
internal const val BUILTIN_BAR_PRESET = "bar-notes"

internal fun isBundledSkinPack(id: String): Boolean = id.startsWith("builtin-", ignoreCase = true)

internal fun JSONObject.skinMap(key: String) = optJSONObject(key) ?: JSONObject()
internal fun JSONObject.skinItems(key: String): List<JSONObject> {
    val array = optJSONArray(key) ?: return emptyList()
    return List(array.length()) { array.getJSONObject(it) }
}
internal fun JSONObject.skinKeys() = keys().asSequence().toList()
internal fun JSONObject.skinCopy() = JSONObject(toString())

internal fun referencedPacks(profile: JSONObject): Set<String> = buildSet {
    fun addRef(ref: String) {
        val id = ref.substringBefore('#')
        if (id.isNotBlank() && id != "builtin" && !isBundledSkinPack(id)) add(id)
    }
    addRef(profile.optString("base", ""))
    addRef(profile.optString("theme", ""))
    addRef(profile.skinMap("params").skinMap("fx.hit").optString("opponent_ref", ""))
    // Snapshot layouts have builtin refs, but their stickers can come from independent packs.
    val snapshots = profile.skinMap("layout_snapshots")
    for (screen in skinScreens) {
        val layout = snapshots.optJSONObject(screen) ?: continue
        val variants = layout.optJSONObject("profiles")
        for (variant in variants?.skinKeys()?.mapNotNull { variants.optJSONObject(it) } ?: listOf(layout)) {
            val widgets = variant.optJSONArray("widgets") ?: continue
            for (i in 0 until minOf(widgets.length(), 128)) {
                val widget = widgets.optJSONObject(i) ?: continue
                if (widget.optString("type") == "custom_widget") widget.skinMap("props").stickerRef()?.let(::addRef)
            }
        }
    }
    for (field in listOf("slots", "layouts")) {
        val values = profile.skinMap(field)
        values.skinKeys().forEach { addRef(values.getString(it)) }
    }
}

/** Flatten the base once. Removing an explicit override must not re-enable a hidden base choice. */
internal fun expandedProfile(profile: JSONObject, resolved: JSONObject): JSONObject {
    val result = profile.skinCopy()
    result.remove("base")
    result.remove("preset")
    val params = result.skinMap("params")
    val parts = resolved.skinMap("components")
    for (slot in parts.skinKeys()) {
        val values = parts.skinMap(slot).skinMap("params")
        if (values.length() > 0) params.put(slot, values.skinCopy())
    }
    result.put("params", params)
    result.put("slots", resolved.skinMap("slots").skinCopy())
    result.put("layouts", resolved.skinMap("layouts").skinCopy())
    if (resolved.opt("theme") is String) result.put("theme", resolved.getString("theme")) else result.remove("theme")
    return result
}

/** Both operands are flat. A missing item in a selected scope resets only that item. */
internal fun applySkinScope(current: JSONObject, preset: JSONObject, scope: Set<String>): JSONObject {
    require(scope.isNotEmpty() && skinSlots.containsAll(scope))
    val next = current.skinCopy()
    for (field in listOf("slots", "params")) {
        val dest = next.skinMap(field)
        val source = preset.skinMap(field)
        for (slot in scope) {
            if (source.has(slot)) dest.put(slot, source.get(slot)) else dest.remove(slot)
        }
        next.put(field, dest)
    }
    if ("ui.chrome" in scope) {
        if (preset.opt("theme") is String) next.put("theme", preset.getString("theme")) else next.remove("theme")
    }
    if ("hud.layout" in scope) {
        next.put("layouts", preset.skinMap("layouts"))
        next.put("layout_snapshots", preset.skinMap("layout_snapshots"))
    }
    return next
}

internal fun skinPreset(name: String, profile: JSONObject) = JSONObject()
    .put("schema_version", 1).put("name", name.trim().take(80)).put("profile", profile.skinCopy())

internal fun packPreset(pack: JSONObject, preset: JSONObject): JSONObject {
    val profile = JSONObject()
    for (field in listOf("slots", "params", "layouts", "theme")) {
        if (preset.has(field)) profile.put(field, preset.get(field))
    }
    return skinPreset("${pack.getString("name")} · ${preset.getString("name")}", profile)
}

internal fun PlayerSettings.skinSnapshot(): JSONObject = JSONObject()
    .put("noteSizeSteps", noteSizeSteps).put("multiFxClassic", multiFxClassic)
    .put("alternateLowerHits", alternateLowerHits).put("alternateUpperHits", alternateUpperHits)
    .put("backgroundStyle", backgroundStyle).put("frameStyle", frameStyle)
    .put("simBeam", simBeam).put("simBeamColor", simBeamColor)
    .put("judgeTextSize", judgeTextSize).put("judgeTextPos", judgeTextPos)
    .put("playHudLayout", playHudLayout.savedValue).put("hitSound", hitSound)
    .put("bgBrightness", bgBrightness).put("bgBlur", bgBlur).put("stageOpacity", stageOpacity)

internal fun skinRequest(sources: List<JSONObject>, profile: JSONObject): String =
    JSONObject().put("packs", JSONArray(sources)).put("profile", profile).toString()
