package io.github.hkvk.unabridged.account

/** A minute of listening, as the player tells of a place every five seconds. */
private const val PLACES_IN_A_MINUTE = 12

/**
 * Notices when a finished book is listened to again, and not just opened. As
 * long as Audible has it as finished, no other device shows where the listener is.
 */
class HeardAgain(private val isFinished: (asin: String) -> Boolean, private val onAgain: (asin: String) -> Unit) {
    private var asin: String? = null
    private var places = 0

    /** Told of each place the voice gets to by itself. */
    fun heard(asin: String) {
        if (asin != this.asin) places = 0
        this.asin = asin
        if (++places < PLACES_IN_A_MINUTE) return
        places = 0
        if (isFinished(asin)) onAgain(asin)
    }
}
