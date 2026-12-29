package io.github.hkvk.unabridged.ui.welcome

import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.SignIn
import io.github.hkvk.unabridged.audible.Store

/** Which of the three steps to an Audible library the listener is on. */
sealed interface SignInProgress {
    data object NotStarted : SignInProgress

    /** They may be in the browser, or back without having finished. */
    data class InBrowser(val store: Store, val problem: Problem? = null) : SignInProgress
    data class Connecting(val store: Store) : SignInProgress
    data object GettingBooks : SignInProgress
}

/** The account goes first: the attempt is still being put away when it opens. */
fun signInProgress(account: Account, signIn: SignIn): SignInProgress = when {
    account is Account.SignedIn -> SignInProgress.GettingBooks
    signIn is SignIn.Waiting -> SignInProgress.InBrowser(signIn.store, signIn.problem)
    signIn is SignIn.Connecting -> SignInProgress.Connecting(signIn.store)
    else -> SignInProgress.NotStarted
}

/** The button that gets on from where a sign-in stands. */
enum class WayOn(val label: String) {
    TryAgain("Try again"),
    OpenAgain("Open Amazon again"),
    StartOver("Start again"),
    ChooseStore("Choose another store"),
}

fun wayOn(problem: Problem?): WayOn = when (problem) {
    Problem.Offline, Problem.Busy -> WayOn.TryAgain
    null, Problem.WrongPage, Problem.NoBrowser -> WayOn.OpenAgain
    Problem.WrongStore -> WayOn.ChooseStore
    else -> WayOn.StartOver
}

fun signInWords(problem: Problem): String = when (problem) {
    Problem.Offline -> "The connection was lost before Audible could finish. Try again when you are online."
    Problem.Busy -> "Audible is busy. Try again in a minute."
    Problem.WrongPage -> "That isn’t the page Amazon ends on. Sign in first, then come back from the page that can’t be found."
    Problem.WrongStore -> "Your account belongs to another Audible store."
    Problem.NoBrowser -> "This phone has no web browser to open Amazon’s page in. Install one, then open Amazon again."
    else -> "That sign-in didn’t work. It may have taken too long. Start again for a fresh page."
}
