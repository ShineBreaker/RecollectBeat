package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class SongFilterTest {

    private fun song(
        title: String = "Song",
        version: Int = 3,
        genreId: Int = 3,
        artist: String = "DJ Test",
        bpm: Double? = 150.0,
        level: Int? = 10,
        diffs: Set<String> = setOf("h"),
    ): SongEntry = SongEntry(
        dir = File(title),
        id = title.lowercase(),
        title = title,
        artist = artist,
        version = version,
        versionName = "",
        charts = diffs.associateWith { "notes_$it.json" },
        levels = diffs.associateWith { level },
        type4 = emptyMap(),
        coverFile = null,
        hasAudio = false,
        genreId = genreId,
        bpm = bpm,
    )

    private fun rankOf(rate: Int): Int = listOf(5500, 6500, 8000, 9000, 9500, 9800).count { rate >= it }

    @Test
    fun degenerate_bounds_mean_that_exact_value() {
        val song = song(level = 10, bpm = 150.0)
        assertTrue(SongFilter(levelMin = 10).matches(song, "h", null, ::rankOf))
        assertFalse(SongFilter(levelMin = 9).matches(song, "h", null, ::rankOf))
        assertTrue(SongFilter(levelMax = 10).matches(song, "h", null, ::rankOf))
        assertTrue(SongFilter(levelMin = 9, levelMax = 11).matches(song, "h", null, ::rankOf))
        assertTrue(SongFilter(bpmMin = 150.0).matches(song, "h", null, ::rankOf))
        assertFalse(SongFilter(bpmMin = 151.0).matches(song, "h", null, ::rankOf))
        // Reversed bounds still form the interval between them.
        assertTrue(SongFilter(levelMin = 12, levelMax = 9).matches(song, "h", null, ::rankOf))
    }

    @Test
    fun unknown_level_or_bpm_never_satisfies_a_bound() {
        assertFalse(SongFilter(levelMin = 1).matches(song(level = null), "h", null, ::rankOf))
        assertFalse(SongFilter(levelMin = 1).matches(song(diffs = setOf("b")), "h", null, ::rankOf))
        assertFalse(SongFilter(bpmMin = 1.0).matches(song(bpm = null), "h", null, ::rankOf))
        assertTrue(SongFilter().matches(song(level = null, bpm = null), "h", null, ::rankOf))
    }

    @Test
    fun playable_only_requires_the_browse_difficulty() {
        val filter = SongFilter(playableOnly = true)
        assertTrue(filter.matches(song(diffs = setOf("h")), "h", null, ::rankOf))
        assertFalse(filter.matches(song(diffs = setOf("b")), "h", null, ::rankOf))
    }

    @Test
    fun generation_genre_and_artist_filters() {
        val song = song(version = 5, genreId = 4, artist = "DJ Sharpnel")
        assertTrue(SongFilter(generations = setOf(5, 6)).matches(song, "h", null, ::rankOf))
        assertFalse(SongFilter(generations = setOf(6)).matches(song, "h", null, ::rankOf))
        assertTrue(SongFilter(genres = setOf(4)).matches(song, "h", null, ::rankOf))
        assertFalse(SongFilter(genres = setOf(3)).matches(song, "h", null, ::rankOf))
        assertTrue(SongFilter(artistQuery = "sharp").matches(song, "h", null, ::rankOf))
        assertFalse(SongFilter(artistQuery = "konami").matches(song, "h", null, ::rankOf))
    }

    @Test
    fun record_kinds_use_the_best_rate() {
        val song = song()
        assertTrue(SongFilter(recordKind = RecordKind.Unplayed).matches(song, "h", null, ::rankOf))
        assertFalse(SongFilter(recordKind = RecordKind.Unplayed).matches(song, "h", 9000, ::rankOf))
        assertTrue(SongFilter(recordKind = RecordKind.Played).matches(song, "h", 9000, ::rankOf))
        // 9000 basis points clears four thresholds, i.e. rank index 4 (AAA).
        assertTrue(
            SongFilter(recordKind = RecordKind.RankAtLeast, recordRank = 4)
                .matches(song, "h", 9000, ::rankOf),
        )
        assertFalse(
            SongFilter(recordKind = RecordKind.RankAtLeast, recordRank = 5)
                .matches(song, "h", 9000, ::rankOf),
        )
        assertFalse(
            SongFilter(recordKind = RecordKind.RankAtLeast, recordRank = 0)
                .matches(song, "h", null, ::rankOf),
        )
    }

    @Test
    fun active_count_counts_each_condition_once() {
        assertEquals(0, SongFilter().activeCount())
        assertEquals(
            4,
            SongFilter(
                playableOnly = true,
                levelMin = 10,
                genres = setOf(2),
                recordKind = RecordKind.Played,
            ).activeCount(),
        )
    }
}
