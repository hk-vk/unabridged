package io.github.hkvk.unabridged.feedback

import io.github.hkvk.unabridged.book.JsonFile
import java.io.File
import kotlin.time.Duration
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ConversationsTest {
    @get:Rule val folder = TemporaryFolder()

    private val fixed = Answer(7, "1970-01-01T00:00:02Z", "Fixed")

    private class MadeUpSite : FeedbackSite {
        var code: String? = "a"
        var found: Outcome<List<Found>> = Outcome.Done(emptyList())
        var checks = 0
        var hold: CompletableDeferred<Unit>? = null
        override suspend fun send(feedback: Feedback) = Outcome.Done(code)
        override suspend fun writeBack(code: String, message: String) = Outcome.Done(3_000L)
        override suspend fun check(codes: List<String>): Outcome<List<Found>> {
            checks++
            hold?.await()
            return found
        }
        fun says(status: String, vararg answers: Answer) {
            found = Outcome.Done(listOf(Found("a", status, answers.toList())))
        }
    }

    private val site = MadeUpSite()
    private val file by lazy { JsonFile(File(folder.root, "feedback.json"), Conversations.serializer) }
    private fun conversations() = Conversations(file, CoroutineScope(Dispatchers.Unconfined), Dispatchers.Unconfined, site) { 1_000 }
    private val Conversations.only get() = all.value.single()
    private fun Conversations.sendOne() = runBlocking { send(Feedback(" Books missing ", "", emptyMap())) }

    @Test
    fun `an answer is new until it is opened, also after a restart`() {
        val all = conversations()
        assertEquals(Outcome.Done(true), all.sendOne())
        assertEquals(Standing.Sent, all.only.standing)

        site.says("replied", fixed)
        all.check(Duration.ZERO)
        assertEquals(Standing.Replied, all.only.standing)
        assertEquals(listOf("Books missing", "Fixed"), all.only.lines.map { it.text })
        assertTrue(conversations().only.unread)

        all.open("a")
        site.says("done", fixed)
        all.check(Duration.ZERO)
        assertFalse(conversations().only.unread)
        assertEquals(Standing.Done, all.only.standing)
    }

    @Test
    fun `writing back reopens it and an older check is dropped`() {
        val all = conversations()
        all.sendOne()
        site.says("done", fixed)
        all.check(Duration.ZERO)

        val hold = CompletableDeferred<Unit>().also { site.hold = it }
        all.check(Duration.ZERO)
        assertNull(runBlocking { all.writeBack("a", "Still missing") })
        hold.complete(Unit)
        assertEquals(Standing.Sent, all.only.standing)
        assertEquals(listOf("Books missing", "Fixed", "Still missing"), all.only.lines.map { it.text })
    }

    @Test
    fun `what was known stays when the website can't say`() {
        val all = conversations()
        all.sendOne()
        site.says("replied", fixed)
        all.check(Duration.ZERO)
        site.found = Outcome.Failed("No connection")
        all.check(Duration.ZERO)
        site.says("unavailable")
        all.check(Duration.ZERO)
        assertEquals(1, all.only.answers.size)
        site.says("unknown")
        all.check(Duration.ZERO)
        assertTrue(all.only.gone)
        assertEquals(1, all.only.answers.size)
    }

    @Test
    fun `it looks again only after a while, and never with nothing sent`() {
        val all = conversations()
        all.check()
        assertEquals(0, site.checks)
        all.sendOne()
        all.check()
        all.check()
        assertEquals(1, site.checks)
    }

    @Test
    fun `a website without codes still takes feedback`() {
        site.code = null
        val all = conversations()
        assertEquals(Outcome.Done(false), all.sendOne())
        assertTrue(all.all.value.isEmpty())
    }
}
