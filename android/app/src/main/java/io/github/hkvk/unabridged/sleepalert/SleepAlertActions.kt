package io.github.hkvk.unabridged.sleepalert

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import io.github.hkvk.unabridged.app

const val ADD_TIME_MINUTES = 15

enum class SleepAlertAction { AddTime, TurnOff, Dismiss }

/** Runs the buttons on the sleep alert. */
class SleepAlertActions : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.app
        when (SleepAlertAction.entries.find { it.name == intent.action }) {
            SleepAlertAction.AddTime -> app.playback.sleep.addMinutes(ADD_TIME_MINUTES)
            SleepAlertAction.TurnOff -> app.playback.sleep.turnOff()
            SleepAlertAction.Dismiss -> app.sleepAlert.dismiss()
            null -> Unit
        }
    }

    companion object {
        fun intent(context: Context, action: SleepAlertAction): PendingIntent = PendingIntent.getBroadcast(
            context,
            0,
            Intent(context, SleepAlertActions::class.java).setAction(action.name),
            PendingIntent.FLAG_IMMUTABLE,
        )
    }
}
