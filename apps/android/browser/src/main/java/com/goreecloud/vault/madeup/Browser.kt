// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault.madeup

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.CancellationSignal
import android.util.Base64
import android.util.Log
import android.webkit.ConsoleMessage
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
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
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewFeature
import org.json.JSONObject
import java.security.MessageDigest

/**
 * A website and the browser that shows it, both made up. `ask` is what the website
 * wants, in the JSON form of WebAuthn. With `how` = "page" a real page asks, inside of
 * Android's own part for showing pages. With "browser" this app asks as a browser does,
 * and with "app" like an app that is none. What came back is in the log.
 */
class Browser : Activity() {
    private lateinit var view: WebView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        view = WebView(this)
        @Suppress("SetJavaScriptEnabled")
        view.settings.javaScriptEnabled = true
        view.webChromeClient = object : WebChromeClient() {
            override fun onConsoleMessage(message: ConsoleMessage): Boolean {
                Log.i(TAG, message.message())
                return true
            }
        }
        setContentView(view)
        onNewIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val ask = String(Base64.decode(intent.getStringExtra("ask") ?: return, Base64.DEFAULT))
        val make = intent.getBooleanExtra("make", false)
        val origin = intent.getStringExtra("origin") ?: return
        when (intent.getStringExtra("how")) {
            "page" -> page(ask, make, origin)
            "browser" -> ask(ask, make, origin)
            else -> ask(ask, make, null)
        }
    }

    private fun page(ask: String, make: Boolean, origin: String) {
        val able = WebViewFeature.isFeatureSupported(WebViewFeature.WEB_AUTHENTICATION)
        Log.i(TAG, "Pages can ask for passkeys: $able. ${WebView.getCurrentWebViewPackage()?.versionName}")
        if (able) WebSettingsCompat.setWebAuthenticationSupport(view.settings, WebSettingsCompat.WEB_AUTHENTICATION_SUPPORT_FOR_BROWSER)
        view.webViewClient = object : WebViewClient() {
            // Nothing is fetched: every address of this website is the same page.
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) =
                WebResourceResponse("text/html", "utf-8", assets.open("page.html"))

            override fun onPageFinished(view: WebView, url: String) {
                view.evaluateJavascript("asked = {make: $make, ask: $ask}", null)
            }
        }
        view.loadUrl("$origin/")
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
