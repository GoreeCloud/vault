// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

internal const val SHARE = "M12 14.5V3.5M7.8 7.5L12 3.5L16.2 7.5M6 11H4.5V20.5H19.5V11H18"

/** Cameras want an empty edge of four squares, dark squares and a light ground, also when Vault is dark. */
private const val EDGE = 4

@Composable
private fun Code(rows: List<String>) = Box(
    Modifier
        .widthIn(max = 300.dp)
        .fillMaxWidth()
        .aspectRatio(1f)
        .background(Color.White, RoundedCornerShape(24.dp))
        .semantics { contentDescription = "A code that another phone can scan to join" },
    Alignment.Center,
) {
    Canvas(Modifier.fillMaxWidth().aspectRatio(1f)) {
        // Whole points, so that no thin lines are left between the squares.
        val step = (size.width / (rows.size + 2 * EDGE)).toInt().coerceAtLeast(1).toFloat()
        val start = ((size.width - step * rows.size) / 2).toInt().toFloat()
        rows.forEachIndexed { y, row ->
            row.forEachIndexed { x, square ->
                if (square == '1') drawRect(INK, Offset(start + x * step, start + y * step), Size(step, step))
            }
        }
    }
}

private val INK = Color(0xFF0D1530)

@Composable
private fun Told(name: String, last: Boolean, content: @Composable () -> Unit) = Column(
    Modifier.fillMaxWidth().ruled(top = true, bottom = last).heightIn(min = 60.dp).padding(vertical = 8.dp),
    Arrangement.spacedBy(2.dp, Alignment.CenterVertically),
) {
    Say(name, size = 14, weight = 600, color = LocalColors.current.soft)
    content()
}

/** For somebody who is there. Vault closes this page by itself. */
@Composable
internal fun ShareWifi(keeper: Keeper, shown: Shown, wifi: Shared, window: MainActivity) = Beneath("Share this Wi-Fi", keeper::leaveForm) {
    val colors = LocalColors.current
    Column(Modifier.fillMaxWidth().padding(SIDE, 22.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
        if (wifi.code.isEmpty()) {
            Say("This is too long for a code. Send it as a text.", align = TextAlign.Center)
        } else {
            Code(wifi.code)
            Say("Point the camera of the other phone at this code. It then offers to join.", size = 17, align = TextAlign.Center)
        }
        Column {
            Told("Network (SSID)", last = false) { Say(wifi.network, size = 18, weight = 650) }
            Told("Password", last = true) {
                if (wifi.password == null) Say("None. Anybody can join.", size = 18) else Say(wifi.password, size = 21, weight = 600, mono = true)
            }
        }
        if (shown.note.isNotEmpty()) Said(shown, align = TextAlign.Center)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
            Press("Copy both", Modifier.weight(1f), loud = false) { keeper.ask("copy-shared", "what" to "both") }
            Press("Send as a text", Modifier.weight(1f)) { window.share(wifi.message) }
        }
        Say(
            (if (wifi.password == null) "" else "Whoever gets it knows the password from then on, and so does the app you send it with. ") +
                // Locking comes first if somebody chose a shorter time for it.
                if (shown.lockAfter > 1) "This page closes by itself after 2 minutes." else "Vault locks itself after 1 minute without a touch.",
            size = 14, color = colors.soft, align = TextAlign.Center,
        )
    }
}
