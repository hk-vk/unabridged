package io.github.hkvk.unabridged.audible

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SavedJsonTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val wanted = mapOf("B1" to Wanted("The Hobbit", 1_000, Problem.NoSpace))

    @Test
    fun `comes back as it was saved`() {
        val file = File(folder.root, "account/downloads.json")
        SavedJson(file, Wanted.serializer).write(wanted)
        assertEquals(wanted, SavedJson(file, Wanted.serializer).read())
        assertEquals(listOf(file), file.parentFile!!.listFiles()!!.toList())
    }

    @Test
    fun `a missing or damaged file reads as nothing`() {
        val file = File(folder.root, "downloads.json")
        assertNull(SavedJson(file, Wanted.serializer).read())
        file.writeText("{\"B1\":{\"tit")
        assertNull(SavedJson(file, Wanted.serializer).read())
    }

    @Test
    fun `a write that can't be made is let go`() {
        val blocked = File(folder.newFile("taken"), "downloads.json")
        SavedJson(blocked, Wanted.serializer).write(wanted)
        assertNull(SavedJson(blocked, Wanted.serializer).read())
    }
}
