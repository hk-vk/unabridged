package io.github.hkvk.unabridged.theme

import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.hkvk.unabridged.R

private fun literata(weight: Int) = Font(
    R.font.literata,
    FontWeight(weight),
    variationSettings = FontVariation.Settings(FontVariation.weight(weight)),
)

private val Literata = FontFamily(literata(450), literata(500))
private val Allo = FontFamily(
    Font(R.font.allo_regular, FontWeight.Normal),
    Font(R.font.allo_medium, FontWeight.Medium),
    Font(R.font.allo_semibold, FontWeight.SemiBold),
)

/** Literata names things: books, pages, sheets. Allo does everything else. */
object Type {
    val page = serif(28f, 1.1f, -0.02f)
    val section = serif(20f, 1.2f, -0.012f)
    val cardTitle = serif(24f, 1.14f, -0.015f)
    val playerTitle = serif(30f, 1.12f, -0.015f)
    val sheetTitle = serif(22f, 1.2f)
    val rowTitle = serif(17f, 1.25f)
    val miniTitle = serif(15.5f, 1.2f)
    val readLine = serif(25f, 1.32f, weight = 450)

    val body = sans(15f, 1.4f)
    val row = sans(16f, 1.3f)
    val small = sans(14f, 1.4f)
    val caption = sans(13f, 1.4f)
    val bookTitle = sans(14f, 1.25f, FontWeight.Medium)
    val tab = sans(12f, 1.2f, FontWeight.Medium)
    val button = sans(16f, 1.25f, FontWeight.Medium)
    val tool = numbers(14.5f)
    val time = numbers(13f)

    private fun serif(size: Float, line: Float, tracking: Float = 0f, weight: Int = 500) =
        style(Literata, size, line, FontWeight(weight)).copy(letterSpacing = tracking.em)

    private fun sans(size: Float, line: Float, weight: FontWeight = FontWeight.Normal) = style(Allo, size, line, weight)

    /** Digits of one width, so a running clock doesn't shake. */
    private fun numbers(size: Float) = sans(size, 1.4f, FontWeight.Medium).copy(fontFeatureSettings = "tnum")

    private fun style(family: FontFamily, size: Float, line: Float, weight: FontWeight) = TextStyle(
        fontFamily = family,
        fontSize = size.sp,
        lineHeight = line.em,
        fontWeight = weight,
        platformStyle = PlatformTextStyle(includeFontPadding = false),
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )
}
