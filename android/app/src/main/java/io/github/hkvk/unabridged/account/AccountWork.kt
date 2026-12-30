package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.book.Book
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

private const val SHOWN_MS = 6_000L

/** Runs what the listener asks of their account, and keeps what went wrong until they have seen it. */
class AccountWork(private val audible: Audible, private val scope: CoroutineScope) {
    private val _problem = MutableStateFlow<Problem?>(null)
    val problem: StateFlow<Problem?> = _problem.asStateFlow()

    private val _fetchProblem = MutableStateFlow<Problem?>(null)

    /** Why the account's books couldn't be fetched. Stays until they are, so a page without books can say so. */
    val fetchProblem: StateFlow<Problem?> = _fetchProblem.asStateFlow()

    private val _buying = MutableStateFlow<String?>(null)

    /** The ASIN of the book the listener went to buy, until it is in their library. */
    val buying: StateFlow<String?> = _buying.asStateFlow()

    private val _adding = MutableStateFlow<String?>(null)

    /** The ASIN of an Included book currently being added directly to the library. */
    val adding: StateFlow<String?> = _adding.asStateFlow()

    fun buy(asin: String) {
        _buying.value = asin
    }

    /** Adds an Included/Free title directly to the Audible library, falling back to [onFallback] if ineligible. */
    fun addToLibrary(asin: String, fallback: BookDetails? = null, onFallback: () -> Unit) {
        if (_adding.value != null) return
        scope.launch {
            _adding.value = asin
            var failed: Problem? = null
            try {
                audible.library.add(asin, fallback)
                if (_buying.value == asin) _buying.value = null
            } catch (error: AudibleException) {
                if (error.problem == Problem.NotAvailable) {
                    onFallback()
                } else {
                    failed = error.problem
                }
            } finally {
                if (_adding.value == asin) _adding.value = null
            }
            if (failed != null) {
                _problem.value = failed
                delay(SHOWN_MS)
                _problem.value = null
            }
        }
    }

    init {
        // The library fetches its books on sign-in but keeps a failure to itself, so this asks again.
        scope.launch {
            audible.account.collect { account ->
                _fetchProblem.value = null
                if (account is Account.SignedIn) refresh()
            }
        }
    }

    fun signOut(then: () -> Unit = {}) = run {
        audible.signOut()
        then()
    }

    /** Looks for new books. Without a connection the known ones still show, so that is only reported when the listener [asked]. */
    fun refresh(asked: Boolean = false) = run {
        try {
            // The library is asked at most once a minute, which is too seldom for a book just bought.
            audible.library.refresh(force = asked || _buying.value != null)
            if (audible.library.books.value.orEmpty().any { it.asin == _buying.value }) _buying.value = null
            _fetchProblem.value = null
        } catch (error: AudibleException) {
            _fetchProblem.value = error.problem
            if (asked || error.problem != Problem.Offline || audible.library.books.value == null) throw error
        }
    }

    /** [then] gets the book when it is ready to play, or null when it can't be. */
    fun stream(books: AccountBooks, book: AudibleBook, atMs: Long?, then: (Book?) -> Unit) = run {
        var ready: Book? = null
        try {
            ready = books.stream(book, atMs)
        } finally {
            then(ready)
        }
    }

    /** Gets the PDF that comes with a book. */
    fun companionPdf(book: AudibleBook, then: (File) -> Unit) = run { then(audible.catalogue.companionPdf(book.asin)) }

    fun removeDownload(asin: String) = run { audible.downloads.delete(asin) }

    private fun run(work: suspend () -> Unit) {
        scope.launch {
            try {
                work()
            } catch (error: AudibleException) {
                _problem.value = error.problem
                delay(SHOWN_MS)
                _problem.value = null
            }
        }
    }
}
