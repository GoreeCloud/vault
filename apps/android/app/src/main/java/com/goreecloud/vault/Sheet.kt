// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.activity.compose.BackHandler
import androidx.annotation.RequiresApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat

/** What is seen while a website waits. The door comes first if the vault is locked. */
@RequiresApi(34)
@Composable
internal fun OverTheWebsite(keeper: Keeper, window: WebsiteActivity) {
    val shown = keeper.shown
    CompositionLocalProvider(LocalColors provides if (shown?.dark == true) DARK else LIGHT, LocalKeeper provides keeper) {
        SideEffect {
            WindowCompat.getInsetsController(window.window, window.window.decorView).run {
                isAppearanceLightStatusBars = false
                isAppearanceLightNavigationBars = shown?.dark == false
            }
        }
        BackHandler(!keeper.busy) { window.cancel() }
        ForgetfulKeyboard {
            when {
                keeper.trouble != null -> LaunchedEffect(Unit) { window.cancel() }
                // Only for a moment, until Vault has looked at the time.
                shown == null || keeper.covered -> {}
                shown.place == "locked" -> Locked(keeper, shown)
                shown.place == "old-file" -> OldFile(keeper, shown)
                // A new vault, or a new passphrase that somebody is choosing, comes first.
                !shown.open || shown.step > 0 -> LaunchedEffect(Unit) { window.cancel() }
                else -> {
                    LaunchedEffect(Unit) { window.begin() }
                    window.saving?.let { SaveAPasskey(keeper, shown, window, it) }
                    window.offer?.let { SignIn(keeper, shown, window, it) }
                }
            }
        }
    }
}

/** The approved sheet: the website stays visible above it, and the buttons below. */
@Composable
private fun Sheet(keeper: Keeper, title: String, text: String, cancel: () -> Unit, button: String, act: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val colors = LocalColors.current
    val nothing = remember { MutableInteractionSource() }
    Box(
        Modifier.fillMaxSize().background(SHADE)
            .clickable(nothing, null, !keeper.busy, "Cancel", Role.Button, cancel)
            .semantics { contentDescription = "Close" },
    )
    Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top)).padding(top = 40.dp).imePadding(), Alignment.BottomCenter) {
        Column(
            Modifier
                .widthIn(max = 560.dp)
                .fillMaxWidth()
                .clip(RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                .background(colors.surface)
                .clickable(nothing, null, false) {}
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
                .semantics { paneTitle = title },
        ) {
            Row(Modifier.fillMaxWidth().ruled(bottom = true).padding(SIDE, 18.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                Box(Modifier.size(50.dp).clip(ROUND).background(NAVY).border(1.dp, SIDE_LINE, ROUND), Alignment.Center) {
                    Image(painterResource(R.drawable.vault_launcher_foreground), null, Modifier.requiredSize(75.dp))
                }
                Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                    Title(title, size = 22)
                    Say(text, size = 16, color = colors.soft)
                }
            }
            Column(Modifier.weight(1f, false).verticalScroll(rememberScrollState()), content = content)
            Row(Modifier.fillMaxWidth().padding(SIDE, 14.dp), Arrangement.spacedBy(12.dp)) {
                Press("Cancel", Modifier.weight(1f), loud = false) { if (!keeper.busy) cancel() }
                Press(if (keeper.busy) "Working" else button, Modifier.weight(2f), onClick = act)
            }
        }
    }
}

/** One of several choices. `under` stands below another one and belongs to it. */
@Composable
private fun Pick(title: String, text: String, on: Boolean, under: Boolean = false, onClick: () -> Unit) {
    val colors = LocalColors.current
    Row(
        Modifier
            .fillMaxWidth()
            .background(if (under) colors.canvas else colors.surface)
            .ruled()
            .selectable(on, role = Role.RadioButton, onClick = onClick)
            .heightIn(min = 66.dp)
            .padding(start = if (under) SIDE + 22.dp else SIDE, end = SIDE, top = 10.dp, bottom = 10.dp),
        Arrangement.spacedBy(14.dp),
        Alignment.CenterVertically,
    ) {
        Dot(on)
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Say(title, size = 17, weight = 650)
            Say(text, size = 15, color = colors.soft)
        }
    }
}

/** One of two, next to each other. */
@Composable
private fun Half(text: String, on: Boolean, modifier: Modifier, onClick: () -> Unit) = Box(
    modifier
        .heightIn(min = 48.dp)
        .clip(RoundedCornerShape(13.dp))
        .background(if (on) LocalColors.current.surface else Color.Transparent)
        .selectable(on, role = Role.RadioButton, onClick = onClick)
        .padding(8.dp, 6.dp),
    Alignment.Center,
) { Say(text, size = 16, weight = 650, align = TextAlign.Center) }

private fun used(key: Passkey) = when (key.used) {
    "Never" -> "Never used"
    "Today", "Yesterday" -> "Last used ${key.used.lowercase()}"
    else -> "Last used ${key.used}"
}

private fun whoAt(account: String, address: String) = if (account.isEmpty()) address else "$account at $address"

private enum class Goes { THERE, INSTEAD, ALONE }

@RequiresApi(34)
@Composable
private fun SaveAPasskey(keeper: Keeper, shown: Shown, window: WebsiteActivity, new: Saving) {
    val colors = LocalColors.current
    val (login, keys) = new.login to new.passkeys
    var goes by remember { mutableStateOf(if (login != null && new.fits) Goes.THERE else Goes.ALONE) }
    var old by remember { mutableStateOf(keys.firstOrNull()?.id) }
    var here by remember { mutableStateOf(true) }
    fun usual() = if (goes == Goes.ALONE) new.nameAlone else new.nameThere
    val name = remember { TextFieldState(usual()) }
    fun choose(to: Goes) {
        // A name that somebody typed stays.
        val untouched = name.text.toString() == usual()
        goes = to
        if (untouched) name.setTextAndPlaceCursorAtEnd(usual())
    }
    val save = {
        if (!keeper.keys.possible) {
            keeper.say("bad", "Give this phone a screen lock in Android's settings first. Vault uses it to check that it is you.")
        } else {
            val home: Any = when (goes) {
                Goes.THERE -> into(login!!.id)
                Goes.INSTEAD -> insteadOf(old!!)
                Goes.ALONE -> "separate"
            }
            window.save(home, name.text.toString(), here)
        }
    }
    Sheet(keeper, "Save a new passkey", whoAt(new.account, new.address), window::cancel, "Save passkey", save) {
        Column(Modifier.selectableGroup()) {
            if (login != null) {
                val stay = when (keys.size) {
                    0 -> "It has no passkey yet"
                    1 -> "The one that is there stays as it is"
                    else -> "The ${keys.size} that are there stay as they are"
                }
                Pick("Add to ${login.name}", stay, goes == Goes.THERE) { choose(Goes.THERE) }
                if (keys.isNotEmpty()) {
                    val one = keys.size == 1
                    Pick(if (one) "Instead of the one there" else "Instead of one of them", "The old one is put aside, not removed", goes == Goes.INSTEAD) { choose(Goes.INSTEAD) }
                    if (goes == Goes.INSTEAD) {
                        for (key in keys) Pick(key.name, used(key), key.id == old, under = true) { old = key.id }
                    }
                }
            }
            Pick("A login of its own", "For another account", goes == Goes.ALONE) { choose(Goes.ALONE) }
        }
        Column(Modifier.padding(SIDE, 16.dp), Arrangement.spacedBy(8.dp)) {
            Say("Where it works", size = 15, weight = 600)
            Row(Modifier.fillMaxWidth().background(colors.tonal, RoundedCornerShape(16.dp)).padding(3.dp).selectableGroup()) {
                Half("Only this phone", here, Modifier.weight(1f)) { here = true }
                Half("All my devices", !here, Modifier.weight(1f)) { here = false }
            }
            Say(
                if (here) "Its key never leaves this phone. If the phone is lost, you need another one." else "It is in your vault and in your backups.",
                Modifier.padding(bottom = 8.dp), 15, color = colors.soft,
            )
            Field("Name", name) { keeper.touch() }
            if (shown.note.isNotEmpty()) Said(shown, Modifier.padding(top = 6.dp))
        }
    }
}

private fun together(names: List<String>) = if (names.size < 2) names.joinToString() else "${names.dropLast(1).joinToString()} and ${names.last()}"

@RequiresApi(34)
@Composable
private fun SignIn(keeper: Keeper, shown: Shown, window: WebsiteActivity, offer: Offer) {
    val colors = LocalColors.current
    val first = offer.ready.firstOrNull()
    if (first == null) {
        LaunchedEffect(Unit) { window.cancel() }
        return
    }
    var picked by remember { mutableStateOf(first) }
    val sign = {
        if (keeper.keys.possible) window.signIn(picked, first.website)
        else keeper.say("bad", "Give this phone a screen lock in Android's settings first. Vault uses it to check that it is you.")
    }
    Sheet(keeper, "Sign in with a passkey", whoAt(first.account, first.website), window::cancel, "Sign in", sign) {
        Column(Modifier.selectableGroup()) {
            for (key in offer.ready) {
                val where = if (key.keeper == "device") "Belongs to this phone" else "In your vault"
                Pick(key.name, "$where. ${used(key)}", key.id == picked.id) { picked = key }
            }
        }
        if (offer.securityKeys.isNotEmpty()) {
            Entry(STICK, "Use a security key", "Android asks for it, not Vault", false, SIDE) { window.cancel() }
        }
        if (offer.away.isNotEmpty()) {
            val names = together(offer.away.map { it.name })
            Say(
                if (offer.away.size == 1) "One more works on its own device only: $names." else "${offer.away.size} more work on their own devices only: $names.",
                Modifier.padding(SIDE, 14.dp), 15, color = colors.soft,
            )
        }
        if (shown.note.isNotEmpty()) Said(shown, Modifier.padding(SIDE, 6.dp))
    }
}
