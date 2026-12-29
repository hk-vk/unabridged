package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.ui.kit.Slide
import kotlinx.coroutines.CoroutineScope

/** Slides a book's own page in over the pages. */
@Stable
class BookPageMotion(scope: CoroutineScope) {
    private val slide = Slide(0f, scope, response = 0.4f)

    /** The book the page is about, kept while it slides away. */
    var bookId by mutableStateOf<String?>(null)
        private set

    /** What the store already said of it, for a book opened from there. */
    var fromStore by mutableStateOf<BookDetails?>(null)
        private set

    /** 0 when away, 1 when it fills the screen. */
    val shown: Float get() = slide.value.coerceIn(0f, 1f)
    val isOpen: Boolean get() = slide.target == 1f

    fun open(bookId: String) = open(bookId, null)

    fun open(book: BookDetails) = open(book.bookId, book)

    private fun open(bookId: String, fromStore: BookDetails?) {
        this.bookId = bookId
        this.fromStore = fromStore
        slide.go(1f)
    }

    fun close() = slide.go(0f)

    fun leanBack(progress: Float) = slide.follow(1 - 0.15f * progress)

    fun stay() = slide.go(1f)
}
