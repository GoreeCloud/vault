// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.content.Context
import android.content.pm.PackageManager
import java.security.MessageDigest

/** The browser of the tests. It has to be signed with the same key as this copy. */
internal fun madeUpBrowser(app: Context): KnownApp? {
    val mine = app.packageManager.getPackageInfo(app.packageName, PackageManager.GET_SIGNING_CERTIFICATES)
    val certificate = mine.signingInfo?.apkContentsSigners?.singleOrNull() ?: return null
    val print = MessageDigest.getInstance("SHA-256").digest(certificate.toByteArray())
    return KnownApp("com.goreecloud.vault.madeup.browser", print.joinToString(":") { "%02X".format(it) })
}
