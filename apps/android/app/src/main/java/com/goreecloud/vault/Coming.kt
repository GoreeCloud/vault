// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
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
    Modifier.fillMaxWidth().ruled(top = first).heightIn(min = 68.dp).padding(SIDE, 12.dp),
    Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
) {
    Say(title, size = 17, weight = 650)
    Say(text, size = 15, color = LocalColors.current.soft)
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
            for ((word, count) in found.kinds) {
                val kind = kind(word) ?: continue
                Row(
                    Modifier.fillMaxWidth().ruled().heightIn(min = 56.dp).padding(SIDE, 8.dp),
                    Arrangement.spacedBy(14.dp),
                    Alignment.CenterVertically,
                ) {
                    Icon(kind.icon, colors.wheel, 24.dp, 1.8f)
                    Say(if (count == 1) kind.one else kind.many, Modifier.weight(1f), 17, 650)
                    Say("$count", size = 16, color = colors.soft)
                }
            }
            if (found.notes.isNotEmpty()) Heading("Good to know")
            found.notes.forEachIndexed { at, note -> Fact(note.title, note.text, at == 0) }
            if (found.folders.isNotEmpty()) {
                Column(Modifier.padding(horizontal = SIDE)) {
                    Switch("Keep the folders", folders, some(found.folders)) { folders = !folders }
                }
            }
        }
    }
    Column(
        Modifier
            .fillMaxWidth()
            .background(colors.surface)
            .ruled(top = true, bottom = false)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
            .padding(SIDE, 10.dp),
        Arrangement.spacedBy(8.dp),
        Alignment.CenterHorizontally,
    ) {
        if (shown.note.isNotEmpty()) Said(shown)
        Row(Modifier.widthIn(max = 640.dp).fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
            if (found.new == 0) {
                Press("Nothing is new. Go back", Modifier.weight(1f)) { keeper.go(Spot.MoveIn) }
            } else {
                Press("Cancel", Modifier.weight(1f), loud = false) { keeper.go(Spot.MoveIn) }
                Press(if (keeper.busy) "Working" else "Bring in ${things(found.new)}", Modifier.weight(2f)) { keeper.bringIn(folders) }
            }
        }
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
        if (export?.gone != true) {
            Say(
                "Now the other file has to go. It shows all of your passwords to anyone who opens it.",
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
            "Keep the other app until you have tried a few logins. Copies of the file can also be in your mail, in a cloud or in the trash.",
            size = 15, color = colors.soft, align = TextAlign.Center,
        )
    }
}
