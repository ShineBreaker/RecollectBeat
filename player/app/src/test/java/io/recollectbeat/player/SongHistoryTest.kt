package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Test

class SongHistoryTest {
    @Test
    fun historyAndAnalysisStartFromTheActiveDifficultyWhenAvailable() {
        assertEquals("h", selectHistoryDifficulty(listOf("b", "h"), "b", "h"))
    }

    @Test
    fun missingActiveDifficultyFallsBackToSavedPreferenceThenFirstAvailable() {
        assertEquals("m", selectHistoryDifficulty(listOf("b", "m"), "m", "h"))
        assertEquals("b", selectHistoryDifficulty(listOf("b", "m"), "h", "s"))
    }

    @Test
    fun emptySongHasNoFallbackDifficulty() {
        assertEquals("", selectHistoryDifficulty(emptyList(), "h", "h"))
    }
}
