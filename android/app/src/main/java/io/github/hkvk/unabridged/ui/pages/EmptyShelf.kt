package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audiobookshelf.AbsAccount
import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text

/** Why the shelf is empty, which decides what stands in for the books. */
sealed interface Emptiness {
    /** Still being read or fetched. */
    data object Loading : Emptiness

    /** Nobody is signed in, so the welcome covers the pages. */
    data object Welcoming : Emptiness

    data class NotFetched(val problem: Problem, val trying: Boolean = false) : Emptiness
    data object NothingInAccount : Emptiness
    data class NothingInSource(val source: BookSource) : Emptiness
}

/** [shelf] is made from [accountBooks] a moment after they arrive, so books that are only in one of them are still loading. */
fun whyEmpty(
    shelf: Shelf?,
    account: Account,
    accountBooks: List<AudibleBook>?,
    problem: Problem?,
    refreshing: Boolean = false,
    absAccount: AbsAccount = AbsAccount.SignedOut,
    absBooks: List<AbsBook>? = null,
    sourceFilter: BookSource? = null,
): Emptiness {
    if (shelf == null || account == Account.Loading) return Emptiness.Loading
    when (sourceFilter) {
        BookSource.Audiobookshelf -> return when {
            absAccount is AbsAccount.Connected && !absAccount.offline && absBooks == null -> Emptiness.Loading
            else -> Emptiness.NothingInSource(BookSource.Audiobookshelf)
        }
        BookSource.Local -> return Emptiness.NothingInSource(BookSource.Local)
        BookSource.Audible -> return when {
            account == Account.SignedOut -> Emptiness.NothingInSource(BookSource.Audible)
            accountBooks == null -> if (problem == null) Emptiness.Loading else Emptiness.NotFetched(problem, refreshing)
            else -> Emptiness.NothingInSource(BookSource.Audible)
        }
        null -> Unit
    }
    return when {
        account == Account.SignedOut && absAccount is AbsAccount.Connected -> when {
            !absAccount.offline && absBooks == null -> Emptiness.Loading
            else -> Emptiness.NothingInAccount
        }
        account == Account.SignedOut -> Emptiness.Welcoming
        accountBooks == null -> if (problem == null) Emptiness.Loading else Emptiness.NotFetched(problem, refreshing)
        accountBooks.isEmpty() -> Emptiness.NothingInAccount
        else -> Emptiness.Loading
    }
}

/** What a listener whose books aren't there sees, with the way to get some. */
@Composable
fun EmptyShelf(why: Emptiness, actions: BookActions) = when (why) {
    Emptiness.Loading, Emptiness.Welcoming -> Unit
    is Emptiness.NotFetched -> if (why.problem == Problem.SignedOut) {
        Explained("Audible signed you out", "Sign in again to get your books back.") {
            SolidButton("Sign in again", onClick = actions::signInAgain)
        }
    } else {
        Explained("Your books aren’t here yet", why.problem.inWords()) {
            SolidButton(if (why.trying) "Trying again" else "Try again", onClick = actions::fetchAgain)
        }
    }
    Emptiness.NothingInAccount -> Explained(
        "No books yet",
        "Your library is empty. You can add M4B, M4A and MP3 books that are on this phone.",
    ) { SolidButton("Add books", onClick = actions::addBooks) }
    is Emptiness.NothingInSource -> when (why.source) {
        BookSource.Audiobookshelf -> Explained(
            "No Audiobookshelf books yet",
            "Books from your connected Audiobookshelf server show here.",
        ) { SolidButton("Show all books", onClick = actions::openSourceSwitcher) }
        BookSource.Local -> Explained(
            "No files of your own yet",
            "You can add M4B, M4A and MP3 books that are on this phone.",
        ) { SolidButton("Add books", onClick = actions::addBooks) }
        BookSource.Audible -> Explained(
            "No Audible books yet",
            "Books in your Audible library show here.",
        ) { SolidButton("Show all books", onClick = actions::openSourceSwitcher) }
    }
}

/** The library has books, but the listener hid every one. */
@Composable
fun AllHidden(actions: BookActions) =
    Explained("All your books are hidden", "Open them to show one again.") { SolidButton("See hidden books", onClick = actions::showHidden) }

/** The library has books, but none that [filters] keep. Without filters, all are hidden. */
@Composable
fun NothingKept(filters: List<Filter>, actions: BookActions) {
    if (filters.isEmpty()) return AllHidden(actions)
    val single = filters.singleOrNull()
    val (title, text) = when (single) {
        null -> "No matching books" to "None of your books match ${filters.joinToString(" · ") { it.label }}."
        Filter.All -> return
        Filter.InProgress -> "Nothing in progress" to "Books you start listening to show here."
        Filter.Unfinished -> "No unfinished books" to "You’ve finished every book."
        Filter.Finished -> "No finished books" to "Books you finish show here."
        Filter.NotStarted -> "Nothing left to start" to "You’ve started every book."
        Filter.Downloaded -> "No downloaded books yet" to "Download a book from your library to listen without a connection."
        Filter.NotDownloaded -> "Everything is downloaded" to "All books from your account are already on this phone."
        Filter.OnThisPhone -> "Nothing on this phone yet" to "Download a book from your library to listen without a connection."
        Filter.Podcasts -> "No podcasts" to "Podcasts in your library show here."
        Filter.YourFiles -> "No files of your own yet" to "You can add M4B, M4A and MP3 books that are on this phone."
        Filter.Hidden -> "No hidden books" to "Books you hide from your library show here."
    }
    Explained(title, text) {
        if (single == Filter.YourFiles) SolidButton("Add books", onClick = actions::addBooks) else SolidButton("Show all books", onClick = actions::showAllBooks)
    }
}

@Composable
fun Explained(title: String, text: String, action: @Composable () -> Unit) =
    Column(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(horizontal = 20.dp, vertical = 24.dp), Arrangement.spacedBy(10.dp)) {
        Text(title, Type.section, Modifier.semantics { heading() })
        Text(text, Type.body, Modifier.padding(bottom = 14.dp).semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.soft)
        action()
    }
