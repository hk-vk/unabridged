package io.github.hkvk.unabridged.playback

import android.os.Bundle
import androidx.media3.common.Player
import androidx.media3.session.CommandButton
import androidx.media3.session.SessionCommand
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.spokenTime

val speedCommand = SessionCommand("speed", Bundle.EMPTY)
val sleepCommand = SessionCommand("sleep", Bundle.EMPTY)

/** The buttons beside play in the system's media controls. Speed and the sleep timer show what they are set to. */
fun mediaButtons(speed: Float, sleep: Sleep, leftMs: Long?): List<CommandButton> {
    val sleepName = when (sleep) {
        Sleep.Off -> "Sleep timer, off"
        is Sleep.EndOfChapter -> "Sleep timer, ${if (sleep.left == 1) "end of chapter" else "${sleep.left} chapters"}"
        is Sleep.Countdown -> "Sleep timer, ${spokenTime(leftMs ?: 0)} left"
    }
    return listOf(
        CommandButton.Builder(CommandButton.ICON_SKIP_BACK_30)
            .setCustomIconResId(R.drawable.ic_back_30)
            .setPlayerCommand(Player.COMMAND_SEEK_BACK)
            .setDisplayName("Back 30 seconds")
            .setSlots(CommandButton.SLOT_BACK)
            .build(),
        CommandButton.Builder(CommandButton.ICON_SKIP_FORWARD_30)
            .setCustomIconResId(R.drawable.ic_forward_30)
            .setPlayerCommand(Player.COMMAND_SEEK_FORWARD)
            .setDisplayName("Forward 30 seconds")
            .setSlots(CommandButton.SLOT_FORWARD)
            .build(),
        speedButton(speed)
            .setSessionCommand(speedCommand)
            .setDisplayName("Speed, ${speedName(speed)}")
            .setSlots(CommandButton.SLOT_BACK_SECONDARY, CommandButton.SLOT_OVERFLOW)
            .build(),
        CommandButton.Builder(CommandButton.ICON_UNDEFINED)
            .setCustomIconResId(if (sleep == Sleep.Off) R.drawable.ic_moon else R.drawable.ic_moon_filled)
            .setSessionCommand(sleepCommand)
            .setDisplayName(sleepName)
            .setSlots(CommandButton.SLOT_FORWARD_SECONDARY, CommandButton.SLOT_OVERFLOW)
            .build(),
    )
}

/** With the speed in its picture, or a general one for a speed between those. */
private fun speedButton(speed: Float): CommandButton.Builder {
    val known = Speed.of(speed) ?: return CommandButton.Builder(CommandButton.ICON_PLAYBACK_SPEED)
    return CommandButton.Builder(CommandButton.ICON_UNDEFINED).setCustomIconResId(known.icon)
}
