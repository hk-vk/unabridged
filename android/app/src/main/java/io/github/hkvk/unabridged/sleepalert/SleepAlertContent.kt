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
    /** How much of the timer has passed, from 0 to 100. */
    val passed: Int = 0,
    val book: String = "",
    val chapter: String = "",
)

fun sleepAlertContent(
    sleep: Sleep,
    /** Time left on the countdown, or to the end of the chapter. */
    leftMs: Long,
    /** How long the timer runs in all. */
    fullMs: Long,
    playing: Boolean,
    clock: Long,
    timeOfDay: (Long) -> String,
): SleepAlertContent? {
    val passed = if (fullMs <= 0) 0 else (100 - leftMs * 100 / fullMs).toInt().coerceIn(0, 100)
    val end = (clock + leftMs + END_STEP_MS / 2) / END_STEP_MS * END_STEP_MS
    return when (sleep) {
        Sleep.Off -> null
        is Sleep.EndOfChapter -> SleepAlertContent(
            title = "Sleep timer",
            text = if (sleep.left == 1) "Stops at the end of the chapter" else "Stops after ${sleep.left} chapters",
            endsAt = end.takeIf { playing },
            chip = if (sleep.left == 1) "Chapter" else "${sleep.left} chapters",
            canAddTime = false,
            passed = passed,
        )
        is Sleep.Countdown ->
            if (playing) SleepAlertContent("Sleep timer", "Pauses at ${timeOfDay(end)}", endsAt = end, passed = passed)
            else SleepAlertContent(
                "Sleep timer, ${spokenTime(leftMs)} left",
                "Waits while the book is paused",
                chip = spokenTime(leftMs),
                passed = passed,
            )
    }
}