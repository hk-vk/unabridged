package io.github.hkvk.unabridged

import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import io.github.hkvk.unabridged.playback.PlayerService
import io.github.hkvk.unabridged.ui.App
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    /** Counts requests from outside, such as the media controls, to show the full player. */
    private val playerRequests = MutableStateFlow(0)
    private var connection: ListenableFuture<MediaController>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen().setKeepOnScreenCondition { app.library.books.value == null }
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
        // Being connected keeps the service there, ready to take playback to the background.
        connection = MediaController.Builder(this, SessionToken(this, ComponentName(this, PlayerService::class.java))).buildAsync()
    }

    override fun onStop() {
        connection?.let(MediaController::releaseFuture)
        super.onStop()
    }

    private fun follow(intent: Intent) {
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
