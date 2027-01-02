// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.toMutableStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

private const val STAR = "M12 3V21M4.2 7.5L19.8 16.5M19.8 7.5L4.2 16.5"

/** One item, on a page of its own. */
@Composable
internal fun Item(keeper: Keeper, shown: Shown, item: Entry) {
    val colors = LocalColors.current
    val row = (shown.rows + shown.hidden.orEmpty()).find { it.id == item.id }
    Page {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            val from = keeper.spot.let { if (it is Spot.InFolder) shown.folders.find { f -> f.id == it.id }?.name ?: it.name else it.name }
            Back(from, keeper::closeItem)
            if (item.kind.isNotEmpty()) Link("Change") { keeper.ask("edit", "existing" to true) }
        }
        Row(Modifier.padding(top = 10.dp, bottom = 8.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
            if (row != null) Tile(row)
            Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                Title(item.name, size = 28)
                val what = kind(item.kind)?.one ?: "Something that this version cannot read"
                Say(if (item.changed.isEmpty()) what else "$what, changed ${item.changed}", size = 15, color = colors.soft)
            }
            if (row != null && !item.hidden) {
                val on = row.favorite
                Box(
                    Modifier
                        .size(48.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .toggleable(on, role = Role.Checkbox) { keeper.ask("favorite", "on" to it) }
                        .semantics { contentDescription = "Favorite" },
                    Alignment.Center,
                ) { Star(on) }
            }
        }
        if (!shown.asks) Said(shown, Modifier.padding(bottom = 8.dp))
        when {
            item.readable -> Login(keeper, shown, item)
            item.kind == "wifi" -> {
                val password = item.parts.find { it.label == "password" }
                if (password != null) WifiPassword(keeper, shown, password)
                Press("Share this Wi-Fi", Modifier.fillMaxWidth().padding(bottom = 20.dp), icon = SHARE) { keeper.ask("share") }
                Parts(keeper, shown, item.parts - setOfNotNull(password))
            }
            item.parts.isNotEmpty() -> Parts(keeper, shown, item.parts)
            else -> Say(item.user, color = colors.soft)
        }
        if (item.kind.isNotEmpty()) {
            val folders = shown.folders.filter { it.id in row?.folders.orEmpty() }
            Row(
                Modifier
                    .fillMaxWidth()
                    .ruled()
                    .clickable(role = Role.Button) { keeper.help = "sort" }
                    .heightIn(min = 62.dp)
                    .padding(vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Fact("Folders", folders.joinToString { it.name }, Modifier.weight(1f))
                Icon(RIGHT, colors.edge, 20.dp)
            }
            Link(if (item.hidden) "Put it back on the lists" else "Hide it", IN_LINE) { keeper.hide(!item.hidden) }
        }
        Link("Remove", IN_LINE, color = colors.bad) { keeper.remove() }
        Asked(shown)
        if (item.hasPassword) {
            Row(Modifier.padding(top = 12.dp), Arrangement.spacedBy(12.dp)) {
                val hidden = shown.password == null
                Press(if (hidden) "Show" else "Hide", Modifier.weight(1f), loud = false) { keeper.ask("show", "on" to hidden) }
                Press("Copy password", Modifier.weight(2f)) { keeper.ask("copy-password") }
            }
        }
    }
}

@Composable
private fun Star(on: Boolean) {
    val color = LocalColors.current.wheel
    val star = remember { PathParser().parsePathString(STARRED).toPath() }
    Canvas(Modifier.size(28.dp)) {
        scale(size.width / 24f, Offset.Zero) {
            if (on) drawPath(star, color)
            drawPath(star, color, style = Stroke(1.9f, join = StrokeJoin.Round))
        }
    }
}

@Composable
private fun Login(keeper: Keeper, shown: Shown, item: Entry) {
    Box(Modifier.fillMaxWidth().ruled(top = true, bottom = false).heightIn(min = 132.dp), Alignment.CenterStart) {
        when {
            !item.hasPassword -> Say("This login has no password.", size = 17, color = LocalColors.current.soft)
            shown.password == null -> Hidden()
            else -> Characters(shown.password, numbered = true)
        }
    }
    CodeOfLogin(keeper, shown, item)
    Row(Modifier.ruled(top = true, bottom = false).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Fact("User name", item.user, Modifier.weight(1f))
        if (item.user.isNotEmpty()) Link("Copy", says = "Copy the user name") { keeper.ask("copy-user") }
    }
    Fact("Website", item.site, Modifier.fillMaxWidth().ruled(top = true).padding(vertical = 12.dp))
    Parts(keeper, shown, item.own, first = false)
    Passkeys(keeper, item)
    AlsoHere(keeper, shown, item)
    Fact("Note", item.note, Modifier.fillMaxWidth().ruled(top = true).padding(vertical = 12.dp))
}

/** What most people open a Wi-Fi for. */
@Composable
private fun WifiPassword(keeper: Keeper, shown: Shown, password: Part) {
    val open = shown.part?.takeIf { it.title == password.label }?.text
    Box(Modifier.fillMaxWidth().ruled(top = true, bottom = false).heightIn(min = 76.dp), Alignment.CenterStart) {
        if (open == null) Hidden() else Characters(open, numbered = false)
    }
    Row(Modifier.padding(bottom = 12.dp), Arrangement.spacedBy(12.dp)) {
        Press(if (open == null) "Show" else "Hide", Modifier.weight(1f), loud = false) {
            if (open == null) keeper.ask("show-part", "label" to password.label) else keeper.ask("hide-part")
        }
        Press("Copy password", Modifier.weight(1f), loud = false) { keeper.ask("copy-part", "label" to password.label) }
    }
}

/** The fields of anything that is no password, and those that a person added to a login. A secret is covered until somebody taps Show. */
@Composable
private fun Parts(keeper: Keeper, shown: Shown, parts: List<Part>, first: Boolean = true) {
    val colors = LocalColors.current
    parts.forEachIndexed { at, part ->
        val open = shown.part?.takeIf { it.title == part.label }?.text
        Row(Modifier.fillMaxWidth().ruled(top = first && at == 0).heightIn(min = 66.dp).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                Say(part.name, size = 14, weight = 600, color = colors.soft)
                when {
                    part.text != null -> Say(part.text.ifEmpty { "None" }, size = 18)
                    open == "" -> Say("None", size = 18)
                    open != null -> Say(open, size = if (open.length > 80) 14 else 20, weight = 600, mono = true)
                    part.ending != null -> Say("Ends with ${part.ending}", size = 18)
                    else -> Say("Covered", size = 18, color = colors.soft)
                }
            }
            if (part.text == null) {
                Link(if (open == null) "Show" else "Hide", says = if (open == null) "Show: ${part.name}" else "Hide: ${part.name}") {
                    if (open == null) keeper.ask("show-part", "label" to part.label) else keeper.ask("hide-part")
                }
            }
            Tool(COPY, "Copy: ${part.name}", colors.link) { keeper.ask("copy-part", "label" to part.label) }
        }
    }
}

/** The folders that something is in. */
@Composable
internal fun Sort(keeper: Keeper, shown: Shown, item: Entry) = Page {
    val row = (shown.rows + shown.hidden.orEmpty()).find { it.id == item.id }
    Back(item.name) { keeper.help = null }
    Title("Folders", Modifier.padding(top = 4.dp, bottom = 10.dp))
    if (shown.folders.isEmpty()) Say("There are no folders yet.", color = LocalColors.current.soft)
    for (folder in shown.folders) {
        val on = folder.id in row?.folders.orEmpty()
        Switch(folder.name, on) { keeper.ask("put-into", "folder" to folder.id, "on" to !on) }
    }
    Said(shown, Modifier.padding(vertical = 12.dp))
    NewFolder(keeper)
}

/** The form for anything that is no password. Vault says which fields it has. */
@Composable
internal fun ItemForm(keeper: Keeper, shown: Shown) {
    val old = shown.picked.takeIf { shown.editing }
    val name = rememberText(old?.name.orEmpty())
    val fields = shown.blanks.map { it to rememberText(it.text) }
    val save = { keeper.saveItem(name.text.toString(), fields.map { (blank, text) -> blank.label to text.text.toString() }) }
    Page {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Link("Cancel", onClick = keeper::leaveForm)
            Title(shown.formName.orEmpty(), size = 19)
            Link("Save", onClick = save)
        }
        Said(shown, Modifier.padding(vertical = 4.dp))
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Say("This is a preview. Use made-up data only.", size = 15, weight = 600, color = LocalColors.current.warning)
            Field("Name", name) { keeper.touch() }
            for ((blank, text) in fields) {
                val hint = when (blank.form) {
                    "date" -> ", such as 2027-04-30"
                    "month" -> ", such as 2027-04"
                    else -> ""
                }
                if (blank.form == "choice") {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Say(blank.name, size = 15, weight = 600)
                        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                            for (choice in blank.choices) {
                                Chip(choice, text.text.toString() == choice) {
                                    val new = if (text.text.toString() == choice) "" else choice
                                    text.edit { replace(0, length, new) }
                                    keeper.touch()
                                }
                            }
                        }
                    }
                } else {
                    val lines = blank.form == "lines"
                    val typing = if (blank.secret && !lines) Typing.SECRET else Typing.WORDS
                    Field(blank.name + hint, text, typing, mono = blank.secret, lines = lines) { keeper.touch() }
                }
            }
            if (shown.formName == "SSH key" && !shown.editing && shown.blanks.none { it.label == "private" }) {
                Say("Vault makes the key itself when you save.", size = 15, color = LocalColors.current.soft)
            }
            Press("Save", Modifier.fillMaxWidth(), onClick = save)
        }
    }
}

@Composable
private fun Fact(name: String, text: String, modifier: Modifier) = Column(modifier, Arrangement.spacedBy(3.dp)) {
    Say(name, size = 14, weight = 600, color = LocalColors.current.soft)
    Say(text.ifEmpty { "None" }, size = 18)
}

/** The wheel of the door is the star that hides a password. Always twelve. */
@Composable
private fun Hidden() = Row(
    Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = "The password is hidden" },
    Arrangement.SpaceBetween,
) { repeat(12) { Icon(STAR, LocalColors.current.wheel, 22.dp, 4.6f) } }

/** Letters, digits and signs have colors of their own, because some look alike. */
@Composable
private fun Characters(text: String, numbered: Boolean) {
    val colors = LocalColors.current
    val large = LocalDensity.current.fontScale > 1.3f
    val across = if (numbered) (if (large) 5 else 9) else (if (large) 6 else 10)
    // A screen reader gets it in one piece, and can spell it.
    Column(
        Modifier.fillMaxWidth().padding(vertical = 10.dp).clearAndSetSemantics { contentDescription = text },
        Arrangement.spacedBy(if (numbered) 10.dp else 0.dp),
    ) {
        text.withIndex().chunked(across).forEach { line ->
            Row {
                for ((at, sign) in line) {
                    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                        val color = if (sign.isDigit()) colors.digit else if (sign.isLetter()) colors.text else colors.sign
                        Say("$sign", size = 27, weight = 600, color = color, mono = true)
                        if (numbered) Say("${at + 1}", size = 13, color = colors.soft)
                    }
                }
                if (line.size < across) Box(Modifier.weight((across - line.size).toFloat()))
            }
        }
    }
}

@Composable
internal fun Edit(keeper: Keeper, shown: Shown) {
    val colors = LocalColors.current
    val old = shown.picked.takeIf { shown.editing }
    val name = rememberText(old?.name.orEmpty())
    val user = rememberText(old?.user.orEmpty())
    val site = rememberText(old?.site.orEmpty())
    val note = rememberText(old?.note.orEmpty())
    var length by remember { mutableIntStateOf(20) }
    var kinds by remember { mutableStateOf(setOf("letters", "digits", "symbols")) }
    fun make() = keeper.ask(
        "make", "length" to length,
        "letters" to ("letters" in kinds), "digits" to ("digits" in kinds), "symbols" to ("symbols" in kinds),
    )
    val own = remember { shown.own.map(::Draft).toMutableStateList() }
    var at by remember { mutableStateOf<Int?>(null) }
    val read = rememberScrollState()
    val open = at
    DisposableEffect(open == null) {
        keeper.over = if (open == null) null else ({ at = null })
        onDispose { keeper.over = null }
    }
    if (open != null) {
        // What somebody typed there stays when the field moves up or down.
        key(own.getOrNull(open)) { OwnField(keeper, shown, own, open) { at = it } }
        return
    }
    val save = { keeper.save(name.text.toString(), user.text.toString(), site.text.toString(), note.text.toString(), own.map { it.now }) }
    val typed = { _: String -> keeper.touch() }
    Page(read = read) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Link("Cancel", onClick = keeper::leaveForm)
            Title(if (shown.editing) "Change" else "New login", size = 19)
            Link("Save", onClick = save)
        }
        Said(shown, Modifier.padding(vertical = 4.dp))
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Field("Name", name, onChange = typed)
            Field("User name", user, onChange = typed)
            Column(Modifier.background(colors.canvas, RoundedCornerShape(18.dp)).padding(16.dp, 12.dp)) {
                Characters(shown.fresh.orEmpty(), numbered = false)
                Link("Make another", IN_LINE, onClick = ::make)
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                    Say("Length", size = 15, weight = 600)
                    Say("$length characters", size = 15, color = colors.soft)
                }
                Slide("Length", length, 12..40, "$length characters", { length = it; keeper.touch() }, ::make)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (kind in listOf("Letters", "Digits", "Symbols")) {
                        val word = kind.lowercase()
                        Kind(kind, word in kinds, Modifier.weight(1f)) {
                            // One kind is always left.
                            val new = if (word in kinds) kinds - word else kinds + word
                            if (new.isNotEmpty()) {
                                kinds = new
                                make()
                            }
                        }
                    }
                }
                Gap(8)
                Say("Vault makes every password itself until it can protect a real one.", size = 14, color = colors.soft)
            }
            Field("Website", site, onChange = typed)
            OwnFields(keeper, own) {
                // What was said before is not about this field.
                keeper.say("plain", "")
                at = it
            }
            Field("Note", note, onDone = save, onChange = typed)
            if (own.isNotEmpty()) {
                Say("Your own fields stay with this login. They are as well protected as its password.", size = 15, color = colors.soft)
            }
        }
    }
}

@Composable
private fun Kind(name: String, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val colors = LocalColors.current
    Box(
        modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(if (on) colors.brand else colors.tonal)
            .toggleable(on, role = Role.Checkbox) { onClick() }
            .padding(4.dp),
        contentAlignment = Alignment.Center,
    ) {
        Say(if (on) "✓ $name" else name, size = 15, weight = 650, color = if (on) colors.onBrand else colors.text, align = TextAlign.Center)
    }
}
