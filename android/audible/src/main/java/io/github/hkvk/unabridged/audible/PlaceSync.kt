package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.HeardPlace
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.getAndUpdate
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Let cellular/Wi-Fi radios sleep during continuous playback; pause, seek and stop still sync immediately. */
private const val SEND_EVERY_MS = 2 * 60_000L

/**
 * Keeps one account's places the same here and on Audible. A place is on the
 * phone before it is sent, and never replaces one from another device that the
 * listener hasn't been asked about.
 */
internal class PlaceSync(
    private val keptFile: SavedJson<Map<String, KeptPlace>>,
    private val elsewhereFile: SavedJson<Map<String, Elsewhere>>,
    private val scope: CoroutineScope,
    /** Runs one write at a time, so an older place never lands on a newer one. */
    private val disk: CoroutineDispatcher,
    private val look: suspend (asins: List<String>) -> List<HeardPlace>,
    private val send: suspend (asin: String, positionMs: Long) -> Unit,
    /** Told when Audible turns a place down. It is still kept here. */
    private val refused: (asin: String) -> Unit,
    private val clock: () -> Long,
    /** While this is false, places are only kept here, and other devices' are left alone. */
    private val syncing: () -> Boolean = { true },
) {
    private val kept = MutableStateFlow(keptFile.read().orEmpty())
    private val _elsewhere = MutableStateFlow(if (syncing()) elsewhereFile.read().orEmpty() else emptyMap())
    private val asked = MutableStateFlow<Set<String>>(emptySet())
    /** Books explicitly reset to 0:00 (e.g. marked unfinished) whose stale remote end position should be overwritten, not prompted. */
    private val resetting = MutableStateFlow<Set<String>>(emptySet())
    private val oneRound = Mutex()
    private val worker = Worker(scope) { round(asked.getAndUpdate { emptySet() }, onlyAsked = false) }
    private var wokenAt: Long? = null

    /** By ASIN. */
    val elsewhere: StateFlow<Map<String, Elsewhere>> = _elsewhere.asStateFlow()

    /** Sends what is waiting. */
    fun wake() = worker.wake()

    fun stop() = worker.stop()

    /** Sync was turned off: there is no other device to follow or ask about. */
    fun forgetElsewhere() = changeElsewhere { emptyMap() }

    /** Sync was turned on: a book that went back to its beginning meanwhile may have been heard elsewhere since. */
    fun askAgain() {
        resetting.value = emptySet()
    }

    /** Looks where other devices have got to in these books. */
    fun check(asins: Collection<String>) {
        if (!syncing()) return
        asked.update { it + asins }
        wake()
    }

    /** The same, for one book and now, without blocking behind unrelated unsent books. */
    suspend fun checkNow(asin: String) {
        round(setOf(asin), onlyAsked = true)
        if (kept.value.values.any { it.unsent }) wake()
    }

    /** Sends an already-kept unsent place for [asin] right away (e.g. on pause). */
    fun flush(asin: String) {
        if (kept.value[asin]?.unsent != true) return
        wokenAt = clock()
        wake()
    }

    /** Drops a stale remote prompt when a book is marked finished locally. */
    fun clearElsewhere(asin: String) {
        resetting.update { it - asin }
        val old = _elsewhere.value[asin]?.positionMs
        if (old != null && asin in kept.value) {
            change(asin) { (it ?: KeptPlace(old)).seeing(old) }
        }
        settled(asin)
    }

    /** Resets a book back to 0:00 (e.g. marked unfinished) and pushes 0:00 without prompting about Audible's stale end position. */
    fun reset(asin: String) {
        val old = _elsewhere.value[asin]?.positionMs
        resetting.update { it + asin }
        change(asin) { current ->
            val base = current ?: KeptPlace(0L)
            val seen = listOfNotNull(base.agreedMs, old).fold(base, KeptPlace::seeing)
            seen.copy(positionMs = 0L, agreedMs = if (base.agreedMs == 0L) 0L else null)
        }
        settled(asin)
        wokenAt = clock()
        wake()
    }

    /** Keeps a place, and sends it [now] or within half a minute. */
    fun heard(asin: String, positionMs: Long, now: Boolean) {
        change(asin) { (it ?: KeptPlace(positionMs)).copy(positionMs = positionMs) }
        val time = clock()
        if (!now && wokenAt?.let { time - it < SEND_EVERY_MS } == true) return
        wokenAt = time
        wake()
    }

    /** Takes in places heard before they could be kept here. What is kept already stays as it is. */
    fun adopt(heard: Map<String, Long>) {
        val missed = heard - kept.value.keys
        if (missed.isEmpty()) return
        missed.forEach { (asin, positionMs) -> change(asin) { it ?: KeptPlace(positionMs) } }
        wake()
    }

    /** Starts from another device's place in a book that was never heard here. Null when there is none. */
    fun takeOver(asin: String): Elsewhere? = if (asin in kept.value) null else goThere(asin)

    /** Goes to the other device's place if the book wasn't heard here since. Otherwise it is null, and the listener's to choose. */
    fun follow(asin: String): Elsewhere? {
        val there = _elsewhere.value[asin] ?: return null
        return if (there.bothMoved || kept.value[asin]?.unsent == true) null else goThere(asin)
    }

    fun goThere(asin: String): Elsewhere? {
        val there = _elsewhere.value[asin] ?: return null
        change(asin) { (it ?: KeptPlace(there.positionMs)).copy(positionMs = there.positionMs).agreeing(there.positionMs) }
        settled(asin)
        return there
    }

    /** Has Audible take the place here, instead of the other device's. */
    fun stay(asin: String, positionMs: Long) {
        val there = _elsewhere.value[asin] ?: return
        change(asin) { (it ?: KeptPlace(positionMs)).copy(positionMs = positionMs).agreeing(there.positionMs) }
        settled(asin)
        wake()
    }

    private suspend fun round(asked: Set<String>, onlyAsked: Boolean) = oneRound.withLock {
        if (!syncing()) return@withLock
        val asins = if (onlyAsked) asked else kept.value.filterValues { it.unsent }.keys + asked
        if (asins.isEmpty()) return@withLock
        try {
            val there = look(asins.toList()).associateBy { it.asin }
            asins.forEach { settle(it, there[it]) }
        } catch (_: AudibleException) {
            // What wasn't sent is still kept, and goes with the next round.
            this.asked.update { it + asked }
        }
    }

    private suspend fun settle(asin: String, there: HeardPlace?) {
        // Turned off while Audible was answering.
        if (!syncing()) return
        val here = kept.value[asin]
        val placeMs = there?.positionMs?.toLong()
        val isResetting = asin in resetting.value
        if (!isResetting && placeMs != null && here?.movedElsewhere(placeMs) != false) {
            val place = Elsewhere(placeMs, there.heardAtMs, bothMoved = here?.unsent == true)
            return changeElsewhere { it + (asin to place) }
        }
        settled(asin)
        if (here == null) return
        // Before it is sent: an answer that gets lost must not make it look like another device's.
        change(asin) { place -> listOfNotNull(placeMs, here.positionMs).fold(place ?: here, KeptPlace::seeing) }
        if (!here.unsent) {
            if (isResetting) resetting.update { it - asin }
            return
        }
        try {
            send(asin, here.positionMs)
        } catch (error: AudibleException) {
            if (error.problem.stopsSending) throw error
            return refused(asin)
        }
        if (isResetting) resetting.update { it - asin }
        change(asin) { (it ?: here).agreeing(here.positionMs) }
    }

    private fun settled(asin: String) {
        if (asin in _elsewhere.value) changeElsewhere { it - asin }
    }

    private fun change(asin: String, edit: (KeptPlace?) -> KeptPlace) {
        val before = kept.getAndUpdate { it + (asin to edit(it[asin])) }
        if (before != kept.value) scope.launch(disk) { keptFile.write(kept.value) }
    }

    private fun changeElsewhere(edit: (Map<String, Elsewhere>) -> Map<String, Elsewhere>) {
        _elsewhere.update(edit)
        scope.launch(disk) { elsewhereFile.write(_elsewhere.value) }
    }
}
