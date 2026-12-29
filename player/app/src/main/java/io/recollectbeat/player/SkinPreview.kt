package io.recollectbeat.player

import androidx.compose.ui.graphics.drawscope.DrawScope
import org.json.JSONObject

internal data class PreviewMetric(
    val width: Float,
    val height: Float,
    val additive: Boolean?,
    val nearest: Boolean,
)

internal data class PreviewSheet(
    val role: String,
    val columns: Int,
    val rows: Int,
    val first: Int,
    val end: Int,
    val scale: Float,
    val alpha: Float,
    val additive: Boolean,
    val exclusive: Boolean,
) {
    fun frame(fraction: Float) = (first + ((end - first) * fraction).toInt()).coerceIn(first, end - 1)
}

private fun JSONObject.factor(key: String, default: Float = 1f) = optDouble(key, default.toDouble())
    .toFloat().takeIf { it.isFinite() }?.coerceIn(0f, 20f) ?: default

/** Decode once on the same IO pass as the bitmap; never traverse JSON on a display tick. */
internal class SkinPreview(plan: JSONObject) {
    private val components = plan.skinMap("components")
    private fun params(slot: String) = components.skinMap(slot).skinMap("params")
    private fun off(slot: String) = components.skinMap(slot).skinMap("effect").optString("engine") == "none"
    val hideCaption = off("fx.judgement_caption")
    val hideFrame = off("stage.frame")
    val hideHit = off("fx.hit")
    val captionScale = params("fx.judgement_caption").factor("scale")
    val captionPosition = params("fx.judgement_caption").factor("pos_fraction", -1f).takeIf { params("fx.judgement_caption").has("pos_fraction") }
    val brightness = params("stage.backdrop").factor("brightness")
    val panelAlpha = params("stage.panel").factor("panel_opacity", 0.5f)
    val hideLanes = params("stage.backdrop").optBoolean("hide_procedural_decor",
        components.skinMap("stage.backdrop").skinMap("backdrop").optBoolean("hide_procedural_decor"))
    val ringSpeed = params("stage.top_rings").factor("ring_spin_speed")
    val metrics = buildMap {
        for (slot in components.skinKeys()) {
            val p = params(slot)
            val sprites = components.skinMap(slot).skinMap("sprites")
            for (name in sprites.skinKeys()) {
                val spec = sprites.skinMap(name)
                val body = name.contains("body")
                val scale = if (slot.startsWith("fx.")) 1f else p.factor("scale")
                val blend = if (body && p.has("body_blend")) p.optString("body_blend") else spec.optString("blend")
                val dpi = if (p.has("dpi_override")) spec.factor("dpi_scale") / p.factor("dpi_override").coerceAtLeast(0.1f) else 1f
                put(name, PreviewMetric(
                    scale * dpi * if (body) p.factor("body_width_scale") else 1f,
                    scale * dpi * if (slot == "stage.judge_line") p.factor("line_height_scale") else 1f,
                    when (blend) { "add" -> true; "alpha" -> false; else -> null },
                    p.optString("filter", spec.optString("filter")) == "nearest",
                ))
            }
        }
    }
    val lower = hit("local")
    val upper = hit("opponent")

    private fun hit(side: String): PreviewSheet? {
        val effect = components.skinMap("fx.hit").skinMap("effect")
        if (effect.optString("engine") != "spritesheet") return null
        val spec = if (effect.has("per_side")) effect.skinMap("per_side").optJSONObject(side) ?: return null else effect
        val grid = spec.optJSONArray("grid") ?: effect.optJSONArray("grid") ?: return null
        val frames = spec.optJSONArray("frames") ?: effect.optJSONArray("frames") ?: return null
        val cols = grid.optInt(0)
        val rows = grid.optInt(1)
        if (cols <= 0 || rows <= 0 || frames.optInt(0) < 0 || frames.optInt(1) <= frames.optInt(0) || frames.optInt(1) > cols.toLong() * rows) return null
        val p = params("fx.hit")
        return PreviewSheet(
            if (effect.has("per_side")) "fx_hit_$side" else "fx_hit", cols, rows,
            frames.getInt(0), frames.getInt(1), p.factor("scale"), p.factor("alpha", effect.factor("alpha")),
            spec.optString("blend", effect.optString("blend")) == "add", p.optBoolean("exclusive", effect.optBoolean("exclusive", true)),
        )
    }
}

internal fun DrawScope.drawHitSheet(
    skin: PlayfieldSkinBundle, fraction: Float, x: Float, y: Float, diameter: Float, opponent: Boolean = false,
): Boolean {
    val preview = skin.preview ?: return false
    if (preview.hideHit) return true
    val sheet = (if (opponent) preview.upper else preview.lower) ?: return false
    val frame = sheet.frame(fraction)
    val size = diameter * sheet.scale
    return drawSkinSprite(skin, sheet.role, x, y, size, size, sheet.alpha, additive = sheet.additive,
        cellCols = sheet.columns, cellRows = sheet.rows, cellCol = frame % sheet.columns, cellRow = frame / sheet.columns) && sheet.exclusive
}
