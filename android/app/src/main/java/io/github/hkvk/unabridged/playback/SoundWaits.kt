package io.github.hkvk.unabridged.playback

import android.os.SystemClock
import androidx.media3.common.Player
import io.github.hkvk.unabridged.audible.logStream

/** Logs how long the listener waits for sound: at the start, after a jump, and when a book stalls. */
class SoundWaits : Player.Listener {
    private var since: Long? = null
    private var why = "start"

    override fun onEvents(player: Player, events: Player.Events) {
        if (events.contains(Player.EVENT_MEDIA_ITEM_TRANSITION)) {
            why = "start"
        } else if (events.contains(Player.EVENT_POSITION_DISCONTINUITY) && why == "stall") {
            why = "jump"
        }
        val waiting = player.playWhenReady && player.playbackState == Player.STATE_BUFFERING
        val asked = since
        if (player.isPlaying) {
            if (asked != null) logStream("sound: ${SystemClock.elapsedRealtime() - asked} ms after a $why")
            why = "stall"
        }
        since = if (waiting) asked ?: SystemClock.elapsedRealtime() else null
    }
}
