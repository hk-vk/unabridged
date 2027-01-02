package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.HeardPlace
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

private const val BOOK = "B002V5D7RU"
private const val MINUTE = 60_000L

@OptIn(ExperimentalCoroutinesApi::class)
class PlaceSyncTest {
    @get:Rule
    val folder = TemporaryFolder()

    /** Audible's place for the book, whichever device it came from. */
    private var there: Long? = null
    private val sent = mutableListOf<Long>()
    private val refused = mutableListOf<String>()
    private var problem: Problem? = null
    private var sendProblem: Problem? = null
    private var answerLost = false
    private var time = 0L
    private var syncing = true
    private var turnedOffWhileLooking = false

    /** The app as it starts, with what an earlier start left on the phone. */
    private fun start(): PlaceSync {
        val dispatcher = UnconfinedTestDispatcher()
        val shelf = folder.root
        return PlaceSync(
            SavedJson(shelf.resolve("places.json"), Shelf.placesSerializer),
            SavedJson(shelf.resolve("elsewhere.json"), Shelf.elsewhereSerializer),
            CoroutineScope(dispatcher),
            dispatcher,
            look = { asins ->
                fail()
                if (turnedOffWhileLooking) syncing = false
                asins.mapNotNull { asin -> there?.let { HeardPlace(asin, it.toULong(), 5) } }
            },
            send = { _, positionMs ->
                fail()
                sendProblem?.let { throw AudibleException(it, "") }
                sent += positionMs
                there = positionMs
                if (answerLost) throw AudibleException(Problem.Offline, "")
            },
            refused = { refused += it },
            clock = { time },
            syncing = { syncing },
        )
    }

    private fun fail() {
        problem?.let { throw AudibleException(it, "") }
    }

    private fun PlaceSync.listenTo(positionMs: Long) = heard(BOOK, positionMs, now = true)

    @Test
    fun `a place goes to Audible`() {
        start().listenTo(5 * MINUTE)
        assertEquals(listOf(5 * MINUTE), sent)
    }

    @Test
    fun `without sync a place stays here, and goes out once sync is on`() {
        syncing = false
        val places = start()
        places.listenTo(5 * MINUTE)
        places.flush(BOOK)
        places.listenTo(9 * MINUTE)
        assertTrue(sent.isEmpty())
        assertNull(there)
        // Still so after the app was closed.
        val later = start()
        later.wake()
        assertTrue(sent.isEmpty())
        syncing = true
        later.wake()
        assertEquals(listOf(9 * MINUTE), sent)
    }

    @Test
    fun `without sync another device's place is neither followed nor asked about`() {
        val places = start()
        places.listenTo(5 * MINUTE)
        there = 50 * MINUTE
        places.check(listOf(BOOK))
        assertEquals(50 * MINUTE, places.elsewhere.value[BOOK]?.positionMs)
        syncing = false
        places.forgetElsewhere()
        places.check(listOf(BOOK))
        assertTrue(places.elsewhere.value.isEmpty())
        assertNull(places.follow(BOOK))
        assertTrue(start().elsewhere.value.isEmpty())
    }

    @Test
    fun `turned off while Audible is answering, nothing is sent or offered`() {
        turnedOffWhileLooking = true
        start().listenTo(5 * MINUTE)
        assertTrue(sent.isEmpty())
        syncing = true
        there = 50 * MINUTE
        val places = start()
        places.check(listOf(BOOK))
        assertTrue(sent.isEmpty())
        assertTrue(places.elsewhere.value.isEmpty())
    }

    @Test
    fun `turned on again, a place moved on both sides is asked about and not replaced`() {
        val places = start()
        places.listenTo(5 * MINUTE)
        syncing = false
        places.listenTo(20 * MINUTE)
        there = 50 * MINUTE
        syncing = true
        places.wake()
        assertEquals(listOf(5 * MINUTE), sent)
        assertEquals(true, places.elsewhere.value[BOOK]?.bothMoved)
    }

    @Test
    fun `while listening a place goes out every two minutes`() {
        val places = start()
        for (second in 0L..240L step 15) {
            time = second * 1_000
            places.heard(BOOK, time, now = false)
        }
        assertEquals(listOf(0L, 120_000L, 240_000L), sent)
    }

    @Test
    fun `says when Audible turns a place down, and keeps it to send again`() {
        sendProblem = Problem.NotAvailable
        val places = start()
        places.listenTo(5 * MINUTE)
        assertEquals(listOf(BOOK), refused)
        sendProblem = null
        places.wake()
        assertEquals(listOf(5 * MINUTE), sent)
    }

    @Test
    fun `a place heard before it could be kept goes to Audible`() {
        start().adopt(mapOf(BOOK to 7 * MINUTE))
        assertEquals(listOf(7 * MINUTE), sent)
        start().adopt(mapOf(BOOK to 3 * MINUTE))
        assertEquals("what is kept stays", listOf(7 * MINUTE), sent)
    }

    @Test
    fun `a place heard before it could be kept doesn't give way to another device's`() {
        there = 90 * MINUTE
        start().check(listOf(BOOK))
        val places = start()
        places.adopt(mapOf(BOOK to 7 * MINUTE))
        assertNull(places.follow(BOOK))
        assertEquals(Elsewhere(90 * MINUTE, 5, bothMoved = true), places.elsewhere.value[BOOK])
        assertTrue(sent.isEmpty())
    }

    @Test
    fun `a place heard offline survives the app being killed and goes out later`() {
        problem = Problem.Offline
        start().listenTo(5 * MINUTE)
        problem = null
        start().wake()
        assertEquals(listOf(5 * MINUTE), sent)
    }

    @Test
    fun `no problem loses a place`() {
        for (any in Problem.entries) {
            sent.clear()
            there = null
            folder.root.listFiles()!!.forEach { it.delete() }
            problem = any
            val places = start()
            places.listenTo(5 * MINUTE)
            assertTrue(sent.isEmpty())
            problem = null
            places.wake()
            assertEquals("after $any", listOf(5 * MINUTE), sent)
        }
    }

    @Test
    fun `another device's place is never replaced without asking`() {
        for (other in listOf(90 * MINUTE, 2 * MINUTE)) {
            sent.clear()
            val places = start()
            places.listenTo(10 * MINUTE)
            sent.clear()
            there = other
            places.listenTo(11 * MINUTE)
            places.listenTo(12 * MINUTE)
            assertTrue(sent.isEmpty())
            assertEquals(Elsewhere(other, 5, bothMoved = true), places.elsewhere.value[BOOK])
            places.stay(BOOK, 12 * MINUTE)
        }
    }

    @Test
    fun `an unsent place and another device's both wait for the answer, even after a restart`() {
        start().listenTo(10 * MINUTE)
        problem = Problem.Offline
        start().listenTo(20 * MINUTE)
        problem = null
        there = 90 * MINUTE
        sent.clear()
        start().wake()
        val places = start()
        assertTrue(sent.isEmpty())
        assertEquals(90 * MINUTE, places.elsewhere.value[BOOK]?.positionMs)
        places.stay(BOOK, 20 * MINUTE)
        assertEquals(listOf(20 * MINUTE), sent)
    }

    @Test
    fun `staying has Audible take the place here, and doesn't ask again`() {
        val places = start()
        places.listenTo(10 * MINUTE)
        there = 90 * MINUTE
        places.check(listOf(BOOK))
        places.stay(BOOK, 10 * MINUTE)
        assertEquals(10 * MINUTE, sent.last())
        assertTrue(places.elsewhere.value.isEmpty())
        there = 90 * MINUTE
        places.check(listOf(BOOK))
        assertTrue("Audible may still answer with the old place", places.elsewhere.value.isEmpty())
    }

    @Test
    fun `follows the other device unless the book was heard here too`() {
        val places = start()
        places.listenTo(10 * MINUTE)
        there = 90 * MINUTE
        places.check(listOf(BOOK))
        assertEquals(90 * MINUTE, places.follow(BOOK)?.positionMs)
        assertTrue(places.elsewhere.value.isEmpty())

        there = 200 * MINUTE
        places.check(listOf(BOOK))
        places.heard(BOOK, 95 * MINUTE, now = false)
        assertNull(places.follow(BOOK))
        assertEquals(200 * MINUTE, places.elsewhere.value[BOOK]?.positionMs)
    }

    @Test
    fun `going there sends nothing back`() {
        val places = start()
        places.listenTo(10 * MINUTE)
        there = 90 * MINUTE
        places.check(listOf(BOOK))
        sent.clear()
        assertEquals(90 * MINUTE, places.goThere(BOOK)?.positionMs)
        places.wake()
        assertTrue(sent.isEmpty())
        places.listenTo(91 * MINUTE)
        assertEquals(listOf(91 * MINUTE), sent)
    }

    @Test
    fun `a few seconds apart isn't worth asking about`() {
        val places = start()
        places.listenTo(10 * MINUTE)
        sent.clear()
        there = 10 * MINUTE + 20_000
        places.check(listOf(BOOK))
        assertTrue(places.elsewhere.value.isEmpty())
        assertTrue(sent.isEmpty())
        places.listenTo(15 * MINUTE)
        assertEquals(listOf(15 * MINUTE), sent)
    }

    @Test
    fun `a place that arrived without an answer isn't taken for another device's`() {
        answerLost = true
        start().listenTo(10 * MINUTE)
        answerLost = false
        val places = start()
        places.listenTo(15 * MINUTE)
        assertTrue(places.elsewhere.value.isEmpty())
        assertEquals(15 * MINUTE, there)
    }

    @Test
    fun `only a book never heard here starts from the other device's place by itself`() {
        there = 40 * MINUTE
        start().check(listOf(BOOK))
        problem = Problem.Offline
        val places = start()
        assertEquals(40 * MINUTE, places.takeOver(BOOK)?.positionMs)
        problem = null
        there = 90 * MINUTE
        places.check(listOf(BOOK))
        assertNull(places.takeOver(BOOK))
        assertEquals(90 * MINUTE, places.elsewhere.value[BOOK]?.positionMs)
        assertTrue(sent.isEmpty())
    }

    @Test
    fun `flush immediately sends a throttled unsent place`() {
        val places = start()
        time = 0
        places.heard(BOOK, 1 * MINUTE, now = false)
        assertEquals(listOf(1 * MINUTE), sent)
        time = 5_000
        places.heard(BOOK, 2 * MINUTE, now = false)
        assertEquals("throttled within 30s", listOf(1 * MINUTE), sent)
        places.flush(BOOK)
        assertEquals(listOf(1 * MINUTE, 2 * MINUTE), sent)
    }

    @Test
    fun `resetting an unfinished book pushes zero without prompting about the stale remote end`() {
        there = 599 * MINUTE
        val places = start()
        places.check(listOf(BOOK))
        assertEquals(599 * MINUTE, places.elsewhere.value[BOOK]?.positionMs)
        places.reset(BOOK)
        assertTrue(places.elsewhere.value.isEmpty())
        assertEquals(listOf(0L), sent)
        assertEquals(0L, there)
    }

    @Test
    fun `a book reset without sync doesn't replace where another device got to since`() {
        val places = start()
        places.listenTo(5 * MINUTE)
        syncing = false
        places.reset(BOOK)
        there = 90 * MINUTE
        syncing = true
        places.askAgain()
        places.wake()
        assertEquals(90 * MINUTE, places.elsewhere.value[BOOK]?.positionMs)
        assertEquals(listOf(5 * MINUTE), sent)
    }

    @Test
    fun `clearElsewhere drops a stale remote prompt when marked finished`() {
        there = 50 * MINUTE
        val places = start()
        places.check(listOf(BOOK))
        assertEquals(50 * MINUTE, places.elsewhere.value[BOOK]?.positionMs)
        places.clearElsewhere(BOOK)
        assertTrue(places.elsewhere.value.isEmpty())
    }
}
