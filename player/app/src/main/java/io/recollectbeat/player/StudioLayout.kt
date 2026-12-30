package io.recollectbeat.player

import androidx.compose.runtime.mutableStateListOf
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.io.File
import java.security.MessageDigest

internal val studioScreens = mapOf(
    "gameplay" to listOf(
        "score", "rival_score", "combo", "rival_combo", "accuracy_rank", "clear_life_gauge",
        "just_reflec_gauge", "rival_jr_gauge", "judge_counts", "timing_error_bar", "timing_text",
        "judgement_caption_anchor", "song_info", "song_progress", "active_mods", "controls_bar", "debug_perf",
    ),
    "select" to listOf(
        "brand_header", "command_bar", "difficulty_rail", "folder_breadcrumb", "song_grid",
        "quick_scrollbar", "detail_panel", "decide_action", "settings_button",
    ),
    "ready" to listOf(
        "song_hero", "hi_speed_console", "color_selector", "gauge_selector", "mod_summary_bar",
        "tab_panel", "action_buttons", "skip_ready_toggle",
    ),
    "result" to listOf(
        "result_header", "song_banner", "clear_status_title", "rank_emblem", "score_card", "rival_score_card",
        "judge_breakdown", "skill_collection_card", "timing_summary_card", "analysis_dashboard", "action_buttons",
    ),
)

internal val studioCritical = setOf(
    "settings_button", "controls_bar", "action_buttons", "decide_action", "tab_panel", "command_bar",
    "difficulty_rail", "song_grid", "detail_panel", // Both detail panes own a nested DECIDE action.
)

/**
 * Gameplay widgets default behind notes; interactive chrome, the caption anchor and the debug
 * overlay stay above. `debug_perf` is a developer readout that changes every frame, so it must
 * never sit in the behind-notes texture path.
 */
internal fun studioDefaultBehindNotes(id: String): Boolean =
    id.substringBefore(':') !in studioCritical &&
        id != "judgement_caption_anchor" && id != "debug_perf"

internal val studioBoxes = setOf("song_grid", "detail_panel", "tab_panel", "analysis_dashboard", "timing_error_bar", "clear_life_gauge")
internal val studioAnchors = listOf(
    "top_left", "top_center", "top_right", "center_left", "center", "center_right",
    "bottom_left", "bottom_center", "bottom_right",
)
internal fun studioProfiles(screen: String) = listOf("$screen.portrait", "$screen.landscape") +
    if (screen == "gameplay") listOf("gameplay.dual") else emptyList()

internal data class StudioRect(val x: Float, val y: Float, val w: Float, val h: Float) {
    val cx get() = x + w / 2
    val cy get() = y + h / 2
    fun json() = JSONArray(listOf(x, y, w, h))
    fun ax(index: Int) = x + w * (index % 3) / 2
    fun ay(index: Int) = y + h * (index / 3) / 2
    fun field(): StudioRect {
        val unit = minOf(w / 768, h / 1360)
        return StudioRect(cx - 384 * unit, cy - 680 * unit, 768 * unit, 1360 * unit)
    }
}

internal data class StudioPlacement(
    val rect: StudioRect,
    val angle: Float = 0f,
    val alpha: Float = 1f,
    val visible: Boolean = true,
    val z: Int = 0,
    val guideX: Float? = null,
    val guideY: Float? = null,
)

private fun JSONObject.number(name: String, fallback: Float = 0f) =
    optDouble(name, fallback.toDouble()).toFloat().takeIf { it.isFinite() } ?: fallback

private fun JSONObject.axis(name: String, index: Int, fallback: Float) =
    optJSONArray(name)?.optDouble(index)?.toFloat()?.takeIf { it.isFinite() } ?: fallback

internal data class StudioSpec(
    val anchor: Int? = null, val origin: Int = 0, val field: Boolean = false,
    val dx: Float = 0f, val dy: Float = 0f, val fractional: Boolean = false,
    val width: Float? = null, val height: Float? = null, val relativeSize: Boolean = false,
    val minWidth: Float? = null, val minHeight: Float? = null,
    val sx: Float = 1f, val sy: Float = 1f, val angle: Float = 0f, val alpha: Float = 1f,
    val z: Int = 0, val visible: Boolean = true, val locked: Boolean = false,
    val behindNotes: Boolean = false,
    val props: String = "{}",
) {
    fun at(rect: StudioRect, space: StudioRect, a: Int = anchor ?: 0, o: Int = origin): StudioSpec {
        val kx = if (field) 768f / space.w else 1f
        val ky = if (field) 1360f / space.h else 1f
        return copy(anchor = a, origin = o, fractional = false,
            dx = (rect.ax(o) - space.ax(a)) * kx, dy = (rect.ay(o) - space.ay(a)) * ky)
    }

    fun encode(id: String): JSONObject {
        val kind = id.substringBefore(':')
        val critical = kind in studioCritical
        return JSONObject().apply {
            put("type", kind)
            put("instance_id", id)
            put("anchor_space", if (field) "playfield" else "safe_screen")
            anchor?.let { put("anchor", studioAnchors[it]) }
            put("origin", studioAnchors[origin])
            put("offset", JSONArray(listOf(dx, dy)))
            if (fractional) put("offset_unit", "fraction_of_safe")
            if (width != null && height != null) put("size", JSONArray(listOf(width, height)))
            if (relativeSize) put("size_unit", "fraction_of_safe")
            if (minWidth != null && minHeight != null) put("min_size_dp", JSONArray(listOf(minWidth, minHeight)))
            put("size_mode", if (kind in studioBoxes) "resizable_box" else "auto_scale")
            put("scale", JSONArray(listOf(sx, sy)))
            put("rotation_deg", angle)
            put("alpha", alpha.coerceIn(if (critical) 0.15f else 0f, 1f))
            put("visible", visible || critical)
            put("locked", locked)
            put("z_index", z)
            put("behind_notes", behindNotes)
            put("props", JSONObject(props))
        }
    }

    companion object {
        fun decode(obj: JSONObject, id: String, screen: String = "gameplay"): StudioSpec {
            fun anchorIndex(name: String) = studioAnchors.indexOf(obj.optString(name)).takeIf { it >= 0 }
            val critical = id in studioCritical
            return StudioSpec(
                anchor = anchorIndex("anchor"), origin = anchorIndex("origin") ?: 0,
                field = obj.optString("anchor_space") == "playfield",
                dx = obj.axis("offset", 0, 0f).coerceIn(-100000f, 100000f),
                dy = obj.axis("offset", 1, 0f).coerceIn(-100000f, 100000f),
                fractional = obj.optString("offset_unit") == "fraction_of_safe",
                width = obj.axis("size", 0, -1f).takeIf { it > 0 },
                height = obj.axis("size", 1, -1f).takeIf { it > 0 },
                relativeSize = obj.optString("size_unit") == "fraction_of_safe",
                minWidth = obj.axis("min_size_dp", 0, -1f).takeIf { it > 0 },
                minHeight = obj.axis("min_size_dp", 1, -1f).takeIf { it > 0 },
                sx = obj.axis("scale", 0, 1f).coerceIn(0.1f, 5f), sy = obj.axis("scale", 1, 1f).coerceIn(0.1f, 5f),
                angle = obj.number("rotation_deg") % 360, alpha = obj.number("alpha", 1f).coerceIn(if (critical) 0.15f else 0f, 1f),
                z = obj.optInt("z_index").coerceIn(-1000, 1000), visible = critical || obj.optBoolean("visible", true),
                locked = obj.optBoolean("locked"),
                behindNotes = screen == "gameplay" &&
                    (if (obj.has("behind_notes")) obj.optBoolean("behind_notes") else studioDefaultBehindNotes(id)),
                props = obj.optJSONObject("props")?.toString() ?: "{}",
            )
        }
    }
}

internal data class StudioPlan(val entries: Map<String, StudioSpec> = emptyMap(), val preset: Int = 0) {
    operator fun get(id: String) = entries[id] ?: StudioSpec(
        behindNotes = id in studioScreens.getValue("gameplay") && studioDefaultBehindNotes(id),
    )
    fun changed(id: String, spec: StudioSpec?) = copy(entries = if (spec == null) entries - id else entries + (id to spec))
    fun json() = JSONObject().put("preset", preset).put("widgets", JSONArray(entries.map { (id, spec) -> spec.encode(id) }))

    companion object {
        fun read(text: String, profile: String): StudioPlan {
            val screen = profile.substringBefore('.')
            val root = JSONTokener(text).nextValue()
            val source = (root as? JSONObject)?.optJSONObject("profiles")?.opt(profile) ?: root
            val widgets = (source as? JSONObject)?.optJSONArray("widgets") ?: source as? JSONArray ?: return StudioPlan()
            val entries = buildMap {
                for (i in 0 until minOf(widgets.length(), 128)) {
                    val obj = widgets.optJSONObject(i) ?: continue
                    val type = obj.optString("type")
                    val id = when (type) {
                        "custom_widget" -> "custom_widget:" + obj.optString("instance_id", "$i").substringAfter(':').take(64)
                        in studioScreens.getValue(screen) -> type
                        else -> continue
                    }
                    val spec = StudioSpec.decode(obj, id, screen)
                    put(id, spec)
                }
            }
            return StudioPlan(entries, (source as? JSONObject)?.optInt("preset") ?: 0)
        }
    }
}

internal fun studioLayoutFile(root: File, profile: String, ref: String): File {
    require(profile in studioProfiles(profile.substringBefore('.')) && profile.substringBefore('.') in studioScreens)
    val suffix = if (ref.isBlank()) "" else MessageDigest.getInstance("SHA-256").digest(ref.toByteArray())
        .take(12).joinToString("", prefix = "-") { "%02x".format(it) }
    return File(File(root, "layouts"), "$profile$suffix.json")
}

/** A whole drag is one transaction, irrespective of how many pointer samples arrived. */
internal class StudioHistory {
    private val past = mutableStateListOf<StudioPlan>()
    private val future = mutableStateListOf<StudioPlan>()
    val canUndo get() = past.isNotEmpty()
    val canRedo get() = future.isNotEmpty()
    fun record(before: StudioPlan, after: StudioPlan) {
        if (before == after) return
        if (past.size == 50) past.removeAt(0)
        past.add(before)
        future.clear()
    }
    fun undo(current: StudioPlan) = past.removeLastOrNull()?.also { future.add(current) } ?: current
    fun redo(current: StudioPlan) = future.removeLastOrNull()?.also { past.add(current) } ?: current
}

internal fun studioSolve(
    plan: StudioPlan, safe: StudioRect, field: StudioRect?, bases: Map<String, StudioRect>,
    moving: String? = null, grid: Int = 0, solve: (String) -> String? = { RbPlayer.nativeSolveLayout(it) },
): Map<String, StudioPlacement> {
    if (bases.isEmpty()) return emptyMap()
    val request = JSONObject().put("safe", safe.json()).put("playfield", field?.json())
        .put("snap_id", moving).put("grid", grid).put("widgets", JSONArray(bases.map { (id, rect) ->
            plan[id].encode(id).put("base", rect.json())
        }))
    val result = solve(request.toString())?.let(::JSONObject)?.optJSONArray("widgets") ?: return emptyMap()
    return buildMap {
        for (i in 0 until result.length()) {
            val p = result.getJSONObject(i)
            val id = p.getString("instance_id")
            val base = bases[id] ?: continue
            // An untouched slot stays in the original layout, including scroll offsets and animations.
            put(id, if (id !in plan.entries) StudioPlacement(base) else StudioPlacement(
                StudioRect(p.number("x"), p.number("y"), p.number("width"), p.number("height")),
                p.number("rotation_deg"), p.number("alpha", 1f), p.getBoolean("visible"), p.getInt("z_index"),
                p.number("guide_x").takeUnless { p.isNull("guide_x") }, p.number("guide_y").takeUnless { p.isNull("guide_y") },
            ))
        }
    }
}
