package io.github.hkvk.unabridged.ui.explore

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Pick
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.arriving
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.kit.rememberBookColors
import io.github.hkvk.unabridged.ui.kit.rememberCover

/** A book picked for the listener, in its cover's colours. */
@Composable
fun PickCard(pick: Pick, onOpen: (BookDetails) -> Unit) {
    val book = pick.book
    val colors = rememberBookColors(book.bookId)
    val picture = rememberCover(book.bookId, LARGE_COVER)
    val arriving = Modifier.arriving(picture)
    BoxWithConstraints(
        Modifier.fillMaxWidth().pressable(pressedScale = 0.98f) { onOpen(book) }.height(300.dp).clip(RoundedCornerShape(32.dp))
            .background(Brush.verticalGradient(0.4f to colors.field, 1f to colors.deep)),
    ) {
        if (picture != null) {
            Image(
                picture, null,
                arriving.align(Alignment.TopCenter).offset(y = (-50).dp).requiredSize(maxWidth)
                    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                    .drawWithContent {
                        drawContent()
                        val end = (350.dp.toPx() / size.height).coerceAtMost(1f)
                        drawRect(Brush.verticalGradient(0.45f * end to Color.Black, 0.92f * end to Color.Transparent), blendMode = BlendMode.DstIn)
                    },
                contentScale = ContentScale.Crop,
            )
        }
        Column(Modifier.align(Alignment.BottomStart).padding(20.dp)) {
            val quiet = colors.onField.copy(alpha = 0.84f)
            Text(pick.reason, Type.small, color = quiet, maxLines = 2)
            Text(book.title, Type.cardTitle, Modifier.padding(vertical = 4.dp), colors.onField, maxLines = 2)
            Text(book.authors.joinToString(", "), Type.small, color = quiet, maxLines = 1)
        }
    }
}
