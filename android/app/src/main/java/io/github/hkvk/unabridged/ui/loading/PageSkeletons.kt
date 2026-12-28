package io.github.hkvk.unabridged.ui.loading

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.pages.CARD_WIDTH

/** The shapes of HomePage, BookCard and BookTile. A size that changes there changes here. */
@Composable
fun HomeSkeleton() = Skeleton(Modifier.fillMaxWidth().clipToBounds()) {
    Column {
        TextBlock(Type.section, 0.5f, Modifier.padding(start = 20.dp, bottom = 12.dp))
        Row(Modifier.wrapContentWidth(Alignment.Start, unbounded = true).padding(start = 20.dp, bottom = 34.dp), Arrangement.spacedBy(12.dp)) {
            CardBlock()
            CardBlock(
                Modifier.graphicsLayer {
                    scaleX = 0.95f
                    scaleY = 0.95f
                    transformOrigin = TransformOrigin(0f, 0.5f)
                },
            )
        }
        TextBlock(Type.section, 0.4f, Modifier.padding(start = 20.dp))
        Row(Modifier.wrapContentWidth(Alignment.Start, unbounded = true).padding(start = 20.dp, top = 12.dp), Arrangement.spacedBy(12.dp)) {
            repeat(6) { TileBlock(Modifier.width(132.dp)) }
        }
    }
}

@Composable
private fun CardBlock(modifier: Modifier = Modifier) = Box(
    modifier.width(CARD_WIDTH.dp).height(356.dp).background(blockColor, RoundedCornerShape(32.dp)),
    Alignment.BottomStart,
) {
    val line = LocalPageColors.current.fill.compositeOver(blockColor)
    Column(Modifier.fillMaxWidth().padding(20.dp)) {
        TextBlock(Type.cardTitle, 0.6f, color = line)
        TextBlock(Type.small, 0.4f, Modifier.padding(top = 6.dp), line)
        Box(Modifier.padding(top = 15.dp, bottom = 9.dp).fillMaxWidth().height(4.dp).background(line, CircleShape))
        TextBlock(Type.time, 0.35f, color = line)
    }
}

@Composable
private fun TileBlock(modifier: Modifier = Modifier) = Column(modifier) {
    Box(Modifier.fillMaxWidth().aspectRatio(1f).background(blockColor, RoundedCornerShape(16.dp)))
    TextBlock(Type.bookTitle, 0.8f, Modifier.padding(top = 8.dp))
    TextBlock(Type.caption, 0.55f)
}

/** The shapes of ExploreFront. */
@Composable
fun ExploreSkeleton() = Skeleton(Modifier.fillMaxWidth().clipToBounds()) {
    Column {
        Box(Modifier.padding(horizontal = 20.dp).fillMaxWidth().height(300.dp).background(blockColor, RoundedCornerShape(32.dp)))
        repeat(2) {
            Box(Modifier.padding(start = 20.dp, top = 24.dp).height(48.dp), Alignment.CenterStart) { TextBlock(Type.section, 0.4f) }
            Row(Modifier.wrapContentWidth(Alignment.Start, unbounded = true).padding(start = 20.dp), Arrangement.spacedBy(12.dp)) {
                repeat(6) { TileBlock(Modifier.width(132.dp)) }
            }
        }
    }
}

/** Fills columns the way LibraryPage's grid does, inside the grid's own side padding. */
@Composable
fun LibrarySkeleton() = Skeleton(Modifier.fillMaxWidth()) {
    BoxWithConstraints {
        val columns = ((maxWidth + 14.dp) / (130.dp + 14.dp)).toInt().coerceAtLeast(1)
        Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
            repeat(4) {
                Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    repeat(columns) { TileBlock(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
fun SearchSkeleton() = Skeleton(Modifier.fillMaxWidth()) {
    Column {
        repeat(8) {
            Row(Modifier.padding(horizontal = 20.dp, vertical = 7.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                Box(Modifier.size(64.dp).background(blockColor, RoundedCornerShape(12.dp)))
                Column {
                    TextBlock(Type.rowTitle, 0.7f)
                    TextBlock(Type.small, 0.45f)
                }
            }
        }
    }
}
