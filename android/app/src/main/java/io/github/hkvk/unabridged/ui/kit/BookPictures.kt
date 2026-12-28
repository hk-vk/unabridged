package io.github.hkvk.unabridged.ui.kit

import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.LocalPageColors

const val SMALL_COVER = 400
const val LARGE_COVER = 1080

/** What a book wears while its cover is on its way. */
private val unknownColors = BookColors.from(Color(0xFF232A44))

@Composable
fun rememberBookColors(book: Book): BookColors = remember(book.coverColor) { BookColors.from(Color(book.coverColor)) }

@Composable
fun rememberBookColors(listing: Listing): BookColors {
    listing.book?.let { return rememberBookColors(it) }
    val covers = LocalContext.current.app.covers
    val colors by produceState(unknownColors, listing.id) {
        covers.color(listing.id)?.let { value = BookColors.from(Color(it)) }
    }
    return colors
}

/** The cover, or null for the moment it takes to load. */
@Composable
fun rememberCover(bookId: String, px: Int): ImageBitmap? {
    val covers = LocalContext.current.app.covers
    // Starts from null on each new book, so one book never shows another's cover.
    val loaded by produceState(covers.cachedCover(bookId, px)?.let { bookId to it }, bookId) {
        value = covers.load(bookId, px)?.let { bookId to it }
    }
    return loaded?.takeIf { it.first == bookId }?.second
}

@Composable
fun rememberCoverColors(bookId: String): ImageBitmap? {
    val covers = LocalContext.current.app.covers
    val blurred by produceState<ImageBitmap?>(null, bookId) { value = covers.ambient(bookId) }
    return blurred
}

@Composable
fun BookCover(bookId: String, corner: Dp, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(corner)
    val cover = rememberCover(bookId, SMALL_COVER)
    Box(modifier.clip(shape).border(1.dp, LocalPageColors.current.hairline, shape)) {
        if (cover != null) Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
    }
}
