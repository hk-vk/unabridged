package io.github.hkvk.unabridged.ui.explore

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Pick
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.arriving
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.kit.rememberBookColors
import io.github.hkvk.unabridged.ui.kit.rememberCover
import io.github.hkvk.unabridged.ui.kit.titleFade

/** A book picked for the listener, in its cover's colours. */
@Composable
fun PickCard(pick: Pick, onOpen: (BookDetails) -> Unit) {
    val book = pick.book
    val cover = rememberBookColors(book.bookId)
    val onDark = LocalPageColors.current.dark
    val colors = remember(cover, onDark) { cover.card(onDark) }
    val picture = rememberCover(book.bookId, LARGE_COVER)
    val arriving = Modifier.arriving(picture)
    val shape = RoundedCornerShape(32.dp)
    BoxWithConstraints(
        Modifier.fillMaxWidth().pressable(pressedScale = 0.98f) { onOpen(book) }.height(300.dp)
            .shadow(14.dp, shape, ambientColor = Color(0x8C140C20), spotColor = Color(0x8C140C20)).clip(shape)
            .background(Brush.verticalGradient(0.4f to colors.field, 1f to colors.deep))
            .border(1.dp, Color.White.copy(alpha = 0.12f), shape),
    ) {
        if (picture != null) {
            Image(
                picture, null,
                arriving.align(Alignment.TopCenter).offset(y = (-50).dp).requiredSize(maxWidth),
                contentScale = ContentScale.Crop,
            )
        }
        var textTop by remember { mutableFloatStateOf(0f) }
        Box(Modifier.matchParentSize().titleFade(colors) { textTop })
        Column(Modifier.align(Alignment.BottomStart).padding(20.dp).onPlaced { textTop = it.positionInParent().y }) {
            val quiet = colors.text.copy(alpha = 0.84f)
            Text(pick.reason, Type.small, color = quiet, maxLines = 2)
            Text(book.title, Type.cardTitle, Modifier.padding(vertical = 4.dp), colors.text, maxLines = 2)
            Text(book.authors.joinToString(", "), Type.small, color = quiet, maxLines = 1)
        }
    }
}
