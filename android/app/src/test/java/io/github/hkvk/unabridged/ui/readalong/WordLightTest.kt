package io.github.hkvk.unabridged.ui.readalong

import io.github.hkvk.unabridged.readalong.engine.TimedLine
import io.github.hkvk.unabridged.readalong.engine.TimedWord
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WordLightTest {
    private val light = WordLight(
        TimedLine(listOf(TimedWord("One", 1_000, 1_400), TimedWord("little", 1_500, 1_520), TimedWord("word", 4_000, 4_500))),
    )

    @Test
    fun `goes through the line without turning back, and ends at its last letter`() {
        val edges = (0L..6_000L step 16).map(light::edgeAt)
        assertEquals(0f, edges.first())
        assertEquals(15f, edges.last())
        assertTrue(edges.zipWithNext().all { (before, after) -> after >= before })
        assertTrue("it never leaps", edges.zipWithNext().all { (before, after) -> after - before < 2 })
    }

    @Test
    fun `waits at the end of a word through a pause`() {
        assertEquals(10f, light.edgeAt(3_000))
    }

    @Test
    fun `lights whole words when animations are off`() {
        assertEquals(listOf(0f, 3f, 10f, 15f), listOf(0L, 1_000L, 1_600L, 4_000L).map(light::wordEndAt))
    }
}
