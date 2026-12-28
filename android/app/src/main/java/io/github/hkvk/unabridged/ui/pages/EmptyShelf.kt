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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

/** Why the shelf is empty, which decides what to offer. */
enum class Emptiness { SignedOut, FetchingAccount, NothingInAccount }

/** What a listener with no books sees, with the ways to get some. */
@Composable
fun EmptyShelf(why: Emptiness, actions: BookActions) {
    val colors = LocalPageColors.current
    Column(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(horizontal = 20.dp, vertical = 24.dp), Arrangement.spacedBy(10.dp)) {
        val (title, text) = when (why) {
            Emptiness.SignedOut -> "Add your first audiobook" to
                "Sign in to Audible to see the books you own, or add M4B, M4A and MP3 books that are on this phone."
            Emptiness.FetchingAccount -> "Getting your Audible books" to "This can take a minute the first time."
            Emptiness.NothingInAccount -> "No books yet" to
                "Your Audible library is empty. You can add M4B, M4A and MP3 books that are on this phone."
        }
        Text(title, Type.section)
        Text(text, Type.body, Modifier.padding(bottom = 14.dp), colors.soft)
        if (why == Emptiness.FetchingAccount) return@Column
        if (why == Emptiness.SignedOut) SolidButton("Sign in to Audible", actions::signIn)
        QuietButton("Choose files", actions.chooseFiles)
        QuietButton("Choose a folder", actions.chooseFolder)
    }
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
