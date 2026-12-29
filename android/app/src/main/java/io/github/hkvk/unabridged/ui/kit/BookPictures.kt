package io.github.hkvk.unabridged.ui.kit

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.LocalPageColors

const val SMALL_COVER = 320
const val LARGE_COVER = 720
private const val COVER_FADE_MS = 260

/** What a book wears while its cover is on its way: grey, so its own colour arrives rather than replaces another. */
private val unknownColors = BookColors.from(Color.Gray)

@Composable
fun rememberBookColors(book: Book): BookColors {
    val covers = LocalContext.current.app.covers
    // The saved colour may be from an older way of picking it, so it only stands in until the cover has been looked at.
    val color by produceState(covers.knownColor(book.id) ?: book.coverColor, book.id) { value = covers.color(book.id) ?: book.coverColor }
    return remember(color) { BookColors.from(Color(color)) }
}

/** What the open player and its sheets wear, on a light page or a dark one. */
@Composable
fun rememberPlayerColors(book: Book): BookColors = rememberBookColors(book).onPage()

@Composable
fun rememberPlayerColors(listing: Listing): BookColors = rememberBookColors(listing).onPage()

@Composable
private fun BookColors.onPage(): BookColors {
    val onDark = LocalPageColors.current.dark
    return remember(this, onDark) { player(onDark) }
}

@Composable
fun rememberBookColors(listing: Listing): BookColors {
    listing.book?.let { return rememberBookColors(it) }
    return rememberBookColors(listing.id)
}

@Composable
fun rememberBookColors(bookId: String): BookColors {
    val covers = LocalContext.current.app.covers
    val known by produceState(covers.knownColor(bookId), bookId) { value = covers.color(bookId) }
    val arrived by animateFloatAsState(if (known == null) 0f else 1f, tween(COVER_FADE_MS), label = "book colours")
    val own = remember(known) { known?.let { BookColors.from(Color(it)) } } ?: return unknownColors
    return if (arrived == 1f) own else mix(unknownColors, own, arrived)
}

private fun mix(from: BookColors, to: BookColors, amount: Float) = BookColors(
    lerp(from.field, to.field, amount),
    lerp(from.deep, to.deep, amount),
    lerp(from.onField, to.onField, amount),
    lerp(from.glow, to.glow, amount),
)

/** Brings a picture in when it had to be loaded. One that is there from the start shows at once. */
@Composable
fun Modifier.arriving(picture: ImageBitmap?): Modifier {
    val shown = animateFloatAsState(if (picture == null) 0f else 1f, tween(COVER_FADE_MS), label = "picture")
    return graphicsLayer { alpha = shown.value }
}

/** The cover, or null for the moment it takes to load. Keeps a loaded cover even if the LRU cache evicts on background. */
@Composable
fun rememberCover(bookId: String, px: Int): ImageBitmap? {
    val covers = LocalContext.current.app.covers
    var cover by remember(bookId, px) { mutableStateOf(covers.cachedCover(bookId, px)) }
    LaunchedEffect(bookId, px) {
        if (cover == null) cover = covers.load(bookId, px)
    }
    return cover
}

@Composable
fun rememberGlow(bookId: String): ImageBitmap? {
    val covers = LocalContext.current.app.covers
    var glow by remember(bookId) { mutableStateOf(covers.cachedGlow(bookId)) }
    LaunchedEffect(bookId) {
        if (glow == null) glow = covers.glow(bookId)
    }
    return glow
}

@Composable
fun BookCover(bookId: String, corner: Dp, modifier: Modifier = Modifier, px: Int = SMALL_COVER) {
    val shape = RoundedCornerShape(corner)
    val cover = rememberCover(bookId, px)
    val colors = LocalPageColors.current
    val arriving = Modifier.arriving(cover)
    Box(modifier.clip(shape).background(colors.fill).border(1.dp, colors.hairline, shape)) {
        if (cover != null) Image(cover, null, arriving.fillMaxSize(), contentScale = ContentScale.Crop)
    }
}
