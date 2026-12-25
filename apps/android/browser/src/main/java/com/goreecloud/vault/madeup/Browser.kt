// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault.madeup

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.CancellationSignal
import android.util.Base64
import android.util.Log
import android.view.Gravity
import android.widget.TextView
import androidx.credentials.CreateCredentialResponse
import androidx.credentials.CreatePublicKeyCredentialRequest
import androidx.credentials.CreatePublicKeyCredentialResponse
import androidx.credentials.CredentialManager
import androidx.credentials.CredentialManagerCallback
import androidx.credentials.GetCredentialRequest
import androidx.credentials.GetCredentialResponse
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PublicKeyCredential
import androidx.credentials.exceptions.CreateCredentialException
import androidx.credentials.exceptions.GetCredentialException
import org.json.JSONObject
import java.security.MessageDigest

/**
 * A browser with one website, both made up. `ask` is what the website wants, in the JSON
 * form of WebAuthn, and `origin` its page. Without an `origin` this asks like an app that
 * is no browser. What came back is in the log.
 */
class Browser : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(TextView(this).apply { text = "Made-up website"; textSize = 28f; gravity = Gravity.CENTER })
        onNewIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val ask = String(Base64.decode(intent.getStringExtra("ask") ?: return, Base64.DEFAULT))
        ask(ask, intent.getBooleanExtra("make", false), intent.getStringExtra("origin"))
    }

    private fun ask(ask: String, make: Boolean, origin: String?) {
        val page = JSONObject()
            .put("type", if (make) "webauthn.create" else "webauthn.get")
            .put("challenge", JSONObject(ask).getString("challenge"))
            .put("origin", origin ?: "none")
            .toString().toByteArray()
        val hash = MessageDigest.getInstance("SHA-256").digest(page).takeIf { origin != null }
        val manager = CredentialManager.create(this)
        if (make) {
            manager.createCredentialAsync(
                this, CreatePublicKeyCredentialRequest(ask, hash, false, origin), CancellationSignal(), mainExecutor,
                object : CredentialManagerCallback<CreateCredentialResponse, CreateCredentialException> {
                    override fun onResult(result: CreateCredentialResponse) = tell((result as CreatePublicKeyCredentialResponse).registrationResponseJson, page)

                    override fun onError(e: CreateCredentialException) = refused(e.type, e.message)
                },
            )
        } else {
            val request = GetCredentialRequest.Builder().addCredentialOption(GetPublicKeyCredentialOption(ask, hash))
            if (origin != null) request.setOrigin(origin)
            manager.getCredentialAsync(
                this, request.build(), CancellationSignal(), mainExecutor,
                object : CredentialManagerCallback<GetCredentialResponse, GetCredentialException> {
                    override fun onResult(result: GetCredentialResponse) = tell((result.credential as PublicKeyCredential).authenticationResponseJson, page)

                    override fun onError(e: GetCredentialException) = refused(e.type, e.message)
                },
            )
        }
    }

    /** A browser puts in itself what it says about the page. */
    private fun tell(answer: String, page: ByteArray) {
        val whole = JSONObject(answer)
        val about = Base64.encodeToString(page, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
        whole.getJSONObject("response").put("clientDataJSON", about)
        Log.i(TAG, "TOLD ${JSONObject().put("answer", whole)}")
    }

    private fun refused(type: String, why: String?) {
        Log.i(TAG, "TOLD ${JSONObject().put("refused", type).put("why", why)}")
    }

    private companion object {
        const val TAG = "MadeUp"
    }
}
