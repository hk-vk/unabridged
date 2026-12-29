package io.github.hkvk.unabridged.ui.welcome

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.QuietButton
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text

/** How long the last step stays when the books take their time. After that the library shows them coming. */
const val SIGN_IN_HOLD_MS = 2_500L

/**
 * The way from no account to a library, as three steps that stay in place. The
 * steps start at the top, the buttons end at the bottom, and both scroll when
 * there isn't room.
 */
@Composable
fun SignInSteps(progress: SignInProgress, actions: SignInActions, modifier: Modifier = Modifier) = BoxWithConstraints(modifier) {
    val colors = LocalPageColors.current
    var code by rememberSaveable { mutableStateOf(actions.suggested.code) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    val store = actions.stores.find { it.code == code } ?: actions.suggested
    val inBrowser = progress as? SignInProgress.InBrowser
    val finishing = progress is SignInProgress.Connecting || progress == SignInProgress.GettingBooks

    Column(Modifier.verticalScroll(rememberScrollState()).heightIn(min = maxHeight).fillMaxWidth(), Arrangement.SpaceBetween) {
        Column(verticalArrangement = Arrangement.spacedBy(26.dp)) {
            Step(
                1,
                if (progress == SignInProgress.NotStarted) StepState.Now else StepState.Done,
                "Open Amazon",
                "You sign in on Amazon’s own page, in your browser. Unabridged never sees your password.",
            ) { StoreLine(actions.stores, store, choosing, { choosing = it }) { code = it.code } }
            Step(
                2,
                if (inBrowser != null) StepState.Now else if (finishing) StepState.Done else StepState.Later,
                "Sign in and come back",
                "Amazon ends on a page that can’t be found. That is expected. Tap “Page not found?” at the edge of it to come back here.",
            ) {
                Column {
                    inBrowser?.problem?.let {
                        Text(
                            signInWords(it),
                            Type.body,
                            Modifier.padding(top = 12.dp).semantics { liveRegion = LiveRegionMode.Polite },
                            colors.accent,
                        )
                    }
                    PasteAddress(actions.finish)
                }
            }
            Step(
                3,
                if (finishing) StepState.Now else StepState.Later,
                "Get your books",
                when (progress) {
                    is SignInProgress.Connecting -> "Connecting to Audible in ${progress.store.name}."
                    SignInProgress.GettingBooks -> "You’re signed in. The first time can take a minute."
                    else -> null
                },
                working = finishing,
            )
        }
        Column(Modifier.padding(top = 28.dp), Arrangement.spacedBy(10.dp)) {
            if (progress == SignInProgress.NotStarted) SolidButton("Open Amazon to sign in") { actions.open(store) }
            if (inBrowser != null) {
                val wayOn = wayOn(inBrowser.problem)
                SolidButton(wayOn.label) {
                    when (wayOn) {
                        WayOn.TryAgain -> actions.tryAgain()
                        WayOn.OpenAgain -> actions.openAgain()
                        WayOn.StartOver -> actions.startOver(inBrowser.store)
                        WayOn.ChooseStore -> {
                            choosing = true
                            actions.cancel()
                        }
                    }
                }
                if (wayOn != WayOn.ChooseStore) QuietButton("Cancel", onClick = actions.cancel)
            }
        }
    }
}
