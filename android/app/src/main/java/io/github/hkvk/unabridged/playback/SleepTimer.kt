package io.github.hkvk.unabridged.playback

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

sealed interface Sleep {
    data object Off : Sleep

    data object EndOfChapter : Sleep

    /** [leftMs] was left at [since], or is standing still when that is null. */
    data class Countdown(val leftMs: Long, val since: Long?) : Sleep {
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
        count(countdown.leftAt(now()) + minutes * 60_000L)
    }

    fun turnOff() {
        _state.value = Sleep.Off
    }

    fun setPlaying(playing: Boolean) {
        this.playing = playing
        (_state.value as? Sleep.Countdown)?.let { count(it.leftAt(now())) }
    }

    /** Time left on the clock, or null when no countdown is set. */
    fun leftMs(): Long? = (_state.value as? Sleep.Countdown)?.leftAt(now())

    private fun count(leftMs: Long) {
        _state.value = Sleep.Countdown(leftMs, now().takeIf { playing })
    }
}
