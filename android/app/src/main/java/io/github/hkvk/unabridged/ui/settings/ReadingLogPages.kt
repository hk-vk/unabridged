package io.github.hkvk.unabridged.ui.settings

import android.content.Context
import android.net.Uri
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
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
import io.github.hkvk.unabridged.audible.bridge.BookOn
import io.github.hkvk.unabridged.audible.bridge.LogChoices
import io.github.hkvk.unabridged.audible.bridge.LogState
import io.github.hkvk.unabridged.audible.bridge.LoggedBook
import io.github.hkvk.unabridged.audible.bridge.Standing
import io.github.hkvk.unabridged.audible.bridge.Tracker
import io.github.hkvk.unabridged.audible.bridge.TrackerBook
import io.github.hkvk.unabridged.audible.bridge.goodreadsList
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.readinglog.shelfBooks
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.QuietButton
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.sheet.SheetState
import io.github.hkvk.unabridged.ui.sheet.disconnectTracker
import java.io.IOException
import java.time.LocalDate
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

@get:DrawableRes
private val Tracker.logo: Int
    get() = when (this) {
        Tracker.HARDCOVER -> R.drawable.logo_hardcover
        Tracker.LITERAL -> R.drawable.logo_literal
        Tracker.NEO_DB -> R.drawable.logo_neodb
        Tracker.BOOK_ORBIT -> R.drawable.logo_bookorbit
    }

/** Literal's logo has one color, which has to show on a dark page too. The others keep theirs. */
private val Tracker.tint: Color?
    @Composable get() = if (this == Tracker.LITERAL) LocalPageColors.current.ink else null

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
    val unsure = state.books.count { it.needsALook }
    val signedOut = connected.find { it.needsSignIn }
    return when {
        connected.isEmpty() -> "Keep your book tracker up to date as you listen"
        signedOut != null -> "${signedOut.tracker.title} needs you to sign in again"
        unsure == 1 -> "1 book needs a look"
        unsure > 1 -> "$unsure books need a look"
        else -> connected.joinToString { it.tracker.title }
    }
}

/** How many books are logged, and how many need the listener. */
fun booksNote(state: LogState): String {
    val off = state.books.count { !it.logged }
    val unsure = state.books.count { it.needsALook }
    return listOfNotNull(
        "${state.books.size - off} logged",
        if (off > 0) "$off switched off" else null,
        if (unsure > 0) "$unsure to look at" else null,
    ).joinToString(" · ")
}

/** Whether the trackers hear of a book, or null while there is no tracker to tell. */
fun isLogged(state: LogState?, id: String): Boolean? {
    if (state == null || state.trackers.none { it.user != null }) return null
    return state.books.none { it.id == id && !it.logged }
}

/** Where a book was found. Says what a tracker calls it when that may be another book. */
fun bookLogNote(book: LoggedBook): String {
    fun names(standing: Standing) = book.on.filter { it.standing == standing }.joinToString { it.tracker.title }
    val unsure = names(Standing.UNSURE)
    val found = names(Standing.FOUND)
    val absent = names(Standing.ABSENT)
    val theirs = book.on.singleOrNull()?.theirTitle
    return when {
        !book.logged -> "Not logged"
        unsure.isNotEmpty() -> "Not found for certain on $unsure"
        theirs != null && !theirs.equals(book.heard?.title, ignoreCase = true) -> "Found on $found as “$theirs”"
        found.isNotEmpty() -> "Found on $found"
        absent.isNotEmpty() -> "Not on $absent"
        else -> "Logged from when you next listen"
    }
}

/** What tells a book on a tracker from the others. */
fun bookNote(book: TrackerBook): String {
    val length = book.audioSeconds?.let { spokenTime(it.toLong() * 1000) } ?: book.pages?.let { "$it pages" }
    return listOfNotNull(book.author.ifBlank { null }, length).joinToString(" · ")
}

/** What a tracker takes a book for, so a wrong one stands out. */
fun matchNote(on: BookOn): String = when (on.standing) {
    Standing.FOUND -> on.theirTitle?.let { "Matched to “$it”" } ?: "Matched"
    Standing.UNSURE -> "Not found for certain"
    Standing.ABSENT -> "You said it isn’t there"
}

/** Waits for the listener to say which book it is on a tracker. */
private val LoggedBook.needsALook: Boolean get() = logged && on.any { it.standing == Standing.UNSURE }

@Composable
fun ReadingLogGroup(state: LogState, onOpen: () -> Unit) {
    val connected = state.trackers.filter { it.user != null }.map { it.tracker }
    val label = if (connected.isEmpty()) "Connect a book tracker" else "Book trackers"
    SettingsGroup("Reading log", listOf({
        RowFrame(R.drawable.ic_bookmark, label, logNote(state), null, Modifier.pressable(pressedScale = 0.98f, onClick = onOpen)) {
            TrackerLogos(connected)
            Onward()
        }
    }))
}

/** The logo of [tracker] on a round ground of its own. */
@Composable
fun TrackerLogo(tracker: Tracker, modifier: Modifier = Modifier) =
    Box(modifier.size(24.dp).background(LocalPageColors.current.raised, CircleShape), Alignment.Center) { Icon(tracker.logo, tracker.tint, 15.dp) }

/** The logos of [trackers], each a little over the one before it. */
@Composable
private fun TrackerLogos(trackers: List<Tracker>) {
    val colors = LocalPageColors.current
    // The color the row has on the page, so each logo is cut out of the one under it.
    val ground = colors.fill.compositeOver(colors.page)
    Row(horizontalArrangement = Arrangement.spacedBy((-8).dp)) {
        for (tracker in trackers) {
            TrackerLogo(tracker, Modifier.background(ground, CircleShape).padding(2.dp))
        }
    }
}

@Composable
internal fun ReadingLogScreen(app: UnabridgedApp, motion: SettingsMotion, sheet: SheetState, inside: PaddingValues) {
    val state by app.readingLog.state.collectAsStateWithLifecycle()
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var saved by remember { mutableStateOf<String?>(null) }
    val books = remember(shelf) { shelfBooks(shelf?.books.orEmpty()) }
    val file = rememberLauncherForActivityResult(CreateDocument("text/csv")) { uri ->
        if (uri != null) scope.launch {
            saved = if (write(context, uri, goodreadsList(books, LocalDate.now().toString()))) "Saved. Import it on the website of Goodreads or StoryGraph" else "It couldn’t be saved there"
        }
    }
    ReadingLogPage(
        state ?: return, saved,
        onBack = motion::back,
        onConnect = { motion.open(SettingsScreen.Tracker, it.name) },
        onDisconnect = { sheet.ask(disconnectTracker(it.title) { app.readingLog.disconnect(it) }) },
        onChoose = app.readingLog::choose,
        onBooks = { motion.open(SettingsScreen.LoggedBooks) },
        onSaveList = { if (books.isEmpty()) saved = "There are no books you started or finished yet" else file.launch(LIST_NAME) },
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

/** [end] says what a tap does, or that it is connected. */
@Composable
private fun TrackerRow(tracker: Tracker, note: String, @DrawableRes end: Int, onClick: () -> Unit) {
    val colors = LocalPageColors.current
    RowFrame(tracker.logo, tracker.title, note, null, Modifier.pressable(pressedScale = 0.98f, onClick = onClick), tracker.tint) {
        Icon(end, if (end == R.drawable.ic_plus) colors.soft else colors.accent, 20.dp)
    }
}

@Composable
private fun Onward() = Icon(R.drawable.ic_chevron_down, LocalPageColors.current.soft, 16.dp, Modifier.rotate(-90f))

@Composable
fun ReadingLogPage(
    state: LogState,
    saved: String?,
    onBack: () -> Unit,
    onConnect: (Tracker) -> Unit,
    onDisconnect: (Tracker) -> Unit,
    onChoose: (LogChoices) -> Unit,
    onBooks: () -> Unit,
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
                one.needsSignIn -> TrackerRow(one.tracker, "Sign in again", R.drawable.ic_account) { onConnect(one.tracker) }
                user != null -> TrackerRow(one.tracker, "Connected as $user. Tap to disconnect", R.drawable.ic_tick) { onDisconnect(one.tracker) }
                else -> TrackerRow(one.tracker, one.tracker.about, R.drawable.ic_plus) { onConnect(one.tracker) }
            }
        }
    })
    if (state.trackers.any { it.user != null }) {
        val choices = state.choices
        SettingsGroup("What to send", listOf(
            { SwitchRow(R.drawable.ic_library, "Books you start and finish", choices.status) { onChoose(choices.copy(status = !choices.status)) } },
            { SwitchRow(R.drawable.ic_clock, "How far you are", choices.progress) { onChoose(choices.copy(progress = !choices.progress)) } },
        ))
    }
    if (state.books.isNotEmpty()) SettingsGroup("Your books", listOf({
        SettingsRow(R.drawable.ic_library, "Choose what to log", note = booksNote(state), onClick = onBooks)
    }))
    SettingsGroup("Goodreads and StoryGraph", listOf({
        SettingsRow(R.drawable.ic_download, "Save a list to import", note = saved ?: "They don’t let apps update them, but both can import your books from a file", onClick = onSaveList)
    }))
}

@Composable
internal fun LoggedBooksScreen(app: UnabridgedApp, motion: SettingsMotion, inside: PaddingValues) {
    val state by app.readingLog.state.collectAsStateWithLifecycle()
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val titles = remember(shelf) { shelf?.books.orEmpty().associate { it.id to it.title } }
    LoggedBooksPage(
        state ?: return, titles,
        onBack = motion::back,
        onLog = { id, logged -> app.readingLog.keepPrivate(id, !logged) },
        onWhichBook = { tracker, id -> motion.open(SettingsScreen.WhichBook, "${tracker.name} $id") },
        inside,
    )
}

/** Every book in the log, with one switch for all trackers. [titles] are of the books on the shelf, by ID. */
@Composable
fun LoggedBooksPage(
    state: LogState,
    titles: Map<String, String>,
    onBack: () -> Unit,
    onLog: (id: String, logged: Boolean) -> Unit,
    onWhichBook: (Tracker, String) -> Unit,
    inside: PaddingValues,
) = Column(Modifier.widthIn(max = 560.dp).fillMaxSize().verticalScroll(rememberScrollState()).padding(inside)) {
    var openBook by rememberSaveable { mutableStateOf<String?>(null) }
    SettingsTitle("Your books", onBack)
    Text(
        "No tracker hears of a book that is switched off. Tap a book to fix a wrong match.",
        Type.body, Modifier.padding(start = 20.dp, end = 20.dp, bottom = 16.dp), LocalPageColors.current.soft,
    )
    SettingsGroup(null, buildList {
        for (book in state.books) {
            val title = book.heard?.title ?: titles[book.id] ?: "A book that isn’t in your library now"
            val isOpen = book.logged && book.on.size > 1 && openBook == book.id
            add {
                BookRow(title, bookLogNote(book), book.logged, { onLog(book.id, !book.logged) }, when {
                    !book.logged || book.on.isEmpty() -> null
                    // With one tracker there is nothing to choose first.
                    book.on.size == 1 -> ({ onWhichBook(book.on.single().tracker, book.id) })
                    else -> ({ openBook = if (isOpen) null else book.id })
                })
            }
            if (isOpen) for (on in book.on) add {
                RowFrame(on.tracker.logo, on.tracker.title, matchNote(on), null, Modifier.pressable(pressedScale = 0.98f) { onWhichBook(on.tracker, book.id) }.padding(start = 20.dp), on.tracker.tint) { Onward() }
            }
        }
    })
}

/** A book with a switch of its own, next to what a tap on its name opens. */
@Composable
private fun BookRow(title: String, note: String, logged: Boolean, onLog: () -> Unit, onOpen: (() -> Unit)?) =
    RowFrame(R.drawable.ic_library, title, note, null, if (onOpen == null) Modifier else Modifier.pressable(pressedScale = 0.98f, onClick = onOpen)) {
        Switch(logged, Modifier.toggles(logged, onLog).semantics { contentDescription = "Log $title" })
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
        onDisconnect = if (one?.user == null) null else ({
            log.disconnect(tracker)
            motion.back()
        }),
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
    /** Null when it isn't connected. */
    onDisconnect: (() -> Unit)?,
    onBack: () -> Unit,
    onBrowser: suspend (server: String) -> Unit,
    onSignIn: suspend (name: String, secret: String) -> Unit,
    inside: PaddingValues,
) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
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
            if (tracker == Tracker.LITERAL) QuietButton("Open literal.club") {
                if (!openInBrowser(context, "https://literal.club")) problem = connectProblem(tracker, Problem.NoBrowser)
            }
            if (tracker != Tracker.HARDCOVER) {
                val isServer = tracker != Tracker.LITERAL
                Text(if (isServer) "Server address" else "Email", Type.body)
                InputField(
                    name, { name = it },
                    placeholder = if (isServer) "books.example.com" else "you@example.com",
                    keyboardType = if (isServer) KeyboardType.Uri else KeyboardType.Email,
                    imeAction = if (inBrowser) ImeAction.Done else ImeAction.Next,
                    onImeAction = { if (inBrowser) submit() else focus.moveFocus(FocusDirection.Down) },
                    fills = if (isServer) null else ContentType.Username + ContentType.EmailAddress,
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
                    fills = if (isKey) null else ContentType.Password,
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
        if (onDisconnect != null) SettingsGroup("Done with ${tracker.title}?", listOf({
            SettingsRow(R.drawable.ic_cancel, "Disconnect", note = "What was logged there stays", onClick = onDisconnect)
        }))
    }
}

private fun howToConnect(tracker: Tracker) = when (tracker) {
    Tracker.HARDCOVER -> "You sign in on Hardcover’s own page. It lets Unabridged see and change your library there, but not your password."
    Tracker.LITERAL -> "Literal has no sign-in page for apps, so you sign in here with your email and password. New there, or usually sign in another way? Create an account or set a password on literal.club, then come back here."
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
    val book = state?.books?.find { it.id == id }
    val found = book?.takeIf { it.logged }?.heard?.let { heard ->
        heard to book.on.find { it.tracker == tracker }
    }
    // Stays there while the page slides away, once the question is answered.
    var last by remember { mutableStateOf(found) }
    LaunchedEffect(found) { if (found != null) last = found }
    LaunchedEffect(state != null, found == null, layer.isOpen) { if (state != null && found == null && layer.isOpen) motion.back() }
    val (heard, on) = found ?: last ?: return
    if (tracker == null) return
    WhichBookPage(
        tracker, heard.title, bookNote(TrackerBook("", null, heard.title, heard.author, heard.lengthMs / 1000u, null)), on?.theirTitle,
        onSearch = { log.candidates(tracker, id, it) },
        onChoose = {
            log.chooseMatch(tracker, id, it)
            motion.back()
        },
        onLeaveOut = {
            log.leaveOut(tracker, id)
            motion.back()
        },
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
    /** What the tracker calls the book it takes this one for. */
    now: String?,
    onSearch: suspend (words: String) -> List<TrackerBook>,
    onChoose: (TrackerBook) -> Unit,
    onLeaveOut: () -> Unit,
    onBack: () -> Unit,
    inside: PaddingValues,
) {
    val soft = LocalPageColors.current.soft
    var words by rememberSaveable { mutableStateOf("") }
    var searched by rememberSaveable { mutableStateOf("") }
    // Asking for the same again is worth it once there is a connection.
    var tries by remember { mutableStateOf(0) }
    var books by remember { mutableStateOf<List<TrackerBook>?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    // BookOrbit only has the listener's own books, and finds them by itself.
    val searches = tracker != Tracker.BOOK_ORBIT
    LaunchedEffect(searched, tries) {
        if (!searches) return@LaunchedEffect
        books = null
        problem = null
        try {
            books = onSearch(searched)
        } catch (error: AudibleException) {
            problem = when (error.problem) {
                Problem.Offline -> "${tracker.title} can’t be reached. Check your connection."
                Problem.SignedOut -> "${tracker.title} needs you to sign in again."
                else -> "${tracker.title} didn’t answer. Try again later."
            }
        }
    }
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(inside)) {
        SettingsTitle(if (searches) "Which book is it?" else "Logged on ${tracker.title}", onBack)
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(4.dp)) {
            Text(title, Type.section)
            if (note.isNotEmpty()) Text(note, Type.body, color = soft)
            if (now != null) Text("${tracker.title} has it as “$now”.", Type.body)
        }
        if (searches) Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 16.dp), Arrangement.spacedBy(12.dp)) {
            InputField(words, { words = it }, "Search ${tracker.title}", KeyboardType.Text, onImeAction = {
                searched = words.trim()
                tries++
            })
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
        SettingsGroup(if (searches) "None of these?" else "Wrong book?", listOf({
            SettingsRow(R.drawable.ic_cancel, "It isn’t on ${tracker.title}", note = "${tracker.title} then hears nothing of this book. Your other trackers still do", onClick = onLeaveOut)
        }))
    }
}
