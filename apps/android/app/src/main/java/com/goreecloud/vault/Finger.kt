// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.app.Activity
import android.content.Context
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import android.util.Log
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.UnrecoverableKeyException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec

private const val STORE = "AndroidKeyStore"
private const val IV = 12

/**
 * A key that Android keeps in the phone's protected storage. It never leaves
 * there, works once for each finger that Android checked, and stops working for
 * good when somebody adds a fingerprint to the phone.
 *
 * It seals one random secret of Vault: there is one key for the vault, and another
 * for the codes. Whether that may be used at all, Vault
 * itself decides, in `apps/shared`.
 */
internal class Finger(private val app: Context, private val name: String, private val why: String) {
    private val keys = KeyStore.getInstance(STORE).apply { load(null) }

    private val able get() = app.getSystemService(BiometricManager::class.java).canAuthenticate(BIOMETRIC_STRONG)

    /** This phone has a sensor that is good enough. */
    val possible get() = able != BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE

    /** And somebody uses it. */
    val ready get() = able == BiometricManager.BIOMETRIC_SUCCESS

    fun forget() = keys.deleteEntry(name)

    /** Seal this for a finger, which has to be there now. Null if that did not work. */
    fun seal(window: Activity, secret: ByteArray, then: (ByteArray?) -> Unit) {
        val cipher = try {
            forget()
            val key = make()
            if (!guarded(key)) return then(null)
            Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key) }
        } catch (_: GeneralSecurityException) {
            return then(null)
        }
        touch(window, why, cipher, secret) { then(it?.let { sealed -> cipher.iv + sealed }) }
    }

    /** What was sealed, after a finger. Null if there was none. `gone` if the key does not work any more. */
    fun open(window: Activity, why: String, sealed: ByteArray, gone: () -> Unit, then: (ByteArray?) -> Unit) {
        val cipher = try {
            val key = keys.getKey(name, null) ?: return gone()
            Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, IV)) }
        } catch (_: KeyPermanentlyInvalidatedException) {
            return gone()
        } catch (_: UnrecoverableKeyException) {
            return gone()
        } catch (_: GeneralSecurityException) {
            return then(null)
        }
        touch(window, why, cipher, sealed.copyOfRange(IV, sealed.size), then)
    }

    private fun make() = try {
        make(ownChip = true)
    } catch (_: StrongBoxUnavailableException) {
        make(ownChip = false)
    }

    private fun make(ownChip: Boolean): SecretKey {
        val rules = KeyGenParameterSpec.Builder(name, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setUserAuthenticationRequired(true)
            .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
            .setInvalidatedByBiometricEnrollment(true)
            .setIsStrongBoxBacked(ownChip)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(rules) }.generateKey()
    }

    /** Whether the phone's protected storage itself insists on the finger, and not only Android. */
    private fun guarded(key: SecretKey): Boolean {
        val info = SecretKeyFactory.getInstance(key.algorithm, STORE).getKeySpec(key, KeyInfo::class.java) as KeyInfo
        val good = info.isUserAuthenticationRequirementEnforcedBySecureHardware
        // A phone that does not exist has no such storage, and tests need one.
        if (BuildConfig.DEBUG) Log.i("Vault", "Finger key guarded by hardware: $good.")
        return good || BuildConfig.DEBUG
    }

    private fun touch(window: Activity, title: String, cipher: Cipher, data: ByteArray, then: (ByteArray?) -> Unit) {
        var waiting = true
        fun done(result: ByteArray?) {
            if (waiting) then(result)
            waiting = false
        }
        BiometricPrompt.Builder(window)
            .setTitle(title)
            .setAllowedAuthenticators(BIOMETRIC_STRONG)
            .setNegativeButton("Cancel", window.mainExecutor) { _, _ -> done(null) }
            .build()
            .authenticate(
                BiometricPrompt.CryptoObject(cipher), CancellationSignal(), window.mainExecutor,
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) =
                        done(
                            try {
                                cipher.doFinal(data)
                            } catch (_: GeneralSecurityException) {
                                null
                            },
                        )

                    override fun onAuthenticationError(code: Int, why: CharSequence) = done(null)
                },
            )
    }
}
