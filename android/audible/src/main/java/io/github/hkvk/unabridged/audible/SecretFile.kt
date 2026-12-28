package io.github.hkvk.unabridged.audible

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import io.github.hkvk.unabridged.audible.bridge.Vault
import io.github.hkvk.unabridged.audible.bridge.VaultException
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

private const val KEYSTORE = "AndroidKeyStore"
private const val KEY = "audible"
private const val CIPHER = "AES/GCM/NoPadding"
private const val NONCE_BYTES = 12
private const val TAG_BITS = 128

/**
 * One secret in a file, encrypted with a key that never leaves the phone's
 * keystore. Keep [file] where backups don't reach: on another phone the key is
 * missing and the file is useless.
 */
internal class SecretFile(private val file: File) : Vault {

    /** Null when nothing is kept, or when the key is gone and it can't be read any more. */
    override fun load(): ByteArray? = attempt {
        val key = key()
        if (key == null || !file.exists()) return null
        val sealed = file.readBytes()
        if (sealed.size <= NONCE_BYTES) return null
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 0, NONCE_BYTES))
        cipher.updateAAD(file.name.toByteArray())
        try {
            cipher.doFinal(sealed, NONCE_BYTES, sealed.size - NONCE_BYTES)
        } catch (_: AEADBadTagException) {
            null
        }
    }

    override fun save(secret: ByteArray) = attempt {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, key() ?: newKey())
        cipher.updateAAD(file.name.toByteArray())
        val sealed = cipher.iv + cipher.doFinal(secret)
        val draft = File(file.path + ".new")
        draft.writeBytes(sealed)
        Files.move(draft.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING)
        Unit
    }

    override fun delete() = attempt {
        Files.deleteIfExists(file.toPath())
        Unit
    }

    private fun key(): SecretKey? =
        KeyStore.getInstance(KEYSTORE).apply { load(null) }.getKey(KEY, null) as SecretKey?

    private fun newKey(): SecretKey {
        val use = KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).apply { init(use) }.generateKey()
    }

    private inline fun <T> attempt(work: () -> T): T = try {
        work()
    } catch (error: IOException) {
        throw VaultException.Failed(error.javaClass.simpleName)
    } catch (error: GeneralSecurityException) {
        throw VaultException.Failed(error.javaClass.simpleName)
    }
}
