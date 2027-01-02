package io.github.hkvk.unabridged.readalong.engine

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import java.util.zip.GZIPInputStream
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface ModelState {
    /** [fraction] is what an earlier try left, which the next one goes on from. */
    data class Missing(val fraction: Float = 0f, val problem: ModelProblem? = null) : ModelState

    data class Downloading(val fraction: Float) : ModelState

    /** An existing on-disk model stays usable while a newer revision downloads in place. */
    data class Updating(val fraction: Float, val problem: ModelProblem? = null) : ModelState

    data object Ready : ModelState
}

/** True whenever a usable model file is already on disk (including during an in-place update). */
val ModelState.isUsable: Boolean
    get() = this is ModelState.Ready || this is ModelState.Updating

enum class ModelProblem { Offline, NoSpace, Damaged }

/** A model that can read a language, and whether it is on the phone. */
data class Choice(val model: SpeechModel, val state: ModelState)

/**
 * Picks the model for a language from what [states] says of each that can read it, the first choice first. One that is
 * here wins, so nobody is asked to download something for a book the phone can read. Then one on its way.
 */
fun choose(states: List<Choice>): Choice =
    states.find { it.state.isUsable }
        ?: states.find { it.state is ModelState.Downloading }
        ?: states.find { it.isStarted }
        ?: states.first()

/**
 * What to offer the listener out of [states], the recommended one first. Several language packs can read English, which
 * is no choice worth making, so only the best of them is there, and any whose download has started.
 */
fun offered(states: List<Choice>): List<Choice> {
    val pack = states.find { it.model.isPack }
    return states.filter { !it.model.isPack || it == pack || it.isStarted }
}

private val Choice.isStarted: Boolean
    get() = when (state) {
        is ModelState.Missing -> state.fraction > 0 || state.problem != null
        else -> true
    }

/**
 * Downloads the speech models and keeps them. Call it from the main thread. On a [smallPhone] language packs come first
 * for every language, as they need the least memory.
 */
class SpeechModels(
    private val folder: File,
    private val scope: CoroutineScope,
    models: List<SpeechModel> = SpeechModel.all,
    private val smallPhone: Boolean = false,
) {
    private val diskSizes = ConcurrentHashMap<String, Long>()
    private val states = models.associate { it.id to MutableStateFlow(stateOnDisk(it)) }
    private val downloads = mutableMapOf<String, Job>()

    fun state(model: SpeechModel): StateFlow<ModelState> = states.getValue(model.id).asStateFlow()

    /** All that can read [language], the first choice first. It changes when a model comes or goes. */
    fun choices(language: SpokenLanguage): Flow<List<Choice>> {
        val models = inOrder(language)
        return combine(models.map(::state)) { now -> models.zip(now.toList(), ::Choice) }.distinctUntilChanged()
    }

    /** What to read [language] with right now. */
    fun chosen(language: SpokenLanguage): SpeechModel = choose(inOrder(language).map { Choice(it, state(it).value) }).model

    /** What to download for [language] on this phone. */
    fun recommended(language: SpokenLanguage): SpeechModel = inOrder(language).first()

    internal fun inOrder(language: SpokenLanguage): List<SpeechModel> =
        if (smallPhone) language.models.sortedBy { !it.isPack } else language.models

    /** A newer pack superseding [model] that isn't ready yet (e.g. `en` replacing `en-ru-uk`). */
    fun upgradeFor(model: SpeechModel): SpeechModel? {
        if (model.id != "en-ru-uk") return null
        val newer = LanguagePacks.all.firstOrNull { it.id == "en" } ?: return null
        val state = states[newer.id]?.value ?: return null
        return newer.takeIf { !state.isUsable }
    }

    /** Whether a newer version of this same pack ID is available on disk (cached in memory, no main-thread I/O). */
    fun hasUpdate(model: SpeechModel): Boolean {
        val expected = model.unpacked ?: return false
        val size = diskSizes[model.id] ?: return false
        return size != expected
    }

    /** Downloads a fresh copy of [model] (or its [upgradeFor]) without breaking the existing file until verified. */
    fun update(model: SpeechModel, keepLanguages: Collection<SpokenLanguage> = emptyList()) {
        val target = upgradeFor(model) ?: model
        val current = states.getValue(target.id).value
        if (current is ModelState.Downloading || (current is ModelState.Updating && current.problem == null)) return
        val wasReady = current.isUsable
        val retiring = target.id == "en" && model.id == "en-ru-uk" &&
            SpokenLanguage.Russian !in keepLanguages && SpokenLanguage.Ukrainian !in keepLanguages
        states.getValue(target.id).value =
            if (wasReady) ModelState.Updating(0f) else ModelState.Downloading(fraction(target))
        downloads[target.id] = scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    // Drop any stale partial file from an older revision before an in-place update.
                    if (wasReady) partial(target).delete()
                    fetch(target) { frac ->
                        states.getValue(target.id).value =
                            if (wasReady) ModelState.Updating(frac) else ModelState.Downloading(frac)
                    }
                    diskSizes[target.id] = file(target).length()
                }
                // Mark the new pack Ready BEFORE retiring the old one so Read along never flashes NeedsSpeech.
                states.getValue(target.id).value = ModelState.Ready
                if (retiring) delete(model)
            } catch (error: ModelException) {
                states.getValue(target.id).value =
                    if (wasReady) ModelState.Updating(0f, error.problem) else ModelState.Missing(fraction(target), error.problem)
            } catch (_: IOException) {
                states.getValue(target.id).value =
                    if (wasReady) ModelState.Updating(0f, ModelProblem.Offline) else ModelState.Missing(fraction(target), ModelProblem.Offline)
            }
        }
    }

    /** Goes on where an earlier download stopped. */
    fun download(model: SpeechModel) {
        val state = states.getValue(model.id)
        if (state.value !is ModelState.Missing) return
        state.value = ModelState.Downloading(fraction(model))
        downloads[model.id] = scope.launch {
            state.value = try {
                withContext(Dispatchers.IO) {
                    fetch(model) { state.value = ModelState.Downloading(it) }
                    diskSizes[model.id] = file(model).length()
                }
                ModelState.Ready
            } catch (error: ModelException) {
                ModelState.Missing(fraction(model), error.problem)
            } catch (_: IOException) {
                ModelState.Missing(fraction(model), ModelProblem.Offline)
            }
        }
    }

    /** As [delete], and it goes on when the page that asked is gone. */
    fun remove(model: SpeechModel) {
        scope.launch { delete(model) }
    }

    /** Stops a download as well. */
    suspend fun delete(model: SpeechModel) {
        downloads.remove(model.id)?.cancelAndJoin()
        withContext(Dispatchers.IO) {
            file(model).delete()
            partial(model).delete()
        }
        diskSizes.remove(model.id)
        states.getValue(model.id).value = ModelState.Missing()
    }

    internal fun file(model: SpeechModel) = File(folder, "${model.id}.${if (model.isPack) "tzf" else "gguf"}")

    private fun partial(model: SpeechModel) = File(folder, "${model.id}.part")

    private fun fraction(model: SpeechModel) = partial(model).length().toFloat() / model.bytes

    private fun stateOnDisk(model: SpeechModel): ModelState {
        val f = file(model)
        return if (f.exists()) {
            diskSizes[model.id] = f.length()
            ModelState.Ready
        } else {
            ModelState.Missing(fraction(model))
        }
    }

    private fun moveReplacing(from: File, to: File) {
        try {
            Files.move(from.toPath(), to.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
        } catch (_: AtomicMoveNotSupportedException) {
            Files.move(from.toPath(), to.toPath(), StandardCopyOption.REPLACE_EXISTING)
        }
    }

    private suspend fun fetch(model: SpeechModel, onProgress: (Float) -> Unit) {
        folder.mkdirs()
        val partial = partial(model)
        if (folder.usableSpace < model.bytes - partial.length() + (model.unpacked ?: 0) + KEEP_FREE) throw ModelException(ModelProblem.NoSpace)
        if (partial.length() < model.bytes) receive(model, partial, onProgress)
        if (partial.length() < model.bytes) throw IOException("The download ended early")
        if (partial.length() > model.bytes || sha256(partial) != model.sha256) {
            partial.delete()
            throw ModelException(ModelProblem.Damaged)
        }
        if (model.unpacked != null) {
            val unpacked = File(folder, "${model.id}.unpacked")
            try {
                unpack(partial, unpacked, model.unpacked)
                partial.delete()
                moveReplacing(unpacked, file(model))
            } catch (error: Throwable) {
                unpacked.delete()
                throw error
            }
            return
        }
        moveReplacing(partial, file(model))
    }

    private suspend fun receive(model: SpeechModel, partial: File, onProgress: (Float) -> Unit) {
        val connection = URL(model.url).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            // Android's own user agent names the phone.
            connection.setRequestProperty("User-Agent", "Unabridged")
            if (partial.length() > 0) connection.setRequestProperty("Range", "bytes=${partial.length()}-")
            val goesOn = when (connection.responseCode) {
                HttpURLConnection.HTTP_PARTIAL -> true
                HttpURLConnection.HTTP_OK -> false
                else -> throw IOException("The server answered ${connection.responseCode}")
            }
            var received = if (goesOn) partial.length() else 0
            FileOutputStream(partial, goesOn).use { output ->
                val buffer = ByteArray(BUFFER)
                connection.inputStream.use { input ->
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val count = input.read(buffer)
                        if (count < 0) break
                        output.write(buffer, 0, count)
                        received += count
                        onProgress(received.toFloat() / model.bytes)
                    }
                }
            }
        } finally {
            connection.disconnect()
        }
    }

    /** Beside the final place, so that whatever stops the app never leaves half a pack there. */
    private fun unpack(from: File, to: File, bytes: Long) {
        val size = GZIPInputStream(from.inputStream(), BUFFER).use { input -> to.outputStream().use { input.copyTo(it, BUFFER) } }
        if (size != bytes) {
            from.delete()
            to.delete()
            throw ModelException(ModelProblem.Damaged)
        }
    }

    private fun sha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(BUFFER)
            while (true) {
                val count = input.read(buffer)
                if (count < 0) break
                digest.update(buffer, 0, count)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private class ModelException(val problem: ModelProblem) : IOException()

    private companion object {
        const val TIMEOUT_MS = 30_000
        const val BUFFER = 256 * 1024

        /** Left alone on the phone, so a model never fills it up. */
        const val KEEP_FREE = 200_000_000L
    }
}
