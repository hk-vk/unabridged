package io.github.hkvk.unabridged.ui.welcome

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.QuietButton
import io.github.hkvk.unabridged.ui.pages.SolidButton
import io.github.hkvk.unabridged.ui.settings.SettingsTitle

/** What the app opens with when there are no books and nobody is signed in. */
@Composable
fun Welcome(
    progress: SignInProgress,
    signIn: SignInActions,
    /** How adding the listener's own files is going. */
    importing: String?,
    edges: PageEdges,
    /** The mark then starts where the splash screen left it. */
    fromSplash: Boolean,
    onAddFiles: () -> Unit,
    onSettings: () -> Unit,
) {
    var connecting by rememberSaveable { mutableStateOf(progress != SignInProgress.NotStarted) }
    // Coming back from the browser goes straight to where the sign-in stands.
    val finishing = progress is SignInProgress.Connecting || progress == SignInProgress.GettingBooks
    LaunchedEffect(finishing) { if (finishing) connecting = true }
    BackHandler(connecting) { connecting = false }
    // Out here, so going back to the first choice doesn't replay it.
    val settle = rememberSettling(fromSplash)

    AnimatedContent(
        connecting,
        Modifier.fillMaxSize(),
        transitionSpec = { fadeIn(tween(220, delayMillis = 90)) togetherWith fadeOut(tween(90)) },
        contentAlignment = Alignment.TopCenter,
        label = "welcome",
    ) { signingIn ->
        val inside = Modifier.fillMaxSize().padding(top = (edges.top + 8).dp, bottom = (edges.bottom + 24).dp)
        if (signingIn) {
            Column(inside.widthIn(max = 560.dp)) {
                SettingsTitle("Sign in to Audible") { connecting = false }
                SignInSteps(progress, signIn, Modifier.weight(1f).padding(horizontal = 20.dp))
            }
        } else {
            FirstChoice(importing, settle, inside, { connecting = true }, onAddFiles, onSettings)
        }
    }
}

@Composable
private fun FirstChoice(
    importing: String?,
    settle: State<Float>,
    modifier: Modifier,
    onSignIn: () -> Unit,
    onAddFiles: () -> Unit,
    onSettings: () -> Unit,
) = BoxWithConstraints(modifier.widthIn(max = 560.dp)) {
    val colors = LocalPageColors.current
    val arriving = Modifier.graphicsLayer { alpha = settle.value }
    Column(Modifier.verticalScroll(rememberScrollState()).heightIn(min = maxHeight).fillMaxWidth().padding(horizontal = 20.dp), Arrangement.SpaceBetween) {
        Box(Modifier.fillMaxWidth(), Alignment.TopEnd) {
            IconButton(R.drawable.ic_account, "Settings", colors.ink, onSettings, arriving, iconSize = 21.dp)
        }
        Column(Modifier.padding(vertical = 28.dp), Arrangement.spacedBy(12.dp)) {
            Mark(settle)
            Text("Your audiobooks, all together", Type.page, arriving.padding(top = 12.dp).semantics { heading() })
            Text("Bring the books you own on Audible, or add ones that are on this phone.", Type.body, arriving, colors.soft)
        }
        Column(arriving, Arrangement.spacedBy(10.dp)) {
            if (importing != null) {
                Text(importing, Type.body, Modifier.padding(bottom = 6.dp).semantics { liveRegion = LiveRegionMode.Polite })
            }
            SolidButton("Sign in to Audible", onSignIn)
            QuietButton("Add books from this phone", onAddFiles)
        }
    }
}
