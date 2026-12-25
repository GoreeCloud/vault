// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.core.net.toUri
import java.time.LocalDate

class MainActivity : ComponentActivity() {
    private val keeper get() = (application as VaultApp).keeper
    private val store = registerForActivityResult(CreateDocument("application/octet-stream")) { place: Uri? ->
        place?.let(keeper::backUpTo)
    }
    private val find = registerForActivityResult(OpenDocument()) { file: Uri? -> file?.let(keeper::bring) }
    private val findExport = registerForActivityResult(OpenDocument()) { file: Uri? -> file?.let(keeper::lookInto) }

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
        setContent { VaultScreen(keeper, this) }
    }

    /** What may take a picture of Vault. This comes before what is shown changes. */
    internal fun protect(shown: Shown) {
        window.setFlags(if (shown.private) FLAG_SECURE else 0, FLAG_SECURE)
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(!shown.hiddenInRecents)
    }

    override fun onStart() {
        super.onStart()
        keeper.cameBack()
    }

    override fun onResume() {
        super.onResume()
        keeper.shown?.let(::protect)
    }

    override fun onPause() {
        // Before Android 13 only this hides the picture among the recent apps.
        val hide = keeper.shown?.hiddenInRecents ?: true
        if (Build.VERSION.SDK_INT < 33 && hide) window.addFlags(FLAG_SECURE)
        super.onPause()
    }

    override fun onStop() {
        keeper.left()
        super.onStop()
    }

    override fun onDestroy() {
        if (keeper.front === this) keeper.front = null
        super.onDestroy()
    }

    override fun onUserInteraction() = keeper.touch()

    internal fun chooseWhereToStore() = open { store.launch("GoreeCloud Vault ${LocalDate.now()}.db") }

    internal fun chooseBackup() = open { find.launch(arrayOf("*/*")) }

    internal fun chooseExport() = open { findExport.launch(arrayOf("*/*")) }

    internal fun share(report: String) = open {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, report)
        startActivity(Intent.createChooser(send, null))
    }

    internal fun visit(address: String) = open { startActivity(Intent(Intent.ACTION_VIEW, address.toUri())) }

    /** Some phones have no app for this. Then nothing happens. */
    private fun open(start: () -> Unit) {
        try {
            start()
        } catch (_: ActivityNotFoundException) {
        }
    }
}
