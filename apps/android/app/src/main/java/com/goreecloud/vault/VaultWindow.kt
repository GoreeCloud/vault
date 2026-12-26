// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import androidx.activity.ComponentActivity
import androidx.activity.enableEdgeToEdge

/** What every window of Vault keeps to. */
abstract class VaultWindow : ComponentActivity() {
    internal val keeper get() = (application as VaultApp).keeper

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Until Vault says something else, nothing may take a picture of it.
        window.addFlags(FLAG_SECURE)
        enableEdgeToEdge()
        if (Build.VERSION.SDK_INT >= 31) window.setHideOverlayWindows(true)
        window.decorView.run {
            // Do not take a tap that went through something on top of Vault.
            filterTouchesWhenObscured = true
            // No other service learns what is in the fields and on the screen.
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
            importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
        }
        keeper.front = this
        keeper.shown?.let(::protect)
    }

    /** What may take a picture of Vault. This comes before what is shown changes. */
    internal fun protect(shown: Shown) {
        window.setFlags(if (shown.private) FLAG_SECURE else 0, FLAG_SECURE)
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(!shown.hiddenInRecents)
    }

    override fun onStart() {
        super.onStart()
        keeper.front = this
        keeper.cameBack()
    }

    override fun onResume() {
        super.onResume()
        keeper.lookAtWebsites()
        keeper.shown?.let(::protect)
    }

    override fun onPause() {
        // Before Android 13 only this hides the picture among the recent apps.
        val hide = keeper.shown?.hiddenInRecents ?: true
        if (Build.VERSION.SDK_INT < 33 && hide) window.addFlags(FLAG_SECURE)
        super.onPause()
    }

    override fun onStop() {
        // If another window of Vault is in front already, nobody left.
        if (keeper.front === this) keeper.left()
        super.onStop()
    }

    override fun onDestroy() {
        if (keeper.front === this) keeper.front = null
        super.onDestroy()
    }

    override fun onUserInteraction() = keeper.touch()
}
