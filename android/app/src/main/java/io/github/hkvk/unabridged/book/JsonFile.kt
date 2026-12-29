package io.github.hkvk.unabridged.book

import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

/** One value kept in a file. A write either lands whole or leaves the old file as it was. */
class JsonFile<T>(private val file: File, private val serializer: KSerializer<T>) {
    private val json = Json { ignoreUnknownKeys = true }

    fun read(): T? = try {
        json.decodeFromString(serializer, file.readText())
    } catch (_: IOException) {
        null
    } catch (_: SerializationException) {
        null
    }

    fun write(value: T) {
        val draft = File(file.path + ".new")
        try {
            file.parentFile?.mkdirs()
            draft.writeText(json.encodeToString(serializer, value))
            Files.move(draft.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING)
        } catch (_: IOException) {
            draft.delete()
        }
    }
}
