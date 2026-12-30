package io.github.hkvk.unabridged

import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.os.SystemClock
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.playback.PlayerService
import io.github.hkvk.unabridged.ui.App
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

private const val SPLASH_AT_MOST_MS = 2_000L

class MainActivity : ComponentActivity() {
    /** Counts requests from outside, such as the media controls, to show the full player. */
    private val playerRequests = MutableStateFlow(0)
    private var connection: ListenableFuture<MediaController>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        val opened = SystemClock.uptimeMillis()
        installSplashScreen().setKeepOnScreenCondition { !shelfSettled() && SystemClock.uptimeMillis() - opened < SPLASH_AT_MOST_MS }
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) follow(intent)
        setContent { App(app, playerRequests) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        follow(intent)
    }

    override fun onStart() {
        super.onStart()
        app.conversations.check()
        // Being connected keeps the service there, ready to take playback to the background.
        connection = MediaController.Builder(this, SessionToken(this, ComponentName(this, PlayerService::class.java))).buildAsync()
    }

    override fun onStop() {
        connection?.let(MediaController::releaseFuture)
        connection = null
        app.covers.trimMemory()
        showAppIcon(this, app.settings.appIcon.value)
        super.onStop()
    }

    /** Whether both the phone's own books and the account's saved ones have been read, so the first screen is the right one. */
    private fun shelfSettled(): Boolean {
        val shelf = app.shelf.value ?: return false
        if (app.audible.account.value == Account.Loading) return false
        return app.audible.library.books.value.isNullOrEmpty() || shelf.books.isNotEmpty()
    }

    private fun follow(intent: Intent) {
        val address = intent.dataString
        if (address != null && app.readingLog.comesFromTracker(address)) return app.readingLog.comeBack(address)
        if (intent.action != OPEN_PLAYER && intent.action != CONTINUE) return
        playerRequests.value++
        if (intent.action == CONTINUE) app.scope.launch {
            // The last book opens once the library has been read.
            app.playback.now.filterNotNull().first()
            app.playback.play()
        }
    }

    companion object {
        const val OPEN_PLAYER = "io.github.hkvk.unabridged.OPEN_PLAYER"
        const val CONTINUE = "io.github.hkvk.unabridged.CONTINUE"
    }
}
