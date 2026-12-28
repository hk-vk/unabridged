package io.github.hkvk.unabridged.playback

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.testBook
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class JumpUndoTest {
    @Test
    fun `a small step offers nothing`() = runTest {
        val undo = JumpUndo(backgroundScope)
        undo.jumped(testBook, MINUTE, MINUTE + 10_000)
        assertNull(undo.from.value)
    }

    @Test
    fun `a small step into another chapter can be undone`() = runTest {
        val undo = JumpUndo(backgroundScope)
        undo.jumped(testBook, 10 * MINUTE - 1_000, 10 * MINUTE)
        assertEquals(10 * MINUTE - 1_000, undo.from.value)
    }

    @Test
    fun `the offer can be taken once`() = runTest {
        val undo = JumpUndo(backgroundScope)
        undo.jumped(testBook, MINUTE, 40 * MINUTE)
        assertEquals(MINUTE, undo.take())
        assertNull(undo.take())
    }

    @Test
    fun `the offer goes away, counted from the last jump`() = runTest {
        val undo = JumpUndo(backgroundScope)
        undo.jumped(testBook, MINUTE, 40 * MINUTE)
        advanceTimeBy(4_000)
        undo.jumped(testBook, 40 * MINUTE, 2 * MINUTE)
        advanceTimeBy(4_000)
        assertEquals(40 * MINUTE, undo.from.value)
        advanceTimeBy(2_001)
        assertNull(undo.from.value)
    }
}
