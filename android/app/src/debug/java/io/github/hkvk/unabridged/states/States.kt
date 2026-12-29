package io.github.hkvk.unabridged.states

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.Store
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.pages.Emptiness
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.settings.SettingsTitle
import io.github.hkvk.unabridged.ui.welcome.SIGN_IN_HOLD_MS
import io.github.hkvk.unabridged.ui.welcome.SignInActions
import io.github.hkvk.unabridged.ui.welcome.SignInProgress
import io.github.hkvk.unabridged.ui.welcome.SignInSteps
import io.github.hkvk.unabridged.ui.welcome.Welcome
import kotlinx.coroutines.delay

private val india = Store("in", "India")
private val stores = listOf(india, Store("us", "United States"), Store("uk", "United Kingdom"), Store("de", "Germany"), Store("ca", "Canada"))
private val edges = PageEdges(48f, 24f)

/** Every state by the name adb asks for it with. */
val states: Map<String, @Composable () -> Unit> = mapOf(
    "splash" to { Welcoming(SignInProgress.NotStarted, fromSplash = true) },
    "welcome" to { Welcoming(SignInProgress.NotStarted) },
    "importing" to { Welcoming(SignInProgress.NotStarted, importing = "Reading file 3 of 12") },
    "flow" to { Flow() },
    "store" to { Steps(SignInProgress.NotStarted) },
    "browser" to { Steps(SignInProgress.InBrowser(india)) },
    "offline" to { Steps(SignInProgress.InBrowser(india, Problem.Offline)) },
    "busy" to { Steps(SignInProgress.InBrowser(india, Problem.Busy)) },
    "no-browser" to { Steps(SignInProgress.InBrowser(india, Problem.NoBrowser)) },
    "wrong-page" to { Steps(SignInProgress.InBrowser(india, Problem.WrongPage)) },
    "wrong-store" to { Steps(SignInProgress.InBrowser(india, Problem.WrongStore)) },
    "expired" to { Steps(SignInProgress.InBrowser(india, Problem.Other)) },
    "connecting" to { Steps(SignInProgress.Connecting(india)) },
    "getting-books" to { Steps(SignInProgress.GettingBooks) },
    "home-loading" to { MadeUpPage(Tab.Home, null, Emptiness.Loading) },
    "library-loading" to { MadeUpPage(Tab.Library, null, Emptiness.Loading) },
    "search-loading" to { MadeUpPage(null, null, Emptiness.Loading) },
    "home-arrives" to { Arriving(Tab.Home) },
    "library-arrives" to { Arriving(Tab.Library) },
    "search-arrives" to { Arriving(null) },
    "home-refreshing" to { MadeUpPage(Tab.Home, madeUpShelf, Emptiness.Loading, refreshing = true) },
    "library-refreshing" to { MadeUpPage(Tab.Library, madeUpShelf, Emptiness.Loading, refreshing = true) },
    "home-offline" to { MadeUpPage(Tab.Home, null, Emptiness.NotFetched(Problem.Offline)) },
    "library-offline" to { MadeUpPage(Tab.Library, null, Emptiness.NotFetched(Problem.Offline)) },
    "home-signed-out" to { MadeUpPage(Tab.Home, null, Emptiness.NotFetched(Problem.SignedOut)) },
    "home-empty" to { MadeUpPage(Tab.Home, null, Emptiness.NothingInAccount) },
    "search-empty" to { MadeUpPage(null, null, Emptiness.NothingInAccount) },
)

private fun pretend(
    open: () -> Unit = {},
    cancel: () -> Unit = {},
    finish: () -> Unit = {},
) = SignInActions(stores, india, open = { open() }, openAgain = finish, tryAgain = finish, startOver = { open() }, cancel, finish = { finish() })

@Composable
private fun Welcoming(progress: SignInProgress, importing: String? = null, fromSplash: Boolean = false) =
    Welcome(progress, pretend(), importing, edges, fromSplash, onAddFiles = {}, onSettings = {})

@Composable
private fun Steps(progress: SignInProgress) = Welcoming(progress).also {
    if (progress == SignInProgress.NotStarted) SignInStart()
}

/** The first step, which the welcome only shows after a press. */
@Composable
private fun SignInStart() = Column(Modifier.fillMaxSize().background(LocalPageColors.current.page).padding(top = 56.dp, bottom = 48.dp)) {
    SettingsTitle("Sign in to Audible") {}
    SignInSteps(SignInProgress.NotStarted, pretend(), Modifier.weight(1f).padding(horizontal = 20.dp))
}

/** The whole way, pressed through by hand. "Open Amazon again" stands for coming back signed in. */
@Composable
private fun Flow() {
    var progress by remember { mutableStateOf<SignInProgress>(SignInProgress.NotStarted) }
    var books by remember { mutableStateOf<Shelf?>(null) }
    var welcoming by remember { mutableStateOf(true) }
    LaunchedEffect(progress) {
        if (progress is SignInProgress.Connecting) {
            delay(1_500)
            progress = SignInProgress.GettingBooks
        } else if (progress == SignInProgress.GettingBooks) {
            delay(SIGN_IN_HOLD_MS)
            welcoming = false
            delay(1_500)
            books = madeUpShelf
        }
    }
    MadeUpPage(Tab.Home, books, Emptiness.Loading)
    val shown by animateFloatAsState(if (welcoming) 1f else 0f, tween(420, easing = SoftOut), label = "welcome")
    if (shown == 0f) return
    val actions = pretend(
        open = { progress = SignInProgress.InBrowser(india) },
        cancel = { progress = SignInProgress.NotStarted },
        finish = { progress = SignInProgress.Connecting(india) },
    )
    Box(Modifier.fillMaxSize().graphicsLayer { alpha = shown }.background(LocalPageColors.current.page)) {
        Welcome(progress, actions, null, edges, fromSplash = true, onAddFiles = {}, onSettings = {})
    }
}

/** Loads for two seconds, to see whether anything shifts. */
@Composable
private fun Arriving(tab: Tab?) {
    val books by produceState<Shelf?>(null) {
        delay(2_000)
        value = madeUpShelf
    }
    MadeUpPage(tab, books, Emptiness.Loading)
}
