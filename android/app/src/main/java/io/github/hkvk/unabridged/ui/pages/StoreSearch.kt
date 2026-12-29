package io.github.hkvk.unabridged.ui.pages

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.ui.kit.rememberOnline
import kotlinx.coroutines.delay

/** Shorter words match half the store. */
private const val SHORTEST = 2

/** Audible is asked once the typing rests. */
private const val REST_MS = 400L

/** What Audible's store has for the words typed. */
sealed interface StoreSearch {
    /** Nothing to ask, or nobody signed in to ask for. */
    data object Off : StoreSearch
    data object Looking : StoreSearch
    data class Found(val query: String, val books: List<BookDetails>, val looking: Boolean = false) : StoreSearch
    data class Failed(val problem: Problem) : StoreSearch
}

@Composable
fun rememberStoreSearch(app: UnabridgedApp, query: String): StoreSearch {
    val account by app.audible.account.collectAsStateWithLifecycle()
    val sourceFilter by app.settings.sourceFilter.collectAsStateWithLifecycle()
    val online = rememberOnline()
    val words = query.trim()
    val allowsAudible = sourceFilter == null || sourceFilter == BookSource.Audible
    val asks = words.length >= SHORTEST && account is Account.SignedIn && allowsAudible
    val answer by produceState<StoreSearch>(StoreSearch.Off, words, asks, online) {
        if (!asks) {
            value = StoreSearch.Off
            return@produceState
        }
        val held = value as? StoreSearch.Found
        // Keep valid results for this exact query even if connectivity flickers or user backspaced to it.
        if (held != null && held.query.equals(words, ignoreCase = true)) {
            if (held.looking) value = held.copy(looking = false)
            return@produceState
        }

        // Keep results visible while refining the same prefix; show a fresh spinner for unrelated queries.
        val refining = held != null && held.books.isNotEmpty() &&
            (words.startsWith(held.query, ignoreCase = true) || held.query.startsWith(words, ignoreCase = true))
        value = if (refining) held.copy(looking = true) else StoreSearch.Looking
        delay(REST_MS)
        value = try {
            StoreSearch.Found(words, app.audible.catalogue.search(words).distinctBy { it.asin }.also(app.storeBooks::saw))
        } catch (error: AudibleException) {
            StoreSearch.Failed(error.problem)
        }
    }
    return answer
}
