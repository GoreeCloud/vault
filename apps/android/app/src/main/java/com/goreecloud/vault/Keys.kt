// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import android.util.Log
import java.math.BigInteger
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec

private const val STORE = "AndroidKeyStore"
private const val MINE = "passkey."
private const val HALF = 32

/**
 * The private keys of the passkeys that belong to this phone. Android keeps them
 * in its protected storage and never gives one away. Each signature needs a
 * finger, a face or the screen lock of its own.
 *
 * Rust calls the first four. A key has the number of its passkey as its name.
 */
internal class Keys(private val app: Context) {
    private val keys = KeyStore.getInstance(STORE).apply { load(null) }

    /** Android checked a person for this one just now, and it signs only once more. */
    private var ready: Pair<String, Signature>? = null

    @Suppress("unused")
    fun all(): ByteArray? = attempt {
        keys.aliases().asSequence().filter { it.startsWith(MINE) }.joinToString("\n") { it.removePrefix(MINE) }.toByteArray()
    }

    /** A 4, then both halves with 32 bytes each. */
    @Suppress("unused")
    fun public(id: ByteArray): ByteArray? = attempt {
        val point = (keys.getCertificate(MINE + String(id)).publicKey as ECPublicKey).w
        byteArrayOf(4) + half(point.affineX) + half(point.affineY)
    }

    @Suppress("unused")
    fun sign(id: ByteArray, message: ByteArray): ByteArray? = attempt {
        synchronized(this) { ready.also { ready = null } }
            ?.takeIf { it.first == String(id) }?.second?.run { update(message); sign() }
    }

    fun remove(id: ByteArray): Boolean = attempt {
        keys.deleteEntry(MINE + String(id))
        !keys.containsAlias(MINE + String(id))
    } ?: false

    /** Without a screen lock Android cannot check anybody. */
    val possible get() = app.getSystemService(KeyguardManager::class.java).isDeviceSecure

    /** A new key with this number, and a signature that waits for a person. */
    fun make(id: String): Signature? = attempt {
        try {
            make(id, ownChip = true)
        } catch (_: StrongBoxUnavailableException) {
            make(id, ownChip = false)
        }
        find(id)
    }

    fun find(id: String): Signature? = attempt {
        Signature.getInstance("SHA256withECDSA").apply { initSign(keys.getKey(MINE + id, null) as PrivateKey) }
    }

    private fun make(id: String, ownChip: Boolean) {
        val rules = KeyGenParameterSpec.Builder(MINE + id, KeyProperties.PURPOSE_SIGN)
            .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
            .setDigests(KeyProperties.DIGEST_SHA256)
            .setUserAuthenticationRequired(true)
            .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL)
            // A passkey must not be lost because somebody added a finger. Vault has to be
            // open as well, and a new finger does not open Vault.
            .setInvalidatedByBiometricEnrollment(false)
            .setIsStrongBoxBacked(ownChip)
            .build()
        KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, STORE).apply { initialize(rules) }.generateKeyPair()
    }

    /**
     * Let Android check who is there. With an `id` this is for one signature of that
     * key, and the phone's protected storage insists on it.
     */
    fun check(window: Activity, title: String, text: String, id: String?, signature: Signature?, then: (Boolean) -> Unit) {
        val prompt = BiometricPrompt.Builder(window)
            .setTitle(title)
            .setSubtitle(text)
            .setAllowedAuthenticators(BIOMETRIC_STRONG or DEVICE_CREDENTIAL)
            .build()
        val answer = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                val good = result.cryptoObject?.signature
                if (id != null && good != null) synchronized(this@Keys) { ready = id to good }
                then(id == null || good != null)
            }

            override fun onAuthenticationError(code: Int, why: CharSequence) = then(false)
        }
        if (signature == null) {
            prompt.authenticate(CancellationSignal(), window.mainExecutor, answer)
        } else {
            prompt.authenticate(BiometricPrompt.CryptoObject(signature), CancellationSignal(), window.mainExecutor, answer)
        }
    }

    private fun half(number: BigInteger): ByteArray {
        val bytes = number.toByteArray().takeLast(HALF).toByteArray()
        return ByteArray(HALF - bytes.size) + bytes
    }

    /** Android's storage for keys fails in more ways than it says. */
    @Suppress("TooGenericExceptionCaught")
    private fun <T> attempt(act: () -> T?): T? = try {
        act()
    } catch (why: Exception) {
        if (BuildConfig.DEBUG) Log.w("Vault", "The storage for keys did not answer.", why)
        null
    }
}
