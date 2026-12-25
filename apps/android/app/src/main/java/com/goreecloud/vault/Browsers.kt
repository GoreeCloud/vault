// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.content.Context
import androidx.credentials.provider.CallingAppInfo
import org.json.JSONArray
import org.json.JSONObject

/** An app that is known by its name and by the certificate it was signed with. */
internal data class KnownApp(val name: String, val certificate: String)

/**
 * The browsers that Vault believes about the website that is open. There is none
 * yet: this preview answers only the made-up browser of its tests. Each one that is
 * added needs its certificate from whoever makes it, and the owner's yes.
 */
private val BROWSERS = listOf<KnownApp>()

/** The form that Android's library wants. */
private fun list(apps: List<KnownApp>) = JSONObject().put(
    "apps",
    JSONArray(
        apps.map {
            val print = JSONObject().put("build", "release").put("cert_fingerprint_sha256", it.certificate)
            val info = JSONObject().put("package_name", it.name).put("signatures", JSONArray(listOf(print)))
            JSONObject().put("type", "android").put("info", info)
        },
    ),
).toString()

/**
 * The website that asks, or null if nobody knows it for certain. That is so for every
 * app that is no browser, and for one that only says that it is one.
 */
internal fun CallingAppInfo.website(app: Context): String? = try {
    getOrigin(list(BROWSERS + listOfNotNull(madeUpBrowser(app))))
} catch (_: IllegalStateException) {
    null
} catch (_: IllegalArgumentException) {
    null
}
