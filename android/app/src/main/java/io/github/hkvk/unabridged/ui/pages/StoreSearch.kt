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
    data class Found(val books: List<BookDetails>) : StoreSearch
    data class Failed(val problem: Problem) : StoreSearch
}

@Composable
fun rememberStoreSearch(app: UnabridgedApp, query: String): StoreSearch {
    val account by app.audible.account.collectAsStateWithLifecycle()
    val online = rememberOnline()
    val words = query.trim()
    val asks = words.length >= SHORTEST && account is Account.SignedIn
    val answer by produceState<StoreSearch>(StoreSearch.Off, words, asks, online) {
        if (!asks) {
            value = StoreSearch.Off
            return@produceState
        }
        // The last answer stays until the next one is here, so the list doesn't blink with every letter.
        if ((value as? StoreSearch.Found)?.books.isNullOrEmpty()) value = StoreSearch.Looking
        delay(REST_MS)
        value = try {
            StoreSearch.Found(app.audible.catalogue.search(words).distinctBy { it.asin }.also(app.storeBooks::saw))
        } catch (error: AudibleException) {
            StoreSearch.Failed(error.problem)
        }
    }
    return answer
}
