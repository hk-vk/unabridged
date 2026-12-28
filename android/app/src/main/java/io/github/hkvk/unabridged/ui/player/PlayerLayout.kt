package io.github.hkvk.unabridged.ui.player

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size

/** Where the parts sit, in dp. The numbers are the design's, on a 360 by 790 phone, stretched to fit other screens. */
data class PlayerLayout(
    /** The cover beside the controls instead of above them, for screens too short to stack them. */
    val sideBySide: Boolean,
    val cover: Rect,
    val left: Float,
    val width: Float,
    val iconsTop: Float,
    val titleTop: Float,
    val scrubTop: Float,
    val controlsTop: Float,
    val toolsTop: Float,
    /** The read-along panel: where its top peeks out, and where it ends up. */
    val panelTop: Float,
    val panelOpenTop: Float,
    val panelHeight: Float,
    val readingCover: Rect,
    val readingTitleTop: Float,
    /** How far the scrubber and controls move down to clear the text. */
    val readingScrubShift: Float,
    val readingControlsShift: Float,
) {
    /** How far a finger travels from the player to read along. */
    val readTravel: Float get() = panelTop - panelOpenTop
}

private const val COVER_OVERLAP = 36f
private const val CONTROLS_STEP = 100f
private const val TOOLS_HEIGHT = 48f
private const val WIDEST_CONTENT = 480f
private const val SHORTEST_COVER = 90f

fun playerLayout(
    width: Float,
    height: Float,
    topInset: Float,
    bottomInset: Float,
    fontScale: Float,
    hasText: Boolean,
): PlayerLayout {
    val text = fontScale.coerceIn(1f, 2f)
    val titleHeight = 44 + 60 * text
    val scrubStep = 44 + 20 * text
    val block = titleHeight + scrubStep + CONTROLS_STEP + TOOLS_HEIGHT
    val coverTop = topInset + 2
    val peek = if (hasText) 90 + maxOf(8f, bottomInset) + 14 else maxOf(8f, bottomInset) + 20

    val lowestTitle = height - peek - block
    val sideBySide = lowestTitle + COVER_OVERLAP - coverTop < SHORTEST_COVER || width > height && height < 600
    if (sideBySide) return besideCover(width, height, topInset, bottomInset, titleHeight, scrubStep)

    val idealTitle = coverTop + width - COVER_OVERLAP
    val spare = (lowestTitle - idealTitle).coerceAtLeast(0f)
    val title = minOf(idealTitle, lowestTitle)
    val contentWidth = minOf(width - 48, WIDEST_CONTENT)
    val left = (width - contentWidth) / 2
    val scrub = title + titleHeight + spare * 0.5f
    val controls = scrub + scrubStep + spare * 0.2f
    val panelTop = height - peek + 14
    val panelOpenTop = topInset + 84
    val readingScrub = height - 146 - maxOf(8f, bottomInset)
    val readingControls = readingScrub + 52
    return PlayerLayout(
        sideBySide = false,
        cover = Rect(0f, coverTop, width, title + COVER_OVERLAP),
        left = left,
        width = contentWidth,
        iconsTop = topInset + 6,
        titleTop = title + spare * 0.3f,
        scrubTop = scrub,
        controlsTop = controls,
        toolsTop = controls + CONTROLS_STEP + spare * 0.1f,
        panelTop = panelTop,
        panelOpenTop = panelOpenTop,
        panelHeight = readingScrub - 10 - panelOpenTop,
        readingCover = Rect(20f, topInset + 14, 76f, topInset + 70),
        readingTitleTop = topInset + 19,
        readingScrubShift = readingScrub - scrub,
        readingControlsShift = readingControls - controls,
    )
}

private fun besideCover(
    width: Float,
    height: Float,
    topInset: Float,
    bottomInset: Float,
    titleHeight: Float,
    scrubStep: Float,
): PlayerLayout {
    val coverWidth = minOf(width * 0.45f, height)
    val left = coverWidth + 32
    val top = topInset + 48
    val room = height - bottomInset - 8 - TOOLS_HEIGHT - top
    // Short screens squeeze the gaps, not the buttons.
    val fit = (room / (titleHeight + scrubStep + CONTROLS_STEP)).coerceIn(0.7f, 1f)
    val title = top + ((room - (titleHeight + scrubStep + CONTROLS_STEP)) / 2).coerceAtLeast(0f)
    val scrub = title + titleHeight * fit
    val controls = scrub + scrubStep * fit
    return PlayerLayout(
        sideBySide = true,
        cover = Rect(0f, 0f, coverWidth, height),
        left = left,
        width = width - left - 32,
        iconsTop = topInset + 6,
        titleTop = title,
        scrubTop = scrub,
        controlsTop = controls,
        toolsTop = controls + CONTROLS_STEP * fit,
        panelTop = height,
        panelOpenTop = height,
        panelHeight = 0f,
        readingCover = Rect.Zero,
        readingTitleTop = title,
        readingScrubShift = 0f,
        readingControlsShift = 0f,
    )
}

/** The book's icon at the start of the docked player, which fills [player]. */
fun dockedCover(player: Rect): Rect = Rect(Offset(player.left + 12, player.top + 10), Size(40f, 40f))
