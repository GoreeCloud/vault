// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.Manifest.permission.CAMERA
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.compose.setContent
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.core.net.toUri
import java.time.LocalDate

/** Android 14 has this page already. Its name became public one version later. */
private const val PASSKEYS = "android.settings.CREDENTIAL_PROVIDER"

class MainActivity : VaultWindow() {
    private val store = registerForActivityResult(CreateDocument("application/octet-stream")) { place: Uri? ->
        place?.let(keeper::backUpTo)
    }
    private val find = registerForActivityResult(OpenDocument()) { file: Uri? -> file?.let(keeper::bring) }
    private val findExport = registerForActivityResult(OpenDocument()) { file: Uri? -> file?.let(keeper::lookInto) }

    private val findPicture = registerForActivityResult(PickVisualMedia()) { picture: Uri? -> picture?.let(keeper::readPicture) }
    private val useCamera = registerForActivityResult(RequestPermission()) { keeper.code(if (it) Coding.SCAN else Coding.NO_CAMERA) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState == null) look(intent)
        setContent { VaultScreen(keeper, this) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        look(intent)
    }

    /** From the list of recent apps Android sends the old one again. */
    private fun look(intent: Intent) {
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        Wish.of(intent)?.let(keeper::want)
        // Any app can send this. Vault shows what is in it, and stores nothing by itself.
        val link = intent.takeIf { it.action == Intent.ACTION_VIEW }?.data ?: return
        if (link.scheme.equals("otpauth", ignoreCase = true)) keeper.bringLink(link.toString())
        // The key must not wait here for the next time.
        setIntent(Intent())
    }

    internal fun openPasskeySettings() {
        if (Build.VERSION.SDK_INT >= 34) leaveTo(Intent(PASSKEYS, "package:$packageName".toUri()))
    }

    internal fun leaveTo(settings: Intent) = open { startActivity(settings) }

    internal fun chooseWhereToStore() = open { store.launch("GoreeCloud Vault ${LocalDate.now()}.backup") }

    internal fun chooseBackup() = open { find.launch(arrayOf("*/*")) }

    internal fun choosePicture() = open { findPicture.launch(PickVisualMediaRequest(ImageOnly)) }

    /** Somebody tapped "Scan". Android asks for the camera now, and never before. */
    internal fun scan() {
        if (checkSelfPermission(CAMERA) == PERMISSION_GRANTED) keeper.code(Coding.SCAN) else open { useCamera.launch(CAMERA) }
    }

    internal fun openTimeSettings() = leaveTo(Intent(Settings.ACTION_DATE_SETTINGS))

    internal fun openAppSettings() = leaveTo(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:$packageName".toUri()))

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
