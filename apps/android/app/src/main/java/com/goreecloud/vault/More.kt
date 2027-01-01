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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

private const val SOURCE = "https://github.com/GoreeCloud/vault"
private const val PRIVATE = "https://github.com/GoreeCloud/support/security/advisories/new"

@Composable
internal fun Backups(keeper: Keeper, shown: Shown, window: MainActivity) {
    val colors = LocalColors.current
    Inner {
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
    }
}

@Composable
private fun Part(name: String, above: Dp = 18.dp) = Title(name, Modifier.padding(start = SIDE, end = SIDE, top = above, bottom = 8.dp), 18)

@Composable
internal fun Settings(keeper: Keeper, shown: Shown) = Inner(sides = false) {
    val minutes = if (shown.lockAfter == 1) "1 minute" else "${shown.lockAfter} minutes"
    Said(shown, Modifier.padding(horizontal = SIDE))
    Part("Security", 4.dp)
    Action("Lock after", "When you leave Vault or do nothing.", minutes, first = true) { keeper.ask("lock-after") }
    if (keeper.finger.possible) {
        val (on, ready) = (shown.finger != "off") to keeper.fingerReady
        val text = if (on || ready) "The passphrase is still needed after a restart." else "Add a fingerprint in Android's settings first."
        Action("Open with fingerprint", text, if (on) "On" else "Off") {
            if (on) keeper.turnFingerOff() else if (ready) keeper.help = "finger"
        }
    }
    keeper.websites?.let { on ->
        Action("Passkeys for websites", "Saved and used through Android.", if (on) "On" else "Off") { keeper.help = "sites" }
    }
    val pictures = when (shown.screenshots) {
        "always" -> "Allowed"
        "until-locked" -> "Until Vault locks"
        else -> "Blocked"
    }
    Action("Screenshots", "What a picture of the screen can show.", pictures) { keeper.ask("go", "page" to "screenshots") }
    Action("Passphrase and recovery key", "Changing one always changes both.", "Change") { keeper.changePassphrase() }
    Part("Your vault")
    Action("Backups", "Keep one somewhere else.", "Open", first = true) { keeper.go(Spot.Backups) }
    Action("Move in from another app", "1Password, Bitwarden, Proton Pass and more.", "Open") { keeper.go(Spot.MoveIn) }
    Action("Website icons", "Off for your privacy.", "Off") { keeper.go(Spot.Icons) }
    Action("Clear the clipboard", "So that a copied password does not stay there.", "${shown.clearAfter} seconds") { keeper.ask("clear-after") }
    Part("AI")
    Action("AI server or OpenRouter", "Nothing is connected, and Vault asks nobody.", "Off", first = true) { keeper.go(Spot.Assistant) }
    Part("This app")
    Action("Appearance", "Light or dark.", if (shown.dark) "Dark" else "Light", first = true) { keeper.ask("appearance") }
    Action("GoreeCloud Labs", "Try it before it's finished.", "Open") { keeper.go(Spot.Labs) }
    Action("Support", "The setup and the tips again, and reporting a problem.", "Open") { keeper.help = "support" }
}

/** Android decides who answers websites. This says what it decided, and leads there. */
@Composable
internal fun ForSites(keeper: Keeper, shown: Shown, window: MainActivity) {
    val colors = LocalColors.current
    val on = keeper.websites == true
    Beneath("Passkeys for websites", { keeper.help = null }, {
        Press(if (on) "Turn it off in Android" else "Open Android's page", Modifier.fillMaxWidth(), loud = !on, onClick = window::openPasskeySettings)
    }) {
        Row(Modifier.fillMaxWidth().background(colors.canvas).padding(SIDE), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            Box(Modifier.size(64.dp).background(colors.tonal, RoundedCornerShape(20.dp)), Alignment.Center) { Icon(KEY, colors.wheel, 34.dp, 1.8f) }
            Column(Modifier.weight(1f), Arrangement.spacedBy(5.dp)) {
                Title(if (on) "On" else "Off", size = 26)
                Say(if (on) "Android asks Vault when a website wants a passkey." else "Android does not ask Vault yet.", color = colors.soft)
            }
        }
        if (on) {
            val (here, everywhere) = shown.worksHere to shown.worksEverywhere
            Part("What you have")
            Fact("$here ${if (here == 1) "belongs" else "belong"} to this phone", if (here == 1) "If it is lost, it is gone." else "If it is lost, they are gone.", PHONE, true)
            Fact("$everywhere ${if (everywhere == 1) "is" else "are"} in your vault", "In your backups too.", SAFE)
        } else {
            Part("How to turn it on")
            Numbered(listOf("Open Android's page for passkeys", "Choose Vault in the list", "Come back here"), SIDE)
        }
        Part("Browsers that Vault believes")
        Fact("None yet", "Vault checks who made a browser before it answers. This preview knows no real one.", null, true)
    }
}

@Composable
private fun Fact(title: String, text: String, icon: String?, first: Boolean = false) = Row(
    Modifier.fillMaxWidth().ruled(top = first).heightIn(min = 68.dp).padding(SIDE, 10.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalColors.current
    if (icon != null) Box(Modifier.size(40.dp).background(colors.tonal, ROUND), Alignment.Center) { Icon(icon, colors.wheel, 22.dp, 1.9f) }
    Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
        Say(title, size = 17, weight = 650)
        Say(text, size = 15, color = colors.soft)
    }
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
    Back("Settings") { keeper.go(Spot.Settings) }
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
    Switch("Hide Vault in recent apps", shown.hiddenInRecents, "While screenshots are blocked, it is always hidden there.") { keeper.ask("recents") }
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
internal fun Support(keeper: Keeper, shown: Shown, window: MainActivity) = Beneath("Support", { keeper.help = null }) {
    Action("Go through the setup again", "Your vault and your passphrase stay as they are.", onClick = keeper::setUpAgain)
    Action("Show the tips again", "They appear once more where they belong.") { keeper.seen(null) }
    Action("A website refuses a code", "Codes need the right time. Turn on the automatic time in Android.") { window.openTimeSettings() }
    Action("Report a problem", "You see the whole report before it is sent, and can change it.") { keeper.help = "report" }
    Action(
        "Report a security problem",
        "Opens the private form of GoreeCloud Support. It needs a GitHub account. Say that it is about Vault for Android ${BuildConfig.VERSION_NAME}.",
    ) { window.visit(PRIVATE) }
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
