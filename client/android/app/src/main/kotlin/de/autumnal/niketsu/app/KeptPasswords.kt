package de.autumnal.niketsu.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.core.content.edit
import de.autumnal.niketsu.Passwords
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

private const val STORE = "AndroidKeyStore"
private const val KEY = "passwords"
private const val CIPHER = "AES/GCM/NoPadding"

/** Of what GCM begins with and ends with: in bytes, and in bits. */
private const val NONCE = 12
private const val TAG = 128

/**
 * Keeps the password of the room in a file of the app's own, encrypted with a
 * key that never leaves the phone's Keystore. What goes wrong is thrown: the
 * library takes it as a place that keeps no password.
 */
internal class KeptPasswords(context: Context) : Passwords {
    private val kept = context.getSharedPreferences("passwords", Context.MODE_PRIVATE)

    override fun get(account: String): String? {
        val sealed = Base64.decode(kept.getString(account, null) ?: return null, Base64.NO_WRAP)
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG, sealed, 0, NONCE))
        return cipher.doFinal(sealed, NONCE, sealed.size - NONCE).decodeToString()
    }

    override fun set(account: String, password: String) {
        val cipher = Cipher.getInstance(CIPHER)
        // the Keystore picks the nonce, anew each time
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val sealed = cipher.iv + cipher.doFinal(password.encodeToByteArray())
        val written = kept.edit().putString(account, Base64.encodeToString(sealed, Base64.NO_WRAP)).commit()
        // the password leaves the config once this returns
        check(written) { "the password was not written" }
    }

    override fun delete(account: String) = kept.edit { remove(account) }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(STORE).apply { load(null) }
        return store.getKey(KEY, null) as SecretKey? ?: made()
    }

    private fun made(): SecretKey {
        val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val key = KeyGenParameterSpec.Builder(KEY, purposes)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE)
        return generator.apply { init(key) }.generateKey()
    }
}
