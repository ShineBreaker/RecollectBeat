package io.recollectbeat.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.round
import kotlin.math.sin

internal class Blueprint(val scene: StudioScene) {
    val initial = scene.plan
    val history = StudioHistory()
    var selected by mutableStateOf<String?>(null)
    var snap by mutableStateOf(true)
    var preview by mutableStateOf(false)
    var top by mutableStateOf(false)
    var expanded by mutableStateOf(false)
    var step by mutableIntStateOf(1)
    var failed by mutableStateOf(false)

    fun apply(plan: StudioPlan) {
        history.record(scene.plan, plan)
        scene.plan = plan
    }

    fun edit(block: (StudioSpec) -> StudioSpec) {
        val id = selected ?: return
        val spec = scene.plan[id]
        if (!spec.locked) apply(scene.plan.changed(id, block(spec)))
    }

    fun space(spec: StudioSpec) = if (spec.field) scene.field else scene.safe

    fun nudge(x: Int, y: Int) {
        val rect = scene.placements[selected]?.rect ?: return
        edit { it.at(rect.copy(x = rect.x + x * step, y = rect.y + y * step), space(it)) }
    }
}

private val handles = listOf(0, 1, 2, 3, 5, 6, 7, 8)
private const val TURN = 9
private const val MOVE = 4
private const val STEM = 26f
private val StudioRect.center get() = Offset(cx, cy)
private fun StudioRect.point(index: Int) = if (index == TURN) Offset(cx, y - STEM) else Offset(ax(index), ay(index))
private fun Offset.turned(deg: Float): Offset {
    val radians = Math.toRadians(deg.toDouble())
    val c = cos(radians).toFloat()
    val s = sin(radians).toFloat()
    return Offset(c * x - s * y, s * x + c * y)
}
private fun StudioPlacement.local(p: Offset) = rect.center + (p - rect.center).turned(-angle)
private fun StudioPlacement.contains(p: Offset): Boolean {
    val delta = local(p) - rect.center
    return abs(delta.x) <= maxOf(14f, rect.w / 2) && abs(delta.y) <= maxOf(14f, rect.h / 2)
}

private fun StudioPlacement.handle(p: Offset): Int? {
    val local = local(p)
    if ((local - rect.center).getDistance() < 9f) return null
    return (handles + TURN).minBy { (local - rect.point(it)).getDistance() }
        .takeIf { (local - rect.point(it)).getDistance() < 13f }
}

/** Resize in the widget's own axes; the opposite handle remains fixed even after a turn. */
internal fun resizeStudio(
    spec: StudioSpec, rect: StudioRect, space: StudioRect, handle: Int, drag: Offset, stretch: Boolean,
): StudioSpec {
    val d = drag.turned(-spec.angle)
    val x = handle % 3 - 1
    val y = handle / 3 - 1
    val fx = x * d.x / rect.w
    val fy = y * d.y / rect.h
    val uniform = (fx + fy) / (abs(x) + abs(y))
    val sx = (spec.sx * (1f + if (stretch) fx else uniform)).coerceIn(0.1f, 5f)
    val sy = (spec.sy * (1f + if (stretch) fy else uniform)).coerceIn(0.1f, 5f)
    val w = rect.w * sx / spec.sx
    val h = rect.h * sy / spec.sy
    val center = rect.center + Offset(x * (w - rect.w) / 2, y * (h - rect.h) / 2).turned(spec.angle)
    return spec.copy(sx = sx, sy = sy).at(StudioRect(center.x - w / 2, center.y - h / 2, w, h), space)
}

private fun rotation(rect: StudioRect, from: Offset, to: Offset, angle: Float): Float {
    fun arg(p: Offset) = atan2(p.y - rect.cy, p.x - rect.cx)
    val raw = angle + Math.toDegrees((arg(to) - arg(from)).toDouble()).toFloat()
    return (round(raw / 15) * 15) % 360
}

@Composable
internal fun BlueprintCanvas(editor: Blueprint) {
    val scene = editor.scene
    val haptics = LocalHapticFeedback.current
    Canvas(Modifier.fillMaxSize().pointerInput(editor) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            down.consume()
            val start = down.position / density
            val before = scene.plan
            val selected = editor.selected
            val handle = scene.placements[selected]?.takeIf { it.visible }?.handle(start)
            val id = if (handle != null) selected else scene.placements.entries
                .filter { (_, p) -> p.visible && p.contains(start) }
                .sortedByDescending { it.value.z }
                .minByOrNull { (_, p) -> p.rect.w * p.rect.h }?.key
            editor.selected = id
            if (id == null || before[id].locked) return@awaitEachGesture
            val spec = before[id]
            val rect = scene.placements[id]?.rect ?: return@awaitEachGesture
            val space = editor.space(spec)
            var aligned = false
            var changed = false
            var finished = false
            try {
                do {
                    val event = awaitPointerEvent()
                    val touch = event.changes.firstOrNull { it.id == down.id } ?: break
                    touch.consume()
                    val now = touch.position / density
                    val delta = now - start
                    if (changed || delta.getDistance() > 2f) {
                        changed = true
                        scene.moving = id.takeIf { editor.snap && handle == null }
                        val next = when (handle ?: MOVE) {
                            MOVE -> spec.at(rect.copy(x = rect.x + delta.x, y = rect.y + delta.y), space)
                            TURN -> spec.copy(angle = rotation(rect, start, now, spec.angle))
                            else -> resizeStudio(spec, rect, space, handle ?: MOVE, delta, id in studioBoxes)
                        }
                        scene.plan = before.changed(id, next)
                        val p = scene.placements[id]
                        val hit = p?.guideX != null || p?.guideY != null
                        if (hit && !aligned) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        aligned = hit
                    }
                    finished = !touch.pressed
                } while (!finished)
            } finally {
                if (!finished) scene.plan = before
                if (changed && finished) {
                    val rectAfter = scene.placements[id]?.rect
                    if (rectAfter != null && handle != TURN) {
                        scene.plan = before.changed(id, scene.plan[id].at(rectAfter, space))
                    }
                    editor.history.record(before, scene.plan)
                }
                scene.moving = null
            }
        }
    }) {
        if (editor.preview) return@Canvas
        val gold = Color(0xFFFFDA91)
        val guide = gold.copy(alpha = 0.8f)
        val trace = PathEffect.dashPathEffect(floatArrayOf(5f, 4f))
        scale(density, density, pivot = Offset.Zero) {
            val safe = scene.safe
            val tl = Offset(safe.x, safe.y)
            drawRect(guide, tl, Size(safe.w, safe.h), style = Stroke(1f, pathEffect = trace))
            if (scene.grid > 0) {
                val gridInk = gold.copy(alpha = 0.13f)
                for (i in 0..safe.w.toInt() step scene.grid) drawLine(gridInk, tl + Offset(i.toFloat(), 0f), tl + Offset(i.toFloat(), safe.h), 0.5f)
                for (i in 0..safe.h.toInt() step scene.grid) drawLine(gridInk, tl + Offset(0f, i.toFloat()), tl + Offset(safe.w, i.toFloat()), 0.5f)
            }
            for ((id, p) in scene.placements) {
                if (!p.visible) continue
                val r = p.rect
                val active = editor.selected == id
                val spec = scene.plan[id]
                rotate(p.angle, r.center) {
                    drawRect(if (active) gold else Color.White.copy(alpha = 0.38f), Offset(r.x, r.y), Size(r.w, r.h), style = Stroke(if (active) 1.5f else 0.8f))
                    if (active && !spec.locked) {
                        drawLine(gold, r.point(1), r.point(TURN), 1.5f)
                        for (i in handles + TURN) {
                            drawCircle(gold, if (i == TURN) 6f else 4f, r.point(i))
                            drawCircle(Color(0xFF15192A), 2f, r.point(i))
                        }
                    }
                }
                if (!active) continue
                val anchor = editor.space(spec).point(spec.anchor ?: 0)
                val origin = r.center + (r.point(spec.origin) - r.center).turned(p.angle)
                drawLine(guide, anchor, origin, 1f, pathEffect = trace)
                drawCircle(gold, 4f, anchor)
                drawCircle(gold, 5f, origin, style = Stroke(1.5f))
                p.guideX?.let { drawLine(gold, Offset(it, safe.y), Offset(it, safe.y + safe.h), 1f) }
                p.guideY?.let { drawLine(gold, Offset(safe.x, it), Offset(safe.x + safe.w, it), 1f) }
            }
        }
    }
}
