package io.github.hkvk.unabridged.sleepalert

import android.annotation.SuppressLint
import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import android.text.format.DateFormat
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.graphics.drawable.IconCompat
import io.github.hkvk.unabridged.MainActivity
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.Settings
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.Sleep
import java.util.Date
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val ID = 2001
private const val CHANNEL = "sleep"
private const val MINUTE_MS = 60_000L

/**
 * Shows the sleep timer outside the app. On Android 16 and up it asks to be a
 * Live Update, which the system shows as a chip in the status bar. Before that
 * it is a plain notification.
 */
class SleepAlert(
    private val context: Context,
    private val playback: Playback,
    private val settings: Settings,
    private val covers: Covers,
) {
    private val manager = NotificationManagerCompat.from(context)
    private var shown: SleepAlertContent? = null

    /** The open book's cover, by the book's id. */
    private var cover: Pair<String, Bitmap?>? = null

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
                .collectLatest {
                    refresh()
                    // The system counts the time down by itself, but not the bar.
                    while (shown?.endsAt != null) {
                        delay(MINUTE_MS)
                        refresh()
                    }
                }
        }
    }

    fun dismiss() {
        dismissed = true
        shown = null
    }

    // Posting without the permission does nothing, which is right for someone who said no.
    @SuppressLint("MissingPermission")
    private suspend fun refresh() {
        val content = content()
        val picture = if (content == null) null else coverOfOpenBook()
        if (content == null) {
            dismissed = false
            if (shown != null) manager.cancel(ID)
        } else if (!dismissed && content != shown) {
            manager.notify(ID, build(content, picture))
        }
        shown = content
    }

    private fun content(): SleepAlertContent? {
        val now = playback.now.value ?: return null
        val sleep = playback.sleep.state.value
        val speed = settings.speed.value
        val (left, full) = if (sleep is Sleep.Countdown) {
            (playback.sleep.leftMs() ?: 0) to sleep.fullMs
        } else {
            val chapters = sleep as? Sleep.EndOfChapter ?: Sleep.EndOfChapter()
            val all = now.book.chapters
            val end = all[(now.chapterIndex + chapters.left - 1).coerceAtMost(all.lastIndex)].endMs
            val start = all[(now.chapterIndex - chapters.of + chapters.left).coerceAtLeast(0)].startMs
            ((end - playback.positionMs) / speed).toLong() to ((end - start) / speed).toLong()
        }
        return sleepAlertContent(sleep, left, full, now.playing, System.currentTimeMillis()) {
            DateFormat.getTimeFormat(context).format(Date(it))
        }?.copy(book = now.book.title, chapter = now.chapter.title)
    }

    private suspend fun coverOfOpenBook(): Bitmap? {
        val id = playback.now.value?.book?.id ?: return null
        cover?.let { (known, picture) -> if (known == id) return picture }
        val picture = withContext(Dispatchers.IO) { covers.thumbnail(id)?.let { BitmapFactory.decodeByteArray(it, 0, it.size) } }
        cover = id to picture
        return picture
    }

    private fun build(content: SleepAlertContent, picture: Bitmap?): Notification {
        val brand = context.getColor(R.color.brand)
        val open = Intent(context, MainActivity::class.java).setAction(MainActivity.OPEN_PLAYER)
        val builder = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(brand)
            .setLargeIcon(picture)
            .setSubText(content.book)
            .setContentTitle(content.title)
            .setContentText(listOf(content.text, content.chapter).filter { it.isNotEmpty() }.joinToString("\n"))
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
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
            builder.setStyle(
                NotificationCompat.ProgressStyle()
                    .addProgressSegment(NotificationCompat.ProgressStyle.Segment(100).setColor(brand))
                    .setProgressTrackerIcon(IconCompat.createWithResource(context, R.drawable.ic_moon_filled))
                    .setProgress(content.passed),
            )
        } else {
            builder.setProgress(100, content.passed, false)
        }
        if (content.canAddTime) {
            builder.addAction(0, "Add $ADD_TIME_MINUTES min", SleepAlertActions.intent(context, SleepAlertAction.AddTime))
        }
        builder.addAction(0, "Turn off", SleepAlertActions.intent(context, SleepAlertAction.TurnOff))
        return builder.build()
    }
}