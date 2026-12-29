package io.github.hkvk.unabridged.ui.pages

import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.Store
import io.github.hkvk.unabridged.book.Shelf
import org.junit.Assert.assertEquals
import org.junit.Test

class WhyEmptyTest {
    private val signedIn = Account.SignedIn(null, Store("in", "India"))
    private val nothing = Shelf(emptyList())
    private val book = AudibleBook("A", "Title", null, emptyList(), emptyList(), emptyList(), 0, null, 0f, false, 0, true)

    @Test
    fun `nothing is said until the shelf and the account have been read`() {
        assertEquals(Emptiness.Loading, whyEmpty(null, Account.SignedOut, null, null))
        assertEquals(Emptiness.Loading, whyEmpty(nothing, Account.Loading, null, null))
        assertEquals(Emptiness.Welcoming, whyEmpty(nothing, Account.SignedOut, null, null))
    }

    @Test
    fun `books that couldn't be fetched say why`() {
        assertEquals(Emptiness.Loading, whyEmpty(nothing, signedIn, null, null))
        assertEquals(Emptiness.NotFetched(Problem.Offline), whyEmpty(nothing, signedIn, null, Problem.Offline))
    }

    @Test
    fun `an empty account differs from books that haven't reached the shelf`() {
        assertEquals(Emptiness.NothingInAccount, whyEmpty(nothing, signedIn, emptyList(), null))
        assertEquals(Emptiness.Loading, whyEmpty(nothing, signedIn, listOf(book), null))
    }
}
