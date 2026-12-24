// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min

/** At least this many characters, as `core/chamber` asks for. It has the last word. */
private const val ENOUGH = 15

/** The approved icon as a door that is closed with three bolts. */
@Composable
internal fun Door(bolts: Int, turning: Boolean, height: Dp, modifier: Modifier = Modifier) {
    val turn by animateFloatAsState(if (turning) 90f else 0f, tween(420), label = "wheel")
    val slid = List(3) { bolt ->
        animateFloatAsState(if (bolts > bolt) 0f else -34f, tween(420), label = "bolt")
    }
    Canvas(modifier.fillMaxWidth().height(height).clearAndSetSemantics {}) {
        // Drawn 390 wide and 260 high, of which the last 28 are the bolts.
        val by = size.height / 260f
        translate((size.width - 390f * by) / 2) {
            scale(by, Offset.Zero) {
                slid.forEachIndexed { bolt, down ->
                    drawRoundRect(GOLD, Offset(75f + 92f * bolt, 196f + down.value), Size(56f, 64f), CornerRadius(14f))
                }
            }
        }
        drawRect(NAVY, size = Size(size.width, 232f * by))
        translate((size.width - 390f * by) / 2) {
            scale(by, Offset.Zero) {
                translate(66.3f, -11.4f) {
                    scale(0.66f, Offset.Zero) {
                        for (hinge in listOf(106f, 228f)) {
                            drawRoundRect(STEEL, Offset(hinge, -20f), Size(56f, 78f), CornerRadius(16f))
                        }
                        val middle = Offset(195f, 190f)
                        drawCircle(NAVY, 154f, middle)
                        drawCircle(RING, 141f, middle)
                        drawCircle(NIGHT, 111f, middle)
                        for (spoke in 0..2) {
                            rotate(turn + 60f * spoke, middle) {
                                drawLine(GOLD, Offset(195f, 120f), Offset(195f, 260f), 34f, StrokeCap.Round)
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The door with something to do under it. It makes room for the keyboard. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AtTheDoor(bolts: Int, turning: Boolean, content: @Composable ColumnScope.() -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize().background(LocalColors.current.surface).imePadding()) {
        val room = if (WindowInsets.isImeVisible) 130.dp else 260.dp
        val height by animateDpAsState(min(room, maxHeight * 0.36f), label = "door")
        Column(Modifier.verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
            Door(bolts, turning, height)
            Column(
                Modifier
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
                    .widthIn(max = 560.dp)
                    .padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                content = content,
            )
        }
    }
}

@Composable
internal fun ClosedDoor() = Box(Modifier.fillMaxSize().background(NAVY)) { Door(3, false, 260.dp) }

/** Three steps for a new vault, or for a new passphrase of an open one. */
@Composable
internal fun SettingUp(keeper: Keeper, shown: Shown, chooseBackup: () -> Unit) {
    val soft = LocalColors.current.soft
    AtTheDoor(shown.step - 1, false) {
        val what = if (shown.replacing) "A new passphrase" else "Setting up"
        Say("$what, bolt ${shown.step} of 3", size = 15, weight = 600, color = soft)
        when (shown.step) {
            1 -> ChoosePassphrase(keeper, shown, chooseBackup)
            2 -> WriteDown(keeper, shown)
            else -> CheckPaper(keeper, shown)
        }
    }
}

@Composable
private fun ChoosePassphrase(keeper: Keeper, shown: Shown, chooseBackup: () -> Unit) {
    val colors = LocalColors.current
    val field = rememberText()
    val phrase = field.text.toString()
    val length = phrase.codePointCount(0, phrase.length)
    val next = { keeper.ask("choose", "secret" to phrase, slow = true) }
    Title(if (shown.replacing) "Choose a new passphrase" else "Choose your passphrase")
    Say("Write a sentence that only you would write. Nobody can reset it for you.", color = colors.soft)
    Field("Passphrase", field, Typing.SECRET, onDone = next) { keeper.touch() }
    if (shown.note.isNotEmpty()) {
        Said(shown)
    } else {
        val text = when {
            length >= ENOUGH -> "$length characters. Long enough."
            length > 0 -> "$length of at least $ENOUGH characters."
            else -> "At least $ENOUGH characters. Spaces count."
        }
        Say(text, size = 15, weight = 600, color = if (length >= ENOUGH) colors.good else colors.soft)
    }
    Press(if (keeper.busy) "Working" else "Slide the first bolt", Modifier.fillMaxWidth(), onClick = next)
    Say(
        "This is a preview. Use a made-up passphrase that you use nowhere else.",
        size = 15, weight = 600, color = colors.warning,
    )
    if (shown.replacing) {
        Link("Keep the old one", Modifier.fillMaxWidth()) { keeper.ask("back-a-step") }
    } else {
        Link("Bring back a backup instead", Modifier.fillMaxWidth(), onClick = chooseBackup)
    }
}

@Composable
private fun WriteDown(keeper: Keeper, shown: Shown) {
    val colors = LocalColors.current
    Title("Write this on paper")
    Say(
        "This recovery key opens your vault if you forget your passphrase. " +
            "Do not take a photo of it: photos are often copied to other places.",
        color = colors.soft,
    )
    Column(Modifier.ruled(top = true).padding(vertical = 6.dp)) {
        shown.groups.withIndex().chunked(2).forEach { pair ->
            Row {
                for ((at, group) in pair) {
                    Row(
                        Modifier.weight(1f).heightIn(min = 48.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Say("${at + 1}", size = 14, color = colors.soft)
                        Say(group, size = 27, weight = 600, mono = true)
                    }
                }
            }
        }
    }
    Press("I wrote it down", Modifier.fillMaxWidth()) { keeper.ask("wrote-it-down") }
    Link("Back", Modifier.fillMaxWidth()) { keeper.ask("back-a-step") }
}

@Composable
private fun CheckPaper(keeper: Keeper, shown: Shown) {
    val colors = LocalColors.current
    val field = rememberText()
    val done = { keeper.ask("confirm", "secret" to field.text.toString(), slow = true) }
    Title("Check your paper")
    Say("Type the recovery key from the paper.", color = colors.soft)
    Field("Recovery key", field, Typing.SECRET, mono = true, onDone = done) { keeper.ask("typed", "secret" to it) }
    Said(shown)
    Press(if (keeper.busy) "Working" else "Finish and lock", Modifier.fillMaxWidth(), onClick = done)
    Link("Start again with another key", Modifier.fillMaxWidth()) { keeper.ask("back-a-step") }
}

@Composable
internal fun Locked(keeper: Keeper, shown: Shown) {
    val field = rememberText()
    var paper by remember { mutableStateOf(false) }
    val open = { keeper.ask("unlock", "secret" to field.text.toString(), "recovery" to paper, slow = true) }
    AtTheDoor(3, keeper.busy) {
        Title(if (shown.brought) "Open your backup" else "Your vault is locked")
        if (shown.brought) {
            Say("Use the passphrase that you had when you made it.", color = LocalColors.current.soft)
        }
        // A key from paper is easier to type if it can be seen.
        Field(
            if (paper) "Recovery key" else "Passphrase", field,
            if (paper) Typing.SECRET else Typing.HIDDEN, mono = paper, onDone = open,
        ) {}
        Press(if (keeper.busy) "Opening" else "Open", Modifier.fillMaxWidth(), onClick = open)
        Said(shown, Modifier.fillMaxWidth(), TextAlign.Center)
        Link(if (paper) "Use the passphrase" else "Use the recovery key", Modifier.fillMaxWidth()) {
            paper = !paper
            field.clearText()
        }
        if (shown.brought) Link("Do not use this file", Modifier.fillMaxWidth()) { keeper.ask("back-a-step") }
    }
}

@Composable
internal fun OldFile(keeper: Keeper, shown: Shown) {
    AtTheDoor(3, keeper.busy) {
        Title("This is not your latest save", size = 28)
        Say(
            "An old file may have been put back. Vault stopped, so nothing was overwritten. " +
                "Choose the copy to go on with.",
            color = LocalColors.current.soft,
        )
        Column(Modifier.selectableGroup()) {
            shown.copies.forEachIndexed { at, copy ->
                Choice(copy.title, copy.text, at == shown.pickedCopy, at == 0) { keeper.ask("pick-copy", "index" to at) }
            }
        }
        Said(shown)
        Press(if (keeper.busy) "Working" else "Restore this copy", Modifier.fillMaxWidth()) { keeper.ask("restore", slow = true) }
        Link("Leave it closed", Modifier.fillMaxWidth()) { keeper.ask("leave-closed") }
    }
}
