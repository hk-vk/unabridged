package io.github.hkvk.unabridged.account

import org.junit.Assert.assertEquals
import org.junit.Test

class HeardAgainTest {
    private val finished = mutableSetOf("A")
    private val again = mutableListOf<String>()
    private val heardAgain = HeardAgain(finished::contains) {
        again += it
        finished -= it
    }

    private fun listen(asin: String, seconds: Int) = repeat(seconds / 5) { heardAgain.heard(asin) }

    @Test
    fun `a finished book is in progress again after a minute, once`() {
        listen("A", 55)
        assertEquals(emptyList<String>(), again)
        listen("A", 300)
        assertEquals(listOf("A"), again)
    }

    @Test
    fun `a moment in one book doesn't count for another`() {
        listen("B", 55)
        listen("A", 30)
        assertEquals(emptyList<String>(), again)
    }
}
