package io.github.hkvk.unabridged.playback

import android.app.PendingIntent
import android.content.Intent
import androidx.media3.common.Player
import androidx.media3.session.CommandButton
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSession.ControllerInfo
import androidx.media3.session.MediaSession.MediaItemsWithStartPosition
import com.google.common.util.concurrent.ListenableFuture
import io.github.hkvk.unabridged.MainActivity
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.chapterIndexAt
import kotlinx.coroutines.guava.future

/** Keeps the book playing in the background and gives the system its media controls. */
class PlayerService : MediaLibraryService() {
    private lateinit var session: MediaLibrarySession

    override fun onCreate() {
        super.onCreate()
        val open = Intent(this, MainActivity::class.java).setAction(MainActivity.OPEN_PLAYER)
        session = MediaLibrarySession.Builder(this, app.playback.sessionPlayer, Resume())
            .setSessionActivity(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setMediaButtonPreferences(buttons)
            .build()
    }

    override fun onGetSession(controllerInfo: ControllerInfo) = session

    override fun onDestroy() {
        app.playback.pause()
        session.release()
        super.onDestroy()
    }

    /** Brings the last book back when the system asks, after the app was closed or the phone restarted. */
    private inner class Resume : MediaLibrarySession.Callback {
        override fun onPlaybackResumption(
            mediaSession: MediaSession,
            controller: ControllerInfo,
            isForPlayback: Boolean,
        ): ListenableFuture<MediaItemsWithStartPosition> = app.scope.future {
            val book = checkNotNull(app.settings.lastBookId?.let { app.library.find(it) }) { "No last book" }
            if (isForPlayback) app.playback.open(book)
            val position = app.places.startOf(book)
            val index = book.chapterIndexAt(position)
            // The system can't read the app's files here, so the cover goes along as data.
            val item = chapterItem(book, index) {
                app.covers.thumbnail(book.id)?.let { setArtworkData(it, null) }
            }
            MediaItemsWithStartPosition(listOf(item), 0, position - book.chapters[index].startMs)
        }
    }
}

private val buttons = listOf(
    button(CommandButton.ICON_SKIP_BACK_30, Player.COMMAND_SEEK_BACK, "Back 30 seconds", CommandButton.SLOT_BACK),
    button(CommandButton.ICON_SKIP_FORWARD_30, Player.COMMAND_SEEK_FORWARD, "Forward 30 seconds", CommandButton.SLOT_FORWARD),
    button(
        CommandButton.ICON_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS, "Previous chapter",
        CommandButton.SLOT_BACK_SECONDARY, CommandButton.SLOT_OVERFLOW,
    ),
    button(
        CommandButton.ICON_NEXT, Player.COMMAND_SEEK_TO_NEXT, "Next chapter",
        CommandButton.SLOT_FORWARD_SECONDARY, CommandButton.SLOT_OVERFLOW,
    ),
)

private fun button(icon: Int, command: Int, name: String, vararg slots: Int): CommandButton =
    CommandButton.Builder(icon).setPlayerCommand(command).setDisplayName(name).setSlots(*slots).build()
