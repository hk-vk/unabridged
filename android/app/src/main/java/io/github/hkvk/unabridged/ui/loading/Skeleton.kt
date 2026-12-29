package io.github.hkvk.unabridged.ui.loading

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.kit.frameClock
import kotlinx.coroutines.delay

/** Most reads finish before this, and a skeleton that only blinks is worse than none. */
private const val TAKING_LONG_MS = 150L

/** Seconds from one sweep of light to the next. */
private const val SWEEP_S = 1.8f

/** True once something has gone on long enough to be worth showing. */
@Composable
fun rememberTakingLong(going: Boolean = true, afterMs: Long = TAKING_LONG_MS): Boolean {
    var long by remember { mutableStateOf(false) }
    LaunchedEffect(going) {
        if (going) delay(afterMs)
        long = going
    }
    return long
}

/** Stands in for books on their way. One band of light crosses all of [blocks] together. */
@Composable
fun Skeleton(modifier: Modifier = Modifier, label: String = "Getting your books", blocks: @Composable () -> Unit) {
    val takingLong = rememberTakingLong()
    val shown by animateFloatAsState(if (takingLong) 1f else 0f, tween(200), label = "skeleton")
    val seconds = frameClock(running = shown > 0f)
    val light = LocalPageColors.current.ink.copy(alpha = 0.07f)
    Box(
        modifier
            .clearAndSetSemantics {
                if (takingLong) {
                    contentDescription = label
                    liveRegion = LiveRegionMode.Polite
                }
            }
            .graphicsLayer {
                alpha = shown
                compositingStrategy = CompositingStrategy.Offscreen
            }
            .drawWithContent {
                drawContent()
                val band = size.width * 0.6f
                val x = (seconds.value % SWEEP_S) / SWEEP_S * (size.width + 2 * band) - band
                drawRect(
                    Brush.linearGradient(listOf(Color.Transparent, light, Color.Transparent), Offset(x - band, 0f), Offset(x, band * 0.3f)),
                    blendMode = BlendMode.SrcAtop,
                )
            },
    ) { blocks() }
}

/** The page's quiet fill made solid, so the sweep reads on it. */
val blockColor: Color
    @Composable get() = with(LocalPageColors.current) { fill.compositeOver(page) }

/** Stands in for one line of text in [style], as tall as the line will be at any text size. */
@Composable
fun TextBlock(style: TextStyle, share: Float, modifier: Modifier = Modifier, color: Color = blockColor) {
    val line = with(LocalDensity.current) { (style.fontSize * style.lineHeight.value).toDp() }
    Box(modifier.fillMaxWidth(share).height(line), Alignment.CenterStart) {
        Box(Modifier.fillMaxWidth().height(line * 0.6f).background(color, RoundedCornerShape(5.dp)))
    }
}
