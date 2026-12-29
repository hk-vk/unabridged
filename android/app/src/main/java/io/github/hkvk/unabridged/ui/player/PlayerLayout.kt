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
    /** The read-along panel: below the screen until it is pulled up, and where it ends up. */
    val panelTop: Float,
    val panelOpenTop: Float,
    val panelHeight: Float,
    val panelWidth: Float,
    /** The room beside the words. */
    val panelSide: Float,
    /** Insets inside the read-along panel (used in edge-to-edge side-by-side mode). */
    val panelTopInset: Float = 0f,
    val panelBottomInset: Float = 0f,
    val readingCover: Rect,
    val readingTitleTop: Float,
    /** How far the scrubber and controls move down to clear the text. */
    val readingScrubShift: Float,
    val readingControlsShift: Float,
) {
    /** How far a finger travels from the player to read along. */
    val readTravel: Float get() = panelTop - panelOpenTop

    /** What the title leaves free for the button beside it, where it had to move up next to one. */
    val besideTitle: Float get() = if (sideBySide && titleTop < iconsTop + ICONS_ROOM) 36f else 0f

    /** The cover as a picture of its own, between the icons and the title or beside them. */
    val picture: Rect
        get() {
            val top = iconsTop + ICONS_ROOM
            val bottom = if (sideBySide) cover.bottom - 24 else titleTop - 18
            val size = minOf(bottom - top, if (sideBySide) cover.width - 48 else width).coerceAtLeast(0f)
            return Rect(Offset(cover.center.x - size / 2, (top + bottom - size) / 2), Size(size, size))
        }

    /** Whether lines of text fit. */
    val canRead: Boolean get() = panelWidth >= NARROWEST_TEXT
}

/** The icons at the top and the space under them. */
internal const val ICONS_ROOM = 48f

private const val COVER_OVERLAP = 36f
private const val CONTROLS_STEP = 100f
private const val TOOLS_HEIGHT = 48f
private const val WIDEST_CONTENT = 480f
private const val SHORTEST_COVER = 90f
private const val NARROWEST_TEXT = 260f

/** Enough to clear the camera on a phone lying on its side. */
private const val SIDE_OF_TEXT = 44f

fun playerLayout(
    width: Float,
    height: Float,
    topInset: Float,
    bottomInset: Float,
    fontScale: Float,
): PlayerLayout {
    val text = fontScale.coerceIn(1f, 2f)
    val titleHeight = 44 + 60 * text
    val scrubStep = 44 + 20 * text
    val block = titleHeight + scrubStep + CONTROLS_STEP + TOOLS_HEIGHT
    val coverTop = topInset + 2
    val lowestTitle = height - maxOf(8f, bottomInset) - 20 - block
    val sideBySide = lowestTitle + COVER_OVERLAP - coverTop < SHORTEST_COVER || width > height && height < 600
    if (sideBySide) return besideCover(width, height, topInset, bottomInset, titleHeight, scrubStep)

    val idealTitle = coverTop + width - COVER_OVERLAP
    val spare = (lowestTitle - idealTitle).coerceAtLeast(0f)
    val title = minOf(idealTitle, lowestTitle)
    val contentWidth = minOf(width - 48, WIDEST_CONTENT)
    val left = (width - contentWidth) / 2
    val scrub = title + titleHeight + spare * 0.5f
    val controls = scrub + scrubStep + spare * 0.2f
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
        panelTop = height,
        panelOpenTop = panelOpenTop,
        panelHeight = readingScrub - 10 - panelOpenTop,
        panelWidth = width,
        panelSide = left,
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
    val low = height - bottomInset - 8 - TOOLS_HEIGHT
    val steps = scrubStep + CONTROLS_STEP
    // Under the icons, or beside them on a short screen.
    val top = (low - steps - titleHeight).coerceIn(topInset + 8, topInset + 48)
    // The names keep their whole height. Only the gaps under them get smaller.
    val fit = ((low - top - titleHeight) / steps).coerceIn(0.7f, 1f)
    val title = top + ((low - top - titleHeight - steps) / 2).coerceAtLeast(0f)
    val scrub = title + titleHeight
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
        // The words lie over the cover, and the controls stay where they are.
        panelOpenTop = 0f,
        panelHeight = height,
        panelWidth = coverWidth,
        panelSide = SIDE_OF_TEXT,
        panelTopInset = topInset,
        panelBottomInset = bottomInset,
        readingCover = Rect(0f, 0f, coverWidth, height),
        readingTitleTop = title,
        readingScrubShift = 0f,
        readingControlsShift = 0f,
    )
}

/** The book's icon at the start of the docked player, which fills [player]. */
fun dockedCover(player: Rect): Rect = Rect(Offset(player.left + 12, player.top + 10), Size(40f, 40f))
