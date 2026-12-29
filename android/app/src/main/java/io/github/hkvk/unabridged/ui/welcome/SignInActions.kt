package io.github.hkvk.unabridged.ui.welcome

import android.app.Activity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.Store

/** What the sign-in steps can offer and do. */
class SignInActions(
    val stores: List<Store>,
    /** The store the phone's region points to. */
    val suggested: Store,
    val open: (Store) -> Unit,
    val openAgain: () -> Unit,
    val tryAgain: () -> Unit,
    val startOver: (Store) -> Unit,
    val cancel: () -> Unit,
    val finish: (address: String) -> Unit,
)

@Composable
fun rememberSignInActions(audible: Audible, activity: Activity): SignInActions = remember(audible, activity) {
    SignInActions(
        audible.stores,
        audible.suggestedStore,
        open = { audible.startSignIn(activity, it) },
        openAgain = { audible.reopenSignIn(activity) },
        tryAgain = { audible.retrySignIn() },
        startOver = {
            audible.cancelSignIn()
            audible.startSignIn(activity, it)
        },
        cancel = { audible.cancelSignIn() },
        finish = { audible.finishSignIn(it) },
    )
}
