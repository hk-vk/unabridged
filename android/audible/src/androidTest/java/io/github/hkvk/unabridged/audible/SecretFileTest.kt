package io.github.hkvk.unabridged.audible

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class SecretFileTest {
    private val file = File(InstrumentationRegistry.getInstrumentation().targetContext.noBackupFilesDir, "secret-test")
    private val secret = "Atnr|a-refresh-token".toByteArray()

    @After
    fun clean() {
        file.delete()
    }

    @Test
    fun keepsASecretThatOnlyItCanRead() {
        assertNull(SecretFile(file).load())
        SecretFile(file).save(secret)
        assertArrayEquals(secret, SecretFile(file).load())
        assertFalse(String(file.readBytes(), Charsets.ISO_8859_1).contains("Atnr"))
    }

    @Test
    fun aFileFromElsewhereReadsAsNothing() {
        SecretFile(file).save(secret)
        val bytes = file.readBytes()
        file.writeBytes(bytes.also { it[it.lastIndex] = (it.last() + 1).toByte() })
        assertNull(SecretFile(file).load())
        file.writeBytes(byteArrayOf(1, 2, 3))
        assertNull(SecretFile(file).load())
    }

    @Test
    fun forgetsWhenAsked() {
        SecretFile(file).save(secret)
        SecretFile(file).delete()
        assertFalse(file.exists())
        assertNull(SecretFile(file).load())
    }
}
