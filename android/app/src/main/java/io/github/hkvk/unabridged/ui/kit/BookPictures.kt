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
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.LocalPageColors

const val SMALL_COVER = 400
const val LARGE_COVER = 1080

@Composable
fun rememberBookColors(book: Book): BookColors = remember(book.coverColor) { BookColors.from(Color(book.coverColor)) }

/** The cover, or null for the moment it takes to load. */
@Composable
fun rememberCover(book: Book, px: Int): ImageBitmap? {
    val covers = LocalContext.current.app.covers
    // Starts from null on each new book, so one book never shows another's cover.
    val loaded by produceState(covers.cachedCover(book.id, px)?.let { book.id to it }, book) {
        value = covers.load(book.id, px)?.let { book.id to it }
    }
    return loaded?.takeIf { it.first == book.id }?.second
}

@Composable
fun rememberCoverColors(book: Book): ImageBitmap? {
    val covers = LocalContext.current.app.covers
    val blurred by produceState<ImageBitmap?>(null, book) { value = covers.ambient(book.id) }
    return blurred
}

@Composable
fun BookCover(book: Book, corner: Dp, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(corner)
    val cover = rememberCover(book, SMALL_COVER)
    Box(modifier.clip(shape).border(1.dp, LocalPageColors.current.hairline, shape)) {
        if (cover != null) Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
    }
}
