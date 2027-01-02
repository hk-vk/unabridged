package io.github.hkvk.unabridged.ui.settings

import io.github.hkvk.unabridged.audible.bridge.BookOn
import io.github.hkvk.unabridged.audible.bridge.HeardBook
import io.github.hkvk.unabridged.audible.bridge.LogChoices
import io.github.hkvk.unabridged.audible.bridge.LogState
import io.github.hkvk.unabridged.audible.bridge.LoggedBook
import io.github.hkvk.unabridged.audible.bridge.Standing
import io.github.hkvk.unabridged.audible.bridge.Tracker
import io.github.hkvk.unabridged.audible.bridge.TrackerBook
import io.github.hkvk.unabridged.audible.bridge.TrackerState
import org.junit.Assert.assertEquals
import org.junit.Test

class ReadingLogPagesTest {
    private fun on(tracker: Tracker, standing: Standing, title: String? = null) = BookOn(tracker, standing, title)

    private fun dune(vararg on: BookOn, logged: Boolean = true) =
        LoggedBook("dune", HeardBook("dune", "Dune", "Frank Herbert", null, null, 1u), logged, on.toList())

    private fun state(books: List<LoggedBook>, vararg trackers: TrackerState) =
        LogState(trackers.toList(), LogChoices(status = true, progress = true), books)

    @Test
    fun `the settings say first what needs the listener`() {
        val none = TrackerState(Tracker.HARDCOVER, null, false)
        val fine = TrackerState(Tracker.NEO_DB, "ada", false)
        val unsure = listOf(dune(on(Tracker.NEO_DB, Standing.UNSURE), on(Tracker.HARDCOVER, Standing.UNSURE)))
        assertEquals("Keep your book tracker up to date as you listen", logNote(state(emptyList(), none)))
        assertEquals("NeoDB", logNote(state(emptyList(), none, fine)))
        assertEquals("1 book needs a look", logNote(state(unsure, fine, none.copy(user = "ada"))))
        assertEquals("Hardcover needs you to sign in again", logNote(state(unsure, none.copy(user = "ada", needsSignIn = true), fine)))
        val off = listOf(dune(on(Tracker.NEO_DB, Standing.UNSURE), logged = false))
        assertEquals("one that is switched off can wait", "NeoDB", logNote(state(off, fine)))
    }

    @Test
    fun `a book on a tracker is told apart by its author and length`() {
        assertEquals("Frank Herbert · 21 hr 2 min", bookNote(TrackerBook("1", null, "Dune", "Frank Herbert", 75_720u, 600u)))
        assertEquals("Frank Herbert · 600 pages", bookNote(TrackerBook("1", null, "Dune", "Frank Herbert", null, 600u)))
        assertEquals("", bookNote(TrackerBook("1", null, "Dune", "", null, null)))
    }

    @Test
    fun `a book that is switched off is kept from every tracker`() {
        val fine = TrackerState(Tracker.NEO_DB, "ada", false)
        val books = listOf(dune(on(Tracker.NEO_DB, Standing.FOUND, "Dune")), LoggedBook("emma", null, false, emptyList()))
        assertEquals("1 logged · 1 switched off", booksNote(state(books, fine)))
        assertEquals(true, isLogged(state(books, fine), "dune"))
        assertEquals(false, isLogged(state(books, fine), "emma"))
        assertEquals("there is no tracker to tell", null, isLogged(state(books, fine.copy(user = null)), "dune"))
    }

    @Test
    fun `a book says where it was found`() {
        val right = on(Tracker.HARDCOVER, Standing.FOUND, "Dune")
        val wrong = on(Tracker.HARDCOVER, Standing.FOUND, "Dune Messiah")
        val absent = on(Tracker.NEO_DB, Standing.ABSENT)
        assertEquals("Found on Hardcover", bookLogNote(dune(right)))
        assertEquals("Found on Hardcover as “Dune Messiah”", bookLogNote(dune(wrong)))
        assertEquals("Not found for certain on NeoDB", bookLogNote(dune(right, on(Tracker.NEO_DB, Standing.UNSURE))))
        assertEquals("Found on Hardcover", bookLogNote(dune(right, absent)))
        assertEquals("Not on NeoDB", bookLogNote(dune(absent)))
        assertEquals("Not logged", bookLogNote(dune(right, logged = false)))
        assertEquals("Matched to “Dune Messiah”", matchNote(wrong))
        assertEquals("You said it isn’t there", matchNote(absent))
    }
}
