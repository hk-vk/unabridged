package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.BridgeException
import io.github.hkvk.unabridged.audible.bridge.InternalException

/** What went wrong, sorted by what a screen can do about it. */
enum class Problem {
    /** Audible no longer accepts this sign-in. */
    SignedOut,
    Offline,

    /** Audible answers, but not now. */
    Busy,

    /** Audible won't give this title to this account or this app. */
    NotAvailable,

    /** The phone is full. */
    NoSpace,

    /** The address isn't the page Amazon ends a sign-in on. */
    WrongPage,

    /** The sign-in is for another country's store. */
    WrongStore,

    /** Nothing on the phone can open the sign-in page. */
    NoBrowser,
    Other,
}

/** The message is for logs. Screens choose their words by [problem]. */
class AudibleException(val problem: Problem, message: String) : Exception(message)

/** Calls the Rust library, turning its errors into [AudibleException]. */
internal inline fun <T> bridged(call: () -> T): T = try {
    call()
} catch (error: BridgeException) {
    throw AudibleException(problemOf(error), error.message.orEmpty())
} catch (error: InternalException) {
    throw AudibleException(Problem.Other, error.message.orEmpty())
}

internal fun problemOf(error: BridgeException): Problem = when (error) {
    is BridgeException.SignedOut -> Problem.SignedOut
    is BridgeException.Offline -> Problem.Offline
    is BridgeException.Busy -> Problem.Busy
    is BridgeException.NotAvailable -> Problem.NotAvailable
    is BridgeException.NoSpace -> Problem.NoSpace
    is BridgeException.WrongPage -> Problem.WrongPage
    is BridgeException.WrongStore -> Problem.WrongStore
    is BridgeException.Other -> Problem.Other
}
