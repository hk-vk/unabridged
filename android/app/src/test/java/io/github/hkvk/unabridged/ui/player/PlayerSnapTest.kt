package io.github.hkvk.unabridged.ui.player

import org.junit.Assert.assertEquals
import org.junit.Test

class PlayerSnapTest {
    private val travel = PlayerTravel(openPx = 1_000f, readPx = 400f)

    @Test
    fun `the player stays under the finger across both steps`() {
        for (px in listOf(0f, 250f, 1_000f, 1_200f, 1_400f)) assertEquals(px, travel.pxAt(travel.stageAt(px)), 0.01f)
    }

    @Test
    fun `a slow release goes to the nearest stage`() {
        assertEquals(DOCKED, travel.settle(0.4f, 0f, DOCKED..PLAYER))
        assertEquals(PLAYER, travel.settle(0.6f, 0f, DOCKED..PLAYER))
        assertEquals(READING, travel.settle(1.6f, 0f, PLAYER..READING))
    }

    @Test
    fun `a flick wins over where the finger let go`() {
        assertEquals(PLAYER, travel.settle(0.2f, 1_500f, DOCKED..PLAYER))
        assertEquals(DOCKED, travel.settle(0.8f, -1_500f, DOCKED..PLAYER))
    }

    @Test
    fun `turning back before letting go undoes the drag`() =
        assertEquals(DOCKED, travel.settle(0.55f, -400f, DOCKED..PLAYER))

    @Test
    fun `one drag goes one stage at most`() {
        assertEquals(DOCKED..PLAYER, dragReach(DOCKED, READING))
        assertEquals(DOCKED..READING, dragReach(PLAYER, READING))
        assertEquals(DOCKED..PLAYER, dragReach(PLAYER, PLAYER))
    }
}
