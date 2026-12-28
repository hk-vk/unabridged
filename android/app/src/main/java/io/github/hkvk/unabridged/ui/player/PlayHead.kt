package io.github.hkvk.unabridged.ui.player

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.ui.kit.animationsOn
import io.github.hkvk.unabridged.ui.kit.calmFrame
import kotlinx.coroutines.delay

private const val STILL_STEP_MS = 250L

/** The place in the book as the screen shows it, a few times a second or closely. */
@Stable
class PlayHead {
    var positionMs by mutableLongStateOf(0)
        internal set
}

/** [closely] says when the words are followed, which takes 30 steps a second. A line that fills over minutes doesn't. */
@Composable
fun rememberPlayHead(playback: Playback, closely: () -> Boolean): PlayHead {
    val head = remember(playback) { PlayHead() }
    val now by playback.now.collectAsStateWithLifecycle()
    val seeks by playback.seeks.collectAsStateWithLifecycle()
    LaunchedEffect(now, seeks) {
        head.positionMs = playback.positionMs
        var last = 0L
        while (now?.playing == true) {
            // There are no frames while the app is out of sight, so this rests then.
            last = if (closely() && animationsOn()) {
                calmFrame(last)
            } else {
                delay(STILL_STEP_MS)
                withFrameNanos { it }
            }
            head.positionMs = playback.positionMs
        }
    }
    return head
}
