package io.github.hkvk.unabridged.audible

import android.os.SystemClock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** A book the listener is waiting for opens without Audible's place after this. */
private const val PATIENCE_MS = 3_000L

/**
 * Where the listener is in their Audible books, on this phone and on their other
 * devices. Nothing here waits for the network except [look], and without an
 * account nothing happens.
 */
class Listening internal constructor(private val scope: CoroutineScope) {
    /** Runs one write at a time, so an older one never lands on a newer one. */
    private val disk = Dispatchers.IO.limitedParallelism(1)

    private val places = MutableStateFlow<PlaceSync?>(null)

    @Volatile
    private var marks: MarkSync? = null

    @Volatile
    private var stats: StatsSync? = null

    /** Books another device moved, by ASIN. The listener chooses with [goThere] or [stay]. */
    @OptIn(ExperimentalCoroutinesApi::class)
    val elsewhere: StateFlow<Map<String, Elsewhere>> =
        places.flatMapLatest { it?.elsewhere ?: flowOf(emptyMap()) }.stateIn(scope, SharingStarted.Eagerly, emptyMap())

    /** When sync was last turned on. A stretch of listening that began before isn't counted. */
    @Volatile
    private var syncingSince = 0L

    /**
     * Whether places, finished marks and listening time are shared with the listener's other devices. While they
     * aren't, nothing is sent and what other devices do is ignored. Places and marks made meanwhile go out once it is
     * on again. Listening time doesn't, as it isn't recorded.
     */
    @Volatile
    var syncing = true
        set(on) {
            if (field == on) return
            field = on
            if (on) syncingSince = System.currentTimeMillis()
            if (on) places.value?.askAgain()
            if (on) sendWaiting() else places.value?.forgetElsewhere()
        }

    private val _refused = MutableStateFlow<String?>(null)

    /** Books whose place was said to be turned down. Once each is enough, as it is sent again and again. */
    private val said = mutableSetOf<String>()

    /** The book, by ASIN, whose place Audible turned down, until [refusalSeen]. */
    val refused: StateFlow<String?> = _refused.asStateFlow()

    fun refusalSeen() {
        _refused.value = null
    }

    internal val waitingMarks: Map<String, Boolean> get() = marks?.waiting.orEmpty()

    internal suspend fun open(shelf: Shelf) {
        close()
        val account = shelf.account
        withContext(disk) {
            marks = MarkSync(shelf.marks, scope, disk, { syncing }) { asin, finished -> bridged { account.setFinished(asin, finished) } }
            stats = StatsSync(shelf.stats, scope, disk, { syncing }) { spans -> bridged { account.recordListening(spans) } }
            places.value = PlaceSync(
                shelf.places, shelf.elsewhere, scope, disk,
                look = { asins -> bridged { account.places(asins) } },
                send = { asin, positionMs -> bridged { account.setPlace(asin, positionMs.toULong()) } },
                refused = { asin -> if (synchronized(said) { said.add(asin) }) _refused.value = asin },
                clock = SystemClock::elapsedRealtime,
                syncing = { syncing },
            )
        }
        sendWaiting()
    }

    internal fun close() {
        places.value?.stop()
        places.value = null
        marks?.stop()
        marks = null
        stats?.stop()
        stats = null
        synchronized(said) { said.clear() }
        _refused.value = null
    }

    /** Sends what Audible doesn't have yet. */
    internal fun sendWaiting() {
        places.value?.wake()
        marks?.wake()
        stats?.wake()
    }

    /** Records a completed listening segment so it counts toward Audible's daily listening time and streaks. */
    fun recordListening(
        asin: String,
        startAtMs: Long,
        endAtMs: Long,
        startPositionMs: Long,
        endPositionMs: Long,
        lengthMs: Long,
        timezone: String,
        streaming: Boolean,
        online: Boolean,
        speed: Float,
    ) {
        if (startAtMs < syncingSince) return
        stats?.record(
            PendingListening(
                asin = asin,
                startAtMs = startAtMs,
                endAtMs = endAtMs,
                startPositionMs = startPositionMs,
                endPositionMs = endPositionMs,
                lengthMs = lengthMs,
                timezone = timezone,
                streaming = streaming,
                online = online,
                speed = speed,
            ),
        )
    }

    internal fun mark(asin: String, finished: Boolean, keepsPlace: Boolean) {
        marks?.set(asin, finished)
        if (finished) places.value?.clearElsewhere(asin) else if (!keepsPlace) places.value?.reset(asin)
        places.value?.wake()
    }

    /** Keeps a place that was reached here. It goes to Audible within half a minute, or at once with [now]. */
    fun heard(asin: String, positionMs: Long, now: Boolean = false) {
        places.value?.heard(asin, positionMs, now)
    }

    /** Sends an already-kept unsent place for [asin] right away, e.g. on pause. */
    fun flush(asin: String) {
        places.value?.flush(asin)
    }

    /** Takes in places that were heard on this phone without Audible being told, by ASIN. */
    fun adopt(heard: Map<String, Long>) {
        places.value?.adopt(heard)
    }

    /** Looks where other devices have got to. [elsewhere] has the answer. */
    fun check(asins: Collection<String>) {
        places.value?.check(asins)
    }

    /** The same for one book, and waits a few seconds for the answer. */
    suspend fun look(asin: String) {
        withTimeoutOrNull(PATIENCE_MS) { places.value?.checkNow(asin) }
    }

    /** Where to start a book that was never heard on this phone, or null when that isn't known. */
    fun takeOver(asin: String): Elsewhere? = places.value?.takeOver(asin)

    /** Goes on from the other device's place when only that one moved. Null when the listener has to choose. */
    fun follow(asin: String): Elsewhere? = places.value?.follow(asin)

    /** Goes on from the other device's place, which this returns. */
    fun goThere(asin: String): Elsewhere? = places.value?.goThere(asin)

    /** Stays at [positionMs], and has every device follow. */
    fun stay(asin: String, positionMs: Long) {
        places.value?.stay(asin, positionMs)
    }
}
