// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/** Which of their files has the most in it. */
private val OTHERS = listOf(
    "1Password" to "File, Export, then your account. Choose 1PUX: the CSV file has only logins.",
    "Bitwarden and Vaultwarden" to "Settings, Export vault. Choose .json, not the encrypted one.",
    "Proton Pass" to "Settings, Export. Choose no encryption.",
    "Chrome, Edge, Firefox and Safari" to "Their password settings export a CSV file.",
    "LastPass, Dashlane, NordPass, KeePassXC" to "Export as CSV.",
    "Something else" to "Any CSV file with a line of column names.",
)

/** Two lines to read. Nothing happens when somebody taps them. */
@Composable
private fun Fact(title: String, text: String, first: Boolean) = Column(
    Modifier.fillMaxWidth().ruled(top = first).heightIn(min = if (text.isEmpty()) 56.dp else 68.dp).padding(SIDE, 12.dp),
    Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
) {
    Say(title, size = 17, weight = 650)
    if (text.isNotEmpty()) Say(text, size = 15, color = LocalColors.current.soft)
}

@Composable
private fun Heading(text: String) = Title(text, Modifier.padding(start = SIDE, end = SIDE, top = 24.dp, bottom = 8.dp), 18)

@Composable
internal fun MoveIn(keeper: Keeper, shown: Shown, window: MainActivity) = Inner(sides = false, under = underNothing()) {
    val colors = LocalColors.current
    Column(Modifier.padding(horizontal = SIDE), Arrangement.spacedBy(14.dp)) {
        Say(
            "Export your passwords in the other app, then choose that file here. Vault shows what is in it before it keeps anything.",
            size = 17, color = colors.soft,
        )
        Press(if (keeper.busy) "Working" else "Choose the file", Modifier.fillMaxWidth(), onClick = window::chooseExport)
        if (shown.note.isNotEmpty()) Said(shown)
        Say(
            "An export is not protected. Everyone who gets the file can read all of your passwords.",
            size = 15, weight = 600, color = colors.warning,
        )
        Say("This is a preview. Use an export with made-up data only.", size = 15, weight = 600, color = colors.warning)
    }
    Heading("Where the file comes from")
    OTHERS.forEachIndexed { at, (name, says) -> Fact(name, says, at == 0) }
}

/** `Home, Money and 3 more`. */
private fun some(names: List<String>) = when {
    names.size <= 2 -> names.joinToString(" and ")
    else -> names.take(2).joinToString(", ") + " and ${names.size - 2} more"
}

@Composable
internal fun WhatWasFound(keeper: Keeper, shown: Shown, found: Found) = Column(Modifier.fillMaxSize()) {
    val colors = LocalColors.current
    var folders by remember { mutableStateOf(true) }
    Box(Modifier.weight(1f)) {
        Inner(sides = false, over = 0.dp, under = 20.dp) {
            Column(
                Modifier.fillMaxWidth().background(colors.canvas).padding(SIDE),
                Arrangement.spacedBy(4.dp),
            ) {
                Say("From ${found.from}", size = 15, color = colors.soft)
                Title("${things(found.all)} found")
            }
            @Composable
            fun Many(icon: String, name: String, count: Int) =
                Row(
                    Modifier.fillMaxWidth().ruled().heightIn(min = 56.dp).padding(SIDE, 8.dp),
                    Arrangement.spacedBy(14.dp),
                    Alignment.CenterVertically,
                ) {
                    Icon(icon, colors.wheel, 24.dp, 1.8f)
                    Say(name, Modifier.weight(1f), 17, 650)
                    Say("$count", size = 16, color = colors.soft)
                }
            val (others, known) = found.kinds.partition { (word, _) -> word == "other" }
            val many = @Composable { kinds: List<Pair<String, Int>> ->
                for ((word, count) in kinds) kind(word)?.let { Many(it.icon, if (count == 1) it.one else it.many, count) }
            }
            many(known)
            if (found.codes > 0) Many(Spot.Totp.icon, if (found.codes == 1) "One-time code" else "One-time codes", found.codes)
            many(others)
            if (found.notes.isNotEmpty()) Heading("Good to know")
            found.notes.forEachIndexed { at, note -> Fact(note.title, note.text, at == 0) }
            if (found.folders.isNotEmpty()) {
                Column(Modifier.padding(horizontal = SIDE)) {
                    Switch("Keep the folders", folders, some(found.folders)) { folders = !folders }
                }
            }
        }
    }
    Below(shown) {
        if (found.new == 0) {
            Press("Nothing is new. Go back", Modifier.weight(1f)) { keeper.go(Spot.MoveIn) }
        } else {
            Press("Cancel", Modifier.weight(1f), loud = false) { keeper.go(Spot.MoveIn) }
            Press(if (keeper.busy) "Working" else "Bring in ${things(found.new)}", Modifier.weight(2f)) { keeper.bringIn(folders) }
        }
    }
}

/** What somebody decides stays in reach, with what Vault says about it. */
@Composable
internal fun Below(shown: Shown, buttons: @Composable RowScope.() -> Unit) = Column(
    Modifier
        .fillMaxWidth()
        .background(LocalColors.current.surface)
        .ruled(top = true, bottom = false)
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
        .padding(SIDE, 10.dp),
    Arrangement.spacedBy(8.dp),
    Alignment.CenterHorizontally,
) {
    if (shown.note.isNotEmpty()) Said(shown)
    Row(Modifier.widthIn(max = 640.dp).fillMaxWidth(), Arrangement.spacedBy(12.dp), content = buttons)
}

/** `3 codes`. */
private fun someCodes(count: Int) = if (count == 1) "1 code" else "$count codes"

/** What goes on once the codes are open, as a button says it. */
internal fun does(waiting: Waiting) =
    if (waiting.things == null) "move ${someCodes(waiting.codes)}" else "bring in ${things(waiting.things)}"

/** Why their lock has to be open for that. */
internal fun why(waiting: Waiting) = when {
    waiting.things == null && waiting.codes == 1 ->
        "It goes behind the lock of your codes, with its login. The lock stays open until Vault locks."
    waiting.things == null -> "They go behind the lock of your codes, each with its login. It stays open until Vault locks."
    waiting.codes == 1 -> "The file has 1 one-time code. It goes behind a lock of its own. Nothing is stored until that is open."
    else -> "The file has ${waiting.codes} one-time codes. They go behind a lock of their own. Nothing is stored until it is open."
}

/** Codes that came along before Vault had a place for them. */
@Composable
internal fun MoveCodesIn(keeper: Keeper, shown: Shown, codes: CodesIn) = Column(Modifier.fillMaxSize()) {
    val colors = LocalColors.current
    val (moving, doubles) = codes.moving.size to codes.doubles
    Box(Modifier.weight(1f)) {
        Inner(sides = false, under = 20.dp) {
            Column(Modifier.padding(horizontal = SIDE), Arrangement.spacedBy(10.dp)) {
                Title("Move these codes to TOTP", size = 26)
                Say(
                    "They came from another app and lie covered beside your passwords. At TOTP they get a lock of their own, and Vault makes the codes.",
                    color = colors.soft,
                )
            }
            if (moving > 0) Heading(if (moving == 1) "This one moves" else "These $moving move")
            codes.moving.forEachIndexed { at, code ->
                Row(
                    Modifier.fillMaxWidth().ruled(top = at == 0).heightIn(min = 66.dp).padding(SIDE, 9.dp),
                    Arrangement.spacedBy(14.dp),
                    Alignment.CenterVertically,
                ) {
                    Box(Modifier.size(40.dp).background(colors.tonal, ROUND).clearAndSetSemantics {}, Alignment.Center) {
                        Say(code.title.trim().take(1).uppercase(), size = 18, weight = 700, color = colors.wheel)
                    }
                    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                        Say(code.title, size = 17, weight = 650)
                        if (code.text.isNotEmpty()) Say(code.text, size = 15, color = colors.soft)
                    }
                }
            }
            if (codes.different.isNotEmpty()) Heading("Different")
            codes.different.forEachIndexed { at, one -> Fact(one.title, one.text, at == 0) }
            Say(
                "Backups from before still have them beside the passwords. Make a new one afterwards.",
                Modifier.padding(SIDE, 16.dp), 15, 600, colors.warning,
            )
        }
    }
    Below(shown) {
        if (moving + doubles == 0) {
            Press("Nothing can move. Go back", Modifier.weight(1f)) { keeper.go(Spot.Dashboard) }
        } else {
            Press("Not now", Modifier.weight(1f), loud = false) { keeper.go(Spot.Dashboard) }
            val does = if (moving > 0) "Move ${someCodes(moving)}" else "Remove the copies"
            Press(if (keeper.busy) "Working" else does, Modifier.weight(2f), onClick = keeper::moveCodes)
        }
    }
}

/** The lock of the codes, on the way to something else. */
@Composable
internal fun CodesFirst(keeper: Keeper, shown: Shown, waiting: Waiting) = Inner(under = underNothing()) {
    if (shown.codes.lock == "missing") {
        Column(Modifier.padding(top = 8.dp), Arrangement.spacedBy(16.dp)) {
            Title("A lock for your codes", size = 24)
            MakeTheLock(keeper, shown)
        }
    } else {
        ClosedCodes(keeper, shown, waiting = waiting)
    }
}

@Composable
internal fun CodesMoved(keeper: Keeper, shown: Shown, window: MainActivity) = Inner(under = underNothing()) {
    val colors = LocalColors.current
    val one = shown.movedCodes == 1
    Column(Modifier.fillMaxWidth().padding(top = 26.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        Box(Modifier.size(116.dp).background(colors.tonal, CircleShape), Alignment.Center) { Icon(DONE, colors.good, 60.dp) }
        Title(if (one) "1 code is at TOTP now" else "${shown.movedCodes} codes are at TOTP now", Modifier.padding(top = 8.dp), 28)
        Say(
            if (one) "It has a lock of its own, and is still with its login." else "They have a lock of their own. Each is still with its login.",
            size = 17, color = colors.soft, align = TextAlign.Center,
        )
        Say(
            if (one) "Backups from before still have it beside the passwords. Make a new one." else "Backups from before still have them beside the passwords. Make a new one.",
            size = 15, weight = 600, color = colors.warning, align = TextAlign.Center,
        )
        if (shown.note.isNotEmpty()) Said(shown, align = TextAlign.Center)
        Press(if (keeper.busy) "Working" else "Make a backup", Modifier.fillMaxWidth(), onClick = window::chooseWhereToStore)
        Link("See the codes") { keeper.go(Spot.Totp) }
    }
}

@Composable
internal fun MovedIn(keeper: Keeper, shown: Shown, count: Int) = Inner(under = underNothing()) {
    val colors = LocalColors.current
    val export = keeper.export
    Column(Modifier.fillMaxWidth().padding(top = 26.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        Box(Modifier.size(116.dp).background(colors.tonal, CircleShape), Alignment.Center) { Icon(DONE, colors.good, 60.dp) }
        Title(
            if (count == 1) "1 thing is in your vault" else "$count things are in your vault",
            Modifier.padding(top = 8.dp), 28,
        )
        val codes = shown.movedCodes
        if (codes > 0) {
            Say(
                if (codes == 1) "1 one-time code is at TOTP, behind its own lock." else "$codes one-time codes are at TOTP, behind their own lock.",
                weight = 650, align = TextAlign.Center,
            )
        }
        if (export?.gone != true) {
            Say(
                "Now the other file has to go. It shows all of your passwords${if (codes > 0) " and codes" else ""} to anyone who opens it.",
                size = 17, color = colors.soft, align = TextAlign.Center,
            )
        }
        if (export != null && !export.gone) {
            Say(export.name, weight = 650, align = TextAlign.Center)
            Press(if (keeper.busy) "Working" else "Delete the file", Modifier.fillMaxWidth(), onClick = keeper::deleteExport)
        }
        if (shown.note.isNotEmpty()) Said(shown, align = TextAlign.Center)
        Link("Look at the vault") { keeper.go(Spot.Dashboard) }
        Say(
            "Keep the other app until you have tried a few logins${if (codes > 0) " and codes" else ""}. Copies of the file can also be in your mail, in a cloud or in the trash.",
            size = 15, color = colors.soft, align = TextAlign.Center,
        )
    }
}
