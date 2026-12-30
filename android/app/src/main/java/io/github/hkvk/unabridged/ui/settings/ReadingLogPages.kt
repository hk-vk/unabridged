package io.github.hkvk.unabridged.ui.settings

import android.content.Context
import android.net.Uri
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.BrowserSignIn
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.bridge.LogChoices
import io.github.hkvk.unabridged.audible.bridge.LogState
import io.github.hkvk.unabridged.audible.bridge.Tracker
import io.github.hkvk.unabridged.audible.bridge.TrackerBook
import io.github.hkvk.unabridged.audible.bridge.goodreadsList
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.readinglog.shelfBooks
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.sheet.SheetState
import io.github.hkvk.unabridged.ui.sheet.disconnectTracker
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val NEODB = "neodb.social"
private const val LIST_NAME = "unabridged-books.csv"

val Tracker.title: String
    get() = when (this) {
        Tracker.HARDCOVER -> "Hardcover"
        Tracker.LITERAL -> "Literal"
        Tracker.NEO_DB -> "NeoDB"
        Tracker.BOOK_ORBIT -> "BookOrbit"
    }

/** What a tracker is, for someone who doesn't know it. */
private val Tracker.about: String
    get() = when (this) {
        Tracker.HARDCOVER -> "Book tracker at hardcover.app"
        Tracker.LITERAL -> "Book club and tracker at literal.club"
        Tracker.NEO_DB -> "Free tracker that runs on many servers"
        Tracker.BOOK_ORBIT -> "Your own library server"
    }

/** What the settings say about the log at a glance. The first thing that needs the listener wins. */
fun logNote(state: LogState): String {
    val connected = state.trackers.filter { it.user != null }
    val unsure = connected.flatMap { it.unmatched }.distinctBy { it.id }.size
    val signedOut = connected.find { it.needsSignIn }
    return when {
        connected.isEmpty() -> "Keep your book tracker up to date as you listen"
        signedOut != null -> "${signedOut.tracker.title} needs you to sign in again"
        unsure == 1 -> "1 book needs a look"
        unsure > 1 -> "$unsure books need a look"
        else -> connected.joinToString { it.tracker.title }
    }
}

/** What tells a book on a tracker from the others. */
fun bookNote(book: TrackerBook): String {
    val length = book.audioSeconds?.let { spokenTime(it.toLong() * 1000) } ?: book.pages?.let { "$it pages" }
    return listOfNotNull(book.author.ifBlank { null }, length).joinToString(" · ")
}

@Composable
fun ReadingLogGroup(state: LogState, onOpen: () -> Unit) {
    val label = if (state.trackers.any { it.user != null }) "Book trackers" else "Connect a book tracker"
    SettingsGroup("Reading log", listOf({ SettingsRow(R.drawable.ic_bookmark, label, note = logNote(state), onClick = onOpen) }))
}

@Composable
internal fun ReadingLogScreen(app: UnabridgedApp, motion: SettingsMotion, sheet: SheetState, inside: PaddingValues) {
    val state by app.readingLog.state.collectAsStateWithLifecycle()
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var saved by remember { mutableStateOf<String?>(null) }
    val file = rememberLauncherForActivityResult(CreateDocument("text/csv")) { uri ->
        if (uri != null) scope.launch {
            val books = shelfBooks(shelf?.books.orEmpty())
            saved = if (write(context, uri, goodreadsList(books))) "Saved. Import it on the website of Goodreads or StoryGraph" else "It couldn’t be saved there"
        }
    }
    val titles = remember(shelf) { shelf?.books.orEmpty().associate { it.id to it.title } }
    ReadingLogPage(
        state ?: return, titles, saved,
        onBack = motion::back,
        onConnect = { motion.open(SettingsScreen.Tracker, it.name) },
        onDisconnect = { sheet.ask(disconnectTracker(it.title) { app.readingLog.disconnect(it) }) },
        onChoose = app.readingLog::choose,
        onWhichBook = { tracker, id -> motion.open(SettingsScreen.WhichBook, "${tracker.name} $id") },
        onLogAgain = { app.readingLog.keepPrivate(it, false) },
        onSaveList = { file.launch(LIST_NAME) },
        inside,
    )
}

private suspend fun write(context: Context, to: Uri, text: String): Boolean = withContext(Dispatchers.IO) {
    try {
        context.contentResolver.openOutputStream(to)?.use { it.write(text.toByteArray()) } != null
    } catch (_: IOException) {
        false
    }
}

/** [titles] are of the books on the shelf, by ID. */
@Composable
fun ReadingLogPage(
    state: LogState,
    titles: Map<String, String>,
    saved: String?,
    onBack: () -> Unit,
    onConnect: (Tracker) -> Unit,
    onDisconnect: (Tracker) -> Unit,
    onChoose: (LogChoices) -> Unit,
    onWhichBook: (Tracker, String) -> Unit,
    onLogAgain: (String) -> Unit,
    onSaveList: () -> Unit,
    inside: PaddingValues,
) = Column(Modifier.widthIn(max = 560.dp).fillMaxSize().verticalScroll(rememberScrollState()).padding(inside)) {
    SettingsTitle("Reading log", onBack)
    Text(
        "As you listen, your tracker hears which book you’re on, how far you are and when you finish. It starts from when you connect.",
        Type.body, Modifier.padding(horizontal = 20.dp), LocalPageColors.current.soft,
    )
    SettingsGroup("Trackers", state.trackers.map { one ->
        {
            val user = one.user
            when {
                one.needsSignIn -> SettingsRow(R.drawable.ic_account, one.tracker.title, note = "Sign in again", onClick = { onConnect(one.tracker) })
                user != null -> SettingsRow(R.drawable.ic_tick, one.tracker.title, note = "Connected as $user", onClick = { onDisconnect(one.tracker) })
                else -> SettingsRow(R.drawable.ic_plus, one.tracker.title, note = one.tracker.about, onClick = { onConnect(one.tracker) })
            }
        }
    })
    val connected = state.trackers.filter { it.user != null }
    if (connected.isNotEmpty()) {
        val choices = state.choices
        SettingsGroup("What to send", listOf(
            { SwitchRow(R.drawable.ic_library, "Books you start and finish", choices.status) { onChoose(choices.copy(status = !choices.status)) } },
            { SwitchRow(R.drawable.ic_clock, "How far you are", choices.progress) { onChoose(choices.copy(progress = !choices.progress)) } },
        ))
    }
    val unsure = connected.flatMap { one -> one.unmatched.map { one.tracker to it } }
    if (unsure.isNotEmpty()) SettingsGroup("Which book is it?", unsure.map { (tracker, book) ->
        { SettingsRow(R.drawable.ic_search, book.title, note = "Not found for certain on ${tracker.title}", onClick = { onWhichBook(tracker, book.id) }) }
    })
    if (state.privateBooks.isNotEmpty()) SettingsGroup("Books you don’t log", state.privateBooks.map { id ->
        { SettingsRow(R.drawable.ic_cancel, titles[id] ?: "A book that isn’t in your library now", note = "Tap to log it again", onClick = { onLogAgain(id) }) }
    })
    SettingsGroup("Goodreads and StoryGraph", listOf({
        SettingsRow(R.drawable.ic_download, "Save a list to import", note = saved ?: "They don’t let apps update them, but both can import your books from a file", onClick = onSaveList)
    }))
}

@Composable
internal fun TrackerScreen(app: UnabridgedApp, motion: SettingsMotion, layer: SettingsLayer, inside: PaddingValues) {
    val log = app.readingLog
    val tracker = Tracker.entries.find { it.name == layer.conversationCode }
    val state by log.state.collectAsStateWithLifecycle()
    val browser by log.browser.collectAsStateWithLifecycle()
    val activity = LocalActivity.current
    // A sign-in that ended before this page was opened says nothing about this one.
    val before = remember { browser }
    val one = state?.trackers?.find { it.tracker == tracker }
    val connected = one?.user != null && !one.needsSignIn
    LaunchedEffect(connected, layer.isOpen) { if (connected && layer.isOpen) motion.back() }
    if (tracker == null) return LaunchedEffect(Unit) { motion.back() }
    ConnectTrackerPage(
        tracker,
        browser.takeIf { it !== before },
        onBack = motion::back,
        onBrowser = { server -> activity?.let { log.signIn(it, tracker, server) } },
        onSignIn = { name, secret -> if (tracker == Tracker.LITERAL) log.signInToLiteral(name, secret) else log.connectBookOrbit(name, secret) },
        inside,
    )
}

/** [onBrowser] opens the page of a tracker, and [onSignIn] signs in with what was typed here. Both throw an [AudibleException]. */
@Composable
fun ConnectTrackerPage(
    tracker: Tracker,
    browser: BrowserSignIn?,
    onBack: () -> Unit,
    onBrowser: suspend (server: String) -> Unit,
    onSignIn: suspend (name: String, secret: String) -> Unit,
    inside: PaddingValues,
) {
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    val soft = LocalPageColors.current.soft
    val inBrowser = tracker == Tracker.HARDCOVER || tracker == Tracker.NEO_DB
    var name by rememberSaveable { mutableStateOf(if (tracker == Tracker.NEO_DB) NEODB else "") }
    // Never saved, as it is a secret.
    var secret by remember { mutableStateOf("") }
    var working by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(browser) {
        problem = when (browser) {
            is BrowserSignIn.Failed -> connectProblem(tracker, browser.problem)
            BrowserSignIn.SaidNo -> "You didn’t allow it there, so nothing is connected."
            else -> null
        }
    }
    fun submit() {
        if (working) return
        problem = null
        working = true
        scope.launch {
            try {
                if (inBrowser) onBrowser(name) else onSignIn(name, secret)
            } catch (error: AudibleException) {
                problem = connectProblem(tracker, error.problem)
            } finally {
                working = false
            }
        }
    }
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(inside)) {
        SettingsTitle("Connect ${tracker.title}", onBack)
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(12.dp)) {
            Text(howToConnect(tracker), Type.body, color = soft)
            if (tracker != Tracker.HARDCOVER) {
                val isServer = tracker != Tracker.LITERAL
                Text(if (isServer) "Server address" else "Email", Type.body)
                InputField(
                    name, { name = it },
                    placeholder = if (isServer) "books.example.com" else "you@example.com",
                    keyboardType = if (isServer) KeyboardType.Uri else KeyboardType.Email,
                    imeAction = if (inBrowser) ImeAction.Done else ImeAction.Next,
                    onImeAction = { if (inBrowser) submit() else focus.moveFocus(FocusDirection.Down) },
                )
            }
            if (!inBrowser) {
                val isKey = tracker == Tracker.BOOK_ORBIT
                Text(if (isKey) "API key" else "Password", Type.body)
                InputField(
                    secret, { secret = it },
                    placeholder = if (isKey) "bok_…" else "password",
                    keyboardType = KeyboardType.Password,
                    password = true,
                    onImeAction = ::submit,
                )
                Text(
                    when {
                        !isKey -> "Your password goes only to Literal. Unabridged doesn’t keep it."
                        name.trim().startsWith("http://") -> "This address isn’t encrypted, so only connect on a network you trust, such as your home Wi-Fi."
                        else -> "The key is kept encrypted on this phone, and goes only to your server."
                    },
                    Type.caption, color = soft,
                )
            }
            problem?.let { Text(it, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.accent) }
            val ready = when {
                tracker == Tracker.HARDCOVER -> true
                inBrowser -> name.isNotBlank()
                else -> name.isNotBlank() && secret.isNotBlank()
            }
            SolidButton(if (working) "Connecting…" else if (inBrowser) "Continue in your browser" else "Connect") { if (ready) submit() }
        }
    }
}

private fun howToConnect(tracker: Tracker) = when (tracker) {
    Tracker.HARDCOVER -> "You sign in on Hardcover’s own page. It lets Unabridged see and change your library there, but not your password."
    Tracker.LITERAL -> "Literal has no sign-in page for apps, so you sign in here with your email and password."
    Tracker.NEO_DB -> "You sign in on your server’s own page. New books are shown to whoever you chose in your NeoDB settings."
    Tracker.BOOK_ORBIT -> "In BookOrbit, open Settings, then API keys, and make a key with read and write access. Books in your BookOrbit library then follow what you hear in Unabridged."
}

private fun connectProblem(tracker: Tracker, problem: Problem) = when (problem) {
    Problem.Offline -> if (tracker == Tracker.HARDCOVER || tracker == Tracker.LITERAL) "${tracker.title} can’t be reached. Check your connection."
    else "That server can’t be reached. Check the address and your connection."
    Problem.Busy -> "${tracker.title} is busy. Try again in a few minutes."
    Problem.SignedOut -> when (tracker) {
        Tracker.LITERAL -> "That email or password isn’t right."
        Tracker.BOOK_ORBIT -> "BookOrbit doesn’t accept that key. It may have expired, or keys may be off on that server."
        else -> "${tracker.title} didn’t accept the sign-in. Try again."
    }
    Problem.NotAvailable -> "That key can only read. Make one with read and write access."
    Problem.NoBrowser -> "This needs a browser on your phone."
    else -> if (tracker == Tracker.HARDCOVER || tracker == Tracker.LITERAL) "That didn’t work. Try again."
    else "That address didn’t answer like a ${tracker.title} server."
}

@Composable
internal fun WhichBookScreen(app: UnabridgedApp, motion: SettingsMotion, layer: SettingsLayer, inside: PaddingValues) {
    val log = app.readingLog
    val code = layer.conversationCode.orEmpty()
    val tracker = Tracker.entries.find { it.name == code.substringBefore(' ') }
    val id = code.substringAfter(' ')
    val state by log.state.collectAsStateWithLifecycle()
    val found = state?.trackers?.find { it.tracker == tracker }?.unmatched?.find { it.id == id }
    // Stays there while the page slides away, once the question is answered.
    var last by remember { mutableStateOf(found) }
    LaunchedEffect(found) { if (found != null) last = found }
    LaunchedEffect(state != null, found == null, layer.isOpen) { if (state != null && found == null && layer.isOpen) motion.back() }
    val book = found ?: last ?: return
    if (tracker == null) return
    WhichBookPage(
        tracker, book.title, bookNote(TrackerBook("", null, book.title, book.author, book.lengthMs / 1000u, null)),
        onSearch = { log.candidates(tracker, id, it) },
        onChoose = { log.chooseMatch(tracker, id, it) },
        onKeepPrivate = { log.keepPrivate(id, true) },
        onBack = motion::back,
        inside,
    )
}

/** Asks which book on [tracker] this is. [onSearch] looks for its title when there are no words, and throws an [AudibleException]. */
@Composable
fun WhichBookPage(
    tracker: Tracker,
    title: String,
    note: String,
    onSearch: suspend (words: String) -> List<TrackerBook>,
    onChoose: (TrackerBook) -> Unit,
    onKeepPrivate: () -> Unit,
    onBack: () -> Unit,
    inside: PaddingValues,
) {
    val soft = LocalPageColors.current.soft
    var words by rememberSaveable { mutableStateOf("") }
    var searched by rememberSaveable { mutableStateOf("") }
    var books by remember { mutableStateOf<List<TrackerBook>?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(searched) {
        books = null
        problem = null
        try {
            books = onSearch(searched)
        } catch (error: AudibleException) {
            problem = if (error.problem == Problem.Offline) "${tracker.title} can’t be reached. Check your connection." else "${tracker.title} didn’t answer. Try again later."
        }
    }
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(inside)) {
        SettingsTitle("Which book is it?", onBack)
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(4.dp)) {
            Text(title, Type.section)
            if (note.isNotEmpty()) Text(note, Type.body, color = soft)
        }
        Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 16.dp), Arrangement.spacedBy(12.dp)) {
            InputField(words, { words = it }, "Search ${tracker.title}", KeyboardType.Text, onImeAction = { searched = words.trim() })
            val found = books
            val says = when {
                problem != null -> problem
                found == null -> "Looking on ${tracker.title}…"
                found.isEmpty() -> "Nothing found. Try other words."
                else -> null
            }
            if (says != null) Text(says, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, soft)
        }
        books?.takeIf { it.isNotEmpty() }?.let { found ->
            SettingsGroup("On ${tracker.title}", found.map { book ->
                { SettingsRow(R.drawable.ic_library, book.title, note = bookNote(book).ifEmpty { null }, onClick = { onChoose(book) }) }
            })
        }
        SettingsGroup("None of these?", listOf({
            SettingsRow(R.drawable.ic_cancel, "Don’t log this book", note = "No tracker hears of it", onClick = onKeepPrivate)
        }))
    }
}
