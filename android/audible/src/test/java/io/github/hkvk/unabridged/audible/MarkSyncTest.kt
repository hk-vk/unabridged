package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.MarkSent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class MarkSyncTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val sent = mutableListOf<Pair<String, Boolean>>()
    private var answer: () -> MarkSent = { MarkSent.SAVED }
    private var syncing = true

    private fun start(): MarkSync {
        val dispatcher = UnconfinedTestDispatcher()
        val file = SavedJson(folder.root.resolve("marks.json"), Shelf.marksSerializer)
        return MarkSync(file, CoroutineScope(dispatcher), dispatcher, { syncing }) { asin, finished ->
            sent += asin to finished
            answer()
        }
    }

    private fun offline(): MarkSent = throw AudibleException(Problem.Offline, "")

    @Test
    fun `a mark made offline goes out after a restart`() {
        answer = ::offline
        start().set("A", true)
        answer = { MarkSent.SAVED }
        val marks = start()
        assertEquals(mapOf("A" to true), marks.waiting)
        marks.wake()
        assertTrue(marks.waiting.isEmpty())
        assertTrue(start().waiting.isEmpty())
    }

    @Test
    fun `without sync a mark waits, and goes out once sync is on`() {
        syncing = false
        start().set("A", true)
        val marks = start()
        marks.wake()
        assertTrue(sent.isEmpty())
        assertEquals(mapOf("A" to true), marks.waiting)
        syncing = true
        marks.wake()
        assertEquals(listOf("A" to true), sent)
    }

    @Test
    fun `only the last choice goes out`() {
        answer = ::offline
        val marks = start()
        marks.set("A", true)
        marks.set("A", false)
        sent.clear()
        answer = { MarkSent.SAVED }
        marks.wake()
        assertEquals(listOf("A" to false), sent)
    }

    @Test
    fun `a changed mind while a mark is on its way goes out too`() {
        lateinit var marks: MarkSync
        answer = {
            if (sent.size == 1) marks.set("A", false)
            MarkSent.SAVED
        }
        marks = start()
        marks.set("A", true)
        assertEquals(listOf("A" to true, "A" to false), sent)
        assertTrue(marks.waiting.isEmpty())
    }

    @Test
    fun `a refused mark is given up`() {
        answer = { MarkSent.REFUSED }
        val marks = start()
        marks.set("A", true)
        assertTrue(marks.waiting.isEmpty())
    }

    @Test
    fun `a mark that doesn't stick waits for the next start`() {
        answer = { MarkSent.UNSAVED }
        val marks = start()
        marks.set("A", true)
        marks.wake()
        assertEquals(1, sent.size)
        start().wake()
        assertEquals(2, sent.size)
    }
}
