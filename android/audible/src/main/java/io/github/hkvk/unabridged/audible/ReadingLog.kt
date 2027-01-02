package io.github.hkvk.unabridged.audible

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent
import androidx.core.net.toUri
import io.github.hkvk.unabridged.audible.bridge.BridgeException
import io.github.hkvk.unabridged.audible.bridge.Heard
import io.github.hkvk.unabridged.audible.bridge.HeardBook
import io.github.hkvk.unabridged.audible.bridge.LogChoices
import io.github.hkvk.unabridged.audible.bridge.LogState
import io.github.hkvk.unabridged.audible.bridge.Tracker
import io.github.hkvk.unabridged.audible.bridge.TrackerBook
import io.github.hkvk.unabridged.audible.bridge.TrackerVault
import java.io.File
import java.time.LocalDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import io.github.hkvk.unabridged.audible.bridge.ReadingLog as Log

/** Every address a tracker's page can come back on starts with this. */
private const val BACK = "unabridged://"

/** When to try again after something that shouldn't happen. */
private const val LATER_MS = 10 * 60_000L

/** How a sign-in in the browser ended. */
sealed interface BrowserSignIn {
    data class Connected(val tracker: Tracker) : BrowserSignIn
    data object SaidNo : BrowserSignIn
    data class Failed(val problem: Problem) : BrowserSignIn
}

/** Keeps the listener's book trackers up to date with what they listen to. What to tell them when is decided in Rust. */
class ReadingLog(private val phone: Context, private val scope: CoroutineScope, private val literal: Boolean, private val bookOrbit: Boolean) {
    // One thing at a time, away from the screen: it reads and writes files.
    private val lane = Dispatchers.IO.limitedParallelism(1)
    private val log by lazy {
        val folder = phone.noBackupFilesDir
        try {
            Log(File(folder, "reading-log.json").path, literal, bookOrbit, TrackerSecrets(folder))
        } catch (_: BridgeException) {
            // Listening goes on without one.
            null
        }
    }

    private val _state = MutableStateFlow<LogState?>(null)
    private val _browser = MutableStateFlow<BrowserSignIn?>(null)
    private val _connected = MutableStateFlow<Tracker?>(null)

    /** There may be something to send. */
    private val news = Channel<Unit>(Channel.CONFLATED)

    /** A tracker couldn't be reached, or asked for rest. More to tell doesn't make that sooner. */
    @Volatile
    private var resting = false

    /** Null until it has been read. */
    val state: StateFlow<LogState?> = _state.asStateFlow()

    /** How the last sign-in in the browser ended, once it did. */
    val browser: StateFlow<BrowserSignIn?> = _browser.asStateFlow()

    /** A tracker that was just connected, until [connectedSeen]. */
    val connected: StateFlow<Tracker?> = _connected.asStateFlow()

    fun connectedSeen() {
        _connected.value = null
    }

    init {
        scope.launch { keepTelling() }
    }

    /** Hears where the listener is in [book]. [settled] is when they stopped for now. */
    fun hear(book: HeardBook, positionMs: Long, finished: Boolean = false, settled: Boolean = false) {
        val heard = Heard(positionMs.coerceAtLeast(0).toULong(), finished, settled, System.currentTimeMillis(), LocalDate.now().toString())
        scope.launch(lane) {
            if (log?.hear(book, heard) == true && !resting) news.trySend(Unit)
        }
    }

    fun choose(choices: LogChoices) = change { it.choose(choices) }

    fun keepPrivate(id: String, private: Boolean) = change { it.keepPrivate(id, private) }

    /** Says that [tracker] doesn't have a book. The others still hear of it. */
    fun leaveOut(tracker: Tracker, id: String) = change { it.leaveOut(tracker, id) }

    /** Takes back that a book was finished, if that was today. */
    fun unfinish(id: String) = change { it.unfinish(id, LocalDate.now().toString()) }

    fun chooseMatch(tracker: Tracker, id: String, book: TrackerBook) = change { it.chooseMatch(tracker, id, book) }

    /**
     * Opens Hardcover's page to sign in on, or that of the NeoDB [server], over the app. It comes back to [comeBack].
     * Throws an [AudibleException] when there is no such page to open.
     */
    suspend fun signIn(activity: Activity, tracker: Tracker, server: String = "") {
        _browser.value = null
        val page = asking { it.start(tracker, server) }
        val tab = CustomTabsIntent.Builder().setShareState(CustomTabsIntent.SHARE_STATE_OFF).build()
        // Named, so the tracker's own app can't take the page instead.
        tab.intent.setPackage(CustomTabsClient.getPackageName(activity, null))
        try {
            tab.launchUrl(activity, page.toUri())
        } catch (_: ActivityNotFoundException) {
            throw AudibleException(Problem.NoBrowser, "nothing opens the sign-in page")
        }
    }

    /** Whether the browser came back on [address] from a tracker's page. */
    fun comesFromTracker(address: String?): Boolean = address?.startsWith(BACK) == true

    /** Ends a sign-in with the [address] the browser came back on. */
    fun comeBack(address: String) {
        scope.launch {
            _browser.value = try {
                when (val tracker = asking { it.finish(address, System.currentTimeMillis()) }) {
                    null -> BrowserSignIn.SaidNo
                    else -> BrowserSignIn.Connected(tracker).also { _connected.value = tracker }
                }
            } catch (error: AudibleException) {
                BrowserSignIn.Failed(error.problem)
            }
        }
    }

    /** Signs in to Literal. The password goes there and isn't kept. */
    suspend fun signInToLiteral(email: String, password: String) {
        asking { it.signInLiteral(email, password, System.currentTimeMillis()) }
        _connected.value = Tracker.LITERAL
    }

    /** Connects BookOrbit with a key the listener made there. */
    suspend fun connectBookOrbit(server: String, key: String) {
        asking { it.connectBookOrbit(server, key, System.currentTimeMillis()) }
        _connected.value = Tracker.BOOK_ORBIT
    }

    fun disconnect(tracker: Tracker) {
        scope.launch {
            try {
                asking { it.disconnect(tracker) }
            } catch (_: AudibleException) {
                // It is forgotten here in any case.
            }
        }
    }

    /** Books on [tracker] that the book [id] may be, for [words] or else for its title. */
    suspend fun candidates(tracker: Tracker, id: String, words: String): List<TrackerBook> =
        asking { it.candidates(tracker, id, words, System.currentTimeMillis()) }

    private suspend fun keepTelling() {
        val log = withContext(lane) { log } ?: return
        look()
        while (true) {
            val waitMs = try {
                bridged { log.send(System.currentTimeMillis()) }?.let { it.toLong() * 1000 }
            } catch (_: AudibleException) {
                LATER_MS
            }
            look()
            if (waitMs == null) {
                news.receive()
            } else {
                resting = true
                withTimeoutOrNull(waitMs) { news.receive() }
                resting = false
            }
        }
    }

    /** Does [work] that asks a tracker something, and shows what came of it. */
    private suspend fun <T> asking(work: suspend (Log) -> T): T {
        val log = withContext(lane) { log } ?: throw AudibleException(Problem.Other, "the log can't be opened")
        try {
            return bridged { work(log) }
        } finally {
            look()
            news.trySend(Unit)
        }
    }

    private fun change(work: (Log) -> Unit) {
        scope.launch {
            withContext(lane) { log?.let(work) }
            look()
            news.trySend(Unit)
        }
    }

    private suspend fun look() {
        _state.value = withContext(lane) { log?.state() }
    }
}

/** The sign-in of each tracker, in a file of its own that only this phone can read. */
private class TrackerSecrets(private val folder: File) : TrackerVault {
    override fun load(tracker: Tracker): ByteArray? = of(tracker).load()

    override fun save(tracker: Tracker, secret: ByteArray) = of(tracker).save(secret)

    override fun delete(tracker: Tracker) = of(tracker).delete()

    private fun of(tracker: Tracker) = SecretFile(File(folder, "tracker-${tracker.name.lowercase()}"))
}
