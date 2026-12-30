package io.recollectbeat.player

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import org.json.JSONObject
import kotlin.math.roundToInt

internal data class ResultValues(
    val score: Int,
    val counts: List<Int>,
    val maxCombo: Int,
    val judgementUnits: Int,
    val reflecLaunches: Int,
    val reflecLimit: Int,
    val rate: Int,
    val rank: String,
    val rankArt: Boolean,
) {
    companion object {
        fun local(state: HudState) = ResultValues(
            state.score, listOf(state.just, state.great, state.good, state.keep, state.miss),
            state.maxCombo, state.judgementUnits, state.reflecLaunches, state.reflecLimit,
            state.resultRate, state.resultRank, state.resultRankArt,
        )

        fun parse(json: JSONObject) = ResultValues(
            json.getInt("score"), json.getJSONArray("counters").let { row -> List(5) { row.getInt(it) } },
            json.getInt("max_combo"), json.getInt("judgement_units"), json.getInt("reflec_launches"),
            json.getInt("reflec_limit"), json.getInt("rate"), json.getString("rank"), json.getBoolean("rank_art"),
        )
    }
}

private val serif = Typeface.create("serif", Typeface.NORMAL)
private val bold = Typeface.create("serif", Typeface.BOLD)
private val ink = 0xff442a1d.toInt()
private val captions = listOf("SCORE", "JUST", "GREAT", "GOOD", "KEEP", "MISS", "JUST REFLEC", "MAX COMBO", "ACHIEVEMENT RATE")
private val countSlots = listOf("sc_ju", "sc_gr", "sc_go", "sc_ke", "sc_mi")
private val labelInks = intArrayOf(0xff9f1861.toInt(), 0xff98264d.toInt(), 0xffa4500b.toInt(),
    0xffa43a25.toInt(), 0xff157486.toInt(), 0xff702f87.toInt(), 0xff8c325d.toInt(), 0xff315f37.toInt(), 0xff285e68.toInt())

@Composable
private fun digitImages(names: List<String>) = names.map { family ->
    (0..9).map { uiBitmap("${family}_0$it", "result")?.asAndroidBitmap() }
}

private class PanelPainter(
    val canvas: android.graphics.Canvas, val paint: Paint,
    val track: ScorePanelTrack?, val slots: Map<String, ScoreSlot>, val tick: Int,
    val families: List<List<Bitmap?>>, val smallFamilies: Set<Int>,
) {
    var opacity = 1f
    fun atSlot(name: String, x: Float, y: Float, draw: () -> Unit) {
        val pose = slots[name]
        if (pose == null && track?.names?.contains(name) == true) return
        canvas.save()
        if (pose == null) canvas.translate(x, y) else canvas.concat(pose.matrix)
        opacity = pose?.alpha ?: 1f
        if (opacity > 0f) draw()
        opacity = 1f
        canvas.restore()
    }
    fun text(word: String, x: Float, y: Float, height: Float, color: Int, centered: Boolean = false) {
        paint.typeface = if (centered) skinTokens.numericFace ?: serif else bold
        paint.textSize = height
        paint.textAlign = if (centered) Paint.Align.CENTER else Paint.Align.LEFT
        paint.color = color
        paint.alpha = (Color.alpha(color) * opacity).roundToInt()
        canvas.drawText(word, x, y - (paint.ascent() + paint.descent()) * .5f, paint)
    }
    fun image(bitmap: Bitmap, x: Float, y: Float, w: Float, h: Float, alpha: Int = 255) {
        paint.color = Color.WHITE
        paint.alpha = (alpha * opacity).roundToInt()
        canvas.drawBitmap(bitmap, null, RectF(x - w / 2, y - h / 2, x + w / 2, y + h / 2), paint)
    }
    fun digits(
        name: String,
        target: Int,
        places: Int,
        x: Float,
        y: Float,
        family: Int = 1,
        pad: Boolean = true,
        color: Int = ink,
        stride: Float? = null,
        digitWidth: Float? = null,
        digitHeight: Float? = null,
    ) = atSlot(name, x, y) {
        val value = resultCount(target, tick)
        val word = value.toString()
        val height = digitHeight ?: if (family == 0) 50f else if (family in smallFamilies) 18f else 26f
        val width = digitWidth ?: if (family == 0) 36f else if (family in smallFamilies) 14f else 18f
        for (i in 0 until if (pad) places else word.length) {
            val lead = i >= word.length
            val digit = if (lead) 0 else word[word.lastIndex - i].digitToInt()
            val a = if (lead) 76 else 255
            val bitmap = families[family][digit]
            val cx = -i * (stride ?: width)
            if (bitmap != null) image(bitmap, cx, 0f, width, height, a)
            else text(digit.toString(), cx, 0f, height * .92f, Color.argb(a, Color.red(color), Color.green(color), Color.blue(color)), true)
        }
    }
}

@Composable
private fun NumberPanel(
    name: String, height: Float, startNs: Long, tick: Int, families: List<List<Bitmap?>>,
    smallFamilies: Set<Int>, description: String, draw: PanelPainter.() -> Unit,
) {
    val track = MenuMovies.resultLayouts[name]
    val current = rememberPanelFrame(track, startNs)
    val paint = remember { Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG) }
    Canvas(Modifier.fillMaxSize().semantics { contentDescription = description }) {
        val canvas = drawContext.canvas.nativeCanvas
        canvas.save()
        val scale = size.width / 376f
        canvas.scale(scale, scale)
        canvas.clipRect(0f, 0f, 376f, height)
        PanelPainter(canvas, paint, track, current.value?.slots.orEmpty(), tick, families, smallFamilies).draw()
        canvas.restore()
    }
}

/**The normal score panel has separate right-anchored number objects for
 * each count, for both sides of a ratio, and for each part of the percentage. */
@Composable
internal fun ResultNumbers(state: ResultValues, startNs: Long, tick: Int) {
    val board = uiBitmap("result_base", "result")?.asAndroidBitmap()
    val justWord = uiBitmap("sc_ti_just_03", "result")?.asAndroidBitmap()
    val reflecWord = uiBitmap("sc_ti_jr_03", "result")?.asAndroidBitmap()
    val families = digitImages(listOf("result_sc", "result_as_a", "result_as_a_s"))
    val counts = state.counts
    val launches = state.reflecLaunches.coerceAtMost(state.reflecLimit)
    val score = state.score.coerceAtLeast(0)
    val scoreLayout = scoreDigitLayout(score)
    val rate = state.rate.coerceIn(0, 10000) / 10
    val spoken = listOf(score.toString()) + counts.map { it.coerceIn(0, 9999).toString() } +
        listOf("${launches.coerceAtMost(99)}/${state.reflecLimit.coerceAtMost(99)}",
            "${state.maxCombo.coerceAtMost(9999)}/${state.judgementUnits.coerceAtMost(9999)}",
            "${rate / 10}.${rate % 10}%")
    NumberPanel("result_score_00", 636f, startNs, tick, families, setOf(2),
        captions.zip(spoken).joinToString(", ") { (label, value) -> "$label $value" }) {
        if (board != null) {
            image(board, 188f, 318f, 376f, 636f)
        } else {
 paint.color = 0xffe9d8ae.toInt()
            canvas.drawRect(0f, 0f, 376f, 636f, paint)
 paint.color = 0xfff7edce.toInt()
            canvas.drawRect(13f, 310f, 363f, 606f, paint)
 paint.color = 0xffad945e.toInt()
            paint.strokeWidth = 1.2f
            for (i in 0..8) canvas.drawLine(18f, 365f + 29f * i, 358f, 365f + 29f * i, paint)
            for (i in captions.indices) {
                if (i == 1 || i == 6) continue
                val y = if (i == 0) 347f else 382f + 29f * (i - 1)
                text(captions[i], 24f, y, if (i == 8) 12f else 16f, labelInks[i])
            }
            text("/", 311f, 524f, 18f, ink, true)
            text("/", 274f, 553f, 18f, ink, true)
            text(".", 310f, 583f, 18f, ink, true)
            text("%", 341f, 583f, 18f, ink, true)
        }
        atSlot("just", 59f, 382f) {
            if (justWord != null) image(justWord, 0f, 0f, 62f, 30f)
            else text("JUST", -31f, 0f, 16f, labelInks[1])
        }
        atSlot("justref", 88f, 527f) {
            if (reflecWord != null) image(reflecWord, 0f, 0f, 122f, 30f)
            else text("JUST REFLEC", -61f, 0f, 16f, labelInks[6])
        }

        digits(
            "result_sc",
            score,
            scoreLayout.digits,
            333f,
            337f,
            0,
            pad = scoreLayout.pad,
            stride = scoreLayout.stride,
            digitWidth = scoreLayout.width,
            digitHeight = scoreLayout.height,
        )
        counts.forEachIndexed { i, value -> digits(countSlots[i], value.coerceIn(0, 9999), 4, 340f, 379f + 29f * i) }
        digits("sc_jr_01", launches.coerceIn(0, 99), 2, 295f, 524f)
        digits("sc_jr_00", state.reflecLimit.coerceIn(0, 99), 2, 340f, 524f)
        digits("sc_mc_01", state.maxCombo.coerceIn(0, 9999), 4, 257f, 553f)
        digits("sc_mc_00", state.judgementUnits.coerceIn(0, 9999), 4, 340f, 553f)
        digits("sc_ar", rate / 10, 3, 299f, 582f, pad = false)
        digits("sc_ars", rate % 10, 1, 322f, 584f, 2, pad = false)
    }
}

data class ResultCollection(val just: List<Int>, val total: List<Int>, val gained: Int, val showGain: Boolean) {
    companion object {
        fun parse(json: JSONObject): ResultCollection {
            fun pair(name: String) = json.getJSONArray(name).let { listOf(it.getInt(0), it.getInt(1)) }
            return ResultCollection(pair("just"), pair("total"), json.getInt("gained"), json.getBoolean("show_gain"))
        }
    }
}

/**The auxiliary card belongs only to the local player. */
@Composable
internal fun CollectionNumbers(state: ResultCollection, side: Int, skill: Records.Skill, startNs: Long, tick: Int) {
    val board = uiBitmap("result_base_01", "result")?.asAndroidBitmap()
    val accent = if (side == 1) "bl" else "r"
    val gain = uiBitmap("sc_jc_up_$accent", "result")?.asAndroidBitmap()
    val families = digitImages(listOf("result_sc", "result_as_a", "result_as_a_s", "result_as_$accent",
        "result_as_${accent}_s", "result_as_b", "result_as_b_s", "result_as_r", "result_as_r_s"))
    val dots = listOf("result_as_b_10", "result_as_r_10").map { uiBitmap(it, "result")?.asAndroidBitmap() }
    val description = stringResource(
        R.string.result_collection_description,
        state.just[0],
        state.total[0],
        state.just[1],
        state.total[1],
    )
    NumberPanel("result_score_01", 248f, startNs, tick, families, setOf(2, 4, 6, 8), description) {
        board?.let { image(it, 188f, 124f, 376f, 248f) }
 val palette = if (side == 1) 0xff1872ad.toInt() else 0xffb52156.toInt()
        fun ratio(key: String, count: Int, total: Int, x: Float, y: Float, smallX: Float, smallY: Float, active: Boolean) {
            digits("sc_jc_${key}_01", count.coerceAtMost(9999), 4, x, y,
                family = if (active) 3 else 1, color = if (active) palette else ink, stride = 16f)
            digits("sc_jc_${key}_00", total.coerceAtMost(9999), 4, smallX, smallY, family = 2, stride = 13f)
        }
        ratio("r", state.just[0], state.total[0], 121f, 97f, 183f, 100f, side == 0)
        ratio("b", state.just[1], state.total[1], 121f, 127f, 183f, 130f, side == 1)
        ratio("a", state.just.sum(), state.total.sum(), 264f, 130f, 333f, 132f, false)
        if (state.showGain) {
            digits("sc_jc_up_00", state.gained.coerceAtMost(9999), 4, 243f, 112f, family = 4, pad = false, color = palette)
            atSlot("sc_jc_up", 263f, 112f) {
                if (gain != null) image(gain, 0f, 0f, 26f, 12f)
                else text("UP", 0f, 0f, 13f, palette, true)
            }
        }
        fun points(key: String, value: Int?, up: Boolean, places: Int, y: Float) {
            if (value == null) {
                atSlot(key, 307f, y) { text("—", 0f, 0f, 20f, Color.WHITE, true) }
                return
            }
            val large = if (up) 7 else 5
 val color = if (up) 0xffff7e98.toInt() else 0xfff9e9c2.toInt()
            digits(key, (value / 10).coerceAtMost(if (places == 3) 999 else 9999), places, 307f, y, large, color = color)
            digits("${key}s", value % 10, 1, 332f, y + 2, large + 1, color = color)
            atSlot("${key}d", 321f, y) {
                val dot = dots[if (up) 1 else 0]
                if (dot != null) image(dot, 0f, 0f, 18f, 26f) else text(".", 0f, 0f, 23f, color, true)
            }
        }
        points("sc_sp", skill.chart, skill.chartUp, 3, 174f)
        points("sc_tsp", skill.total, skill.totalUp, 4, 206f)
    }
}
