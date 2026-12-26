package app.mystify.android.core

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.core.content.edit
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The key that encrypts the saved login. It lies on disk wrapped by a second key, which the
 * Android Keystore never hands out.
 */
class KeyVault(context: Context) {
    private val prefs = context.getSharedPreferences("vault", Context.MODE_PRIVATE)

    fun key(): ByteArray = open() ?: create()

    private fun open(): ByteArray? {
        val (iv, wrapped) = prefs.getString(KEY, null)?.split(":")?.map { Base64.decode(it, Base64.NO_WRAP) } ?: return null
        return try {
            cipher(Cipher.DECRYPT_MODE, GCMParameterSpec(128, iv)).doFinal(wrapped)
        } catch (_: GeneralSecurityException) {
            // The Keystore lost its key, which happens after some system updates. The login that it
            // protected cannot be read any more, so the listener signs in again.
            null
        }
    }

    private fun create(): ByteArray {
        val key = ByteArray(32).also(SecureRandom()::nextBytes)
        val cipher = cipher(Cipher.ENCRYPT_MODE, null)
        val parts = listOf(cipher.doFinal(key).let { cipher.iv to it }).flatMap { listOf(it.first, it.second) }
        prefs.edit(commit = true) { putString(KEY, parts.joinToString(":") { Base64.encodeToString(it, Base64.NO_WRAP) }) }
        return key
    }

    private fun cipher(mode: Int, spec: GCMParameterSpec?) =
        Cipher.getInstance("AES/GCM/NoPadding").apply { init(mode, wrapper(), spec) }

    private fun wrapper(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val spec = KeyGenParameterSpec.Builder(ALIAS, purposes)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    private companion object {
        const val KEY = "login"
        const val ALIAS = "mystify-login"
    }
}
