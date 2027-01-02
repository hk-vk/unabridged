package io.github.hkvk.unabridged.ui.settings

import io.github.hkvk.unabridged.audible.bridge.LogChoices
import io.github.hkvk.unabridged.audible.bridge.LogState
import io.github.hkvk.unabridged.audible.bridge.LoggedBook
import io.github.hkvk.unabridged.audible.bridge.MatchedBook
import io.github.hkvk.unabridged.audible.bridge.Tracker
import io.github.hkvk.unabridged.audible.bridge.TrackerBook
import io.github.hkvk.unabridged.audible.bridge.TrackerState
import io.github.hkvk.unabridged.audible.bridge.UnmatchedBook
import org.junit.Assert.assertEquals
import org.junit.Test

class ReadingLogPagesTest {
    private val dune = UnmatchedBook("dune", "Dune", "Frank Herbert", 1u)

    private fun note(vararg trackers: TrackerState) = logNote(LogState(trackers.toList(), LogChoices(status = true, progress = true), emptyList()))

    @Test
    fun `the settings say first what needs the listener`() {
        val none = TrackerState(Tracker.HARDCOVER, null, false, emptyList(), emptyList())
        val fine = TrackerState(Tracker.NEO_DB, "ada", false, emptyList(), emptyList())
        assertEquals("Keep your book tracker up to date as you listen", note(none))
        assertEquals("NeoDB", note(none, fine))
        assertEquals("1 book needs a look", note(fine.copy(unmatched = listOf(dune)), none.copy(user = "ada", unmatched = listOf(dune))))
        assertEquals("Hardcover needs you to sign in again", note(none.copy(user = "ada", needsSignIn = true), fine.copy(unmatched = listOf(dune))))
    }

    @Test
    fun `a book on a tracker is told apart by its author and length`() {
        assertEquals("Frank Herbert · 21 hr 2 min", bookNote(TrackerBook("1", null, "Dune", "Frank Herbert", 75_720u, 600u)))
        assertEquals("Frank Herbert · 600 pages", bookNote(TrackerBook("1", null, "Dune", "Frank Herbert", null, 600u)))
        assertEquals("", bookNote(TrackerBook("1", null, "Dune", "", null, null)))
    }

    @Test
    fun `a book that is switched off is kept from every tracker`() {
        val match = MatchedBook("dune", "Dune", "Frank Herbert", 1u, "Dune")
        val fine = TrackerState(Tracker.NEO_DB, "ada", false, emptyList(), listOf(match))
        val books = listOf(LoggedBook("dune", "Dune", true), LoggedBook("emma", null, false))
        val state = LogState(listOf(fine), LogChoices(status = true, progress = true), books)
        assertEquals("1 logged · 1 switched off", booksNote(state))
        assertEquals(true, isLogged(state, "dune"))
        assertEquals(false, isLogged(state, "emma"))
        assertEquals(null, isLogged(state.copy(trackers = listOf(fine.copy(user = null))), "dune"))
        assertEquals("Logged on Hardcover, NeoDB", bookLogNote(true, listOf(Tracker.HARDCOVER, Tracker.NEO_DB), emptyList()))
        assertEquals("Not found for certain on NeoDB", bookLogNote(true, listOf(Tracker.HARDCOVER), listOf(Tracker.NEO_DB)))
        assertEquals("Not logged", bookLogNote(false, listOf(Tracker.HARDCOVER), emptyList()))
    }

    @Test
    fun `a logged book says what the tracker takes it for`() {
        val book = MatchedBook("dune", "Dune", "Frank Herbert", 1u, "Dune Messiah")
        assertEquals("Matched to “Dune Messiah”", matchNote(book))
        assertEquals("Matched", matchNote(book.copy(theirTitle = null)))
    }
}
