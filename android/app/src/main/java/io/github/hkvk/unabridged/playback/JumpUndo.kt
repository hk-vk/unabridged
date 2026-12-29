package io.github.hkvk.unabridged.playback

import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.chapterIndexAt
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

private const val SMALL_JUMP_MS = 15_000L
private const val OFFERED_MS = 6_000L

/** Offers the way back for a few seconds after a big jump. */
class JumpUndo(private val scope: CoroutineScope) {
    private val _from = MutableStateFlow<Long?>(null)

    /** Where the last big jump started, while going back is on offer. */
    val from: StateFlow<Long?> = _from.asStateFlow()

    private var expiry: Job? = null

    fun jumped(book: Book, fromMs: Long, toMs: Long) {
        if (!isBigJump(book, fromMs, toMs)) return
        _from.value = fromMs
        expiry?.cancel()
        expiry = scope.launch {
            delay(OFFERED_MS)
            _from.value = null
        }
    }

    /** Takes the offer, which can be used once. */
    fun take(): Long? = _from.value.also { clear() }

    fun clear() {
        expiry?.cancel()
        _from.value = null
    }
}

fun isBigJump(book: Book, fromMs: Long, toMs: Long): Boolean =
    book.chapterIndexAt(fromMs) != book.chapterIndexAt(toMs) || abs(toMs - fromMs) > SMALL_JUMP_MS
