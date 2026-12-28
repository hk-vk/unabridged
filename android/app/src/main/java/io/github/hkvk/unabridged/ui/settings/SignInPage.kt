package io.github.hkvk.unabridged.ui.settings

import android.app.Activity
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.SignIn
import io.github.hkvk.unabridged.audible.Store
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.pages.QuietButton
import io.github.hkvk.unabridged.ui.pages.SolidButton

/** Choosing a store, then waiting for the listener to finish on Amazon's page in their browser. */
@Composable
fun SignInPage(audible: Audible, inside: PaddingValues, onBack: () -> Unit, onSignedIn: () -> Unit) {
    val account by audible.account.collectAsStateWithLifecycle()
    val signIn by audible.signIn.collectAsStateWithLifecycle()
    val activity = LocalActivity.current ?: return
    LaunchedEffect(account) { if (account is Account.SignedIn) onSignedIn() }
    when (val step = signIn) {
        SignIn.Idle -> ChooseStore(audible, activity, inside, onBack)
        is SignIn.Waiting -> Waiting(audible, step, activity, inside, onBack)
        is SignIn.Connecting -> Plain(inside, onBack) {
            Text("Connecting to Audible in ${step.store.name}", Type.section, Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            Text("Almost there.", Type.body, color = LocalPageColors.current.soft)
        }
    }
}

@Composable
private fun ChooseStore(audible: Audible, activity: Activity, inside: PaddingValues, onBack: () -> Unit) {
    var code by rememberSaveable { mutableStateOf(audible.suggestedStore.code) }
    val top = PaddingValues(top = inside.calculateTopPadding(), bottom = 12.dp)
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize()) {
        LazyColumn(Modifier.weight(1f), contentPadding = top) {
            item { SettingsTitle("Sign in to Audible", onBack) }
            item {
                Text(
                    "You sign in on Amazon's own page in your browser. Unabridged never sees your password.",
                    Type.body,
                    Modifier.padding(horizontal = 20.dp),
                    LocalPageColors.current.soft,
                )
            }
            item { Text("Your Audible store", Type.section, Modifier.padding(start = 20.dp, end = 20.dp, top = 24.dp, bottom = 8.dp)) }
            items(audible.stores, key = { it.code }) { StoreRow(it, it.code == code) { code = it.code } }
        }
        Box(Modifier.padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = inside.calculateBottomPadding())) {
            SolidButton("Open Amazon to sign in") {
                audible.stores.find { it.code == code }?.let { audible.startSignIn(activity, it) }
            }
        }
    }
}

@Composable
private fun StoreRow(store: Store, chosen: Boolean, onChoose: () -> Unit) = Row(
    Modifier.fillMaxWidth().pressable(role = Role.RadioButton, pressedScale = 0.98f, onClick = onChoose)
        .semantics { selected = chosen }.heightIn(min = 48.dp).padding(horizontal = 20.dp),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Text(store.name, Type.button, color = if (chosen) colors.accent else colors.ink)
    if (chosen) Icon(R.drawable.ic_tick, colors.accent, 22.dp)
}

@Composable
private fun Waiting(audible: Audible, step: SignIn.Waiting, activity: Activity, inside: PaddingValues, onBack: () -> Unit) =
    Plain(inside, onBack) {
        val soft = LocalPageColors.current.soft
        Text("Finish signing in on Amazon's page", Type.section)
        Text(
            "After you sign in, Amazon shows a page that says it can't be found. That is expected. " +
                "Tap “Page not found? Tap to finish signing in” at the edge of it to come back.",
            Type.body,
            color = soft,
        )
        step.problem?.let {
            Text(it.inWords(), Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.accent)
        }
        SolidButton("Open Amazon again") { audible.reopenSignIn(activity) }
        QuietButton("Cancel") { audible.cancelSignIn() }

        Text("Nothing to tap on that page?", Type.section, Modifier.padding(top = 20.dp))
        Text("Copy the address of the page that can't be found, and paste it here.", Type.body, color = soft)
        val address = rememberTextFieldState()
        AddressField(address)
        QuietButton("Continue") { if (address.text.isNotBlank()) audible.finishSignIn(address.text.trim().toString()) }
    }

@Composable
private fun AddressField(address: TextFieldState) {
    val colors = LocalPageColors.current
    BasicTextField(
        address,
        Modifier.fillMaxWidth().background(colors.fill, RoundedCornerShape(20.dp)).heightIn(min = 52.dp)
            .padding(horizontal = 18.dp, vertical = 14.dp).semantics { contentDescription = "Page address" },
        textStyle = Type.row.copy(color = colors.ink),
        lineLimits = TextFieldLineLimits.SingleLine,
        cursorBrush = SolidColor(colors.accent),
        decorator = { field ->
            if (address.text.isEmpty()) Text("https://www.amazon…", Type.row, color = colors.soft, maxLines = 1)
            field()
        },
    )
}

@Composable
private fun Plain(inside: PaddingValues, onBack: () -> Unit, content: @Composable () -> Unit) =
    LazyColumn(Modifier.widthIn(max = 560.dp).fillMaxSize().imePadding(), contentPadding = inside) {
        item { SettingsTitle("Sign in to Audible", onBack) }
        item { Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(12.dp)) { content() } }
    }
