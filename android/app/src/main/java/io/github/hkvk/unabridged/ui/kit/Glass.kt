package io.github.hkvk.unabridged.ui.kit

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import com.kyant.backdrop.drawBackdrop
import com.kyant.backdrop.effects.blur
import com.kyant.backdrop.effects.colorControls
import com.kyant.backdrop.effects.lens
import com.kyant.backdrop.highlight.Highlight
import com.kyant.backdrop.shadow.Shadow
import io.github.hkvk.unabridged.theme.PageColors

private val canBlur = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
private val canBend = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

/**
 * Liquid glass that bends what is behind its edge. Android 12 can only blur, so
 * there it is frosted, and older phones get a solid surface.
 */
fun Modifier.glass(behind: Backdrop, colors: PageColors, shape: CornerBasedShape, edge: Dp = 24.dp, blur: Dp = 4.dp): Modifier {
    if (!canBlur) return shadow(6.dp, shape).background(colors.glass, shape).border(0.5.dp, colors.hairline, shape)
    val tint = colors.glass.copy(alpha = if (canBend) 0.42f else 0.72f)
    return drawBackdrop(
        behind,
        { shape },
        effects = {
            colorControls(saturation = 1.5f)
            blur(blur.toPx())
            lens(edge.toPx(), edge.toPx())
        },
        highlight = { Highlight.Default.copy(alpha = if (colors.dark) 0.5f else 0.95f) },
        shadow = { Shadow(24.dp, DpOffset(0.dp, 8.dp), Color(0xFF241E2B).copy(alpha = if (colors.dark) 0.4f else 0.16f)) },
        onDrawSurface = { drawRect(tint) },
    )
}

/** Frosts the page behind the docked player, which tints it with the book's colour. */
fun Modifier.frosted(behind: Backdrop, colors: PageColors, shape: CornerBasedShape): Modifier {
    if (!canBlur) return shadow(8.dp, shape).background(colors.page, shape)
    return drawBackdrop(
        behind,
        { shape },
        effects = {
            colorControls(saturation = 1.6f)
            blur(18.dp.toPx())
        },
        highlight = { Highlight.Plain },
        shadow = { Shadow(22.dp, DpOffset(0.dp, 10.dp), Color(0xFF1B142B).copy(alpha = 0.32f)) },
    )
}
