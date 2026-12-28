package io.github.hkvk.unabridged.sleepalert

import android.annotation.SuppressLint
import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.text.format.DateFormat
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import io.github.hkvk.unabridged.MainActivity
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.Settings
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.Sleep
import java.util.Date
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

private const val ID = 2001
private const val CHANNEL = "sleep"

/**
 * Shows the sleep timer outside the app. On Android 16 and up it asks to be a
 * Live Update, which the system shows as a chip in the status bar. Before that
 * it is a plain notification.
 */
class SleepAlert(
    private val context: Context,
    private val playback: Playback,
    private val settings: Settings,
) {
    private val manager = NotificationManagerCompat.from(context)
    private var shown: SleepAlertContent? = null

    /** Swiped away, so it stays away until the next timer. */
    private var dismissed = false

    fun start(scope: CoroutineScope) {
        // Left over if the app was killed while it was up.
        manager.cancel(ID)
        manager.createNotificationChannel(
            NotificationChannelCompat.Builder(CHANNEL, NotificationManagerCompat.IMPORTANCE_LOW)
                .setName("Sleep timer")
                .setDescription("The time left, with buttons to add time or turn it off")
                .setShowBadge(false)
                .build(),
        )
        scope.launch {
            combine(playback.now, playback.seeks, playback.sleep.state, settings.speed) { _, _, _, _ -> }
                .collect { refresh() }
        }
    }

    fun dismiss() {
        dismissed = true
        shown = null
    }

    // Posting without the permission does nothing, which is right for someone who said no.
    @SuppressLint("MissingPermission")
    private fun refresh() {
        val content = content()
        if (content == null) {
            dismissed = false
            if (shown != null) manager.cancel(ID)
        } else if (!dismissed && content != shown) {
            manager.notify(ID, build(content))
        }
        shown = content
    }

    private fun content(): SleepAlertContent? {
        val now = playback.now.value ?: return null
        val sleep = playback.sleep.state.value
        val left = if (sleep == Sleep.EndOfChapter) {
            ((now.chapter.endMs - playback.positionMs) / settings.speed.value).toLong()
        } else {
            playback.sleep.leftMs() ?: 0
        }
        return sleepAlertContent(sleep, left, now.playing, System.currentTimeMillis()) {
            DateFormat.getTimeFormat(context).format(Date(it))
        }
    }

    private fun build(content: SleepAlertContent): Notification {
        val open = Intent(context, MainActivity::class.java).setAction(MainActivity.OPEN_PLAYER)
        val builder = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_moon)
            .setContentTitle(content.title)
            .setContentText(content.text)
            .setContentIntent(PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setDeleteIntent(SleepAlertActions.intent(context, SleepAlertAction.Dismiss))
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setRequestPromotedOngoing(true)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
        if (content.endsAt != null) {
            builder.setWhen(content.endsAt).setShowWhen(true).setUsesChronometer(true).setChronometerCountDown(true)
        } else {
            builder.setShowWhen(false).setShortCriticalText(content.chip)
        }
        if (content.canAddTime) {
            builder.addAction(0, "Add $ADD_TIME_MINUTES min", SleepAlertActions.intent(context, SleepAlertAction.AddTime))
        }
        builder.addAction(0, "Turn off", SleepAlertActions.intent(context, SleepAlertAction.TurnOff))
        return builder.build()
    }
}
