package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.book.percent
import io.github.hkvk.unabridged.book.timeLeft
import io.github.hkvk.unabridged.book.timeOfDay
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.frameClock
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.pages.ProgressLine
import io.github.hkvk.unabridged.ui.player.PlayHead
import kotlin.math.sin

/** The time a book ends says little when that is days away. */
private const val DAY_MS = 24 * 60 * 60_000L

@Composable
fun ChaptersSheet(state: SheetState, now: NowPlaying, head: PlayHead, speed: Float, colors: SheetColors, onChoose: (Chapter) -> Unit) {
    val book = now.book
    // Opens with the current chapter in view, and one before it for context.
    val list = rememberLazyListState((now.chapterIndex - 1).coerceAtLeast(0))
    SheetHost(state, "Chapters", colors) {
        Column(Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp)) {
            ProgressLine({ head.positionMs.toFloat() / book.durationMs.coerceAtLeast(1) }, colors.chosen, colors.track)
            Row(Modifier.fillMaxWidth().padding(top = 9.dp), Arrangement.SpaceBetween) {
                val place = "${percent(head.positionMs, book.durationMs)}, chapter ${now.chapterIndex + 1} of ${book.chapters.size}"
                Text(place, Type.time, color = colors.text)
                Text(timeLeft(head.positionMs, book.durationMs, speed), Type.time, color = colors.text)
            }
            val leftMs = ((book.durationMs - head.positionMs) / speed).toLong()
            if (now.playing && leftMs < DAY_MS) {
                Text("Ends at ${timeOfDay(LocalContext.current, leftMs)}", Type.time, Modifier.align(Alignment.End).padding(top = 2.dp), colors.text.copy(alpha = 0.72f))
            }
        }
        LazyColumn(state = list) {
            itemsIndexed(book.chapters) { index, chapter ->
                ChapterRow(chapter, index.compareTo(now.chapterIndex), now.playing, colors) {
                    if (index != now.chapterIndex) onChoose(chapter)
                    state.hide()
                }
            }
        }
    }
}

/** Podcast episodes sheet opened from the player when playing a chapterless episode. */
@Composable
fun EpisodesSheet(
    state: SheetState,
    now: NowPlaying,
    episodes: List<Listing>,
    colors: SheetColors,
    onChoose: (Listing) -> Unit,
) {
    val currentIndex = episodes.indexOfFirst { it.id == now.book.id }.coerceAtLeast(0)
    val list = rememberLazyListState((currentIndex - 1).coerceAtLeast(0))
    SheetHost(state, "Episodes", colors) {
        LazyColumn(state = list) {
            itemsIndexed(episodes, key = { _, ep -> ep.id }) { index, episode ->
                val current = episode.id == now.book.id
                val color = if (current) colors.onChosen else colors.text.copy(alpha = if (episode.finished) 0.56f else 1f)
                Row(
                    Modifier.fillMaxWidth().pressable(pressedScale = 0.98f) {
                        if (!current) onChoose(episode)
                        state.hide()
                    }.semantics { selected = current }
                        .background(if (current) colors.chosen else Color.Transparent, RoundedCornerShape(20.dp))
                        .heightIn(min = 50.dp).padding(horizontal = 14.dp, vertical = 8.dp),
                    Arrangement.spacedBy(12.dp),
                    Alignment.CenterVertically,
                ) {
                    val weight = if (current) FontWeight.SemiBold else FontWeight.Normal
                    Text(episode.title, Type.row.copy(fontWeight = weight), Modifier.weight(1f), color, maxLines = 2)
                    if (current) Equalizer(now.playing, color)
                    if (episode.lengthMs > 0L) {
                        Text(
                            clockTime(episode.lengthMs),
                            Type.small.copy(fontWeight = weight, fontFeatureSettings = "tnum"),
                            color = color.copy(alpha = color.alpha * 0.72f),
                        )
                    }
                }
            }
        }
    }
}

/** [order] is below zero for a chapter already heard and zero for the current one. */
@Composable
private fun ChapterRow(chapter: Chapter, order: Int, playing: Boolean, colors: SheetColors, onClick: () -> Unit) {
    val current = order == 0
    val color = if (current) colors.onChosen else colors.text.copy(alpha = if (order < 0) 0.62f else 1f)
    Row(
        Modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onClick = onClick).semantics { selected = current }
            .background(if (current) colors.chosen else Color.Transparent, RoundedCornerShape(20.dp))
            .heightIn(min = 50.dp).padding(horizontal = 14.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        val weight = if (current) FontWeight.SemiBold else FontWeight.Normal
        Text(chapter.title, Type.row.copy(fontWeight = weight), Modifier.weight(1f), color, maxLines = 2)
        if (current) Equalizer(playing, color)
        Text(clockTime(chapter.lengthMs), Type.small.copy(fontWeight = weight, fontFeatureSettings = "tnum"), color = color.copy(alpha = color.alpha * 0.72f))
    }
}

@Composable
private fun Equalizer(playing: Boolean, color: Color) {
    val seconds by frameClock(playing, calm = true)
    Canvas(
        Modifier.size(11.5.dp, 10.dp),
    ) {
        repeat(3) { index ->
            val height = size.height * if (playing) 0.7f + 0.3f * sin(seconds * 3.5f + index * 2f) else 0.4f
            drawRoundRect(color, Offset(index * 4.5.dp.toPx(), size.height - height), Size(2.5.dp.toPx(), height), CornerRadius(1.dp.toPx()))
        }
    }
}
