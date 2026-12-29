package io.github.hkvk.unabridged.ui.welcome

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.kit.Swap
import io.github.hkvk.unabridged.ui.kit.animationsOn
import io.github.hkvk.unabridged.ui.kit.lerp
import kotlinx.coroutines.delay

/** The size the splash screen draws its icon at, and how much of that the mark fills. */
private const val SPLASH_DP = 288f
private const val MARK_SHARE = 60f / 108f
private const val MARK_DP = 60f

/** How long the system takes to put its splash screen away. */
const val SPLASH_LEAVES_MS = 240

/** From 0, the splash screen, to 1, the welcome. */
@Composable
fun rememberSettling(fromSplash: Boolean): State<Float> {
    var settled by rememberSaveable { mutableStateOf(!fromSplash) }
    val settle = remember { Animatable(if (settled) 1f else 0f) }
    LaunchedEffect(Unit) {
        if (settled) return@LaunchedEffect
        // Lets the system take its own copy of the mark away first.
        if (animationsOn()) delay(SPLASH_LEAVES_MS.toLong())
        settled = true
        settle.animateTo(1f, tween(620, easing = Swap))
    }
    return settle.asState()
}

/** The app's mark, on its way from the middle of the window to its place here. */
@Composable
fun Mark(settle: State<Float>) {
    val window = LocalWindowInfo.current.containerSize
    var away by remember { mutableStateOf(Offset.Zero) }
    Box(
        Modifier.size(MARK_DP.dp).onPlaced {
            val middle = it.positionInRoot() + Offset(it.size.width / 2f, it.size.height / 2f)
            away = Offset(window.width / 2f, window.height / 2f) - middle
        },
        Alignment.Center,
    ) {
        Image(
            painterResource(R.drawable.ic_splash),
            null,
            Modifier.requiredSize(SPLASH_DP.dp).graphicsLayer {
                val left = 1 - settle.value
                val scale = lerp(MARK_DP / (SPLASH_DP * MARK_SHARE), 1f, left)
                scaleX = scale
                scaleY = scale
                translationX = away.x * left
                translationY = away.y * left
            },
            colorFilter = ColorFilter.tint(LocalPageColors.current.ink),
        )
    }
}
