package io.github.hkvk.unabridged.audible

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon

private const val CHANNEL = "audible-downloads"

/** The notification that says how far a book's download is. */
internal class DownloadNotice(private val context: Context, private val asin: String, private val title: String) {
    init {
        val name = context.getString(R.string.audible_downloads)
        context.getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
    }

    fun of(download: Download): Notification {
        val (text, fraction) = when (download) {
            is Download.Running -> R.string.audible_downloading to download.fraction
            is Download.Preparing -> R.string.audible_preparing to download.fraction
            else -> R.string.audible_waiting to null
        }
        return Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.audible_notice)
            .setColor(context.getColor(R.color.audible_notice))
            .setContentTitle(title)
            .setContentText(context.getString(text))
            .setProgress(100, ((fraction ?: 0f) * 100).toInt(), fraction == null)
            .setCategory(Notification.CATEGORY_PROGRESS)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openApp())
            .apply { if (download !is Download.Preparing) addAction(pause()) }
            .build()
    }

    private fun openApp(): PendingIntent? =
        context.packageManager.getLaunchIntentForPackage(context.packageName)
            ?.let { PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE) }

    private fun pause(): Notification.Action {
        val intent = Intent(context, PauseDownload::class.java).putExtra(ASIN, asin)
        val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        return Notification.Action.Builder(
            Icon.createWithResource(context, R.drawable.audible_download),
            context.getString(R.string.audible_pause),
            PendingIntent.getBroadcast(context, idOf(asin), intent, flags),
        ).build()
    }
}

/** The notification's Pause button. */
internal class PauseDownload : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        intent.getStringExtra(ASIN)?.let(Audible.get(context).downloads::pause)
    }
}
