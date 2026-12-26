// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.content.Intent
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.annotation.RequiresApi
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.credentials.CreatePublicKeyCredentialRequest
import androidx.credentials.CreatePublicKeyCredentialResponse
import androidx.credentials.GetCredentialResponse
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PublicKeyCredential
import androidx.credentials.exceptions.domerrors.DomError
import androidx.credentials.exceptions.domerrors.EncodingError
import androidx.credentials.exceptions.domerrors.InvalidStateError
import androidx.credentials.exceptions.domerrors.NotAllowedError
import androidx.credentials.exceptions.domerrors.NotSupportedError
import androidx.credentials.exceptions.domerrors.SecurityError
import androidx.credentials.exceptions.domerrors.UnknownError
import androidx.credentials.exceptions.publickeycredential.CreatePublicKeyCredentialDomException
import androidx.credentials.exceptions.publickeycredential.GetPublicKeyCredentialDomException
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.CallingAppInfo
import androidx.credentials.provider.PendingIntentHandler
import org.json.JSONObject

internal const val USER = "user"

/** What a browser passed on. `hash` is what it tells the website about the page. */
internal class Asking(val json: String, val page: String, val hash: ByteArray) {
    val parts get() = arrayOf<Pair<String, Any>>("json" to json, "origin" to page)
    val sure get() = arrayOf(*parts, "hash" to numbers(hash))
}

/**
 * Over the website: saving a new passkey, signing in, or only opening the vault.
 * Android opens it after a person tapped Vault in Android's own list.
 */
@RequiresApi(34)
class WebsiteActivity : VaultWindow() {
    private var unlocking: BeginGetCredentialRequest? = null
    private var making = false

    /** Null if only the vault has to be opened. */
    internal var asking: Asking? = null
        private set
    internal var saving by mutableStateOf<Saving?>(null)
        private set
    internal var offer by mutableStateOf<Offer?>(null)
        private set

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val create = PendingIntentHandler.retrieveProviderCreateCredentialRequest(intent)
        val get = PendingIntentHandler.retrieveProviderGetCredentialRequest(intent)
        unlocking = PendingIntentHandler.retrieveBeginGetCredentialRequest(intent)
        val wish = create?.callingRequest as? CreatePublicKeyCredentialRequest
        val option = get?.credentialOptions?.filterIsInstance<GetPublicKeyCredentialOption>()?.firstOrNull()
        making = wish != null
        asking = when {
            wish != null -> asking(wish.requestJson, create.callingAppInfo, wish.clientDataHash)
            option != null -> asking(option.requestJson, get.callingAppInfo, option.clientDataHash)
            else -> null
        }
        // The caller is looked at again here, because the first look only filled a list.
        if (asking == null && unlocking == null) return refuse("SecurityError")
        setContent { OverTheWebsite(keeper, this) }
    }

    private fun asking(json: String, who: CallingAppInfo, hash: ByteArray?): Asking? {
        val page = who.website(this) ?: return null
        // Without this a browser would leave it to Vault to describe the page.
        return Asking(json, page, hash?.takeIf { it.size == 32 } ?: return null)
    }

    /** The vault is open now. What there is to decide? */
    internal fun begin() {
        val asked = asking
        val list = unlocking
        when {
            asked == null && list != null -> offer(this, keeper, list) {
                val result = Intent()
                PendingIntentHandler.setBeginGetCredentialResponse(result, it)
                end(result)
            }
            asked == null || saving != null || offer != null -> {}
            making -> keeper.ask("website-save", *asked.parts, then = ::took)
            else -> {
                val user = numbers(intent.getByteArrayExtra(USER) ?: ByteArray(0))
                keeper.ask("website-sign-in", *asked.parts, "user" to user, then = ::took)
            }
        }
    }

    private fun took(now: Shown) {
        val told = now.website
        when {
            told.refused != null -> refuse(told.refused)
            told.answer != null -> answer(told.answer)
            told.saving != null -> saving = told.saving
            told.offer != null -> offer = told.offer
        }
    }

    // What a person decided. Android checks who it is, and only then Vault acts.

    internal fun save(home: Any, name: String, here: Boolean) {
        val (asked, new) = (asking ?: return) to (saving ?: return)
        if (keeper.busy) return
        val id = new.id.joinToString("") { "%02x".format(it) }
        val signature = if (here) keeper.keys.make(id) ?: return keeper.say("bad", "Android could not make a key on this phone.") else null
        keeper.keys.check(this, "Save the passkey", "For ${new.address}", id.takeIf { here }, signature) { good ->
            if (!good) {
                if (here) keeper.keys.remove(id.toByteArray())
                return@check
            }
            keeper.ask(
                "website-save-now", *asked.sure, "id" to numbers(new.id), "home" to home, "name" to name, "on_device" to here,
                slow = true, then = ::took,
            )
        }
    }

    internal fun signIn(key: Passkey, address: String) {
        val asked = asking ?: return
        if (keeper.busy) return
        val here = key.keeper == "device"
        val signature = if (here) keeper.keys.find(key.number) ?: return keeper.say("bad", "Android no longer has the key of this passkey.") else null
        keeper.keys.check(this, "Sign in", "To $address", key.number.takeIf { here }, signature) { good ->
            if (good) keeper.ask("website-sign-now", *asked.sure, "id" to key.id, slow = true, then = ::took)
        }
    }

    // What Android gets back.

    private fun end(result: Intent) {
        setResult(RESULT_OK, result)
        finish()
    }

    /** Back to Android's list, where a person can choose something else. */
    internal fun cancel() {
        setResult(RESULT_CANCELED)
        finish()
    }

    private fun answer(json: String) {
        val result = Intent()
        if (making) {
            PendingIntentHandler.setCreateCredentialResponse(result, CreatePublicKeyCredentialResponse(json))
        } else {
            PendingIntentHandler.setGetCredentialResponse(result, GetCredentialResponse(PublicKeyCredential(json)))
        }
        end(result)
    }

    /** The website gets one of the names that WebAuthn defines, and no reason. */
    private fun refuse(name: String) {
        val error: DomError = when (name) {
            "EncodingError" -> EncodingError()
            "InvalidStateError" -> InvalidStateError()
            "NotAllowedError" -> NotAllowedError()
            "NotSupportedError" -> NotSupportedError()
            "SecurityError" -> SecurityError()
            else -> UnknownError()
        }
        val result = Intent()
        if (making) {
            PendingIntentHandler.setCreateCredentialException(result, CreatePublicKeyCredentialDomException(error))
        } else {
            PendingIntentHandler.setGetCredentialException(result, GetPublicKeyCredentialDomException(error))
        }
        end(result)
    }
}

/** Where a new passkey goes, as Vault wants to hear it. */
internal fun into(login: Int) = JSONObject().put("login", login)

internal fun insteadOf(key: Int) = JSONObject().put("instead-of", key)
