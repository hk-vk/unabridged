package io.github.hkvk.unabridged.ui.kit

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.runtime.Composable
import kotlin.coroutines.cancellation.CancellationException

/** Follows the back gesture as it happens, then either goes back or returns. */
@Composable
fun FollowBack(enabled: Boolean, onLean: (Float) -> Unit, onBack: () -> Unit, onStay: () -> Unit) =
    PredictiveBackHandler(enabled) { gesture ->
        try {
            gesture.collect { onLean(SoftOut.transform(it.progress)) }
            onBack()
        } catch (cancelled: CancellationException) {
            onStay()
            throw cancelled
        }
    }
