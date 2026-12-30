package io.github.hkvk.unabridged.audiobookshelf

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsVault
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsVaultException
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
private const val KEY_ALIAS = "audiobookshelf"
private const val CIPHER = "AES/GCM/NoPadding"
private const val NONCE_BYTES = 12
private const val TAG_BITS = 128

/**
 * Encrypted token file backed by Android Keystore AES-GCM. Only access and
 * refresh tokens live here; passwords are never stored.
 */
internal class AbsSecretFile(private val file: File) : AbsVault {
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
        KeyStore.getInstance(KEYSTORE).apply { load(null) }.getKey(KEY_ALIAS, null) as SecretKey?

    private fun newKey(): SecretKey {
        val spec = KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).apply { init(spec) }.generateKey()
    }

    private inline fun <T> attempt(work: () -> T): T = try {
        work()
    } catch (error: IOException) {
        throw AbsVaultException.Failed(error.javaClass.simpleName)
    } catch (error: GeneralSecurityException) {
        throw AbsVaultException.Failed(error.javaClass.simpleName)
    }
}
