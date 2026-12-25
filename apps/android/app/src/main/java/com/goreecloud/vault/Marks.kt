// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.security.KeyStore
import javax.crypto.KeyGenerator

private const val STORE = "AndroidKeyStore"

/**
 * Which save of the vault is the newest, written down where the files of the app
 * are not: in the names of keys that Android keeps. Nobody uses the keys. What a
 * name means, only Rust knows, in `apps/shared/src/names.rs`, which also calls
 * this. If anything goes wrong, the answer is null or false, and never a guess.
 */
@Suppress("unused") // Rust calls all three.
internal class Marks {
    private val keys = KeyStore.getInstance(STORE).apply { load(null) }

    /** All names, one in each line. */
    fun all(): ByteArray? = attempt { keys.aliases().asSequence().joinToString("\n").toByteArray() }

    /** Android answers only once the key is stored for good. */
    fun make(name: ByteArray): Boolean = attempt {
        val rules = KeyGenParameterSpec.Builder(String(name), KeyProperties.PURPOSE_SIGN).build()
        KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_HMAC_SHA256, STORE).apply { init(rules) }.generateKey()
        keys.containsAlias(String(name))
    } ?: false

    fun remove(name: ByteArray): Boolean = attempt {
        keys.deleteEntry(String(name))
        !keys.containsAlias(String(name))
    } ?: false

    /** Android's storage for keys fails in more ways than it says. */
    @Suppress("TooGenericExceptionCaught")
    private fun <T> attempt(act: () -> T): T? = try {
        act()
    } catch (why: Exception) {
        if (BuildConfig.DEBUG) Log.w("Vault", "The storage for keys did not answer.", why)
        null
    }
}
