package io.github.hkvk.unabridged.audible

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.telephony.TelephonyManager
import androidx.annotation.VisibleForTesting
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import io.github.hkvk.unabridged.audible.bridge.BookStream
import io.github.hkvk.unabridged.audible.bridge.BridgeException
import io.github.hkvk.unabridged.audible.bridge.VaultException
import io.github.hkvk.unabridged.audible.bridge.restoreAccount
import io.github.hkvk.unabridged.audible.bridge.stores as bridgeStores
import java.io.File
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import io.github.hkvk.unabridged.audible.bridge.Account as BridgeAccount
import io.github.hkvk.unabridged.audible.bridge.SignIn as Attempt

/** An attempt left open longer than this isn't picked up again when the app starts. */
private const val ATTEMPT_LASTS_MS = 60 * 60_000L

/** The listener's Audible account. One for the whole app; get it with [Audible.get]. */
class Audible internal constructor(
    private val phone: Context,
    private val files: File,
    secrets: File,
    private val scope: CoroutineScope,
) {
    private val saved = SecretFile(File(secrets, "audible-account"))
    private val attemptFile = File(secrets, "audible-sign-in")
    private val savedAttempt = SecretFile(attemptFile)

    private val _account = MutableStateFlow<Account>(Account.Loading)
    private val _signIn = MutableStateFlow<SignIn>(SignIn.Idle)

    /** Held while the account or the sign-in attempt changes. */
    private val changing = Mutex()
    @Volatile
    private var signedIn: Shelf? = null
    private var attempt: Attempt? = null

    /** Amazon's address, while it is only Audible that couldn't be reached with it. It is never saved. */
    private var unusedAddress: String? = null

    val account: StateFlow<Account> = _account.asStateFlow()
    val signIn: StateFlow<SignIn> = _signIn.asStateFlow()
    val listening = Listening(scope)
    private val covers = Covers(File(files, "covers"))
    val library = AudibleLibrary(covers, listening, scope)
    val catalogue = Catalogue(library, covers)
    val downloads = Downloads(DownloadJobs(phone), scope, AndroidStorageRoom(phone))

    val stores: List<Store> by lazy { bridgeStores().map { it.toStore() } }

    /** A guess at the listener's store, from the network, the SIM, and then the phone's language. */
    val suggestedStore: Store
        get() {
            val telephony = phone.getSystemService(TelephonyManager::class.java)
            val countries = listOf(telephony?.networkCountryIso, telephony?.simCountryIso, Locale.getDefault().country)
            return storeFor(countries, stores)
        }

    init {
        change { restore() }
        val sendWaiting = object : ConnectivityManager.NetworkCallback() {
            @Volatile
            private var validated = false

            override fun onAvailable(network: Network) {
                validated = false
                listening.sendWaiting()
            }

            override fun onCapabilitiesChanged(network: Network, networkCapabilities: NetworkCapabilities) {
                val ready = networkCapabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
                if (ready && !validated) {
                    validated = true
                    listening.sendWaiting()
                } else if (!ready) {
                    validated = false
                }
            }

            override fun onLost(network: Network) {
                validated = false
            }
        }
        phone.getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(sendWaiting)
    }

    /** Opens Amazon's sign-in page for [store] in the person's browser. */
    fun startSignIn(activity: Activity, store: Store): Job = change {
        if (signedIn == null) show(begin(store), activity)
    }

    /** Opens the page again for the same attempt. */
    fun reopenSignIn(activity: Activity): Job = change {
        attempt?.let { show(it, activity) }
    }

    /** Finishes with the address of the page Amazon ended on. */
    fun finishSignIn(address: String): Job = change { finish(address) }

    /** Finishes with the same address again, after [Problem.Offline] or [Problem.Busy]. */
    fun retrySignIn(): Job = change { unusedAddress?.let { finish(it) } }

    private suspend fun finish(address: String) {
        val attempt = attempt ?: return
        unusedAddress = null
        val store = attempt.store().toStore()
        _signIn.value = SignIn.Connecting(store)
        try {
            enter(attempt.finish(address, saved))
            endAttempt()
        } catch (error: BridgeException) {
            val problem = problemOf(error)
            if (problem == Problem.Offline || problem == Problem.Busy) unusedAddress = address
            _signIn.value = SignIn.Waiting(store, problem)
        }
    }

    fun cancelSignIn(): Job = change { endAttempt() }

    /**
     * Takes this phone off the account's devices and forgets the sign-in.
     * Offline, it is only forgotten here.
     */
    suspend fun signOut() = withContext(scope.coroutineContext + NonCancellable) {
        changing.withLock {
            val leaving = signedIn ?: return@withLock
            val before = _account.value
            _account.value = Account.Loading
            library.close()
            catalogue.close()
            listening.close()
            downloads.close()
            try {
                bridged { leaving.account.signOut() }
            } catch (error: AudibleException) {
                open(leaving)
                _account.value = before
                throw error
            }
            signedIn = null
            _account.value = Account.SignedOut
        }
    }

    internal suspend fun begin(store: Store): Attempt = withContext(Dispatchers.IO) {
        Attempt(store.code).also {
            attempt = it
            keep(it)
        }
    }

    /**
     * What a player needs for [book]. Comes from the phone when it was asked for
     * or downloaded before. A downloaded book whose chapters can't be had now is
     * one long chapter.
     */
    suspend fun playable(book: AudibleBook): Playable {
        val shelf = signedIn ?: throw AudibleException(Problem.SignedOut, "nobody is signed in")
        val contents = try {
            shelf.contents(book.asin)
        } catch (error: AudibleException) {
            val lengthMs = shelf.lengthOnPhone(book.asin)
                ?: book.lengthMs.takeIf { it > 0 && shelf.hasFile(book.asin) }
                ?: throw error
            Contents(lengthMs, emptyList())
        }
        val chapters = contents.chapters.ifEmpty { listOf(AudibleChapter(book.title, 0, contents.lengthMs)) }
        return Playable(uriOf(book.asin), contents.lengthMs, chapters)
    }

    /**
     * Gets a book that isn't on the phone ready to play as it arrives. Throws
     * when it can't: Audible only says so when it is asked for the book.
     */
    suspend fun openStream(book: AudibleBook) {
        streamOf(book.asin)
    }

    /**
     * Gets the sound at [placeMs] from Audible before the player asks for it.
     * When it can't, the player finds out for itself.
     */
    suspend fun makeStreamReady(book: AudibleBook, placeMs: Long) {
        try {
            val stream = streamOf(book.asin)
            bridged { stream.makeReady(placeMs.toULong()) }
        } catch (_: AudibleException) {
        }
    }

    /** Whether fetching something the listener hasn't asked for could cost them. */
    val onMeteredNetwork: Boolean
        get() = phone.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered

    /**
     * Plays [Playable.uri], from the phone or else as it arrives, and leaves
     * every other address to [others]. When Audible can't deliver, the player's
     * error has an [AudibleException] among its causes.
     */
    @UnstableApi
    fun dataSources(others: DataSource.Factory): DataSource.Factory =
        bookSources(others, downloads::file, ::streamOf) { offset, length -> read(offset, length) }

    /** Like [dataSources], for reading a book beside the player without disturbing what is fetched for it. */
    @UnstableApi
    fun quietDataSources(others: DataSource.Factory): DataSource.Factory =
        bookSources(others, downloads::file, ::streamOf) { offset, length -> readBeside(offset, length) }

    private suspend fun streamOf(asin: String): BookStream =
        (signedIn ?: throw AudibleException(Problem.SignedOut, "nobody is signed in")).streams.of(asin)

    private fun change(work: suspend () -> Unit): Job = scope.launch { changing.withLock { work() } }

    private suspend fun restore() {
        val restored = withContext(Dispatchers.IO) {
            try {
                restoreAccount(saved)
            } catch (_: BridgeException) {
                null
            }
        }
        if (restored != null) return enter(restored)
        attempt = withContext(Dispatchers.IO) { unfinishedAttempt() }
        attempt?.let { _signIn.value = SignIn.Waiting(it.store().toStore()) }
        _account.value = Account.SignedOut
    }

    private suspend fun enter(account: BridgeAccount) {
        open(Shelf(account, File(files, account.key()), File(phone.cacheDir, "audible/${account.key()}")))
        _account.value = Account.SignedIn(account.name(), account.store().toStore())
    }

    private suspend fun open(shelf: Shelf) {
        signedIn = shelf
        downloads.open(shelf)
        listening.open(shelf)
        catalogue.open(shelf)
        library.open(shelf)
    }

    private fun show(attempt: Attempt, activity: Activity) {
        unusedAddress = null
        val problem = try {
            openSignInPage(activity, attempt.page())
            null
        } catch (_: ActivityNotFoundException) {
            Problem.NoBrowser
        }
        _signIn.value = SignIn.Waiting(attempt.store().toStore(), problem)
    }

    private fun keep(attempt: Attempt) = try {
        savedAttempt.save(attempt.saved())
    } catch (_: VaultException) {
        // It still works for as long as Android keeps the app running.
    }

    private fun unfinishedAttempt(): Attempt? {
        if (System.currentTimeMillis() - attemptFile.lastModified() > ATTEMPT_LASTS_MS) return null
        return try {
            savedAttempt.load()?.let(Attempt::resume)
        } catch (_: VaultException) {
            null
        } catch (_: BridgeException) {
            null
        }
    }

    private suspend fun endAttempt() {
        attempt = null
        unusedAddress = null
        _signIn.value = SignIn.Idle
        withContext(Dispatchers.IO) {
            try {
                savedAttempt.delete()
            } catch (_: VaultException) {
                // Useless without Amazon's address, and dropped after an hour.
            }
        }
    }

    companion object {
        // Holds the application's context only.
        @SuppressLint("StaticFieldLeak")
        @Volatile
        private var instance: Audible? = null

        /** Makes [audible] the one [get] returns. */
        @VisibleForTesting
        internal fun use(audible: Audible) {
            instance = audible
        }

        fun get(context: Context): Audible = instance ?: synchronized(this) {
            instance ?: with(context.applicationContext) {
                Audible(this, File(filesDir, "audible"), noBackupFilesDir, MainScope())
            }.also { instance = it }
        }
    }
}
