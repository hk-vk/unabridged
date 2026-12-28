package io.github.hkvk.unabridged

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Lets adb silence the player while it is tested on someone's phone. Debug builds only. */
class VolumeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        context.app.playback.sessionPlayer.volume = intent.getFloatExtra("volume", 1f)
    }
}
