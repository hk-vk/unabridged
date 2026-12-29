package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color

/** The desktop app's accents: deep on a light page, glowing on a dark one. */
enum class Accent(val onLight: Color, val onDark: Color) {
    Ember(Color(0xFF9E2A14), Color(0xFFFF8A6B)),
    Fjord(Color(0xFF0A4F55), Color(0xFF6EB0B0)),
    Plum(Color(0xFF3E1F73), Color(0xFFB08CDC)),
    Moss(Color(0xFF1F4D2B), Color(0xFF89B992)),
    Saffron(Color(0xFF7A4A06), Color(0xFFF6C773)),
}

fun PageColors.wearing(accent: Accent): PageColors = copy(accent = if (dark) accent.onDark else accent.onLight)
