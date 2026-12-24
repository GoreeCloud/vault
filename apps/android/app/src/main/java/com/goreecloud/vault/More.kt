// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp

private const val SOURCE = "https://github.com/GoreeCloud/vault"

@Composable
internal fun Backups(keeper: Keeper, shown: Shown, window: MainActivity) {
    val colors = LocalColors.current
    Page {
        Title("Backups", size = 32)
        Gap(12)
        Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Say(
                "A backup is a sealed copy of your whole vault. It opens with the passphrase that you had when you made it.",
                size = 17, color = colors.soft,
            )
            Say(
                "If you lose this phone, the backups on it are gone too. Keep one somewhere else.",
                weight = 600, color = colors.warning,
            )
            Press(if (keeper.busy) "Working" else "Make a backup somewhere else", Modifier.fillMaxWidth(), onClick = window::chooseWhereToStore)
            Press("Make a backup on this phone", Modifier.fillMaxWidth(), loud = false) { keeper.ask("back-up", slow = true) }
            Said(shown)
        }
        shown.backups.forEachIndexed { at, backup ->
            Column(
                Modifier.fillMaxWidth().ruled(top = at == 0).heightIn(min = 68.dp).padding(vertical = 10.dp),
                Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
            ) {
                Say(backup.title, size = 17, weight = 650)
                Say(backup.text, size = 15, color = colors.soft)
            }
        }
        Gap(104)
    }
}

@Composable
internal fun Settings(keeper: Keeper, shown: Shown) = Page(sides = false) {
    val minutes = if (shown.lockAfter == 1) "1 minute" else "${shown.lockAfter} minutes"
    Title("Settings", Modifier.padding(horizontal = SIDE), 32)
    Said(shown, Modifier.padding(SIDE, 6.dp))
    Action("Lock after", "When you leave Vault or do nothing.", minutes, first = true) { keeper.ask("lock-after") }
    if (keeper.finger.possible) {
        val (on, ready) = (shown.finger != "off") to keeper.finger.ready
        val text = if (on || ready) "The passphrase is still needed after a restart." else "Add a fingerprint in Android's settings first."
        Action("Open with fingerprint", text, if (on) "On" else "Off") {
            if (on) keeper.turnFingerOff() else if (ready) keeper.help = "finger"
        }
    }
    Action("Clear the clipboard", "So that a copied password does not stay there.", "${shown.clearAfter} seconds") { keeper.ask("clear-after") }
    Action("Appearance", "Light or dark.", if (shown.dark) "Dark" else "Light") { keeper.ask("appearance") }
    val pictures = when (shown.screenshots) {
        "always" -> "Allowed"
        "until-locked" -> "Until Vault locks"
        else -> "Blocked"
    }
    Action("Screenshots", "What a picture of the screen can show.", pictures) { keeper.go("screenshots") }
    Action("Passphrase and recovery key", "Changing one always changes both.", "Change") { keeper.ask("new-passphrase") }
    Action("Support", "Report a problem, and see the tips again.", "Open") { keeper.help = "support" }
    Gap(104)
}

/** Whoever picks up an open vault must not be able to add their own finger to it. */
@Composable
internal fun WithFinger(keeper: Keeper, shown: Shown) = Page {
    val colors = LocalColors.current
    val field = rememberText()
    val on = { keeper.turnFingerOn(field.text.toString()) }
    Back("Settings") { keeper.help = null }
    Title("Open with fingerprint", Modifier.padding(top = 4.dp, bottom = 6.dp))
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Say(
            "Every fingerprint on this phone will open your vault. Vault asks for the passphrase " +
                "after a restart, at least every three days, and when a fingerprint is added.",
            color = colors.soft,
        )
        Field("Passphrase", field, Typing.HIDDEN, onDone = on) { keeper.touch() }
        Said(shown)
        Press(if (keeper.busy) "Working" else "Turn it on", Modifier.fillMaxWidth(), onClick = on)
    }
}

@Composable
internal fun Screenshots(keeper: Keeper, shown: Shown) = Page {
    val colors = LocalColors.current
    Back("Settings") { keeper.go("settings") }
    Title("Screenshots", Modifier.padding(top = 4.dp, bottom = 6.dp))
    Say("Android blocks them for Vault, and screen recording and sharing too. You decide when to allow them.", color = colors.soft)
    Said(shown)
    Capture(
        "Everything in Vault", shown.screenshots,
        listOf("Other apps get an empty picture.", "Then it is blocked again.", "Names and notes can be captured."),
    ) { keeper.ask("screenshots", "choice" to it) }
    Capture(
        "Passphrases, keys and passwords", shown.secretScreenshots,
        listOf("Blocked while one can be on the screen.", "Then they are blocked again.", "A picture of one gives it away."),
    ) { keeper.ask("secret-screenshots", "choice" to it) }
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(shown.hiddenInRecents, role = Role.Switch) { keeper.ask("recents") }
            .heightIn(min = 56.dp)
            .padding(vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Say("Hide Vault in recent apps", size = 17, weight = 650)
            Say("While screenshots are blocked, it is always hidden there.", size = 15, color = colors.soft)
        }
        val on = shown.hiddenInRecents
        Box(
            Modifier.size(52.dp, 32.dp).background(if (on) colors.brand else colors.edge, RoundedCornerShape(16.dp)).padding(4.dp),
            if (on) Alignment.CenterEnd else Alignment.CenterStart,
        ) { Box(Modifier.size(24.dp).background(if (on) colors.onBrand else colors.surface, RoundedCornerShape(12.dp))) }
    }
}

@Composable
private fun Capture(what: String, now: String, texts: List<String>, onPick: (String) -> Unit) {
    Title(what, Modifier.padding(top = 20.dp, bottom = 8.dp), 18)
    Column(Modifier.selectableGroup()) {
        val choices = listOf("block" to "Block", "until-locked" to "Allow until Vault locks", "always" to "Always allow")
        choices.forEachIndexed { at, (word, name) -> Choice(name, texts[at], word == now, at == 0) { onPick(word) } }
    }
}

@Composable
internal fun Support(keeper: Keeper, shown: Shown, window: MainActivity) = Page(sides = false) {
    Column(Modifier.padding(horizontal = SIDE)) {
        Back("Settings") { keeper.help = null }
        Title("Support", Modifier.padding(top = 4.dp, bottom = 12.dp), 32)
    }
    Action("Report a problem", "You see the whole report before it is sent, and can change it.", first = true) { keeper.help = "report" }
    Action(
        "Report a security problem",
        "There is no private place for this yet. Write only that you found one, and no details.",
    ) { keeper.help = "report" }
    Action("Show the tips again", "They appear once more where they belong.") { keeper.showTip(true) }
    Action("Source and licenses", "Opens github.com/GoreeCloud/vault in your browser.") { window.visit(SOURCE) }
    Said(shown, Modifier.padding(SIDE, 14.dp))
    Say(
        "Vault never puts passwords, user names or websites in a report.\n" +
            "Vault for Android ${BuildConfig.VERSION_NAME}. GPL-3.0-only.",
        Modifier.padding(SIDE, 14.dp), 15, color = LocalColors.current.soft,
    )
}

@Composable
internal fun Report(keeper: Keeper, window: MainActivity) = Page {
    val phone = "Android ${Build.VERSION.RELEASE}, ${Build.MANUFACTURER} ${Build.MODEL}"
    val text = rememberText("Vault for Android ${BuildConfig.VERSION_NAME}\n$phone\n\nWhat I did:\n\nWhat happened:\n\nWhat I expected:\n")
    Back("Support") { keeper.help = "support" }
    Title("Report a problem", Modifier.padding(top = 4.dp, bottom = 6.dp))
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Say("This is all of it. Do not write a password, a user name or a website.", color = LocalColors.current.soft)
        Field("Your report", text, lines = true) { keeper.touch() }
        Press("Share the report", Modifier.fillMaxWidth()) { window.share(text.text.toString()) }
        Say("You choose the app that sends it. Vault itself cannot use the network.", size = 15, color = LocalColors.current.soft)
    }
}
