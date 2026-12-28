package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.timeLeftAt
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.rememberBookColors
import io.github.hkvk.unabridged.ui.kit.rememberCover
import io.github.hkvk.unabridged.ui.player.PlayButton
import kotlin.math.abs

const val CARD_WIDTH = 288

/** A book to carry on with. [offset] is how many cards it is from the front, for the deck's depth. */
@Composable
fun BookCard(
    book: Book,
    positionMs: Long,
    speed: Float,
    playing: Boolean,
    offset: () -> Float,
    onOpen: () -> Unit,
    onPlay: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = rememberBookColors(book)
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
            .clickable(onClickLabel = "Open ${book.title}", onClick = onOpen),
    ) {
        rememberCover(book, LARGE_COVER)?.let { cover ->
            Image(
                cover,
                null,
                Modifier
                    .align(Alignment.TopCenter)
                    .offset(y = (-26).dp)
                    .requiredSize((CARD_WIDTH + 40).dp)
                    .graphicsLayer {
                        translationX = -offset().coerceIn(-1f, 1f) * 20 * density
                        compositingStrategy = CompositingStrategy.Offscreen
                    }
                    .drawWithContent {
                        drawContent()
                        drawRect(Brush.verticalGradient(0.5f to Color.Black, 0.92f to Color.Transparent), blendMode = BlendMode.DstIn)
                    },
                contentScale = ContentScale.Crop,
            )
        }
        Column(Modifier.align(Alignment.BottomStart).padding(20.dp)) {
            Column(Modifier.padding(end = 72.dp)) {
                Text(book.title, Type.cardTitle, color = colors.onField, maxLines = 2)
                Text(book.author, Type.small, Modifier.padding(top = 6.dp), colors.onField.copy(alpha = 0.84f), maxLines = 1)
            }
            ChapterBar(book, { positionMs }, colors.light, Color.White.copy(alpha = 0.26f), Modifier.padding(top = 15.dp, bottom = 9.dp))
            Text(book.timeLeftAt(positionMs, speed), Type.time, color = colors.onField, maxLines = 1)
        }
        PlayButton(
            playing, colors, onPlay, buttonSize = 60, iconSize = 27,
            Modifier.align(Alignment.BottomEnd).padding(end = 20.dp, bottom = 72.dp),
            label = (if (playing) "Pause " else "Play ") + book.title,
        )
    }
}
