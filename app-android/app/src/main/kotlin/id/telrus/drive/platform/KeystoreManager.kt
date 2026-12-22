package id.telrus.drive.platform

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.UiError
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Wraps the 32-byte database master key with a key that stays in the Android Keystore.
 *
 * The wrapping key does not require user authentication, because transfers continue while the
 * screen is locked. App lock is a separate gate on the interface. If the wrapping key is lost
 * (app data cleared, or the system invalidates it) the wrapped key cannot be opened again.
 */
class KeystoreManager(private val file: File, private val wrapping: WrappingKey) {
    enum class Status { None, Stored, Lost }

    /** Source of the wrapping key, separate so the file handling can be tested. */
    interface WrappingKey {
        /** @return the key, or null when it does not exist. */
        fun find(): SecretKey?
        fun create(): SecretKey
    }

    @Synchronized
    fun status(): Status {
        if (!file.exists()) return Status.None
        return try {
            open().fill(0)
            Status.Stored
        } catch (_: EngineException) {
            Status.Lost
        }
    }

    /**
     * The caller must overwrite the returned array after handing it to the engine.
     * An existing file that cannot be opened is reported, never replaced, because replacing it
     * would make existing data unreadable for good.
     */
    @Synchronized
    fun loadOrCreate(): ByteArray {
        if (file.exists()) return open()
        val key = ByteArray(KEY_BYTES).also { SecureRandom().nextBytes(it) }
        try {
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.ENCRYPT_MODE, wrapping.find() ?: wrapping.create())
            val sealed = cipher.doFinal(key)
            file.parentFile?.mkdirs()
            val temp = File(file.path + ".tmp")
            temp.outputStream().use {
                it.write(byteArrayOf(VERSION, cipher.iv.size.toByte()) + cipher.iv + sealed)
                it.fd.sync()
            }
            if (!temp.renameTo(file)) throw IOException("rename")
            return key
        } catch (e: GeneralSecurityException) {
            key.fill(0)
            throw unavailable(e)
        } catch (e: IOException) {
            key.fill(0)
            throw EngineException(UiError(ErrorCode.Io)).apply { initCause(e) }
        }
    }

    private fun open(): ByteArray {
        try {
            val data = file.readBytes()
            if (data.size < 2 || data[0] != VERSION || data.size <= 2 + data[1]) throw GeneralSecurityException("format")
            val iv = data.copyOfRange(2, 2 + data[1])
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, wrapping.find() ?: throw GeneralSecurityException("no key"), GCMParameterSpec(TAG_BITS, iv))
            val key = cipher.doFinal(data, 2 + iv.size, data.size - 2 - iv.size)
            if (key.size != KEY_BYTES) throw GeneralSecurityException("length")
            return key
        } catch (e: GeneralSecurityException) {
            throw unavailable(e)
        } catch (e: IOException) {
            throw unavailable(e)
        }
    }

    private fun unavailable(cause: Exception) = EngineException(UiError(ErrorCode.KeyUnavailable)).apply { initCause(cause) }

    private class AndroidKey(private val strongBox: Boolean) : WrappingKey {
        override fun find(): SecretKey? = KeyStore.getInstance(PROVIDER).apply { load(null) }.getKey(ALIAS, null) as SecretKey?

        override fun create(): SecretKey {
            if (strongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                try {
                    return generate(spec().setIsStrongBoxBacked(true).build())
                } catch (_: StrongBoxUnavailableException) {
                    // The regular Keystore is used instead.
                }
            }
            return generate(spec().build())
        }

        private fun spec() = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)

        private fun generate(spec: KeyGenParameterSpec): SecretKey =
            KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER).apply { init(spec) }.generateKey()
    }

    companion object {
        const val KEY_BYTES = 32
        private const val VERSION: Byte = 1
        private const val TAG_BITS = 128
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val PROVIDER = "AndroidKeyStore"
        private const val ALIAS = "telrus_db_key"

        fun create(context: Context) = KeystoreManager(
            File(context.noBackupFilesDir, "db.key"),
            AndroidKey(
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
                    context.packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE),
            ),
        )
    }
}
