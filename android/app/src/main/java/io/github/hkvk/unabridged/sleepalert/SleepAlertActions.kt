package io.github.hkvk.unabridged.sleepalert

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.playback.SKIP_MS

const val ADD_TIME_MINUTES = 15

enum class SleepAlertAction(val label: String) {
    AddTime("Add $ADD_TIME_MINUTES min"),
    TurnOff("Turn off"),
    Back("Back 30 s"),
    Pause("Pause"),
    Forward("Forward 30 s"),
    Dismiss(""),
}

/** Runs the buttons on the alert. */
class SleepAlertActions : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.app
        when (SleepAlertAction.entries.find { it.name == intent.action }) {
            SleepAlertAction.AddTime -> app.playback.sleep.addMinutes(ADD_TIME_MINUTES)
            SleepAlertAction.TurnOff -> app.playback.sleep.turnOff()
            SleepAlertAction.Back -> app.playback.skip(-SKIP_MS)
            SleepAlertAction.Pause -> app.playback.pause()
            SleepAlertAction.Forward -> app.playback.skip(SKIP_MS)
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
