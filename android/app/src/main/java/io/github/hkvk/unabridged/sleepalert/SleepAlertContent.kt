package io.github.hkvk.unabridged.sleepalert

import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.playback.Sleep

/** Ends are rounded to this, so a few milliseconds of drift don't post the alert again. */
private const val END_STEP_MS = 2_000L

/** What the alert says. It is only posted again when this changes. */
data class SleepAlertContent(
    val title: String,
    val text: String,
    /** The status bar chip counts down to this moment. */
    val endsAt: Long? = null,
    /** Shown in the chip when nothing is counting down. */
    val chip: String? = null,
    val canAddTime: Boolean = true,
)

fun sleepAlertContent(
    sleep: Sleep,
    /** Time left on the countdown, or to the end of the chapter. */
    leftMs: Long,
    playing: Boolean,
    clock: Long,
    timeOfDay: (Long) -> String,
): SleepAlertContent? {
    val end = (clock + leftMs + END_STEP_MS / 2) / END_STEP_MS * END_STEP_MS
    return when (sleep) {
        Sleep.Off -> null
        Sleep.EndOfChapter -> SleepAlertContent(
            title = "Sleep timer",
            text = "Stops at the end of the chapter",
            endsAt = end.takeIf { playing },
            chip = "Chapter",
            canAddTime = false,
        )
        is Sleep.Countdown ->
            if (playing) SleepAlertContent("Sleep timer", "Pauses at ${timeOfDay(end)}", endsAt = end)
            else SleepAlertContent(
                "Sleep timer, ${spokenTime(leftMs)} left",
                "Waits while the book is paused",
                chip = spokenTime(leftMs),
            )
    }
}
