// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldDecorator
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.flow.drop

/** The first letter of a login, or the drawing of its kind. */
@Composable
internal fun Tile(row: Row) = Box(
    Modifier.size(40.dp).background(LocalColors.current.tonal, RoundedCornerShape(13.dp)).clearAndSetSemantics {},
    Alignment.Center,
) {
    val color = LocalColors.current.wheel
    val kind = kind(row.kind)
    when {
        row.kind == "password" -> Say(row.name.trim().take(1).uppercase(), size = 18, weight = 700, color = color)
        kind != null -> Icon(kind.icon, color, 22.dp, 1.9f)
        else -> Icon("M12 7V13M12 17V17.1", color, 22.dp)
    }
}

/** Opens at a tap. The button at its end copies what it is for. */
@Composable
internal fun Line(keeper: Keeper, row: Row, tip: Tip? = null) = Row(Modifier.fillMaxWidth().ruled(), verticalAlignment = Alignment.CenterVertically) {
    val colors = LocalColors.current
    Row(
        Modifier
            .weight(1f)
            .clickable(role = Role.Button) { keeper.read(row.id) }
            .heightIn(min = 66.dp)
            .padding(start = SIDE, top = 9.dp, bottom = 9.dp),
        Arrangement.spacedBy(14.dp),
        Alignment.CenterVertically,
    ) {
        Tile(row)
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Say(row.name, size = 17, weight = 650)
            if (row.user.isNotEmpty()) Say(row.user, size = 15, color = colors.soft)
        }
        if (row.passkeys > 0) Keys(row.passkeys)
    }
    if (row.kind.isNotEmpty()) {
        val copy = { keeper.ask("copy-from", "id" to row.id) }
        Box(Modifier.padding(horizontal = 6.dp).explained(tip, copy)) {
            Tool(COPY, "Copy: ${row.name}", colors.link, copy)
        }
    }
}

@Composable
internal fun Rows(keeper: Keeper, rows: List<Row>, empty: String, under: (@Composable ColumnScope.() -> Unit)? = null) = Column {
    val first = rows.find { it.kind == "password" }
    LazyColumn(Modifier.weight(1f), remember(keeper.spot) { keeper.list() }, PaddingValues(bottom = underBar())) {
        items(rows, { it.id }) { Line(keeper, it, if (it == first) Tip.COPY else null) }
        if (rows.isEmpty()) item { Say(empty, Modifier.padding(SIDE, 36.dp), 17, color = LocalColors.current.soft) }
        if (under != null) item { Column(content = under) }
    }
}

// The dashboard.

private val NUMBERS = listOf("No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine")

@Composable
internal fun Dashboard(
    keeper: Keeper,
    shown: Shown,
    wide: Boolean,
) = LazyColumn(Modifier.fillMaxSize(), remember { keeper.list() }, PaddingValues(bottom = underBar())) {
    val rows = shown.rows
    item { Hero(keeper, shown, wide) }
    if (shown.looks.isNotEmpty()) {
        item { Section("Needs a look") }
        items(shown.looks) { look ->
            val (icon, only) = when (look.what) {
                "twice" -> COPY to "twice"
                "weak" -> "M12 3.5L21.5 20H2.5ZM12 9.5V14M12 17V17.1" to "weak"
                "soon" -> CLOCK to "soon"
                "codes" -> Spot.Totp.icon to null
                else -> BOX to null
            }
            Row(
                Modifier
                    .fillMaxWidth()
                    .ruled()
                    .clickable(role = Role.Button) {
                        when {
                            only != null -> keeper.go(Spot.Search, Filters(only = setOf(only)))
                            look.what == "codes" -> keeper.go(Spot.CodesIn)
                            else -> keeper.go(Spot.Backups)
                        }
                    }
                    .heightIn(min = 66.dp)
                    .padding(SIDE, 9.dp),
                Arrangement.spacedBy(14.dp),
                Alignment.CenterVertically,
            ) {
                Box(Modifier.size(40.dp), Alignment.Center) { Icon(icon, LocalColors.current.warning, 26.dp, 1.9f) }
                Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                    Say(look.title, size = 17, weight = 650)
                    Say(look.text, size = 15, color = LocalColors.current.soft)
                }
                Icon(RIGHT, LocalColors.current.edge, 20.dp)
            }
        }
    }
    val lately = rows.sortedByDescending { it.changedAt }.take(3)
    if (lately.isNotEmpty()) {
        item { Section("Changed lately") }
        val first = lately.find { it.kind == "password" }
        items(lately) { Line(keeper, it, if (it == first) Tip.COPY else null) }
    }
    val favorites = rows.filter { it.favorite }.take(5)
    if (favorites.isNotEmpty()) {
        item { Section("Favorites") }
        items(favorites) { Line(keeper, it) }
    }
}

@Composable
private fun Section(name: String) =
    Title(name, Modifier.fillMaxWidth().ruled().padding(start = SIDE, end = SIDE, top = 20.dp, bottom = 8.dp), 18)

@Composable
private fun Hero(keeper: Keeper, shown: Shown, wide: Boolean) {
    val flagged = shown.rows.count { it.twice || it.weak || it.soon }
    val (total, looks) = shown.total to shown.looks.size
    Column(
        Modifier
            .fillMaxWidth()
            .background(NAVY)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top))
            .padding(start = if (wide) SIDE else 8.dp, end = SIDE, top = 8.dp, bottom = 22.dp),
        Arrangement.spacedBy(18.dp),
    ) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            if (!wide) {
                val open = { keeper.sidebar = true }
                Box(Modifier.explained(Tip.SIDEBAR, open)) { Tool(MENU, "Open the sidebar", RING, open) }
            }
            Row(
                Modifier
                    .explained(Tip.SEARCH) { keeper.go(Spot.Search) }
                    .weight(1f)
                    .clip(RoundedCornerShape(14.dp))
                    .background(RING)
                    .clickable(role = Role.Button) { keeper.go(Spot.Search) }
                    .heightIn(min = 48.dp)
                    .padding(horizontal = 14.dp),
                Arrangement.spacedBy(10.dp),
                Alignment.CenterVertically,
            ) {
                Icon(LENS, LIGHT.soft, 22.dp, 2f)
                Say("Search", Modifier.weight(1f).semantics { contentDescription = "Search your vault" }, 17, color = LIGHT.soft)
                Icon(SLIDERS, LIGHT.link, 22.dp, 2f)
            }
            Box(
                Modifier
                    .size(48.dp)
                    .clip(CircleShape)
                    .background(GOLD)
                    .clickable(role = Role.Button) { keeper.profile = true }
                    .semantics { contentDescription = "Your profile" },
                Alignment.Center,
            ) { Icon(KINDS[3].icon, NIGHT, 25.dp) }
        }
        Row(Modifier.fillMaxWidth().padding(start = if (wide) 0.dp else 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
                val number = NUMBERS.getOrNull(looks) ?: "$looks"
                val title = when {
                    total == 0 -> "Your vault is empty"
                    looks == 0 -> "Everything is fine"
                    looks == 1 -> "One thing needs a look"
                    else -> "$number things need a look"
                }
                val text = when {
                    total == 0 -> "The plus button adds the first thing."
                    flagged == 0 -> "${things(total)} in your vault."
                    flagged == total -> "Tap one to see what to do."
                    else -> "The other ${total - flagged} in your vault ${if (total - flagged == 1) "is" else "are"} fine."
                }
                Title(title, size = 32, color = RING)
                Say(text, color = PALE)
            }
            Wheel(if (total == 0) 1f else (total - flagged).toFloat() / total)
        }
    }
}

/** The wheel of the door. Its ring is as full as the vault is fine. */
@Composable
private fun Wheel(fine: Float) = Canvas(Modifier.size(128.dp).clearAndSetSemantics {}) {
    val by = size.width / 138f
    val ring = Stroke(13f * by, cap = StrokeCap.Round)
    drawCircle(Color(0xFF3A4C80), 60f * by, style = Stroke(13f * by))
    if (fine >= 0.999f) {
        drawCircle(RING, 60f * by, style = Stroke(13f * by))
    } else if (fine > 0f) {
        val corner = Offset(9f * by, 9f * by)
        drawArc(RING, -90f + (1 - fine) * 180f, 360f * fine, false, corner, Size(120f * by, 120f * by), style = ring)
    }
    drawCircle(NIGHT, 45f * by)
    for (spoke in 0..2) rotate(60f * spoke) {
        drawLine(GOLD, Offset(69f * by, 43f * by), Offset(69f * by, 95f * by), 13f * by, StrokeCap.Round)
    }
}

// Kinds and folders.

/** Every kind. With `rows`, how many there are of each, and only those that are there. */
@Composable
internal fun Types(rows: List<Row>?, open: (String) -> Unit) = Inner(sides = false) {
    val colors = LocalColors.current
    val usual = setOf("password", "card", "bank", "person", "wifi", "note", "document", "ssh-key")
    // A record of a person's own has fields that only the command line can name.
    val kinds = KINDS.filter { kind ->
        if (rows == null) kind.word != "other" else kind.word in usual || rows.any { it.kind == kind.word }
    }
    if (rows == null) Say("What do you want to keep?", Modifier.padding(start = SIDE, end = SIDE, bottom = 12.dp), 17, color = colors.soft)
    kinds.chunked(2).forEachIndexed { at, pair ->
        Row(Modifier.fillMaxWidth().ruled(top = at == 0 && rows == null)) {
            for (kind in pair) {
                val count = rows?.count { it.kind == kind.word }
                Row(
                    Modifier
                        .weight(1f)
                        .clickable(role = Role.Button) { open(kind.word) }
                        .heightIn(min = 66.dp)
                        .padding(start = 18.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                    Arrangement.spacedBy(13.dp),
                    Alignment.CenterVertically,
                ) {
                    Icon(kind.icon, colors.wheel, 26.dp, 1.8f)
                    Say(if (rows == null) kind.one else kind.many, Modifier.weight(1f), 16, 650)
                    if (count != null) Say("$count", size = 15, color = colors.soft)
                }
            }
            if (pair.size == 1) Box(Modifier.weight(1f))
        }
    }
}

@Composable
internal fun Folders(keeper: Keeper, shown: Shown) = Inner(sides = false) {
    val colors = LocalColors.current
    Say("Folders sort what you have. Something can be in several of them.", Modifier.padding(start = SIDE, end = SIDE, bottom = 12.dp), color = colors.soft)
    Said(shown, Modifier.padding(horizontal = SIDE))
    shown.folders.forEachIndexed { at, folder ->
        val inside = shown.rows.filter { folder.id in it.folders }
        Row(
            Modifier
                .fillMaxWidth()
                .ruled(top = at == 0)
                .clickable(role = Role.Button) { keeper.go(Spot.InFolder(folder.id)) }
                .heightIn(min = 66.dp)
                .padding(SIDE, 9.dp),
            Arrangement.spacedBy(14.dp),
            Alignment.CenterVertically,
        ) {
            Box(Modifier.size(40.dp).background(colors.tonal, RoundedCornerShape(13.dp)), Alignment.Center) { Icon(FOLDER, colors.wheel, 22.dp, 1.9f) }
            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                Say(folder.name, size = 17, weight = 650)
                Say(if (inside.isEmpty()) "Empty" else inside.take(2).joinToString { it.name }, size = 15, color = colors.soft)
            }
            Say("${inside.size}", size = 15, color = colors.soft)
            Icon(RIGHT, colors.edge, 20.dp)
        }
    }
    Column(Modifier.padding(SIDE, 16.dp)) { NewFolder(keeper) }
}

@Composable
internal fun NewFolder(keeper: Keeper) {
    val name = rememberText()
    val make = {
        val before = keeper.shown?.folders?.size ?: 0
        keeper.ask("new-folder", "name" to name.text.toString()) { if (it.folders.size > before) name.edit { replace(0, length, "") } }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Field("New folder", name, onDone = make) { keeper.touch() }
        Press("Make the folder", Modifier.fillMaxWidth(), loud = false, onClick = make)
    }
}

@Composable
internal fun InFolder(keeper: Keeper, shown: Shown, id: Int) {
    val folder = shown.folders.find { it.id == id }
    var renaming by remember { mutableStateOf(false) }
    Rows(keeper, shown.rows.filter { id in it.folders }, "Nothing is in this folder. Open something and tap Folders to put it here.") {
        Column(Modifier.padding(SIDE, 16.dp), Arrangement.spacedBy(10.dp)) {
            if (renaming && folder != null) {
                val name = rememberText(folder.name)
                val save = { keeper.ask("rename-folder", "folder" to id, "name" to name.text.toString()) { if (it.note == "Saved.") renaming = false } }
                Field("Name of the folder", name, onDone = save) { keeper.touch() }
                Press("Save the name", Modifier.fillMaxWidth(), onClick = save)
            } else {
                Link("Rename the folder", IN_LINE) { renaming = true }
                Link("Remove the folder, but nothing in it", IN_LINE, color = LocalColors.current.bad) {
                    keeper.ask("remove-folder", "folder" to id) { if (it.folders.none { folder -> folder.id == id }) keeper.arrive(Spot.Folders) }
                }
            }
        }
    }
}

@Composable
internal fun Hidden(keeper: Keeper, shown: Shown) {
    val hidden = shown.hidden
    if (hidden != null) {
        Rows(keeper, hidden, "Nothing is hidden. Open something and tap Hide it.")
        return
    }
    val colors = LocalColors.current
    Inner {
        Column(Modifier.fillMaxWidth().padding(top = 30.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
            val finger = shown.finger == "ready"
            if (finger) {
                Box(
                    Modifier
                        .size(116.dp)
                        .clip(CircleShape)
                        .background(colors.tonal)
                        .clickable(role = Role.Button, onClick = keeper::revealWithFinger)
                        .semantics { contentDescription = "Show hidden items with your fingerprint" },
                    Alignment.Center,
                ) { Icon(PRINT, colors.wheel, 60.dp, 1.6f) }
            }
            Title(if (finger) "Touch to see them" else "Is it you?", size = 24)
            Say(
                "What you hide is on no list and in no search. Vault does not even say how many there are.",
                color = colors.soft, align = TextAlign.Center,
            )
            Said(shown, align = TextAlign.Center)
            if (!finger) {
                val field = rememberText()
                val show = { keeper.ask("reveal", "secret" to field.text.toString(), slow = true) }
                Field("Passphrase", field, Typing.HIDDEN, onDone = show) { keeper.touch() }
                Press(if (keeper.busy) "Working" else "Show them", Modifier.fillMaxWidth(), onClick = show)
            }
        }
    }
}

// Searching.

@Composable
internal fun Search(keeper: Keeper, shown: Shown) = Column {
    val filters = keeper.filters
    Row(
        Modifier
            .fillMaxWidth()
            .background(NAVY)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top))
            .padding(start = 8.dp, end = 16.dp, top = 8.dp, bottom = 14.dp),
        Arrangement.spacedBy(6.dp),
        Alignment.CenterVertically,
    ) {
        Tool(LEFT, "Back", RING) { keeper.go(Spot.Dashboard) }
        val search = rememberText(keeper.query)
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) {
            if (keeper.eager) focus.requestFocus()
            keeper.eager = false
        }
        LaunchedEffect(search) { snapshotFlow { search.text.toString() }.drop(1).collect(keeper::search) }
        BasicTextField(
            search,
            Modifier.weight(1f).focusRequester(focus).semantics { contentDescription = "Search for" },
            textStyle = TextStyle(color = LIGHT.text, fontSize = 17.sp),
            lineLimits = TextFieldLineLimits.SingleLine,
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false),
            decorator = TextFieldDecorator { field ->
                Box(
                    Modifier.heightIn(min = 48.dp).background(RING, RoundedCornerShape(14.dp)).padding(14.dp, 10.dp),
                    Alignment.CenterStart,
                ) {
                    if (search.text.isEmpty()) Say("Search", Modifier.clearAndSetSemantics {}, 17, color = LIGHT.soft)
                    field()
                }
            },
        )
    }
    val now = System.currentTimeMillis() / 1_000
    val found = shown.rows.filter { filters.fits(it, now) }
    LazyColumn(Modifier.weight(1f), remember { keeper.list() }, PaddingValues(bottom = 32.dp)) {
        item {
            Column(Modifier.fillMaxWidth().background(LocalColors.current.canvas).padding(top = 8.dp, bottom = 14.dp), Arrangement.spacedBy(8.dp)) {
                // Searching for a kind changes which rows there are, so offer what is chosen too.
                val kinds = KINDS.filter { kind -> kind.word == filters.kind || shown.rows.any { it.kind == kind.word } }
                Chips("Type", kinds.map { it.word to it.many }, setOfNotNull(filters.kind)) {
                    keeper.filters = filters.copy(kind = it.takeIf { word -> word != filters.kind })
                }
                Chips("Folder", shown.folders.map { "${it.id}" to it.name }, setOfNotNull(filters.folder?.toString())) {
                    keeper.filters = filters.copy(folder = it.toInt().takeIf { id -> id != filters.folder })
                }
                val only = listOf("favorite" to "Favorites", "twice" to "Password used twice", "weak" to "Weak password", "soon" to "Runs out soon")
                Chips("Only", only, filters.only) {
                    keeper.filters = filters.copy(only = if (it in filters.only) filters.only - it else filters.only + it)
                }
                Chips("Changed", listOf("week" to "This week", "month" to "This month", "year" to "Over a year ago"), setOfNotNull(filters.since)) {
                    keeper.filters = filters.copy(since = it.takeIf { word -> word != filters.since })
                }
            }
        }
        item { Say(things(found.size), Modifier.fillMaxWidth().ruled().padding(start = SIDE, top = 14.dp, bottom = 8.dp), 15, 600, LocalColors.current.soft) }
        items(found, { it.id }) { Line(keeper, it) }
        item {
            Say(
                "You can type it too: kind:card, folder:home, is:weak or is:favorite. Secrets and hidden items are never searched.",
                Modifier.padding(SIDE, 16.dp), 15, color = LocalColors.current.soft,
            )
        }
    }
}

@Composable
private fun Chips(name: String, all: List<Pair<String, String>>, on: Set<String>, onPick: (String) -> Unit) {
    if (all.isEmpty()) return
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Say(name, Modifier.padding(horizontal = SIDE), 14, 600, LocalColors.current.soft)
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = SIDE), Arrangement.spacedBy(8.dp)) {
            for ((word, text) in all) Chip(text, word in on) { onPick(word) }
        }
    }
}

@Composable
internal fun Chip(name: String, on: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val colors = LocalColors.current
    val round = RoundedCornerShape(14.dp)
    Box(
        modifier
            .clip(round)
            .background(if (on) colors.brand else colors.surface)
            .border(1.5.dp, if (on) colors.brand else colors.edge, round)
            .toggleable(on, role = Role.Checkbox) { onClick() }
            .heightIn(min = 48.dp)
            .padding(horizontal = 15.dp),
        Alignment.Center,
    ) { Say(name, size = 16, weight = if (on) 700 else 500, color = if (on) colors.onBrand else colors.text, align = TextAlign.Center) }
}
