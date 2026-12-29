package io.github.hkvk.unabridged.theme

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

/** The colours of the pages. The player never uses them: it wears the book's own. */
@Immutable
data class PageColors(
    val dark: Boolean,
    val page: Color,
    /** Sheets, a step above the page. */
    val raised: Color,
    val ink: Color,
    val soft: Color,
    /** The chosen tab. */
    val accent: Color,
    /** Buttons and rows at rest. */
    val fill: Color,
    val hairline: Color,
    /** The one filled button on a page, and the text on it. */
    val solid: Color,
    val onSolid: Color,
    val glass: Color,
    /** Laid over the blurred covers at the top of a page, so text stays readable. */
    val veil: Color,
)

val LightPage = PageColors(
    dark = false,
    page = Color.White,
    raised = Color.White,
    ink = Color(0xFF241E2B),
    soft = Color(0xFF665F70),
    accent = Color(0xFF9E2A14),
    fill = Color(0x0F241E2B),
    hairline = Color(0x1A000000),
    solid = Color(0xFF241E2B),
    onSolid = Color.White,
    glass = Color(0xFFFAFAFA),
    veil = Color.White.copy(alpha = 0.52f),
)

val DarkPage = PageColors(
    dark = true,
    page = Color(0xFF1B1A1F),
    raised = Color(0xFF28272F),
    ink = Color(0xFFECEBF0),
    soft = Color(0xFFA9A7B3),
    accent = Color(0xFFFF8A6B),
    fill = Color(0x14FFFFFF),
    hairline = Color(0x1FFFFFFF),
    solid = Color(0xFFECEBF0),
    onSolid = Color(0xFF1B1A1F),
    glass = Color(0xFF34323C),
    veil = Color(0xFF1B1A1F).copy(alpha = 0.6f),
)

val LocalPageColors = staticCompositionLocalOf { LightPage }
