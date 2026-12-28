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
    val buttons: List<SleepAlertAction> = listOf(SleepAlertAction.AddTime, SleepAlertAction.TurnOff),
    /** How much of the timer has passed, from 0 to 100. */
    val passed: Int = 0,
    val book: String = "",
    val chapter: String = "",
    val kind: AlertKind = AlertKind.Sleep,
)

/** What the alert is about. The sleep timer goes first, so there is never more than one. */
enum class AlertKind(val id: Int, val channel: String) { Sleep(2001, "sleep"), Playing(2002, "playing") }

/** The playing book, with the time left in its chapter. */
fun playingAlertContent(chapter: String, leftMs: Long, fullMs: Long, clock: Long) = SleepAlertContent(
    title = chapter,
    text = "",
    endsAt = roundedEnd(clock, leftMs),
    buttons = listOf(SleepAlertAction.Back, SleepAlertAction.Pause, SleepAlertAction.Forward),
    passed = passed(leftMs, fullMs),
    kind = AlertKind.Playing,
)

private fun passed(leftMs: Long, fullMs: Long): Int = if (fullMs <= 0) 0 else (100 - leftMs * 100 / fullMs).toInt().coerceIn(0, 100)

private fun roundedEnd(clock: Long, leftMs: Long): Long = (clock + leftMs + END_STEP_MS / 2) / END_STEP_MS * END_STEP_MS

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
    val passed = passed(leftMs, fullMs)
    val end = roundedEnd(clock, leftMs)
    return when (sleep) {
        Sleep.Off -> null
        Sleep.EndOfChapter -> SleepAlertContent(
            title = "Sleep timer",
            text = "Stops at the end of the chapter",
            endsAt = end.takeIf { playing },
            chip = "Chapter",
            buttons = listOf(SleepAlertAction.TurnOff),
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
