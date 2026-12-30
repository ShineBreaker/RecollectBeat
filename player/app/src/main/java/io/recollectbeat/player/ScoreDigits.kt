package io.recollectbeat.player

// gives each CScrollNumber ten updates. Its integer stride or
// interval can make a particular roll last longer.
internal fun resultCount(target: Int, tick: Int): Int {
    if (target <= 0) return 0
    val stride = maxOf(1, target / 10).toLong()
    val interval = maxOf(1, 10 / target)
    val rolled = stride * (tick.coerceIn(0, 19) / interval)
    return minOf(target.toLong(), rolled).toInt()
}

private const val SCORE_DIGIT_ANCHOR_X = 333f
private const val SCORE_DIGIT_BASE_WIDTH = 36f
private const val SCORE_DIGIT_BASE_HEIGHT = 50f
private const val SCORE_DIGIT_LEFT_LIMIT = 110f

internal data class ScoreDigitLayout(
    val digits: Int,
    val width: Float,
    val height: Float,
    val stride: Float,
    val pad: Boolean,
)

/** Scores above 9999 keep the right anchor but shrink uniformly so they clear the SCORE label. */
internal fun scoreDigitLayout(score: Int): ScoreDigitLayout {
    val text = score.coerceAtLeast(0).toString()
    if (text.length <= 4) {
        return ScoreDigitLayout(
            digits = 4,
            width = SCORE_DIGIT_BASE_WIDTH,
            height = SCORE_DIGIT_BASE_HEIGHT,
            stride = SCORE_DIGIT_BASE_WIDTH,
            pad = true,
        )
    }
    val digits = text.length
    val maxWidth = (SCORE_DIGIT_ANCHOR_X - SCORE_DIGIT_LEFT_LIMIT) / (digits - 0.5f)
    val width = minOf(SCORE_DIGIT_BASE_WIDTH, maxWidth).coerceAtLeast(1f)
    val scale = width / SCORE_DIGIT_BASE_WIDTH
    return ScoreDigitLayout(
        digits = digits,
        width = width,
        height = SCORE_DIGIT_BASE_HEIGHT * scale,
        stride = width,
        pad = false,
    )
}
