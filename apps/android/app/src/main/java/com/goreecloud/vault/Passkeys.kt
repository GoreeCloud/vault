// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

private const val KEY = "M8 12.5A4.5 4.5 0 1 0 8 3.5A4.5 4.5 0 0 0 8 12.5ZM11.2 11.2L20 20M16.7 16.7L19.2 14.2M13.6 13.6L15.6 11.6"
private const val SAFE =
    "M4 4.5H20V18.5H4ZM12 15A3.5 3.5 0 1 0 12 8A3.5 3.5 0 0 0 12 15ZM12 10V13M10.7 10.75L13.3 12.25M13.3 10.75L10.7 12.25M6.5 18.5V20.5M17.5 18.5V20.5"
private const val STICK =
    "M8.5 3.5H15.5V8H8.5ZM7 8H17V18A2.5 2.5 0 0 1 14.5 20.5H9.5A2.5 2.5 0 0 1 7 18ZM12 14.6A1.5 1.5 0 1 0 12 11.6A1.5 1.5 0 0 0 12 14.6Z"
private const val PHONE = "M8 3H16A1.6 1.6 0 0 1 17.6 4.6V19.4A1.6 1.6 0 0 1 16 21H8A1.6 1.6 0 0 1 6.4 19.4V4.6A1.6 1.6 0 0 1 8 3ZM11 18H13"
private const val TABLET =
    "M5.5 3H18.5A1.5 1.5 0 0 1 20 4.5V19.5A1.5 1.5 0 0 1 18.5 21H5.5A1.5 1.5 0 0 1 4 19.5V4.5A1.5 1.5 0 0 1 5.5 3ZM10.5 18H13.5"
private const val DESKTOP = "M4 5H20V16H4ZM9 20H15M12 16V20"
private const val LAPTOP = "M5.5 5.5H18.5V15H5.5ZM3 18.5H21"
private const val BOTH = "M4 5H9C12 5 12 12 15 12H20M4 19H9C12 19 12 12 15 12M17 9L20 12L17 15"

/** Where the key is. Which kind of device it is, only its name can say. */
private fun Passkey.icon() = when (keeper) {
    "vault" -> SAFE
    "security-key" -> STICK
    "device" -> listOf("tablet" to TABLET, "laptop" to LAPTOP, "desktop" to DESKTOP, "computer" to DESKTOP)
        .find { (word, _) -> device.contains(word, ignoreCase = true) }?.second ?: PHONE
    else -> KEY
}

private fun passkeys(count: Int) = if (count == 1) "1 passkey" else "$count passkeys"

@Composable
private fun Drawing(icon: String, size: Dp = 40.dp) = Box(
    Modifier.size(size).background(LocalColors.current.tonal, RoundedCornerShape(size / 3)).clearAndSetSemantics {},
    Alignment.Center,
) { Icon(icon, LocalColors.current.wheel, size * 0.55f, 1.9f) }

/** How many there are, at the end of the line of a login. */
@Composable
internal fun Keys(count: Int) = Row(
    Modifier.clearAndSetSemantics { contentDescription = passkeys(count) },
    Arrangement.spacedBy(5.dp),
    Alignment.CenterVertically,
) {
    Icon(KEY, LocalColors.current.wheel, 20.dp, 1.9f)
    Say("$count", size = 15, weight = 600, color = LocalColors.current.soft)
}

@Composable
private fun Entry(icon: String, title: String, text: String, first: Boolean, side: Dp = 0.dp, end: @Composable () -> Unit = {}, onClick: (() -> Unit)? = null) = Row(
    Modifier
        .fillMaxWidth()
        .ruled(top = first)
        .run { if (onClick == null) this else clickable(role = Role.Button, onClick = onClick) }
        .heightIn(min = 66.dp)
        .padding(side, 9.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    Drawing(icon)
    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
        Say(title, size = 17, weight = 650)
        if (text.isNotEmpty()) Say(text, size = 15, color = LocalColors.current.soft)
    }
    end()
}

@Composable
private fun OnePasskey(keeper: Keeper, key: Passkey, first: Boolean, side: Dp = 0.dp) = Entry(
    key.icon(), key.name, if (key.ready) key.kept else key.state, first, side,
    end = { if (key.ready) Say("Works here", size = 15, weight = 650, color = LocalColors.current.good) },
) { keeper.openPasskey(key.id) }

/** All of a login, and what else belongs to it. */
@Composable
internal fun Passkeys(keeper: Keeper, item: Entry) {
    val colors = LocalColors.current
    var adding by remember(item.id, item.passkeys.size) { mutableStateOf(false) }
    val count = item.passkeys.count { !it.aside }
    Row(Modifier.fillMaxWidth().padding(top = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        Title(if (count == 0) "Passkeys" else "Passkeys ($count)", size = 18)
        Link(if (adding) "Cancel" else "Add", says = if (adding) "Do not add a passkey" else "Add a passkey") { adding = !adding }
    }
    if (adding) {
        val name = rememberText()
        val save = { keeper.ask("security-key", "name" to name.text.toString()) }
        Column(Modifier.padding(bottom = 16.dp), Arrangement.spacedBy(10.dp)) {
            Say(
                "A website asks Vault for a passkey of this phone. That comes later. " +
                    "A security key you can write down here, so that you know where it works. Its key stays in it.",
                size = 15, color = colors.soft,
            )
            Field("Name of the security key", name, onDone = save) { keeper.touch() }
            Press("Add the security key", Modifier.fillMaxWidth(), loud = false, onClick = save)
        }
    }
    item.passkeys.forEachIndexed { at, key -> OnePasskey(keeper, key, at == 0) }
    if (item.passkeys.isEmpty() && !adding) Say("None", Modifier.fillMaxWidth().ruled().padding(bottom = 12.dp), 18)
}

@Composable
internal fun AlsoHere(keeper: Keeper, shown: Shown, item: Entry) {
    if (item.with.isEmpty()) return
    Title("Also for this account", Modifier.padding(top = 20.dp, bottom = 8.dp), 18)
    val rows = shown.rows + shown.hidden.orEmpty()
    item.with.forEachIndexed { at, other ->
        val kind = kind(rows.find { it.id == other.id }?.kind.orEmpty())
        Entry(kind?.icon ?: KINDS[5].icon, other.name, kind?.one.orEmpty(), at == 0) { keeper.read(other.id) }
    }
}

/** Under the list of logins: what a person should put in order. */
@Composable
internal fun UnderLogins(keeper: Keeper, shown: Shown) {
    val colors = LocalColors.current
    val names = shown.same.firstOrNull()?.mapNotNull { id -> shown.rows.find { it.id == id } }.orEmpty()
    if (names.size > 1) {
        Column(Modifier.background(colors.canvas)) {
            Entry(
                BOTH, "Two logins look like one account", "${names[0].name}, and ${names[1].name}", false, SIDE,
                end = { Icon(RIGHT, colors.edge, 20.dp) },
            ) { keeper.lookAtBoth(names[0].id, names[1].id) }
        }
    }
    if (shown.loose.isNotEmpty()) {
        Title("Passkeys without a login", Modifier.padding(start = SIDE, end = SIDE, top = 20.dp, bottom = 8.dp), 18)
        shown.loose.forEachIndexed { at, key -> OnePasskey(keeper, key, at == 0, SIDE) }
    }
}

@Composable
private fun Fact(name: String, text: String, first: Boolean = false) = Column(
    Modifier.fillMaxWidth().ruled(top = first).heightIn(min = 60.dp).padding(vertical = 9.dp),
    Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
) {
    Say(name, size = 15, color = LocalColors.current.soft)
    Say(text.ifEmpty { "None" }, size = 17)
}

/** One passkey, on a page of its own. */
@Composable
internal fun OnePasskeyPage(keeper: Keeper, shown: Shown, key: Passkey) = Page {
    val colors = LocalColors.current
    // What a person is doing here: nothing, renaming it, saying whose it is, or moving it.
    var doing by remember(key.id) { mutableStateOf("") }
    val done = { now: Shown -> if (now.tone == "good") doing = "" }
    Back(if (shown.picked?.passkeys?.any { it.id == key.id } == true) shown.picked.name else "Logins") { keeper.help = null }
    Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Drawing(key.icon(), 64.dp)
        Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
            Title(key.name, size = 26)
            Say(key.state, weight = 600, color = if (key.ready) colors.good else colors.soft)
        }
    }
    if (key.keeper.isEmpty()) return@Page
    Fact("Its key", key.kept, first = true)
    Fact("Belongs to", key.device.ifEmpty { "No device" })
    Fact("Website", key.website)
    Fact("Account", key.account)
    Fact("Made", key.made)
    Fact("Last used", key.used)
    // Beside the buttons, because the page can be longer than the screen.
    if (shown.note.isNotEmpty() && !shown.asks) Said(shown, Modifier.padding(top = 14.dp))
    Column(Modifier.padding(top = 16.dp), Arrangement.spacedBy(12.dp)) {
        when (doing) {
            "name", "device" -> {
                val renaming = doing == "name"
                val text = remember(doing) { TextFieldState(if (renaming) key.name else key.device) }
                val save = { keeper.ask(if (renaming) "passkey-name" else "passkey-device", "id" to key.id, "name" to text.text.toString(), then = done) }
                Field(if (renaming) "Name of the passkey" else "Which device it belongs to", text, onDone = save) { keeper.touch() }
                Press("Save", Modifier.fillMaxWidth(), onClick = save)
                Link("Cancel", IN_LINE) { doing = "" }
            }
            "move" -> {
                Title("Which login is it for?", size = 18)
                Column {
                    val logins = shown.rows.filter { it.kind == "password" && it.id != shown.picked?.id }
                    logins.forEachIndexed { at, row ->
                        Entry(KINDS[0].icon, row.name, row.user, at == 0) { keeper.movePasskey(key.id, row.id) }
                    }
                    Entry(PLUS, "A login of its own", "For another account", logins.isEmpty()) { keeper.movePasskey(key.id, null) }
                }
                Link("Cancel", IN_LINE) { doing = "" }
            }
            else -> {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Press("Rename", Modifier.weight(1f), loud = false) { doing = "name" }
                    Press("Move", Modifier.weight(1f), loud = false) { doing = "move" }
                }
                Press(if (key.aside) "Offer it again" else "Put aside", Modifier.fillMaxWidth(), loud = false) {
                    keeper.ask("passkey-aside", "id" to key.id, "on" to !key.aside)
                }
                Say(
                    if (key.aside) "Remove it from the website first. Here it will be gone for good."
                    else "Vault offers it no more. It stays here until you remove it.",
                    size = 15, color = colors.soft,
                )
                Link("Say which device it belongs to", IN_LINE) { doing = "device" }
                if (key.aside) Link("Remove", IN_LINE, color = colors.bad) { keeper.ask("passkey-remove", "id" to key.id) }
                Asked(shown)
            }
        }
    }
}

/** Two logins of one account become one. Nothing happens before the last button. */
@Composable
internal fun BecomeOne(keeper: Keeper, shown: Shown, pair: Pair<Int, Int>) = Page {
    val colors = LocalColors.current
    val rows = listOf(pair.first, pair.second).sorted().mapNotNull { id -> shown.rows.find { it.id == id } }
    Back("Logins") { keeper.leaveBoth() }
    Title("One account?", Modifier.padding(top = 4.dp, bottom = 8.dp))
    Say("Both have the same website and the user name ${rows.firstOrNull()?.user.orEmpty()}. Which one stays?", Modifier.padding(bottom = 14.dp), 17, color = colors.soft)
    Column(Modifier.selectableGroup()) {
        rows.forEachIndexed { at, row ->
            val says = listOfNotNull(passkeys(row.passkeys).takeIf { row.passkeys > 0 }, "Changed ${row.changed}").joinToString(". ")
            Choice(row.name, says, row.id == pair.first, at == 0) { keeper.lookAtBoth(row.id, if (row.id == pair.first) pair.second else pair.first) }
        }
    }
    val joining = shown.joining?.takeIf { it.other == pair.second }
    if (joining != null) {
        Title("What it will have", Modifier.padding(top = 20.dp, bottom = 8.dp), 18)
        joining.lines.forEachIndexed { at, line ->
            val icon = if (line.title == "Password") KINDS[0].icon else if ("passkey" in line.title) KEY else KINDS[5].icon
            Entry(icon, line.title, line.text, at == 0)
        }
        Say("Nothing is thrown away. What was different is kept beside the login.", Modifier.padding(vertical = 14.dp), 15, color = colors.soft)
    } else {
        Said(shown, Modifier.padding(vertical = 14.dp))
    }
    Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(12.dp)) {
        Press("Not now", Modifier.weight(1f), loud = false) { keeper.leaveBoth() }
        if (joining != null) Press("Make them one", Modifier.weight(2f)) { keeper.makeOne(pair) }
    }
}
