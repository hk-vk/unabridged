package io.github.hkvk.unabridged.ui.kit

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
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
import io.github.hkvk.unabridged.theme.DarkGlass
import io.github.hkvk.unabridged.theme.GlassLook
import io.github.hkvk.unabridged.theme.LightGlass
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.PageColors

private val canBlur = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
private val canBend = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

/**
 * Liquid glass that bends what is behind its edge and calms what is behind its
 * middle, so text on it reads over any cover. Android 12 can only blur, so
 * there it is frosted. Older phones, and people who asked for plain surfaces,
 * get a solid one.
 */
@Composable
fun Modifier.glass(behind: Backdrop, colors: PageColors, shape: CornerBasedShape, edge: Dp = 24.dp, blur: Dp = 16.dp): Modifier {
    if (!canBlur || LocalPlainSurfaces.current) {
        return shadow(6.dp, shape).background(colors.glass, shape).border(0.5.dp, colors.hairline, shape)
    }
    val look = if (colors.dark) DarkGlass else LightGlass
    val tint = colors.glass.copy(alpha = if (canBend) look.tint else 0.72f)
    val shadow = Shadow(24.dp, DpOffset(0.dp, 8.dp), Color(0xFF241E2B).copy(alpha = if (colors.dark) 0.4f else 0.16f))
    return bending(behind, look, shape, edge, blur, if (colors.dark) 0.5f else 0.95f, shadow, tint)
}

/** The same glass for the docked player, which lays the book's own [field] over it. */
@Composable
fun Modifier.bookGlass(behind: Backdrop, field: Color, dark: Boolean, shape: CornerBasedShape): Modifier {
    if (!canBlur || LocalPlainSurfaces.current) return shadow(8.dp, shape).background(field, shape)
    val shadow = Shadow(22.dp, DpOffset(0.dp, 10.dp), Color(0xFF1B142B).copy(alpha = if (dark) 0.32f else 0.18f))
    return bending(behind, if (dark) DarkGlass else LightGlass, shape, 24.dp, 16.dp, if (dark) 0.5f else 0.95f, shadow, Color.Transparent)
}

/** A round or pill-shaped floating glass control in a page header. */
@Composable
fun Modifier.glassBar(behind: Backdrop, colors: PageColors = LocalPageColors.current): Modifier =
    glass(behind, colors, RoundedCornerShape(22.dp), edge = 17.dp, blur = 2.dp)

/** Same floating pill silhouette as [glassBar], for plain pages with no backdrop behind them. */
@Composable
fun Modifier.quietBar(colors: PageColors = LocalPageColors.current): Modifier {
    val shape = RoundedCornerShape(22.dp)
    return background(colors.fill, shape).border(0.5.dp, colors.hairline, shape)
}

private fun Modifier.bending(
    behind: Backdrop,
    look: GlassLook,
    shape: CornerBasedShape,
    edge: Dp,
    blur: Dp,
    shine: Float,
    shadow: Shadow,
    tint: Color,
) = drawBackdrop(
    behind,
    { shape },
    effects = {
        colorControls(look.brightness, look.contrast, look.saturation)
        blur(blur.toPx())
        lens(edge.toPx(), edge.toPx())
    },
    highlight = { Highlight.Default.copy(alpha = shine) },
    shadow = { shadow },
    onDrawSurface = { drawRect(tint) },
)
