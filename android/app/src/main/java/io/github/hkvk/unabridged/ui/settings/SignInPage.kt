package io.github.hkvk.unabridged.ui.settings

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.welcome.SIGN_IN_HOLD_MS
import io.github.hkvk.unabridged.ui.welcome.SignInProgress
import io.github.hkvk.unabridged.ui.welcome.SignInSteps
import io.github.hkvk.unabridged.ui.welcome.rememberSignInActions
import io.github.hkvk.unabridged.ui.welcome.signInProgress
import kotlinx.coroutines.delay

/** The sign-in steps as a page of the settings. */
@Composable
fun SignInPage(audible: Audible, edges: PageEdges, onBack: () -> Unit, onDone: () -> Unit) {
    val account by audible.account.collectAsStateWithLifecycle()
    val signIn by audible.signIn.collectAsStateWithLifecycle()
    val books by audible.library.books.collectAsStateWithLifecycle()
    val activity = LocalActivity.current ?: return
    val progress = signInProgress(account, signIn)
    LaunchedEffect(progress, books != null) {
        if (progress != SignInProgress.GettingBooks) return@LaunchedEffect
        if (books == null) delay(SIGN_IN_HOLD_MS)
        onDone()
    }
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().padding(top = (edges.top + 8).dp, bottom = (edges.bottom + 24).dp)) {
        SettingsTitle("Sign in to Audible", onBack)
        SignInSteps(progress, rememberSignInActions(audible, activity), Modifier.weight(1f).padding(horizontal = 20.dp))
    }
}
