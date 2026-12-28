package io.github.hkvk.unabridged.ui.settings

import java.net.URLDecoder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class FeedbackTest {
    private fun part(address: String, name: String) =
        URLDecoder.decode(address.substringAfter("$name=").substringBefore("&"), "UTF-8")

    @Test
    fun `the message arrives whole, with only the details that were shown`() {
        val address = feedbackAddress(" Skips & jumps #2\nEvery time + again ", listOf("Unabridged 1", "Android 16"))
        assertEquals("Skips & jumps #2", part(address, "title"))
        assertEquals("Skips & jumps #2\nEvery time + again\n\nUnabridged 1 · Android 16", part(address, "body"))
        assertEquals("Hello", part(feedbackAddress("Hello", emptyList()), "body"))
    }

    @Test
    fun `an empty message and one too long to open are held back`() {
        assertNotNull(feedbackProblem("  \n", emptyList()))
        assertNotNull(feedbackProblem("word ".repeat(2_000), emptyList()))
        assertNull(feedbackProblem("It works", emptyList()))
    }
}
