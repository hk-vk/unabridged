package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

/** Why the shelf is empty, which decides what stands in for the books. */
sealed interface Emptiness {
    /** Still being read or fetched. */
    data object Loading : Emptiness

    /** Nobody is signed in, so the welcome covers the pages. */
    data object Welcoming : Emptiness

    data class NotFetched(val problem: Problem, val trying: Boolean = false) : Emptiness
    data object NothingInAccount : Emptiness
}

/** [shelf] is made from [accountBooks] a moment after they arrive, so books that are only in one of them are still loading. */
fun whyEmpty(
    shelf: Shelf?,
    account: Account,
    accountBooks: List<AudibleBook>?,
    problem: Problem?,
    refreshing: Boolean = false,
): Emptiness = when {
    shelf == null || account == Account.Loading -> Emptiness.Loading
    account == Account.SignedOut -> Emptiness.Welcoming
    accountBooks == null -> if (problem == null) Emptiness.Loading else Emptiness.NotFetched(problem, refreshing)
    accountBooks.isEmpty() -> Emptiness.NothingInAccount
    else -> Emptiness.Loading
}

/** What a listener whose books aren't there sees, with the way to get some. */
@Composable
fun EmptyShelf(why: Emptiness, actions: BookActions) = when (why) {
    Emptiness.Loading, Emptiness.Welcoming -> Unit
    is Emptiness.NotFetched -> if (why.problem == Problem.SignedOut) {
        Explained("Audible signed you out", "Sign in again to get your books back.") {
            SolidButton("Sign in again", actions::signInAgain)
        }
    } else {
        Explained("Your books aren’t here yet", why.problem.inWords()) {
            SolidButton(if (why.trying) "Trying again" else "Try again", actions::fetchAgain)
        }
    }
    Emptiness.NothingInAccount -> Explained(
        "No books yet",
        "Your Audible library is empty. You can add M4B, M4A and MP3 books that are on this phone.",
    ) { SolidButton("Add books", actions::addBooks) }
}

/** The library has books, but none that [filter] keeps. */
@Composable
fun NothingKept(filter: Filter, actions: BookActions) {
    val (title, text) = when (filter) {
        Filter.All -> return
        Filter.InProgress -> "Nothing in progress" to "Books you start listening to show here."
        Filter.Finished -> "No finished books" to "Books you finish show here."
        Filter.NotStarted -> "Nothing left to start" to "You’ve started every book."
        Filter.OnThisPhone -> "Nothing on this phone yet" to "Download a book from your library to listen without a connection."
        Filter.Podcasts -> "No podcasts" to "Podcasts in your Audible library show here."
        Filter.YourFiles -> "No files of your own yet" to "You can add M4B, M4A and MP3 books that are on this phone."
    }
    Explained(title, text) {
        if (filter == Filter.YourFiles) SolidButton("Add books", actions::addBooks) else SolidButton("Show all books", actions::showAllBooks)
    }
}

@Composable
fun Explained(title: String, text: String, action: @Composable () -> Unit) =
    Column(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(horizontal = 20.dp, vertical = 24.dp), Arrangement.spacedBy(10.dp)) {
        Text(title, Type.section, Modifier.semantics { heading() })
        Text(text, Type.body, Modifier.padding(bottom = 14.dp).semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.soft)
        action()
    }

/** The main thing to do on a page. */
@Composable
fun SolidButton(label: String, onClick: () -> Unit) =
    WideButton(label, LocalPageColors.current.solid, LocalPageColors.current.onSolid, onClick)

@Composable
fun QuietButton(label: String, onClick: () -> Unit) =
    WideButton(label, LocalPageColors.current.fill, LocalPageColors.current.ink, onClick)

@Composable
private fun WideButton(label: String, color: Color, onColor: Color, onClick: () -> Unit) = Box(
    Modifier.fillMaxWidth().pressable(onClick = onClick).background(color, CircleShape).heightIn(min = 52.dp)
        .padding(horizontal = 20.dp, vertical = 8.dp),
    Alignment.Center,
) { Text(label, Type.button.copy(textAlign = TextAlign.Center), color = onColor) }
