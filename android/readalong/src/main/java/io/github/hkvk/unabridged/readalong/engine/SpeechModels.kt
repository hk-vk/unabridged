package io.github.hkvk.unabridged.readalong.engine

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface ModelState {
    /** [fraction] is what an earlier try left, which the next one goes on from. */
    data class Missing(val fraction: Float = 0f, val problem: ModelProblem? = null) : ModelState

    data class Downloading(val fraction: Float) : ModelState

    data object Ready : ModelState
}

enum class ModelProblem { Offline, NoSpace, Damaged }

/** Downloads the speech models and keeps them. Call it from the main thread. */
class SpeechModels(private val folder: File, private val scope: CoroutineScope, models: List<SpeechModel> = SpeechModel.all) {
    private val states = models.associate { it.id to MutableStateFlow(stateOnDisk(it)) }
    private val downloads = mutableMapOf<String, Job>()

    fun state(model: SpeechModel): StateFlow<ModelState> = states.getValue(model.id).asStateFlow()

    /** Goes on where an earlier download stopped. */
    fun download(model: SpeechModel) {
        val state = states.getValue(model.id)
        if (state.value !is ModelState.Missing) return
        state.value = ModelState.Downloading(fraction(model))
        downloads[model.id] = scope.launch {
            state.value = try {
                withContext(Dispatchers.IO) { fetch(model) { state.value = ModelState.Downloading(it) } }
                ModelState.Ready
            } catch (error: ModelException) {
                ModelState.Missing(fraction(model), error.problem)
            } catch (_: IOException) {
                ModelState.Missing(fraction(model), ModelProblem.Offline)
            }
        }
    }

    /** Stops a download as well. */
    suspend fun delete(model: SpeechModel) {
        downloads.remove(model.id)?.cancelAndJoin()
        withContext(Dispatchers.IO) {
            file(model).delete()
            partial(model).delete()
        }
        states.getValue(model.id).value = ModelState.Missing()
    }

    internal fun file(model: SpeechModel) = File(folder, "${model.id}.gguf")

    private fun partial(model: SpeechModel) = File(folder, "${model.id}.part")

    private fun fraction(model: SpeechModel) = partial(model).length().toFloat() / model.bytes

    private fun stateOnDisk(model: SpeechModel) =
        if (file(model).exists()) ModelState.Ready else ModelState.Missing(fraction(model))

    private suspend fun fetch(model: SpeechModel, onProgress: (Float) -> Unit) {
        folder.mkdirs()
        val partial = partial(model)
        if (folder.usableSpace < model.bytes - partial.length() + KEEP_FREE) throw ModelException(ModelProblem.NoSpace)
        if (partial.length() < model.bytes) receive(model, partial, onProgress)
        if (partial.length() < model.bytes) throw IOException("The download ended early")
        if (partial.length() > model.bytes || sha256(partial) != model.sha256) {
            partial.delete()
            throw ModelException(ModelProblem.Damaged)
        }
        Files.move(partial.toPath(), file(model).toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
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
