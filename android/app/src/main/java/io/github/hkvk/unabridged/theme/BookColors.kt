package io.github.hkvk.unabridged.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp

/** The most and least colour a book's background holds. */
internal const val MOST_CHROMA = 0.078f
internal const val LEAST_CHROMA = 0.026f

/** Colour as weak as this has no hue to speak of. */
private const val GREY = 0.01f

/** The hue that still looks like [hue] when it is dark. Dark yellow reads as olive, and amber reads as dark gold. */
internal fun darkHue(hue: Float): Float = when (hue) {
    in 65f..<112f -> 65f + (hue - 65f) * 0.2f
    // Then quickly back, so a green stays green.
    in 112f..<125f -> 74.4f + (hue - 112f) * (125f - 74.4f) / 13f
    else -> hue
}

/** The colours a book's card and player draw with, all from its cover: as rich as the design's, and dark enough to read on. */
@Immutable
data class BookColors(
    /** Top and bottom of the background. */
    val field: Color,
    val deep: Color,
    /** Text on the background. */
    val onField: Color,
    /** The book's own hue, lifted to light: sound bars and spoken words. */
    val glow: Color,
    /** The solid play button, filled progress and the chosen row in a sheet, and what is drawn on them. */
    val light: Color = lerp(glow, Color.White, 0.45f),
    val onLight: Color = deep,
    /** Sheets and the read-along panel: one shade lighter than the background. */
    val panel: Color = lerp(field, Color.White, 0.08f),
    val dark: Boolean = true,
    /** What a cover turns on its way into a light background. Straight from black to pale would be grey. */
    val melt: Color = Color.Transparent,
) {
    private val tint = if (dark) Color.White else onField

    /** Behind quiet buttons and fields. */
    val fill: Color = tint.copy(alpha = 0.1f)

    /** What a line still has to fill. */
    val track: Color = tint.copy(alpha = 0.26f)

    /** The line that shows the place in the chapter. */
    val wave: Color = if (dark) onField else light

    /** The book's colour on a light page. Paler than a light yellow it would turn milky, and greener it would look sour. */
    private fun inLight(lightness: Float, share: Float): Color {
        val (_, chroma, hue) = glow.toOklch()
        val isGrey = field.toOklch().chroma < 0.015f
        return Oklch(lightness, (if (isGrey) 0.02f else chroma) * share, if (hue in 88f..<120f) 88f else hue).toColor()
    }

    /** Text and buttons on a light page, dark enough for any of its [inLight] colours. */
    private fun inInk(lightness: Float, share: Float): Color {
        val (_, chroma, hue) = glow.toOklch()
        val isGrey = field.toOklch().chroma < 0.015f
        return Oklch(lightness, (if (isGrey) 0.02f else chroma) * share, darkHue(hue)).toColor()
    }

    /** What the top of a light page is washed with: paler than the cards, so they stand out on it. */
    val wash: Color = inLight(0.94f, 0.45f)

    /** A card's colours. On a light page they are light, as the docked player's are, so the two always belong together. */
    fun card(onDark: Boolean): CardColors {
        if (onDark) return CardColors(field, deep, onField, Color.White.copy(alpha = 0.26f), light, deep)
        // The open player's, so a card and the player it opens are one colour.
        return with(player(onDark = false)) { CardColors(field, deep, onField, onField.copy(alpha = 0.15f), light, onLight, melt) }
    }

    /** The docked player: the book's own dark on a dark page, and its light on a light one. */
    fun docked(dark: Boolean): DockedColors =
        if (dark) DockedColors(field, onField, glow) else DockedColors(inLight(0.90f, 0.75f), inInk(0.24f, 0.4f), inInk(0.48f, 1f))

    /** The open player, read along and their sheets: as they are on a dark page, and in the docked player's light on a light one. */
    fun player(onDark: Boolean): BookColors = if (onDark) this else BookColors(
        field = inLight(0.89f, 0.72f),
        deep = inLight(0.835f, 0.82f),
        onField = inInk(0.24f, 0.4f),
        glow = inInk(0.38f, 1f),
        light = inInk(0.40f, 0.9f),
        onLight = inLight(0.97f, 0.2f),
        panel = inLight(0.92f, 0.52f),
        dark = false,
        melt = inLight(0.66f, 1.3f),
    )

    companion object {
        /** [cover] says the hue and how colourful it is, as [dominantColor] finds them. */
        fun from(cover: Color): BookColors {
            val (_, coverChroma, coverHue) = cover.toOklch()
            val isGrey = coverChroma < GREY
            // Grey is kept a little warm, which goes with the gold on it.
            val hue = if (isGrey) 60f else coverHue
            val chroma = if (isGrey) 0.008f else coverChroma.coerceIn(LEAST_CHROMA, MOST_CHROMA)
            val onField = Oklch(0.96f, 0.012f, hue).toColor()
            val dark = darkHue(hue)
            val muted = onField.copy(alpha = 0.68f)

            // Darken until the weakest text clears AA on the lighter end.
            var lightness = 0.345f
            var field = Oklch(lightness, chroma, dark).toColor()
            while (contrast(muted.compositeOver(field), field) < 4.5f && lightness > 0.1f) {
                lightness -= 0.01f
                field = Oklch(lightness, chroma, dark).toColor()
            }
            val deep = Oklch(lightness * 0.66f, chroma * 0.6f, dark).toColor()
            return BookColors(field, deep, onField, glow(if (isGrey) 85f else hue, chroma))
        }

        private fun glow(hue: Float, chroma: Float): Color {
            // Yellow-green looks sickly on a dark field; lean to gold or leaf.
            val kind = when (hue) {
                in 100f..<120f -> 98f
                in 120f..<145f -> 147f
                else -> hue
            }
            return Oklch(0.87f, (chroma * 1.3f).coerceIn(0.07f, 0.115f), kind).toColor()
        }
    }
}

@Immutable
data class DockedColors(val field: Color, val text: Color, val bars: Color)

/** Text and buttons on a card, over [field] at the title and [deep] at the bottom edge. */
@Immutable
data class CardColors(val field: Color, val deep: Color, val text: Color, val track: Color, val button: Color, val onButton: Color, val melt: Color = Color.Transparent)
