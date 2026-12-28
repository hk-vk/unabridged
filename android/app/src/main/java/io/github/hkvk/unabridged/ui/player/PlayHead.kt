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
import kotlinx.coroutines.delay

private const val STILL_STEP_MS = 250L

/** The place in the book as the screen shows it, refreshed on every frame while playing. */
@Stable
class PlayHead {
    var positionMs by mutableLongStateOf(0)
        internal set
}

@Composable
fun rememberPlayHead(playback: Playback): PlayHead {
    val head = remember(playback) { PlayHead() }
    val now by playback.now.collectAsStateWithLifecycle()
    val seeks by playback.seeks.collectAsStateWithLifecycle()
    LaunchedEffect(now, seeks) {
        head.positionMs = playback.positionMs
        while (now?.playing == true) {
            if (animationsOn()) withFrameNanos {} else delay(STILL_STEP_MS)
            head.positionMs = playback.positionMs
        }
    }
    return head
}
