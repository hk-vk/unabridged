package io.github.hkvk.unabridged.audible

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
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
class Audible internal constructor(files: File, secrets: File, private val scope: CoroutineScope) {
    private val saved = SecretFile(File(secrets, "audible-account"))
    private val attemptFile = File(secrets, "audible-sign-in")
    private val savedAttempt = SecretFile(attemptFile)

    private val _account = MutableStateFlow<Account>(Account.Loading)
    private val _signIn = MutableStateFlow<SignIn>(SignIn.Idle)

    /** Held while the account or the sign-in attempt changes. */
    private val changing = Mutex()
    private var signedIn: BridgeAccount? = null
    private var attempt: Attempt? = null

    val account: StateFlow<Account> = _account.asStateFlow()
    val signIn: StateFlow<SignIn> = _signIn.asStateFlow()
    val library = AudibleLibrary(files, scope)

    val stores: List<Store> by lazy { bridgeStores().map { it.toStore() } }

    /** The store of the country the phone is set to, or the American one. */
    val suggestedStore: Store
        get() {
            val country = Locale.getDefault().country.lowercase().let { if (it == "gb") "uk" else it }
            return stores.find { it.code == country } ?: stores.first()
        }

    init {
        change { restore() }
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
    fun finishSignIn(address: String): Job = change {
        val attempt = attempt ?: return@change
        val store = attempt.store().toStore()
        _signIn.value = SignIn.Connecting(store)
        try {
            enter(attempt.finish(address, saved))
            endAttempt()
        } catch (error: BridgeException) {
            _signIn.value = SignIn.Waiting(store, problemOf(error))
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
            try {
                bridged { leaving.signOut() }
            } catch (error: AudibleException) {
                library.open(leaving)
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
        signedIn = account
        library.open(account)
        _account.value = Account.SignedIn(account.name(), account.store().toStore())
    }

    private fun show(attempt: Attempt, activity: Activity) {
        val problem = try {
            openSignInPage(activity, attempt.page())
            null
        } catch (_: ActivityNotFoundException) {
            Problem.Other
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

        fun get(context: Context): Audible = instance ?: synchronized(this) {
            instance ?: with(context.applicationContext) {
                Audible(File(filesDir, "audible"), noBackupFilesDir, MainScope())
            }.also { instance = it }
        }
    }
}
