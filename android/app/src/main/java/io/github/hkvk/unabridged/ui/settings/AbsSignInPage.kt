package io.github.hkvk.unabridged.ui.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.audiobookshelf.AbsManager
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsException
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsServerStatus
import io.github.hkvk.unabridged.audiobookshelf.serverHostKey
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import kotlinx.coroutines.launch

/** Two-step Audiobookshelf connection flow: verify server address, then sign in. */
@Composable
fun AbsSignInPage(
    abs: AbsManager,
    inside: PaddingValues,
    onBack: () -> Unit,
    onDone: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    val colors = LocalPageColors.current
    var address by remember { mutableStateOf("") }
    var probed by remember { mutableStateOf<AbsServerStatus?>(null) }
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var working by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    BackHandler(enabled = probed != null) {
        probed = null
        password = ""
        error = null
    }

    fun submitProbe() {
        if (working) return
        val trimmed = address.trim()
        if (trimmed.isEmpty()) {
            error = "Enter your server address."
            return
        }
        working = true
        error = null
        scope.launch {
            try {
                probed = abs.probe(trimmed)
            } catch (e: AbsException) {
                error = e.userMessage("Couldn't reach that server.")
            } finally {
                working = false
            }
        }
    }

    fun submitSignIn(status: AbsServerStatus) {
        if (working) return
        val user = username.trim()
        if (user.isEmpty()) {
            error = "Enter your username."
            return
        }
        working = true
        error = null
        scope.launch {
            try {
                abs.signIn(status.serverUrl, user, password)
                password = ""
                onDone()
            } catch (e: AbsException) {
                error = e.userMessage("Couldn't sign in.")
            } finally {
                working = false
            }
        }
    }

    Column(
        Modifier
            .widthIn(max = 560.dp)
            .fillMaxSize()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(inside),
    ) {
        SettingsTitle(if (probed == null) "Connect Audiobookshelf" else "Sign in") {
            if (probed != null) {
                probed = null
                password = ""
                error = null
            } else {
                onBack()
            }
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val status = probed
            if (status == null) {
                Text("Server address", Type.body, color = colors.ink)
                InputField(
                    value = address,
                    onValueChange = {
                        address = it
                        error = null
                    },
                    placeholder = "books.example.com",
                    keyboardType = KeyboardType.Uri,
                    imeAction = ImeAction.Done,
                    onImeAction = ::submitProbe,
                )
                Text(
                    "The address you open Audiobookshelf with in your browser.",
                    Type.caption,
                    color = colors.soft,
                )
                if (error != null) {
                    Text(error.orEmpty(), Type.body, color = colors.accent)
                }
                Spacer(Modifier.height(12.dp))
                SolidButton(if (working) "Checking…" else "Continue", onClick = ::submitProbe)
            } else {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .padding(vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column {
                        Text(serverHostKey(status.serverUrl), Type.body, color = colors.ink)
                        Text("Audiobookshelf server ${status.version}", Type.caption, color = colors.soft)
                    }
                }
                if (status.isHttp) {
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .background(colors.fill, RoundedCornerShape(16.dp))
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text("Unencrypted connection (http)", Type.body, color = colors.accent)
                        Text(
                            "Your password will be sent without HTTPS. Only continue on a private network you trust (like Tailscale or home Wi-Fi).",
                            Type.caption,
                            color = colors.soft,
                        )
                    }
                }
                Text("Username", Type.body, color = colors.ink)
                InputField(
                    value = username,
                    onValueChange = {
                        username = it
                        error = null
                    },
                    placeholder = "username",
                    keyboardType = KeyboardType.Text,
                    imeAction = ImeAction.Next,
                    onImeAction = { focus.moveFocus(FocusDirection.Down) },
                )
                Spacer(Modifier.height(4.dp))
                Text("Password", Type.body, color = colors.ink)
                InputField(
                    value = password,
                    onValueChange = {
                        password = it
                        error = null
                    },
                    placeholder = "password",
                    keyboardType = KeyboardType.Password,
                    password = true,
                    imeAction = ImeAction.Done,
                    onImeAction = { submitSignIn(status) },
                )
                Text(
                    "Your password goes only to this server. Unabridged doesn’t keep it.",
                    Type.caption,
                    color = colors.soft,
                )
                if (error != null) {
                    Text(error.orEmpty(), Type.body, color = colors.accent)
                }
                Spacer(Modifier.height(12.dp))
                SolidButton(if (working) "Signing in…" else "Sign in", onClick = { submitSignIn(status) })
            }
        }
    }
}

private fun AbsException.userMessage(fallback: String): String = when (this) {
    is AbsException.Offline -> "Couldn't reach the server. Check the address and connection."
    is AbsException.Unauthorized -> reason.replaceFirstChar(Char::uppercase)
    is AbsException.CleartextRefused -> "Refused an insecure connection to $host."
    is AbsException.NotAudiobookshelf -> "That address didn't answer like an Audiobookshelf server."
    is AbsException.Http -> "Server returned $status${if (detail.isNotBlank()) ": $detail" else "."}"
    is AbsException.InvalidUrl -> reason.replaceFirstChar(Char::uppercase)
    is AbsException.Vault -> reason.replaceFirstChar(Char::uppercase)
    is AbsException.Other -> reason.replaceFirstChar(Char::uppercase)
}.ifBlank { fallback }

@Composable
internal fun InputField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    keyboardType: KeyboardType,
    password: Boolean = false,
    imeAction: ImeAction = ImeAction.Done,
    onImeAction: () -> Unit = {},
    /** What a password manager may fill in. */
    fills: ContentType? = null,
) {
    val colors = LocalPageColors.current
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        textStyle = Type.body.copy(color = colors.ink),
        cursorBrush = SolidColor(colors.accent),
        visualTransformation = if (password) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.None,
            autoCorrectEnabled = false,
            keyboardType = keyboardType,
            imeAction = imeAction,
        ),
        keyboardActions = KeyboardActions(
            onNext = { onImeAction() },
            onDone = { onImeAction() },
        ),
        modifier = Modifier
            .semantics { if (fills != null) contentType = fills }
            .fillMaxWidth()
            .background(colors.fill, RoundedCornerShape(16.dp))
            .padding(horizontal = 16.dp, vertical = 16.dp),
        decorationBox = { inner ->
            if (value.isEmpty()) Text(placeholder, Type.body, color = colors.soft.copy(alpha = 0.7f))
            inner()
        },
    )
}
