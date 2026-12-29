package io.github.hkvk.unabridged.ui.welcome

import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.SignIn
import io.github.hkvk.unabridged.audible.Store
import org.junit.Assert.assertEquals
import org.junit.Test

class SignInProgressTest {
    private val india = Store("in", "India")
    private val signedIn = Account.SignedIn(null, india)

    @Test
    fun `signing in never steps back to the start on its way out`() {
        assertEquals(SignInProgress.Connecting(india), signInProgress(Account.SignedOut, SignIn.Connecting(india)))
        assertEquals(SignInProgress.GettingBooks, signInProgress(signedIn, SignIn.Connecting(india)))
        assertEquals(SignInProgress.GettingBooks, signInProgress(signedIn, SignIn.Idle))
    }

    @Test
    fun `a sign-in left in the browser is picked up with what went wrong`() {
        assertEquals(
            SignInProgress.InBrowser(india, Problem.WrongPage),
            signInProgress(Account.SignedOut, SignIn.Waiting(india, Problem.WrongPage)),
        )
        assertEquals(WayOn.OpenAgain, wayOn(null))
        assertEquals(WayOn.OpenAgain, wayOn(Problem.NoBrowser))
        assertEquals(WayOn.TryAgain, wayOn(Problem.Offline))
        assertEquals(WayOn.TryAgain, wayOn(Problem.Busy))
        assertEquals(WayOn.ChooseStore, wayOn(Problem.WrongStore))
        assertEquals(WayOn.StartOver, wayOn(Problem.Other))
    }
}
