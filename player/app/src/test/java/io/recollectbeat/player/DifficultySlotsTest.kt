package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Test

class DifficultySlotsTest {

    @Test
    fun order_keeps_base_and_places_active_cluster_member_on_top() {
        assertEquals(listOf("b", "m", "h"), difficultySlotOrder(setOf("b", "m", "h"), "h"))
        assertEquals(listOf("b", "m", "w", "h"), difficultySlotOrder(setOf("b", "m", "h", "w"), "h"))
        assertEquals(listOf("b", "m", "h", "w"), difficultySlotOrder(setOf("b", "m", "h", "w"), "w"))
        assertEquals(listOf("b", "m", "s", "h"), difficultySlotOrder(setOf("b", "m", "h", "s"), "h"))
        assertEquals(listOf("b", "m", "h", "s"), difficultySlotOrder(setOf("b", "m", "h", "s"), "s"))
        assertEquals(
            listOf("b", "m", "s", "w", "h"),
            difficultySlotOrder(setOf("b", "m", "h", "s", "w"), "h"),
        )
        assertEquals(
            listOf("b", "m", "h", "w", "s"),
            difficultySlotOrder(setOf("b", "m", "h", "s", "w"), "s"),
        )
        assertEquals(
            listOf("b", "m", "h", "s", "w"),
            difficultySlotOrder(setOf("b", "m", "h", "s", "w"), "w"),
        )
        assertEquals(listOf("s"), difficultySlotOrder(setOf("s"), "s"))
    }

    @Test
    fun x_positions_keep_cluster_members_selectable() {
        val bmh = setOf("b", "m", "h")
        assertEquals(306, difficultySlotX("b", bmh))
        assertEquals(375, difficultySlotX("m", bmh))
        assertEquals(444, difficultySlotX("h", bmh))

        val bmhW = setOf("b", "m", "h", "w")
        assertEquals(444, difficultySlotX("h", bmhW))
        assertEquals(453, difficultySlotX("w", bmhW))

        val bmhS = setOf("b", "m", "h", "s")
        assertEquals(444, difficultySlotX("h", bmhS))
        assertEquals(453, difficultySlotX("s", bmhS))

        val all = setOf("b", "m", "h", "s", "w")
        assertEquals(444, difficultySlotX("h", all))
        assertEquals(451, difficultySlotX("s", all))
        assertEquals(458, difficultySlotX("w", all))

        assertEquals(444, difficultySlotX("s", setOf("s")))
    }

    @Test
    fun tapping_active_cluster_member_cycles_only_available_cluster() {
        assertEquals("h", resolveDifficultySlotTap(setOf("b", "m", "h"), "h", "h"))
        assertEquals("w", resolveDifficultySlotTap(setOf("b", "m", "h", "w"), "h", "h"))
        assertEquals("h", resolveDifficultySlotTap(setOf("b", "m", "h", "w"), "w", "w"))
        assertEquals("s", resolveDifficultySlotTap(setOf("b", "m", "h", "s"), "h", "h"))
        assertEquals("h", resolveDifficultySlotTap(setOf("b", "m", "h", "s"), "s", "s"))
        assertEquals("s", resolveDifficultySlotTap(setOf("b", "m", "h", "s", "w"), "h", "h"))
        assertEquals("w", resolveDifficultySlotTap(setOf("b", "m", "h", "s", "w"), "s", "s"))
        assertEquals("h", resolveDifficultySlotTap(setOf("b", "m", "h", "s", "w"), "w", "w"))
        assertEquals("b", resolveDifficultySlotTap(setOf("b", "m", "h", "s", "w"), "b", "m"))
        assertEquals("m", resolveDifficultySlotTap(setOf("b", "m", "h", "s", "w"), "m", "m"))
    }
}
