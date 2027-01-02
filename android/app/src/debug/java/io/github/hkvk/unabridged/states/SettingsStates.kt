package io.github.hkvk.unabridged.states

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.Appearance
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Sharing
import io.github.hkvk.unabridged.audible.SoundQuality
import io.github.hkvk.unabridged.audible.Store
import io.github.hkvk.unabridged.audible.bridge.BadgeStyle
import io.github.hkvk.unabridged.audible.bridge.ButtonStyle
import io.github.hkvk.unabridged.audible.bridge.DiscordChoices
import io.github.hkvk.unabridged.audible.bridge.DiscordStatus
import io.github.hkvk.unabridged.audible.bridge.ProgressMode
import io.github.hkvk.unabridged.audible.bridge.ThirdLine
import io.github.hkvk.unabridged.feedback.Answer
import io.github.hkvk.unabridged.feedback.Conversation
import io.github.hkvk.unabridged.feedback.Outcome
import io.github.hkvk.unabridged.feedback.Sent
import io.github.hkvk.unabridged.readalong.NameEnrichment
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.theme.Accent
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.settings.AboutGroup
import io.github.hkvk.unabridged.ui.settings.AccountGroup
import io.github.hkvk.unabridged.ui.settings.AppearanceGroup
import io.github.hkvk.unabridged.ui.settings.ConversationPage
import io.github.hkvk.unabridged.ui.settings.DiscordGroup
import io.github.hkvk.unabridged.ui.settings.DownloadedBook
import io.github.hkvk.unabridged.ui.settings.DownloadedBooksPage
import io.github.hkvk.unabridged.ui.settings.DownloadsGroup
import io.github.hkvk.unabridged.ui.settings.FeedbackPage
import io.github.hkvk.unabridged.ui.settings.NotificationsGroup
import io.github.hkvk.unabridged.ui.settings.ReadAlongGroup
import io.github.hkvk.unabridged.ui.settings.SettingsTitle
import io.github.hkvk.unabridged.ui.settings.WhatsNewPage
import io.github.hkvk.unabridged.ui.settings.YourFeedbackPage
import io.github.hkvk.unabridged.ui.settings.languageRows
import io.github.hkvk.unabridged.ui.settings.summed
import io.github.hkvk.unabridged.ui.sheet.DiscordSheet
import io.github.hkvk.unabridged.ui.sheet.QualitySheet
import io.github.hkvk.unabridged.ui.sheet.QuestionSheet
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.forSheet
import io.github.hkvk.unabridged.ui.sheet.removeDownload

private val inside = PaddingValues(top = 56.dp, bottom = 48.dp)
private val signedIn = Account.SignedIn("Sample Listener", Store("in", "India"))
private val kept = List(4) { DownloadedBook("made-up-$it", madeUpShelf.books[it].title, (620L - it * 130) * 1_000_000) }

private val madeUpFeedback = listOf(
    Conversation(
        "made-up-1", listOf(Sent(1_798_000_000_000, "Could you add a sort by series in the library?")),
        listOf(Answer(1, "2026-12-29T10:00:00Z", "Good idea. It’s in the next version.")),
    ),
    Conversation("made-up-2", listOf(Sent(1_797_000_000_000, "The finished mark doesn’t stay after I close the app.")), done = true),
)

/** The settings, where every switch works but changes nothing real. */
val settingsStates: Map<String, @Composable () -> Unit> = mapOf(
    "settings" to { MadeUpSettings(signedIn) },
    "settings-signed-out" to { MadeUpSettings(Account.SignedOut) },
    "settings-audible-signed-out" to { MadeUpSettings(signedIn, signedOutByAudible = true) },
    "downloads" to { DownloadedBooksPage(kept, {}, {}, inside) },
    "downloads-none" to { DownloadedBooksPage(emptyList(), {}, {}, inside) },
    "downloads-remove" to { Removing() },
    "sound-quality" to { ChoosingQuality() },
    "discord" to { SharingOnDiscord() },
    "whats-new" to { WhatsNewPage(LocalContext.current.app.assets, {}, {}, inside) },
    "feedback" to { FeedbackPage(1f, { Outcome.Done(true) }, {}, inside) },
    "your-feedback" to { YourFeedbackPage(madeUpFeedback, {}, {}, inside) },
    "conversation" to { ConversationPage(madeUpFeedback[0], {}, { null }, inside) },
)

private val madeUpSpeech = SpeechModel.all.associateWith { model ->
    if (SpokenLanguage.Malayalam in model.languages) ModelState.Ready else ModelState.Missing()
}

@Composable
private fun MadeUpSettings(account: Account, signedOutByAudible: Boolean = false) {
    var appearance by remember { mutableStateOf(Appearance.Auto) }
    var look by remember { mutableStateOf(ReadingLook()) }
    var wifiOnly by remember { mutableStateOf(true) }
    var sleepTimer by remember { mutableStateOf(true) }
    val context = LocalContext.current
    LazyColumn(contentPadding = inside) {
        item { SettingsTitle("Settings") {} }
        item { AccountGroup(account, signedOutByAudible, {}, {}, {}) }
        item { AppearanceGroup(appearance, { appearance = it }, Appearance.Auto, {}, Accent.Ember) {} }
        item {
            ReadAlongGroup(
                look,
                { look = it },
                {},
                NameEnrichment.Online,
                {},
                languageRows(
                    madeUpSpeech,
                    listOf(SpokenLanguage.Malayalam),
                    { it.models.first() },
                    onAdd = { _, _ -> },
                    onGoOn = {},
                    onDelete = { _, _ -> },
                ),
            )
        }
        item { DownloadsGroup(wifiOnly, { wifiOnly = it }, SoundQuality.High, {}, summed(kept, context)) {} }
        item { NotificationsGroup(sleepTimer) { sleepTimer = !sleepTimer } }
        item { DiscordGroup(madeUpSharing, false, {}, {}, {}) }
        item { AboutGroup("0.1.0", true, {}, {}, {}, {}, {}, conversations = 2, unread = 1) }
    }
}

@Composable
private fun ChoosingQuality() {
    var quality by remember { mutableStateOf(SoundQuality.High) }
    MadeUpSettings(signedIn)
    QualitySheet(rememberSheet(Sheet.Quality), quality, LocalPageColors.current.forSheet()) { quality = it }
}

private val madeUpSharing = Sharing(
    DiscordChoices(true, BadgeStyle.LIGHT, ProgressMode.CHAPTER, ThirdLine.CHAPTER, ButtonStyle.APP_ONLY, true, emptyList()),
    DiscordStatus("Sample Listener", signingIn = false, connecting = false, needsSignIn = false, problem = null),
)

@Composable
private fun SharingOnDiscord() {
    var choices by remember { mutableStateOf(madeUpSharing.choices) }
    MadeUpSettings(signedIn)
    DiscordSheet(rememberSheet(Sheet.Discord), null, choices, "Sample Listener", LocalPageColors.current.forSheet(), { choices = it }) {}
}

@Composable
private fun Removing() {
    val sheet = rememberSheet(Sheet.Question)
    DownloadedBooksPage(kept, {}, {}, inside)
    QuestionSheet(sheet, removeDownload(kept[0].title, arrived = true) {}, LocalPageColors.current.forSheet())
}
