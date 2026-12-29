package io.github.hkvk.unabridged.playback

import android.app.PendingIntent
import android.content.Intent
import android.os.Bundle
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSession.ConnectionResult
import androidx.media3.session.MediaSession.ControllerInfo
import androidx.media3.session.MediaSession.MediaItemsWithStartPosition
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.hkvk.unabridged.MainActivity
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.chapterIndexAt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.guava.future
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Keeps the book playing in the background and gives the system its media controls. */
class PlayerService : MediaLibraryService() {
    private lateinit var session: MediaLibrarySession
    private lateinit var showing: Job

    override fun onCreate() {
        super.onCreate()
        val open = Intent(this, MainActivity::class.java).setAction(MainActivity.OPEN_PLAYER)
        session = MediaLibrarySession.Builder(this, app.playback.sessionPlayer, Callback())
            .setSessionActivity(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setMediaButtonPreferences(buttons())
            .build()
        showing = app.scope.launch {
            combine(app.settings.speed, app.playback.sleep.state) { _, _ -> }.collect { session.setMediaButtonPreferences(buttons()) }
        }
    }

    private fun buttons() = with(app.playback) { mediaButtons(app.settings.speed.value, sleep.state.value, sleep.leftMs()) }

    override fun onGetSession(controllerInfo: ControllerInfo) = session

    override fun onDestroy() {
        showing.cancel()
        app.playback.pause()
        session.release()
        super.onDestroy()
    }

    private inner class Callback : MediaLibrarySession.Callback {
        override fun onConnect(session: MediaSession, controller: ControllerInfo): ConnectionResult {
            val usual = super.onConnect(session, controller)
            // Another app may look at what is playing, but these two are for the system and this app.
            if (!controller.isTrusted) return usual
            val commands = usual.availableSessionCommands.buildUpon().add(speedCommand).add(sleepCommand).build()
            return ConnectionResult.AcceptedResultBuilder(session).setAvailableSessionCommands(commands).build()
        }

        override fun onCustomCommand(
            session: MediaSession,
            controller: ControllerInfo,
            command: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            when (command) {
                speedCommand -> app.playback.setSpeed(Speed.after(app.settings.speed.value).value)
                sleepCommand -> app.playback.sleep.step()
            }
            return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }

        /** Brings the last book back when the system asks, after the app was closed or the phone restarted. */
        override fun onPlaybackResumption(
            mediaSession: MediaSession,
            controller: ControllerInfo,
            isForPlayback: Boolean,
        ): ListenableFuture<MediaItemsWithStartPosition> = app.scope.future {
            val book = checkNotNull(app.settings.lastBookId?.let { app.findBook(it) }) { "No last book" }
            if (isForPlayback) app.playback.open(book)
            val position = app.places.startOf(book)
            val index = book.chapterIndexAt(position)
            // The system can't read the app's files here, so the cover goes along as data.
            val artwork = withContext(Dispatchers.IO) { app.covers.thumbnail(book.id) }
            val item = chapterItem(book, index) {
                artwork?.let { setArtworkData(it, null) }
            }
            MediaItemsWithStartPosition(listOf(item), 0, position - book.chapters[index].startMs)
        }
    }
}
