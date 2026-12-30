package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.timeLeft
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.arriving
import io.github.hkvk.unabridged.ui.kit.rememberBookColors
import io.github.hkvk.unabridged.ui.kit.rememberCover
import io.github.hkvk.unabridged.ui.kit.titleFade
import io.github.hkvk.unabridged.ui.loading.WorkingArc
import io.github.hkvk.unabridged.ui.player.PlayButton
import kotlin.math.abs

const val CARD_WIDTH = 288

/** How far a cover slides inside its card as the deck moves, and so how much of each side is out of sight. */
private const val SLIDE = 10

/** A book to carry on with. [offset] is how many cards it is from the front, for the deck's depth. */
@Composable
fun BookCard(
    book: Listing,
    speed: Float,
    playing: Boolean,
    offset: () -> Float,
    actions: BookActions,
    modifier: Modifier = Modifier,
) {
    val cover = rememberBookColors(book)
    val onDark = LocalPageColors.current.dark
    val colors = remember(cover, onDark) { cover.card(onDark) }
    val onPhone = book.book != null
    val shape = RoundedCornerShape(32.dp)
    Box(
        modifier
            .height(356.dp)
            .graphicsLayer {
                val away = offset().coerceIn(-1f, 1f)
                scaleX = 1 - abs(away) * 0.05f
                scaleY = scaleX
                transformOrigin = TransformOrigin(if (away > 0) 0f else 1f, 0.5f)
            }
            .shadow(14.dp, shape, ambientColor = Color(0x8C140C20), spotColor = Color(0x8C140C20))
            .clip(shape)
            .background(Brush.verticalGradient(0.4f to colors.field, 1f to colors.deep))
            .border(1.dp, Color.White.copy(alpha = 0.12f), shape)
            .combinedClickable(
                onClickLabel = "Open ${book.title}",
                onLongClickLabel = "More",
                onLongClick = { actions.showMore(book) },
                onClick = { actions.open(book) },
            ),
    ) {
        val picture = rememberCover(book.id, LARGE_COVER)
        val arriving = Modifier.arriving(picture)
        picture?.let { cover ->
            Image(
                cover,
                null,
                arriving
                    .align(Alignment.TopCenter)
                    .wrapContentSize(Alignment.TopCenter, unbounded = true)
                    .requiredSize((CARD_WIDTH + 2 * SLIDE).dp)
                    .graphicsLayer { translationX = -offset().coerceIn(-1f, 1f) * SLIDE * density },
                contentScale = ContentScale.Crop,
            )
        }
        var textTop by remember { mutableFloatStateOf(0f) }
        Box(Modifier.matchParentSize().titleFade(colors) { textTop })
        Column(Modifier.align(Alignment.BottomStart).padding(20.dp).onPlaced { textTop = it.positionInParent().y }) {
            Column(Modifier.padding(end = if (book.hasEpisodes) 0.dp else 72.dp)) {
                Text(book.title, Type.cardTitle, color = colors.text, maxLines = 3)
                Text(book.author, Type.small, Modifier.padding(top = 6.dp), colors.text.copy(alpha = 0.84f), maxLines = 2)
            }
            if (book.hasEpisodes) {
                Text("Podcast", Type.time, Modifier.padding(top = 14.dp), colors.text.copy(alpha = 0.84f), maxLines = 1)
            } else {
                ProgressLine(
                    { book.positionMs.toFloat() / book.lengthMs.coerceAtLeast(1) },
                    colors.button, colors.track, Modifier.padding(top = 15.dp, bottom = 9.dp),
                )
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                    Text(timeLeft(book.positionMs, book.lengthMs, speed), Type.time, color = colors.text, maxLines = 1)
                    if (!onPhone) listingDownloadNote(book)?.let { Text(it, Type.time, color = colors.text.copy(alpha = 0.84f), maxLines = 1) }
                }
            }
        }
        if (!book.hasEpisodes) {
            val corner = Modifier.align(Alignment.BottomEnd).padding(end = 20.dp, bottom = 72.dp)
            if (actions.opening == book.id) {
                Box(corner.size(60.dp).background(colors.button, CircleShape).semantics { contentDescription = "Getting ${book.title} ready" }, Alignment.Center) {
                    WorkingArc(colors.onButton, size = 27.dp)
                }
            } else {
                val label = (if (playing) "Pause " else "Play ") + book.title
                PlayButton(playing, colors.button, colors.onButton, { actions.playOrPause(book) }, buttonSize = 60, iconSize = 27, corner, label)
            }
            if (!onPhone && (book.audible?.downloadable == true || book.absBook != null)) {
                DownloadButton(book, actions, Modifier.align(Alignment.TopEnd).padding(12.dp))
            }
        }
    }
}
