package io.github.hkvk.unabridged.playback

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

val SLEEP_MINUTES = listOf(15, 30, 45, 60)

/** A timer that has only just started still counts as its full length. */
private const val JUST_STARTED_MS = 60_000L

sealed interface Sleep {
    data object Off : Sleep

    data object EndOfChapter : Sleep

    /** [leftMs] of [fullMs] was left at [since], or is standing still when that is null. */
    data class Countdown(val leftMs: Long, val since: Long?, val fullMs: Long = leftMs) : Sleep {
        fun leftAt(now: Long): Long = (leftMs - (now - (since ?: now))).coerceAtLeast(0)
    }
}

/** Decides when to stop. Time only passes while a book is playing. */
class SleepTimer(private val now: () -> Long) {
    private val _state = MutableStateFlow<Sleep>(Sleep.Off)
    val state: StateFlow<Sleep> = _state.asStateFlow()

    private var playing = false

    fun startMinutes(minutes: Int) = count(minutes * 60_000L)

    fun startEndOfChapter() {
        _state.value = Sleep.EndOfChapter
    }

    fun addMinutes(minutes: Int) {
        val countdown = _state.value as? Sleep.Countdown ?: return
        val added = minutes * 60_000L
        count(countdown.leftAt(now()) + added, countdown.fullMs + added)
    }

    /** The next longer timer, then off: what one button can do. */
    fun step() {
        val left = leftMs() ?: 0
        val longer = SLEEP_MINUTES.firstOrNull { it * 60_000L > left + JUST_STARTED_MS }
        if (_state.value == Sleep.EndOfChapter || longer == null) turnOff() else startMinutes(longer)
    }

    fun turnOff() {
        _state.value = Sleep.Off
    }

    fun setPlaying(playing: Boolean) {
        this.playing = playing
        (_state.value as? Sleep.Countdown)?.let { count(it.leftAt(now()), it.fullMs) }
    }

    /** Time left on the clock, or null when no countdown is set. */
    fun leftMs(): Long? = (_state.value as? Sleep.Countdown)?.leftAt(now())

    private fun count(leftMs: Long, fullMs: Long = leftMs) {
        _state.value = Sleep.Countdown(leftMs, now().takeIf { playing }, fullMs)
    }
}
