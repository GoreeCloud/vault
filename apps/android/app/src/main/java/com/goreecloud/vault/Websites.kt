// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import androidx.annotation.RequiresApi
import androidx.credentials.exceptions.ClearCredentialException
import androidx.credentials.exceptions.CreateCredentialException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.provider.AuthenticationAction
import androidx.credentials.provider.BeginCreateCredentialRequest
import androidx.credentials.provider.BeginCreateCredentialResponse
import androidx.credentials.provider.BeginCreatePublicKeyCredentialRequest
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.BeginGetCredentialResponse
import androidx.credentials.provider.BeginGetPublicKeyCredentialOption
import androidx.credentials.provider.CreateEntry
import androidx.credentials.provider.CredentialProviderService
import androidx.credentials.provider.ProviderClearCredentialStateRequest
import androidx.credentials.provider.PublicKeyCredentialEntry
import java.util.UUID

/**
 * Android asks this what Vault has for a website, and shows it in a list of its own.
 * Whatever a person taps there opens [WebsiteActivity]. Nothing is made or signed
 * here. It exists from Android 14 on.
 */
@RequiresApi(34)
class Websites : CredentialProviderService() {
    private val keeper get() = (application as VaultApp).keeper

    override fun onCreate() {
        super.onCreate()
        keeper.wasChosen()
    }

    override fun onBeginGetCredentialRequest(
        request: BeginGetCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginGetCredentialResponse, GetCredentialException>,
    ) = offer(this, keeper, request) { callback.onResult(it) }

    override fun onBeginCreateCredentialRequest(
        request: BeginCreateCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginCreateCredentialResponse, CreateCredentialException>,
    ) {
        val known = request is BeginCreatePublicKeyCredentialRequest && request.callingAppInfo?.website(this) != null
        if (!known) return callback.onResult(BeginCreateCredentialResponse())
        keeper.ask("tick", quiet = true) { now ->
            // A vault that is locked says so once a person chose it.
            val there = now.open || now.place == "locked"
            val entries = if (there) listOf(CreateEntry("Your vault", opening(this))) else emptyList()
            callback.onResult(BeginCreateCredentialResponse(entries))
        }
    }

    override fun onClearCredentialStateRequest(
        request: ProviderClearCredentialStateRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<Void?, ClearCredentialException>,
    ) = callback.onResult(null)
}

/** Android writes what was asked into it, so it cannot be sealed. Only Vault can open it. */
private fun opening(app: Context, user: ByteArray? = null): PendingIntent {
    val intent = Intent(app, WebsiteActivity::class.java).setIdentifier(UUID.randomUUID().toString())
    if (user != null) intent.putExtra(USER, user)
    return PendingIntent.getActivity(app, 0, intent, PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
}

/** One line for each account. No names before the vault is open. */
@RequiresApi(34)
internal fun offer(app: Context, keeper: Keeper, request: BeginGetCredentialRequest, then: (BeginGetCredentialResponse) -> Unit) {
    val page = request.callingAppInfo?.website(app)
    val asked = request.beginGetCredentialOptions.filterIsInstance<BeginGetPublicKeyCredentialOption>().firstOrNull()
    if (page == null || asked == null) return then(BeginGetCredentialResponse())
    keeper.ask("website-accounts", "json" to asked.requestJson, "origin" to page, quiet = true) { now ->
        then(
            when {
                now.place == "locked" -> BeginGetCredentialResponse(
                    authenticationActions = listOf(AuthenticationAction("Open GoreeCloud Vault", opening(app))),
                )
                else -> BeginGetCredentialResponse(
                    now.website.accounts.orEmpty().map { (user, name) -> PublicKeyCredentialEntry(app, name, opening(app, user), asked) },
                )
            },
        )
    }
}
