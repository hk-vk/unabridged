package io.github.hkvk.unabridged.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class FeedbackTest {
    private fun problem(message: String, replyTo: String = "") = Feedback(message, replyTo, emptyMap()).problem

    @Test
    fun `only what the form shows is sent`() {
        assertEquals(
            """{"message":"Skips & \"jumps\"\nEvery time","email":null,"details":{"speed":"1.5×"}}""",
            Feedback(" Skips & \"jumps\"\nEvery time ", " ", mapOf("speed" to "1.5×")).json(),
        )
        assertEquals("""{"message":"Hi","email":"me@example.com","details":{}}""", Feedback("Hi", " me@example.com ", emptyMap()).json())
    }

    @Test
    fun `an empty message and one the website would refuse are held back`() {
        assertNotNull(problem("  \n"))
        assertNotNull(problem("x".repeat(5_001)))
        assertNull(problem("😀".repeat(5_000)))
        assertNull(problem("It works"))
    }

    @Test
    fun `emails follow the website's rule`() {
        listOf("listener@example.com", "a.b+c@mail.example.co.uk").forEach { assertNull(it, problem("Hi", it)) }
        listOf(
            "listener", "listener@example", "two@at@example.com", "space in@example.com", "[link](x)@example.com",
            "@example.com", "listener@.com", "listener@example.", "me\u200b@example.com", "\u0430pple@example.com",
        ).forEach { assertNotNull(it, problem("Hi", it)) }
    }

    @Test
    fun `only a filed message counts as sent`() {
        assertNull(refusal(201))
        listOf(200, 302, 400, 413, 429, 500, 503).forEach { assertNotNull(refusal(it)) }
    }
}
