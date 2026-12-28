package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Text

/** An account's book that can't be played yet, and why. */
@Composable
fun NotOnPhoneSheet(state: SheetState, book: Listing, colors: SheetColors) = SheetHost(state, "Not on this phone", colors) {
    val quiet = colors.text.copy(alpha = 0.76f)
    Row(Modifier.padding(horizontal = 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        BookCover(book.id, 14.dp, Modifier.size(96.dp))
        Column {
            Text(book.title, Type.rowTitle, color = colors.text, maxLines = 3)
            Text(book.author, Type.small, Modifier.padding(top = 4.dp), quiet, maxLines = 2)
            Text(spokenTime(book.lengthMs), Type.small, color = quiet)
        }
    }
    Text(
        "This book is in your Audible library. Unabridged for Android can't download it yet, so it can't be played here.",
        Type.body,
        Modifier.padding(start = 12.dp, end = 12.dp, top = 16.dp, bottom = 8.dp),
        colors.text,
    )
}

@Composable
fun SignOutSheet(state: SheetState, colors: SheetColors, onSignOut: () -> Unit) = SheetHost(state, "Sign out of Audible?", colors) {
    ActionRow(R.drawable.ic_account, "Sign out", "Your Audible books leave this app. Books you added yourself stay.", colors) {
        state.hide()
        onSignOut()
    }
    ActionRow(R.drawable.ic_cancel, "Stay signed in", "Keep everything as it is", colors) { state.hide() }
}
