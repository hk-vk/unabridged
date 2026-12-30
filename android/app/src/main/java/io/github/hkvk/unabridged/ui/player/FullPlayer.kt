package io.github.hkvk.unabridged.ui.player

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.GraphicsLayerScope
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.Sleep
import io.github.hkvk.unabridged.playback.speedName
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.lerp
import io.github.hkvk.unabridged.ui.kit.part
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SheetState
import kotlin.math.abs
import kotlinx.coroutines.delay

@Composable
fun FullPlayer(
    now: NowPlaying,
    readAlong: ReadAlongState,
    playback: Playback,
    head: PlayHead,
    motion: PlayerMotion,
    layout: PlayerLayout,
    colors: BookColors,
    docked: () -> Rect,
    sheet: SheetState,
    actions: BookActions,
) {
    val app = LocalContext.current.app
    val speed by app.settings.speed.collectAsStateWithLifecycle()
    val episodes by app.episodes.collectAsStateWithLifecycle()
    val currentEpisode = episodes[now.book.id]
    val episodeSiblings = remember(currentEpisode?.parentId, episodes) {
        val parent = currentEpisode?.parentId ?: return@remember emptyList()
        episodes.values
            .filter { it.parentId == parent }
            .sortedWith(compareBy({ it.publishedAtMs }, { it.releaseDate.orEmpty() }, { it.id }))
    }
    // If an episode was opened straight from Home on cold start, load its show's episodes
    // in the background so </>, Episodes sheet, and Finished Up Next have the full list.
    LaunchedEffect(currentEpisode?.parentId) {
        val parentId = currentEpisode?.parentId ?: return@LaunchedEffect
        if (episodeSiblings.size > 1) return@LaunchedEffect
        val show = app.shelf.value?.books?.find { it.id == parentId } ?: return@LaunchedEffect
        runCatching {
            show.absBook?.let { app.abs.episodes(it) }
            show.audible?.let { app.audible.library.episodes(it, oldestFirst = false, after = null) }
        }
    }
    val stepEpisodes = currentEpisode != null && now.book.chapters.size <= 1 && episodeSiblings.size > 1
    val episodeIndex = remember(now.book.id, episodeSiblings) {
        episodeSiblings.indexOfFirst { it.id == now.book.id }
    }
    val undoFrom by playback.undo.from.collectAsStateWithLifecycle()
    val isShown by remember(motion) { derivedStateOf { motion.open > 0f } }
    val sleep = sleepLabel(playback, isShown)
    Box(
        Modifier.fillMaxSize().graphicsLayer {
            translationY = (1 - motion.open) * docked().top * density
            alpha = part(motion.open, 0.08f, 0.45f)
        },
    ) {
        TopIcons(motion, layout, colors, sheet)
        Heading(now, motion, layout, colors.onField)
        val isUp by remember(motion) { derivedStateOf { motion.open == 1f } }
        val showsWords by remember(motion) { derivedStateOf { motion.reading > 0f || motion.stage == READING } }
        if (isUp && layout.canRead) Box(Modifier.placedWhile { showsWords }) {
            ReadAlong(
                readAlong, now.book.chapters, playback, head, motion, layout, colors,
                onLook = { sheet.show(Sheet.Reading) },
                onLanguage = { sheet.show(Sheet.Language) },
            )
        }
        val showsWave by remember(motion) { derivedStateOf { motion.open > 0f && motion.stage != READING } }
        Scrubber(
            now, head, speed, undoFrom, colors, playback::jumpTo, playback::undoJump, isShown,
            animateWave = showsWave,
            Modifier.offset(layout.left.dp, layout.scrubTop.dp).width(layout.width.dp)
                .graphicsLayer { if (!layout.sideBySide) hop(motion.reading, layout.readingScrubShift) },
        )
        PlayerControls(
            now.playing,
            now.loading || actions.opening != null,
            playback,
            colors,
            Modifier.offset((layout.left - 12).dp, layout.controlsTop.dp).width((layout.width + 24).dp).graphicsLayer {
                if (layout.sideBySide) return@graphicsLayer
                hop(motion.reading, layout.readingControlsShift)
                val size = 1 - motion.reading * 0.12f
                scaleX = size
                scaleY = size
            },
            previousLabel = if (stepEpisodes) "Previous episode" else "Previous chapter",
            nextLabel = if (stepEpisodes) "Next episode" else "Next chapter",
            onPrevious = if (stepEpisodes) {
                {
                    if (playback.positionMs > 5_000L || episodeIndex <= 0) {
                        playback.jumpTo(0L)
                    } else {
                        actions.play(episodeSiblings[episodeIndex - 1])
                    }
                }
            } else {
                playback::previousChapter
            },
            onNext = if (stepEpisodes) {
                {
                    if (episodeIndex in 0 until episodeSiblings.lastIndex) {
                        actions.play(episodeSiblings[episodeIndex + 1])
                    }
                }
            } else {
                playback::nextChapter
            },
        )
        if (layout.sideBySide || motion.stage != READING || motion.moving) {
            PlayerTools(
                speedName(speed), sleep, colors.onField,
                onSpeed = { sheet.show(Sheet.Speed) },
                onSleep = { sheet.show(Sheet.Sleep) },
                onChapters = { sheet.show(Sheet.Chapters) },
                onReadAlong = if (layout.canRead) ({ motion.go(if (motion.stage == READING) PLAYER else READING) }) else null,
                modifier = Modifier.offset(layout.left.dp, layout.toolsTop.dp).width(layout.width.dp)
                    .graphicsLayer { if (!layout.sideBySide) alpha = (1 - motion.reading * 4).coerceAtLeast(0f) },
                chaptersLabel = if (stepEpisodes) "Episodes" else "Chapters",
            )
        }
    }
    ChapterTick(now) { motion.open == 1f }
}

/** Fades out where it was and in again where it is needed, so it never crosses the text. */
private fun GraphicsLayerScope.hop(reading: Float, shift: Float) {
    alpha = ((abs(reading - 0.5f) - 0.16f) / 0.26f).coerceIn(0f, 1f)
    translationY = (if (reading > 0.5f) shift - (1 - reading) * 30 else reading * 30) * density
}

@Composable
private fun TopIcons(motion: PlayerMotion, layout: PlayerLayout, colors: BookColors, sheet: SheetState) {
    val color = colors.onField
    // Over a dark cover the icons are light on any page. Beside the controls only the first is over the cover.
    val overDark = colors.dark || motion.coverIsDark
    val onCover = if (overDark) Color.White else color
    val shade = when {
        colors.dark || overDark && !layout.sideBySide -> Color.Black.copy(alpha = 0.42f)
        layout.sideBySide -> Color.Transparent
        else -> colors.field.copy(alpha = 0.5f)
    }
    Box(
        Modifier.fillMaxWidth().height((layout.iconsTop + 88).dp)
            .graphicsLayer { alpha = (1 - motion.reading * 4).coerceAtLeast(0f) }
            .drawBehind {
                drawRect(Brush.verticalGradient(listOf(shade, shade.copy(alpha = 0f))), size = Size(size.width, size.height))
            },
    ) {
        if (motion.stage != READING) {
            Row(Modifier.offset(y = layout.iconsTop.dp).padding(horizontal = 9.dp).fillMaxWidth(), Arrangement.SpaceBetween) {
                IconButton(R.drawable.ic_chevron_down, "Close player", if (colors.dark) color else onCover, { motion.go(DOCKED) }, iconSize = 21.dp)
                IconButton(R.drawable.ic_more, "More", if (colors.dark || layout.sideBySide) color else onCover, { sheet.show(Sheet.More) }, iconSize = 21.dp)
            }
        }
    }
    if (motion.stage == READING) {
        Row(
            Modifier.fillMaxWidth().offset(y = (if (layout.sideBySide) layout.iconsTop else layout.readingCover.top - 8).dp).padding(end = 8.dp)
                .graphicsLayer { alpha = (motion.reading * 3 - 2).coerceIn(0f, 1f) },
            Arrangement.End,
        ) {
            IconButton(R.drawable.ic_chevron_down, "Close read along", color, { motion.go(PLAYER) }, iconSize = 21.dp)
        }
    }
}

/** Where the title starts in read along, beside the small cover. */
private const val READING_TITLE_LEFT = 86f

/** How large the title and the author are there, next to their size in the player. */
private const val READING_TITLE = 0.64f
private const val READING_AUTHOR = 0.83f

/** The room between them in the player, and in read along. */
private const val TITLE_GAP = 6f
private const val READING_GAP = 3f

@Composable
private fun Heading(now: NowPlaying, motion: PlayerMotion, layout: PlayerLayout, color: Color) {
    // Beside the cover it stays as it is.
    val reading = { if (layout.sideBySide) 0f else motion.reading }
    var titleHeight by remember { mutableIntStateOf(0) }
    var authorHeight by remember { mutableIntStateOf(0) }
    // The words shrink on the way to read along, so more of them fit. Only the title has the close button beside it.
    fun edge(size: Float, spare: Float) = lerp(layout.width, (layout.left * 2 + layout.width - READING_TITLE_LEFT - spare) / size, reading())
    Column(
        Modifier.offset(layout.left.dp, layout.titleTop.dp).width((layout.width - layout.besideTitle).dp).graphicsLayer {
            if (layout.sideBySide) return@graphicsLayer
            translationX = motion.reading * (READING_TITLE_LEFT - layout.left) * density
            // The names are centred beside the small cover, whatever the size of the text.
            val names = titleHeight * READING_TITLE + READING_GAP * density + authorHeight * READING_AUTHOR
            translationY = motion.reading * (layout.readingCover.center.y * density - names / 2 - layout.titleTop * density)
        },
    ) {
        BasicText(
            now.book.title,
            Modifier.onSizeChanged { titleHeight = it.height }.shrinking { lerp(1f, READING_TITLE, reading()) }.fadedPast { edge(READING_TITLE, spare = 56f) },
            Type.playerTitle.copy(color = color),
            overflow = TextOverflow.Ellipsis,
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(21.sp, Type.playerTitle.fontSize, 1.sp),
        )
        val quiet = color.copy(alpha = 0.84f)
        Column(
            Modifier.padding(top = TITLE_GAP.dp)
                .graphicsLayer { translationY = -reading() * (titleHeight * (1 - READING_TITLE) + (TITLE_GAP - READING_GAP) * density) }
                .shrinking { lerp(1f, READING_AUTHOR, reading()) }.fadedPast { edge(READING_AUTHOR, spare = 12f) },
        ) {
            Text("By ${now.book.author}", Type.body, Modifier.onSizeChanged { authorHeight = it.height }, quiet, maxLines = 1)
            val second = now.problem ?: now.book.narrator.ifEmpty { null }?.let { "Read by $it" }
            if (second != null) {
                Text(second, Type.body, Modifier.graphicsLayer { alpha = (1 - reading() * 3).coerceAtLeast(0f) }, quiet, maxLines = 1)
            }
        }
    }
}

private fun Modifier.shrinking(scale: () -> Float) = graphicsLayer {
    transformOrigin = TransformOrigin(0f, 0f)
    scaleX = scale()
    scaleY = scale()
}

/** "Sleep", or what the timer has left. Only ticks while the player is on screen and started. */
@Composable
private fun sleepLabel(playback: Playback, isShown: Boolean): String {
    val sleep by playback.sleep.state.collectAsStateWithLifecycle()
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val label by produceState("Sleep", sleep, isShown, lifecycle) {
        when (val current = sleep) {
            Sleep.Off -> value = "Sleep"
            is Sleep.EndOfChapter -> value = current.left.let { if (it == 1) "Chapter" else "$it chapters" }
            is Sleep.Countdown -> {
                value = clockTime(playback.sleep.leftMs() ?: 0)
                if (isShown) {
                    lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
                        while (true) {
                            value = clockTime(playback.sleep.leftMs() ?: 0)
                            delay(250)
                        }
                    }
                }
            }
        }
    }
    return label
}

/** A small tap in the hand when the chapter changes with the player open. */
@Composable
private fun ChapterTick(now: NowPlaying, isOpen: () -> Boolean) {
    val haptics = LocalHapticFeedback.current
    val last = remember(now.book.id) { intArrayOf(now.chapterIndex) }
    LaunchedEffect(now.book.id, now.chapterIndex) {
        if (last[0] != now.chapterIndex && isOpen()) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
        last[0] = now.chapterIndex
    }
}
