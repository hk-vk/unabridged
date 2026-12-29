package io.github.hkvk.unabridged.readalong.engine

import java.io.IOException
import kotlin.coroutines.EmptyCoroutineContext
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

private const val HOUR_MS = 3_600_000L

@OptIn(ExperimentalCoroutinesApi::class)
class KeepAheadTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val stream = FakeStream()
    private val needsPhone = MutableStateFlow(false)
    private var placeMs = 0L
    private var ahead = Ahead.OnMeteredData
    private var chapterStarts = emptyList<Long>()
    private var latest: Following? = null
    private val text get() = latest!!.text

    @Test
    fun `starts with a short stretch at the listener's place`() = following {
        placeMs = 600_000
        advanceTimeBy(5_000)
        assertEquals(594_000L..614_000L, stream.asked.first())
        assertTrue(text.covers(placeMs))
    }

    @Test
    fun `fetches no further than the lead`() = following {
        advanceTimeBy(300_000)
        assertTrue(stream.furthestMs <= Ahead.OnMeteredData.wantedMs + 30_000)
        repeat(600) {
            placeMs += 1_000
            advanceTimeBy(1_000)
            assertTrue(text.covers(placeMs))
            assertTrue(stream.furthestMs - placeMs <= Ahead.OnMeteredData.wantedMs + 30_000)
        }
        assertEquals("nothing is fetched twice", stream.furthestMs, stream.fetchedMs)
    }

    @Test
    fun `fetches nothing while the player needs the connection`() = following {
        needsPhone.value = true
        advanceTimeBy(60_000)
        assertEquals(0, stream.asked.size)
        assertEquals("what is saved shows all the same", 0, text.lines.size)

        needsPhone.value = false
        advanceTimeBy(1_000)
        needsPhone.value = true
        runCurrent()
        val before = stream.fetchedMs
        advanceTimeBy(60_000)
        assertEquals("a fetch under way stops", before, stream.fetchedMs)

        needsPhone.value = false
        advanceTimeBy(60_000)
        assertEquals("and goes on where it was", stream.furthestMs, stream.fetchedMs)
    }

    @Test
    fun `a jump leaves out what lies between`() = following {
        advanceTimeBy(1_000)
        placeMs = 1_800_000
        advanceTimeBy(30_000)
        assertTrue(text.covers(placeMs))
        assertTrue(stream.kept.none { it in 21_000 until 1_794_000 })
    }

    @Test
    fun `a jump while it waits for the player is not fetched for the old place`() = following {
        needsPhone.value = true
        advanceTimeBy(5_000)
        placeMs = 1_800_000
        needsPhone.value = false
        advanceTimeBy(30_000)
        assertEquals(1_794_000L, stream.asked.first().first)
    }

    @Test
    fun `without a connection it keeps the text, says so and goes on later`() = following {
        advanceTimeBy(2_500)
        val before = text.heardUntil(0)
        stream.offline = true
        advanceTimeBy(20_000)
        assertTrue(latest!!.problem is IOException)
        assertTrue(text.heardUntil(0) >= before)
        assertEquals("nothing counts as heard that never came", stream.furthestMs, text.heardUntil(0))

        stream.offline = false
        advanceTimeBy(120_000)
        assertNull(latest!!.problem)
        assertTrue(text.heardUntil(0) >= Ahead.OnMeteredData.wantedMs)
        assertEquals(stream.furthestMs, stream.fetchedMs)
    }

    @Test
    fun `fills in recent earlier chapter text up to the listener once there is enough ahead`() {
        chapterStarts = listOf(0, 400_000, 900_000)
        placeMs = 600_000
        following {
            advanceTimeBy(6_000)
            assertTrue("what comes next goes first", stream.asked.all { it.first >= 594_000 })
            advanceTimeBy(60_000)
            assertEquals(stream.furthestMs, text.heardUntil(480_000))
            assertTrue("backfill stops at the 2-minute window behind the listener", stream.kept.all { it >= 480_000 })
            assertEquals(stream.kept.size * 1_000L, stream.fetchedMs)
        }
    }

    @Test
    fun `rests as long as it works once there is enough, unless it is told not to`() {
        fun timeFor(goal: Ahead): Long {
            ahead = goal
            var took = 0L
            following {
                while (latest == null || text.heardUntil(0) < 300_000) {
                    advanceTimeBy(100)
                    took += 100
                }
            }
            return took
        }
        val straight = timeFor(Ahead(wantedMs = 15 * 60_000L, refillBelowMs = 5 * 60_000L, paced = false))
        folder.root.listFiles()!!.forEach { it.deleteRecursively() }
        stream.kept.clear()
        latest = null
        val paced = timeFor(Ahead.OnBattery)
        assertTrue("$paced after $straight", paced > straight * 1.5)
        assertTrue("$paced after $straight", paced < straight * 2.2)
    }

    private fun following(test: suspend TestScope.() -> Unit) = runTest {
        val following = launch {
            val saved = SavedText.of(folder.root, "text", HOUR_MS)
            keepAhead(saved, listOf(HOUR_MS), chapterStarts, { null }, { ahead }, { placeMs }, needsPhone, stream, EmptyCoroutineContext, testScheduler.timeSource)
                .collect { latest = it }
        }
        test()
        following.cancel()
    }
}

/** A streamed book that keeps what it has fetched, a second at a time, as the real one does. Each takes 50 ms. */
private class FakeStream : Scribe {
    val asked = mutableListOf<LongRange>()
    val kept = sortedSetOf<Long>()
    var fetchedMs = 0L
    var offline = false
    val furthestMs get() = (kept.lastOrNull() ?: -1_000) + 1_000

    override suspend fun write(next: NextPiece): Piece {
        asked += next.fromMs..next.toMs
        for (second in next.fromMs until next.toMs step 1_000) {
            if (second in kept) continue
            if (offline) throw IOException("offline")
            delay(50)
            kept += second
            fetchedMs += 1_000
        }
        return Piece(next.fromMs, next.toMs, listOf(HeardWord("word", next.fromMs, next.toMs)))
    }

    override fun pause() = Unit
}
