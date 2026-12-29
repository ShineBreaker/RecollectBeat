package io.recollectbeat.player

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import kotlinx.coroutines.isActive

/** Mirrors rbviewer_core::hud::HudFrame::words. The JNI scratch buffer is never observed by UI. */
@Stable
internal class GameplayFrame(private val session: Long) {
    private val slots = Array(WORD_COUNT) { mutableIntStateOf(0) }
    private val flags = Array(6) { mutableIntStateOf(0) }
    private val refresh = mutableIntStateOf(0)
    private var windowStart = Long.MIN_VALUE
    private var frames = 0
    val refreshHz get() = refresh.intValue

    /** Measured display callbacks, not simulation ticks or the configured peak refresh rate. */
    fun onVsync(nanos: Long) {
        if (windowStart == Long.MIN_VALUE) windowStart = nanos
        else if (nanos > windowStart) {
            frames++
            val elapsed = nanos - windowStart
            if (elapsed >= 1_000_000_000L) {
                refresh.intValue = ((frames * 1_000_000_000L + elapsed / 2) / elapsed).toInt()
                windowStart = nanos
                frames = 0
            }
        }
    }

    fun publish(words: IntArray): Boolean {
        if (words.size != WORD_COUNT) return false
        val owner = (words[1].toLong() shl 32) or (words[0].toLong() and 0xffffffffL)
        if (owner != session) return false
        // Do not filter on simulation frame: a paused visual update can share its frame number.
        for (i in 2..48) {
            if (i == 21) {
                for (bit in flags.indices) flags[bit].intValue = (words[i] ushr bit) and 1
            } else {
                slots[i].intValue = words[i]
            }
        }
        return true
    }

    val frame get() = slots[2].intValue
    val score get() = slots[3].intValue
    val combo get() = slots[4].intValue
    val rivalScore get() = slots[5].intValue
    val rivalCombo get() = slots[6].intValue
    val achievementBp get() = slots[7].intValue.coerceIn(0, 10000)
    val rankIndex get() = slots[8].intValue
    val clear get() = slots[9].intValue.coerceIn(0, 1000)
    fun charge(rival: Boolean) = slots[if (rival) 11 else 10].intValue.coerceIn(0, 500)
    fun life(rival: Boolean) = slots[if (rival) 14 else 12].intValue.coerceAtLeast(0)
    fun lifeMax(rival: Boolean) = slots[if (rival) 15 else 13].intValue.coerceAtLeast(1)
    fun count(index: Int) = slots[16 + index].intValue
    val hard get() = flags[0].intValue != 0
    val normalClear get() = flags[1].intValue != 0
    fun unbroken(rival: Boolean) = flags[if (rival) 3 else 2].intValue != 0
    val showRival get() = flags[4].intValue != 0
    val danger get() = flags[5].intValue != 0
    val timeMs get() = slots[23].intValue
    val durationMs get() = slots[24].intValue
    val rate get() = slots[25].intValue / 1000.0
    val samples get() = slots[26].intValue
    val meanX10 get() = slots[27].intValue
    val urX10 get() = slots[28].intValue
    val errorCount get() = slots[29].intValue.coerceIn(0, 16)
    fun errorX10(index: Int) = slots[30 + index].intValue
    val tick get() = slots[46].intValue
    val hudShake get() = slots[47].intValue / 1000f
    val barShake get() = slots[48].intValue / 1000f

    companion object {
        const val WORD_COUNT = 64
    }
}

@Composable
internal fun rememberGameplayFrame(session: Long?): GameplayFrame? {
    val frame = remember(session) { session?.let(::GameplayFrame) }
    LaunchedEffect(frame) {
        if (frame == null) return@LaunchedEffect
        val buffer = IntArray(GameplayFrame.WORD_COUNT)
        val poll: (Long) -> Unit = { nanos ->
            frame.onVsync(nanos)
            if (RbPlayer.nativePollHudFrame(buffer)) frame.publish(buffer)
        }
        while (isActive) withFrameNanos(poll)
    }
    return frame
}
