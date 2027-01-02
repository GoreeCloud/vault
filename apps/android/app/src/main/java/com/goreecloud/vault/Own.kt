// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

private const val DOTS = "M5 12H5.1M12 12H12.1M19 12H19.1"
private const val UP = "M6 14L12 8L18 14"
private const val DOWN = "M6 10L12 16L18 10"
private const val BIN = "M5 7H19M9.5 7V4.5H14.5V7M7 7L8 20H16L17 7M10.5 11V16M13.5 11V16"

/** Vault itself has the last word about this, when a login is saved. */
private const val MOST = 30

/** Names that many people need, and whether such a field is usually a secret. */
private val IDEAS = listOf(
    "Customer number" to false, "PIN" to true, "Security question" to true, "Account number" to false, "Phone number" to false,
)

/** A field that a person added to a login, while its form is open. Nothing of it is stored before "Save". */
internal class Draft(own: Own) {
    var name by mutableStateOf(own.name)
    var covered by mutableStateOf(own.covered)
    val text = TextFieldState(own.text)

    /** A field for dots has one line only. */
    val lines = '\n' in own.text
    val now get() = Own(name, text.text.toString(), covered)
}

/** The fields in the form of a login, and the way to one more. */
@Composable
internal fun OwnFields(keeper: Keeper, own: List<Draft>, onOpen: (Int) -> Unit) {
    val colors = LocalColors.current
    own.forEachIndexed { at, field ->
        key(field) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.Bottom) {
                Box(Modifier.weight(1f)) {
                    val typing = if (!field.covered) Typing.WORDS else if (field.lines) Typing.SECRET else Typing.HIDDEN
                    Field(field.name, field.text, typing, lines = field.lines) { keeper.touch() }
                }
                Box(Modifier.padding(bottom = 2.dp)) { Tool(DOTS, "More about: ${field.name}", colors.link) { onOpen(at) } }
            }
        }
    }
    if (own.size < MOST) {
        Press("Add a field", Modifier.fillMaxWidth(), loud = false, icon = PLUS) { onOpen(own.size) }
    } else {
        Say("A login holds $MOST fields of your own.", size = 15, color = colors.soft)
    }
}

/** One field: a new one if it is not among them yet. */
@Composable
internal fun OwnField(keeper: Keeper, shown: Shown, own: SnapshotStateList<Draft>, at: Int, onDone: (Int?) -> Unit) {
    val colors = LocalColors.current
    val field = own.getOrNull(at)
    val name = rememberText(field?.name.orEmpty())
    val text = rememberText()
    var covered by remember { mutableStateOf(field?.covered == true) }
    var wrong by remember { mutableStateOf<String?>(null) }
    fun keep() {
        val called = name.text.trim().toString()
        val same = own.any { it !== field && it.name.trim().lowercase() == called.lowercase() }
        when {
            called.isEmpty() -> wrong = "Give the field a name first."
            same -> wrong = "This login has a field with this name already. Choose another one."
            else -> {
                if (field == null) own.add(Draft(Own(called, text.text.toString(), covered)))
                field?.name = called
                field?.covered = covered
                onDone(null)
            }
        }
    }
    fun move(by: Int) {
        val to = at + by
        if (to !in own.indices) return keeper.say("plain", if (by < 0) "It is the first one." else "It is the last one.")
        own.add(to, own.removeAt(at))
        keeper.say("plain", if (by < 0) "Moved up." else "Moved down.")
        onDone(to)
    }
    OnePage(if (field == null) "Add a field" else "This field", if (shown.editing) "Change" else "New login", { onDone(null) }, shown, {
        Press("Cancel", Modifier.weight(1f), loud = false) { onDone(null) }
        Press(if (field == null) "Add it" else "Done", Modifier.weight(2f), onClick = ::keep)
    }) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Field("What is it called?", name, bad = wrong != null) { wrong = null; keeper.touch() }
            wrong?.let { Say(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, 15, 600, colors.bad) }
        }
        if (field == null) {
            FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
                for ((idea, secret) in IDEAS) Idea(idea) {
                    name.edit { replace(0, length, idea) }
                    covered = secret
                    keeper.touch()
                }
            }
            Field("What is in it?", text, if (covered) Typing.SECRET else Typing.WORDS) { keeper.touch() }
        }
        Column(Modifier.ruled(top = true, bottom = false)) {
            Switch("Cover it", covered, "Like a password. Vault shows it only when you tap Show.") { covered = !covered }
        }
        if (field != null) {
            Column {
                Does(UP, "Move up") { move(-1) }
                Does(DOWN, "Move down") { move(1) }
                Does(BIN, "Remove this field", colors.bad) { own.remove(field); onDone(null) }
            }
            Say("Nothing changes in your vault before you tap Save on the page of the login.", size = 15, color = colors.soft)
        }
    }
}

@Composable
private fun Idea(name: String, onClick: () -> Unit) = Box(
    Modifier
        .clip(RoundedCornerShape(14.dp))
        .background(LocalColors.current.tonal)
        .clickable(role = Role.Button, onClick = onClick)
        .heightIn(min = 48.dp)
        .padding(horizontal = 15.dp),
    Alignment.Center,
) { Say(name, size = 15, weight = 600) }

@Composable
private fun Does(icon: String, name: String, color: Color = LocalColors.current.text, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().ruled().clickable(role = Role.Button, onClick = onClick).heightIn(min = 64.dp).padding(vertical = 8.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    Box(Modifier.size(40.dp), Alignment.Center) { Icon(icon, color, 24.dp, 2f) }
    Say(name, size = 17, weight = 650, color = color)
}

/** A page over a form, with its buttons in reach. */
@Composable
private fun OnePage(
    title: String,
    from: String,
    back: () -> Unit,
    shown: Shown,
    foot: @Composable RowScope.() -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) = Column(Modifier.fillMaxSize().background(LocalColors.current.surface), horizontalAlignment = Alignment.CenterHorizontally) {
    Column(
        Modifier
            .weight(1f)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top))
            .verticalScroll(rememberScrollState())
            .widthIn(max = 640.dp)
            .fillMaxWidth()
            .padding(SIDE, 12.dp),
        Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.fillMaxWidth(), Alignment.CenterStart) {
            Title(title, Modifier.align(Alignment.Center), 19)
            Back(from, back)
        }
        content()
    }
    Below(shown, foot)
}
