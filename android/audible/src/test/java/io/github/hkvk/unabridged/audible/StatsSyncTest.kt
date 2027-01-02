package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.ListeningSpan
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class StatsSyncTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val sent = mutableListOf<List<ListeningSpan>>()
    private var problem: Problem? = null
    private var syncing = true

    private fun start(): StatsSync {
        val dispatcher = UnconfinedTestDispatcher()
        val file = SavedJson(folder.root.resolve("stats.json"), Shelf.statsSerializer)
        return StatsSync(file, CoroutineScope(dispatcher), dispatcher, { syncing }) { batch ->
            problem?.let { throw AudibleException(it, "") }
            sent += batch
        }
    }

    private fun span(startMs: Long = 10_000L, endMs: Long = 70_000L) = PendingListening(
        asin = "B002V5D7RU",
        startAtMs = startMs,
        endAtMs = endMs,
        startPositionMs = 0L,
        endPositionMs = endMs - startMs,
        lengthMs = 3_600_000L,
        timezone = "Asia/Kolkata",
        streaming = false,
        online = true,
        speed = 1.25f,
    )

    @Test
    fun `without sync listening is never recorded, and what waited goes out later`() {
        problem = Problem.Offline
        val stats = start()
        stats.record(span(10_000L, 130_000L))
        problem = null
        syncing = false
        stats.record(span(200_000L, 400_000L))
        assertTrue(sent.isEmpty())
        syncing = true
        stats.wake()
        assertEquals(listOf(10_000L), sent.flatten().map { it.startAtMs })
    }

    @Test
    fun `ignores very short accidental play-pause blips`() {
        val stats = start()
        stats.record(span(startMs = 1_000L, endMs = 4_000L))
        assertTrue(sent.isEmpty())
        assertTrue(stats.waiting.isEmpty())
    }

    @Test
    fun `persists offline listening spans across restart and flushes them when back online`() {
        problem = Problem.Offline
        start().record(span(10_000L, 130_000L))
        assertTrue(sent.isEmpty())

        problem = null
        val stats = start()
        assertEquals(1, stats.waiting.size)
        stats.wake()
        assertEquals(1, sent.size)
        assertEquals("B002V5D7RU", sent[0][0].asin)
        assertEquals("Asia/Kolkata", sent[0][0].timezone)
        assertTrue(stats.waiting.isEmpty())
        assertTrue(start().waiting.isEmpty())
    }

    @Test
    fun `drops permanently rejected spans instead of wedging future stats`() {
        problem = Problem.NotAvailable
        val stats = start()
        stats.record(span())
        assertTrue(stats.waiting.isEmpty())
    }
}
