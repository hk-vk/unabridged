package io.github.hkvk.unabridged.playback

import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy.LoadErrorInfo
import io.github.hkvk.unabridged.audible.Problem

private const val LONGEST_WAIT_MS = 10_000L

/** About five minutes of trying. After that the listener is told, and the phone can rest. */
private const val MOST_TRIES = 34

/** Keeps a streamed book (Audible or Audiobookshelf) waiting through a tunnel or a lift, so it goes on by itself once the connection is back. */
@UnstableApi
class Reconnect : DefaultLoadErrorHandlingPolicy() {
    override fun getMinimumLoadableRetryCount(dataType: Int): Int = Int.MAX_VALUE

    override fun getRetryDelayMsFor(info: LoadErrorInfo): Long = when (audibleProblem(info.exception)) {
        Problem.Offline, Problem.Busy -> retryDelayMs(info.errorCount)
        null -> when {
            isTransientHttp(info.exception) -> retryDelayMs(info.errorCount)
            info.errorCount > super.getMinimumLoadableRetryCount(C.DATA_TYPE_MEDIA) -> C.TIME_UNSET
            else -> super.getRetryDelayMsFor(info)
        }
        else -> C.TIME_UNSET
    }
}

private fun isTransientHttp(error: Throwable): Boolean {
    val http = generateSequence<Throwable>(error) { it.cause }
        .filterIsInstance<HttpDataSource.HttpDataSourceException>()
        .firstOrNull() ?: return false
    return when (http) {
        is HttpDataSource.InvalidResponseCodeException -> http.responseCode == 408 || http.responseCode == 429 || http.responseCode >= 500
        else -> true
    }
}

/** How long to wait after the [failures]th failure in a row, or [C.TIME_UNSET] to give up. */
fun retryDelayMs(failures: Int): Long = if (failures > MOST_TRIES) C.TIME_UNSET else minOf(failures * 1_000L, LONGEST_WAIT_MS)
