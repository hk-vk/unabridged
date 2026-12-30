package io.github.hkvk.unabridged.ui.welcome

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.QuietButton
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Swap
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.fadeUnderStatusBar
import io.github.hkvk.unabridged.ui.settings.SettingsTitle

private enum class WelcomePage { FirstChoice, Steps, SignedIn }

/** What the app opens with when there are no books and nobody is signed in. */
@Composable
fun Welcome(
    progress: SignInProgress,
    signIn: SignInActions,
    /** How adding the listener's own files is going. */
    importing: String?,
    edges: PageEdges,
    /** The mark then starts where the splash screen left it, and the covers rise into place. */
    fromSplash: Boolean,
    onAddFiles: () -> Unit,
    onConnectAbs: () -> Unit = {},
    onSettings: () -> Unit,
    /** The listener's books, once Audible has sent them. */
    own: List<String> = emptyList(),
) = BoxWithConstraints(Modifier.fillMaxSize()) {
    var connecting by rememberSaveable { mutableStateOf(progress != SignInProgress.NotStarted) }
    // Coming back from the browser goes straight to where the sign-in stands.
    val finishing = progress is SignInProgress.Connecting || progress == SignInProgress.GettingBooks
    LaunchedEffect(finishing) { if (finishing) connecting = true }
    val page = when {
        progress == SignInProgress.GettingBooks -> WelcomePage.SignedIn
        connecting -> WelcomePage.Steps
        else -> WelcomePage.FirstChoice
    }
    BackHandler(page == WelcomePage.Steps) { connecting = false }
    // Out here, so going back to the first choice doesn't replay it.
    val settle = rememberSettling(fromSplash)

    // The first choice says how much room it leaves. The wall stays that tall when it comes back.
    val guess = maxHeight.value * 0.6f
    var wall by rememberSaveable { mutableFloatStateOf(guess) }
    val lifted by animateFloatAsState(if (page == WelcomePage.Steps) 1f else 0f, tween(620, easing = Swap), label = "wall")
    if (lifted < 1f) {
        Box(Modifier.fillMaxSize().fadeUnderStatusBar(edges.top)) {
            CoverWall(own, fromSplash, { lifted }, Modifier.fillMaxWidth().height(wall.dp))
        }
    }

    AnimatedContent(
        page,
        Modifier.fillMaxSize(),
        transitionSpec = {
            fadeIn(tween(220, delayMillis = 90)) + slideInVertically(tween(400, delayMillis = 90, easing = SoftOut)) { it / 24 } togetherWith fadeOut(tween(90))
        },
        contentAlignment = Alignment.TopCenter,
        label = "welcome",
    ) { shown ->
        when (shown) {
            WelcomePage.FirstChoice -> FirstChoice(importing, settle, edges, { wall = it }, { connecting = true }, onConnectAbs, onAddFiles, onSettings)
            WelcomePage.Steps -> Column(Modifier.fillMaxSize().padding(top = (edges.top + 8).dp, bottom = (edges.bottom + 24).dp).widthIn(max = 560.dp)) {
                SettingsTitle("Sign in to Audible") { connecting = false }
                SignInSteps(progress, signIn, Modifier.weight(1f).padding(horizontal = 20.dp))
            }
            WelcomePage.SignedIn -> Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()).widthIn(max = 560.dp).padding(horizontal = 20.dp).padding(top = wall.dp, bottom = (edges.bottom + 24).dp),
                Arrangement.spacedBy(12.dp),
            ) {
                Mark(settle)
                Text("You’re signed in", Type.page, Modifier.semantics { heading() })
                Text(
                    if (own.isEmpty()) "Your books are on their way. The first time can take a minute." else "Here are your books.",
                    Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.soft,
                )
            }
        }
    }
}

@Composable
private fun FirstChoice(
    importing: String?,
    settle: State<Float>,
    edges: PageEdges,
    /** Told how much height is left above the words. */
    onRoom: (Float) -> Unit,
    onSignIn: () -> Unit,
    onConnectAbs: () -> Unit,
    onAddFiles: () -> Unit,
    onSettings: () -> Unit,
) = Box(Modifier.fillMaxSize(), Alignment.TopCenter) {
    val colors = LocalPageColors.current
    val density = LocalDensity.current.density
    val arriving = Modifier.graphicsLayer { alpha = settle.value }
    val underButton = edges.top + 64
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().padding(top = underButton.dp)) {
        Spacer(Modifier.weight(1f).fillMaxWidth().onSizeChanged { onRoom(underButton + it.height / density) })
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = (edges.bottom + 24).dp),
            Arrangement.spacedBy(12.dp),
        ) {
            Mark(settle)
            Text("Your audiobooks, all together", Type.page, arriving.semantics { heading() })
            Text("Bring your books from Audible or your Audiobookshelf server, or add ones that are on this phone.", Type.body, arriving, colors.soft)
            Column(arriving.padding(top = 12.dp), Arrangement.spacedBy(10.dp)) {
                if (importing != null) {
                    Text(importing, Type.body, Modifier.padding(bottom = 6.dp).semantics { liveRegion = LiveRegionMode.Polite })
                }
                SolidButton("Sign in to Audible", onClick = onSignIn)
                QuietButton("Connect Audiobookshelf", onClick = onConnectAbs)
                QuietButton("Add books from this phone", onClick = onAddFiles)
            }
        }
    }
    Box(Modifier.fillMaxWidth().padding(top = (edges.top + 8).dp, end = 16.dp), Alignment.TopEnd) {
        Box(arriving.shadow(6.dp, CircleShape).background(colors.page, CircleShape)) {
            IconButton(R.drawable.ic_account, "Settings", colors.ink, onSettings, iconSize = 21.dp)
        }
    }
}
