package io.github.hkvk.unabridged.ui.kit

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import kotlin.math.sign

/** How far a page stands to its own side when it comes in. */
private const val SIDESTEP_DP = 28

/**
 * One of several pages side by side: the one at [place], while the one [at] is chosen. The old page goes
 * first and the new one follows from its own side, so the two are never read through each other.
 */
@Composable
fun Showing(place: Int, at: Int, page: @Composable () -> Unit) {
    val on = place == at
    var from by remember { mutableIntStateOf(at) }
    val shown by animateFloatAsState(
        if (on) 1f else 0f,
        if (on) tween(260, delayMillis = 60, easing = SoftOut) else tween(80),
        label = "page",
    )
    LaunchedEffect(at) { if (!on) from = at }
    if (shown == 0f && !on) return
    Box(
        Modifier.graphicsLayer {
            alpha = shown
            if (on) translationX = (1 - shown) * SIDESTEP_DP * density * (place - from).sign
        },
    ) { page() }
}
