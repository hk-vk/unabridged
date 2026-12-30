package io.github.hkvk.unabridged.ui.welcome

import androidx.activity.compose.LocalActivity
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.inWords
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.pages.PageEdges
import kotlinx.coroutines.delay

/** How long the wall of covers waits for the books of a new account. After that the library shows them coming. */
private const val WAIT_FOR_BOOKS_MS = 12_000L

/** Time for the listener's own covers to take over the wall. */
private const val OWN_COVERS_MS = 2_600L

/** Whether the welcome covers the pages. */
@Stable
class WelcomeState {
    var open by mutableStateOf(false)
        internal set
}

/**
 * Lies over the pages and the dock while there is nothing for them to show, and
 * dissolves into the library once it fills.
 */
@Composable
fun WelcomeLayer(app: UnabridgedApp, state: WelcomeState, edges: PageEdges, onAddFiles: () -> Unit, onConnectAbs: () -> Unit, onSettings: () -> Unit) {
    val activity = LocalActivity.current ?: return
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val account by app.audible.account.collectAsStateWithLifecycle()
    val absAccount by app.abs.account.collectAsStateWithLifecycle()
    val signIn by app.audible.signIn.collectAsStateWithLifecycle()
    val importing by app.importer.state.collectAsStateWithLifecycle()

    val books = shelf?.books
    val nobody = books?.isEmpty() == true && account == Account.SignedOut && absAccount is io.github.hkvk.unabridged.audiobookshelf.AbsAccount.SignedOut
    // Stays for the last step after a sign-in, until the books are there or take too long.
    var holding by remember { mutableStateOf(false) }
    val signedIn = account is Account.SignedIn
    val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
    LaunchedEffect(nobody, books.isNullOrEmpty(), fetchProblem != null) {
        if (nobody) holding = true
        else if (holding) {
            // The library behind it says what went wrong.
            if (books.isNullOrEmpty()) { if (fetchProblem == null) delay(WAIT_FOR_BOOKS_MS) }
            else if (signedIn) delay(OWN_COVERS_MS)
            holding = false
        }
    }
    val open = nobody || holding
    SideEffect { state.open = open }

    var launching by rememberSaveable { mutableStateOf(true) }
    val known = books != null && account != Account.Loading
    LaunchedEffect(known) { if (known) launching = false }
    // Starting here once it is known what to show means the welcome is there from its first frame.
    if (!known) return
    val fromSplash = remember { launching }
    val shown by animateFloatAsState(if (open) 1f else 0f, tween(420, easing = SoftOut), label = "welcome")
    if (!open && shown == 0f) return
    Box(
        Modifier.fillMaxSize().graphicsLayer { alpha = shown }
            // Taps must not fall through to the pages below.
            .pointerInput(Unit) {}
            .background(LocalPageColors.current.page),
    ) {
        Welcome(
            signInProgress(account, signIn),
            rememberSignInActions(app.audible, activity),
            importing.inWords(),
            edges,
            fromSplash,
            onAddFiles,
            onConnectAbs,
            onSettings,
            own = if (signedIn) books.orEmpty().take(WALL_BOOKS).map { it.id } else emptyList(),
        )
    }
}
