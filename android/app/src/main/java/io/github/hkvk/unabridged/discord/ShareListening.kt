package io.github.hkvk.unabridged.discord

import io.github.hkvk.unabridged.audible.Discord
import io.github.hkvk.unabridged.audible.bridge.Listening
import io.github.hkvk.unabridged.playback.NowPlaying
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map

/** How often to look whether the listener jumped. Discord counts along by itself, so little of this is sent. */
private const val LOOK_EVERY_MS = 3_000L

/** A little over the pause that Discord isn't told about, so a short one doesn't blink. */
private const val PAUSED_FOR_GOOD_MS = 3_500L

/** Keeps the listener's Discord profile showing what is played, while they share it. */
suspend fun shareListening(discord: Discord, now: Flow<NowPlaying?>, speed: Flow<Float>, listening: (NowPlaying, Float) -> Listening) {
    var shared = false
    val choices = discord.sharing.filterNotNull().map { it.choices }.distinctUntilChanged()
    combine(choices, now, speed, ::Triple).collectLatest { (choices, now, speed) ->
        if (!choices.enabled) {
            // Without ever having shared there is nothing to take down, and no need to connect.
            if (shared) discord.show(null)
            shared = false
            return@collectLatest
        }
        shared = true
        discord.show(now?.let { listening(it, speed) })
        if (now == null) return@collectLatest
        while (now.playing) {
            delay(LOOK_EVERY_MS)
            discord.show(listening(now, speed))
        }
        delay(PAUSED_FOR_GOOD_MS)
        discord.show(listening(now, speed))
    }
}

/** What Discord is told about [now] at [positionMs]. A book from the account has a public [coverUrl] and a [page] on Audible. */
fun listeningTo(now: NowPlaying, positionMs: Long, speed: Float, coverUrl: String?, page: String?): Listening {
    val chapter = now.chapter
    return Listening(
        id = now.book.id,
        title = now.book.title,
        author = now.book.author,
        chapter = chapter.title,
        coverUrl = coverUrl,
        audibleUrl = page,
        chapterElapsed = (positionMs - chapter.startMs).coerceIn(0, chapter.lengthMs) / 1000.0,
        chapterDuration = chapter.lengthMs / 1000.0,
        bookElapsed = positionMs.coerceIn(0, now.book.durationMs) / 1000.0,
        bookDuration = now.book.durationMs / 1000.0,
        playing = now.playing,
        rate = speed,
    )
}
