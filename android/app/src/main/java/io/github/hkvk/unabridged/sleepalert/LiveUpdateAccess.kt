package io.github.hkvk.unabridged.sleepalert

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.core.app.NotificationManagerCompat

/** Android has a switch for live updates in each app's settings. This reads it and leads there. */
class LiveUpdateAccess(private val context: Context) {
    private val manager = NotificationManagerCompat.from(context)

    /** False on phones that have no live updates at all. */
    val exists: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA

    val notificationsOn: Boolean get() = manager.areNotificationsEnabled()

    /** Whether the sleep timer can show in the status bar. */
    val isOn: Boolean get() = notificationsOn && (!exists || manager.canPostPromotedNotifications())

    fun openSettings() {
        val page = if (exists && notificationsOn) Settings.ACTION_APP_NOTIFICATION_PROMOTION_SETTINGS else Settings.ACTION_APP_NOTIFICATION_SETTINGS
        try {
            open(page)
        } catch (_: ActivityNotFoundException) {
            // Not every maker includes the live updates page. This one is always there.
            open(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        }
    }

    private fun open(page: String) = context.startActivity(
        Intent(page).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
    )
}
