package io.github.hkvk.unabridged.audible

import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runInterruptible

private const val PATIENCE_MS = 15_000

/** Cover pictures, fetched once each. They are public, so nothing about the listener is sent. */
internal class Covers(private val directory: File) {
    private val loading = Dispatchers.IO.limitedParallelism(4)

    /** Null when there is none, or it can't be fetched now. */
    suspend fun file(asin: String, address: String?): File? = fetched(address, "$asin.jpg")

    suspend fun large(asin: String, address: String?): File? = fetched(address, "$asin.large.jpg")

    private suspend fun fetched(address: String?, name: String): File? {
        val file = File(directory, name)
        val url = address?.takeIf { it.startsWith("https://") } ?: return null
        return runInterruptible(loading) {
            try {
                file.also { if (!it.exists()) fetch(url, it) }
            } catch (_: IOException) {
                null
            }
        }
    }

    private fun fetch(url: String, file: File) {
        directory.mkdirs()
        val draft = File.createTempFile("cover", null, directory)
        val connection = URL(url).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = PATIENCE_MS
            connection.readTimeout = PATIENCE_MS
            connection.inputStream.use { from -> draft.outputStream().use(from::copyTo) }
            Files.move(draft.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING)
        } finally {
            connection.disconnect()
            draft.delete()
        }
    }
}
