// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.content.Intent
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.provider.Settings
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min

/**
 * The part of setting up that comes after the three bolts. Vault itself knows nothing
 * of it. Where somebody is, is kept, so that it goes on there after an interruption.
 */
internal enum class Step { HELLO, FINGER, WEBSITES, FIRST, DONE }

private const val PEN = "M4 20L5.2 15.4L16 4.6A2.2 2.2 0 0 1 19.4 8L8.6 18.8ZM14 6.6L17.4 10"
private const val BOLTS = "M6 4H8V11H6ZM11 4H13V11H11ZM16 4H18V11H16ZM4 15H20M4 19H14"
internal const val PHONE = "M8 3H16A1.6 1.6 0 0 1 17.6 4.6V19.4A1.6 1.6 0 0 1 16 21H8A1.6 1.6 0 0 1 6.4 19.4V4.6A1.6 1.6 0 0 1 8 3ZM11 18H13"
private const val TURN = "M19.5 12A7.5 7.5 0 1 1 17 6.4M17.5 3V7H13.5"
private const val DAYS = "M4.5 6H19.5V20H4.5ZM4.5 10.5H19.5M8.5 3.5V7.5M15.5 3.5V7.5M8.5 14.5H8.6M12 14.5H12.1M15.5 14.5H15.6"
private const val BRING = "M4 5V19H12M12 12H21M17.5 8.5L21 12L17.5 15.5M4 5H12"
private val SHELF = Color(0xFF5A70AC)
private val FINE = Color(0xFF95E0BB)
private val THIN = Color(0xFF3A4C80)

/** The first thing that anybody sees of Vault, and once more when somebody asks for it. */
@Composable
internal fun Welcome(again: Boolean, choices: Int, begin: () -> Unit, other: () -> Unit) = Box(Modifier.fillMaxSize().background(NAVY), Alignment.TopCenter) {
    BoxWithConstraints(Modifier.widthIn(max = 560.dp).semantics { paneTitle = "Welcome" }) {
        val high = min(352.dp, maxHeight * (0.42f / LocalDensity.current.fontScale.coerceAtLeast(1f)))
        Column {
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                WholeDoor(high)
                Column(
                    Modifier
                        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
                        .padding(start = 24.dp, end = 24.dp, top = 22.dp, bottom = 16.dp),
                ) {
                    Title("A vault of your own", size = 38, color = RING)
                    Say("For passwords, passkeys, cards and notes. Only you can open it.", Modifier.padding(top = 10.dp, bottom = 16.dp), 17, color = PALE)
                    val facts = if (again) {
                        listOf(
                            BOLTS to "Your vault and your passphrase stay as they are",
                            TURN to "You can skip everything that comes now",
                        )
                    } else {
                        listOf(
                            PEN to "Have a pen and a sheet of paper ready",
                            BOLTS to "Three bolts lock it. Then ${if (choices == 1) "comes one choice" else "come ${if (choices == 2) "two" else "three"} choices"} that you can skip",
                            PHONE to "Vault cannot use the network. Everything stays here",
                        )
                    }
                    facts.forEachIndexed { at, (icon, says) -> Fact(icon, says, GOLD, RING, THIN, at == 0) }
                }
            }
            Column(
                Modifier
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
                    .padding(start = 24.dp, end = 24.dp, bottom = 12.dp),
                Arrangement.spacedBy(4.dp),
            ) {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp)
                        .clip(RoundedCornerShape(18.dp))
                        .background(GOLD)
                        .clickable(role = Role.Button, onClick = begin)
                        .padding(16.dp, 8.dp),
                    Alignment.Center,
                ) { Say("Begin", size = 18, weight = 700, color = NIGHT) }
                Link(if (again) "Not now" else "Bring back a backup instead", Modifier.fillMaxWidth(), Color(0xFFC9D6FF), onClick = other)
            }
        }
    }
}

/** One sentence with its drawing, between two lines. */
@Composable
private fun Fact(icon: String, says: String, drawn: Color, text: Color, line: Color, first: Boolean) = Row(
    Modifier
        .fillMaxWidth()
        .ruled(top = first, color = line)
        .heightIn(min = 52.dp)
        .padding(vertical = 8.dp),
    Arrangement.spacedBy(16.dp),
    Alignment.CenterVertically,
) {
    Icon(icon, drawn, 24.dp, 1.9f)
    Say(says, Modifier.weight(1f), 17, color = text)
}

/** What is open now, and what a person does with it first. */
@Composable
internal fun Guided(keeper: Keeper, shown: Shown, step: Step, window: MainActivity) {
    val on = { keeper.nextStep(step) }
    // Something may have changed since: the vault is not empty any more, for example.
    if (step != Step.HELLO && step != Step.DONE && step !in keeper.steps()) {
        LaunchedEffect(step) { on() }
        return
    }
    when (step) {
        Step.HELLO -> Welcome(true, 0, on) { keeper.guideTo(null) }
        Step.FINGER -> ForTheFinger(keeper, shown, window, on)
        Step.WEBSITES -> ForWebsites(keeper, window, on)
        Step.FIRST -> Inside(keeper, step, "What goes in first?", "You can do the others at any time.", null) {
            Way(BRING, "Move in from another app", "1Password, Bitwarden, Proton Pass and more", true) {
                on()
                keeper.go(Spot.MoveIn)
            }
            Way(PLUS, "Add one login", "A name, a user name and a password") {
                keeper.add("password", on)
            }
            Way(Spot.Dashboard.icon, "Start with an empty vault", "Look around first", onClick = on)
            Beware("Put in made-up things only. This is a preview.")
        }
        Step.DONE -> Inside(
            keeper, step, "It is yours now", "All of this can be changed in the settings.", "Go to my vault",
            { keeper.guideTo(null) }, "Look at the setup again", { keeper.guideTo(Step.HELLO) },
        ) {
            val (yes, later) = LocalColors.current.good to LocalColors.current.soft
            State("Passphrase and paper key", "Checked", yes, true)
            if (keeper.finger.possible) shown.finger.let { State("Fingerprint", if (it == "off") "Later" else "On", if (it == "off") later else yes) }
            if (keeper.websites != null) State("Passkeys for websites", if (keeper.websites == true) "On" else "Later", if (keeper.websites == true) yes else later)
            State("Locks by itself", if (shown.lockAfter == 1) "After 1 minute" else "After ${shown.lockAfter} minutes", later)
        }
    }
}

@Composable
private fun ForTheFinger(keeper: Keeper, shown: Shown, window: MainActivity, on: () -> Unit) {
    val field = rememberText()
    val (already, ready) = (shown.finger != "off") to keeper.finger.ready
    val asks = ready && !already && !shown.justMade
    val turnOn = { keeper.turnFingerOn(field.text.toString().takeIf { asks }, on) }
    val button = when {
        already -> "Go on"
        !ready -> "Open Android's settings"
        keeper.busy -> "Working"
        else -> "Use my fingerprint"
    }
    val act = {
        when {
            already -> on()
            ready -> turnOn()
            else -> window.leaveTo(Intent(Settings.ACTION_BIOMETRIC_ENROLL).putExtra(Settings.EXTRA_BIOMETRIC_AUTHENTICATORS_ALLOWED, BIOMETRIC_STRONG))
        }
    }
    Inside(
        keeper, Step.FINGER, "Open it with your finger", if (already) "It is on." else "It is quicker, and nobody sees what you type.",
        button, act, if (already) null else "Not now", on,
    ) {
        val colors = LocalColors.current
        Column(Modifier.padding(horizontal = 24.dp)) {
            Fact(PRINT, "Every fingerprint on this phone will open your vault", colors.wheel, colors.text, colors.line, true)
            Fact(TURN, "After a restart Vault asks for the passphrase", colors.wheel, colors.text, colors.line, false)
            Fact(DAYS, "At least every three days too, so that you do not forget it", colors.wheel, colors.text, colors.line, false)
            // Only the first minutes of a new vault do without this.
            if (asks) Field("Passphrase", field, Typing.HIDDEN, onDone = turnOn) { keeper.touch() }
        }
        if (!ready && !already) Beware("This phone knows no fingerprint yet. Add one in Android's settings first.")
        if (shown.tone == "bad") Said(shown, Modifier.padding(24.dp, 14.dp))
    }
}

@Composable
private fun ForWebsites(keeper: Keeper, window: MainActivity, on: () -> Unit) {
    val already = keeper.websites == true
    Inside(
        keeper, Step.WEBSITES, "Sign in without a password",
        if (already) "It is on. Android asks Vault when a website wants a passkey." else "Websites can ask Vault for a passkey. Android has to know that you want this.",
        if (already) "Go on" else "Open Android's page", { if (already) on() else window.openPasskeySettings() }, if (already) null else "Not now", on,
    ) {
        if (!already) Numbered(listOf("Open Android's page for passkeys", "Choose Vault in the list", "Come back, and go on here"), 24.dp)
        Beware("This preview answers only made-up websites.")
    }
}

/** Behind the open door: what it is about, and one or two buttons that stay in reach. */
@Composable
private fun Inside(
    keeper: Keeper, step: Step, title: String, says: String, yes: String?,
    act: () -> Unit = {}, no: String? = null, skip: () -> Unit = {}, content: @Composable ColumnScope.() -> Unit,
) = Box(Modifier.fillMaxSize().background(LocalColors.current.surface).imePadding(), Alignment.TopCenter) {
    val colors = LocalColors.current
    BoxWithConstraints(Modifier.semantics { paneTitle = title }) {
        // Large words need the room more than the drawing.
        val high = min(244.dp, maxHeight * (0.32f / LocalDensity.current.fontScale.coerceAtLeast(1f)))
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.weight(1f).verticalScroll(remember(step) { ScrollState(0) }), horizontalAlignment = Alignment.CenterHorizontally) {
                // A little lower, so that the clock of the phone is not on the door.
                Box(Modifier.fillMaxWidth().height(12.dp).background(NAVY))
                OpenDoor(step, high)
                Column(
                    Modifier
                        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
                        .widthIn(max = 560.dp)
                        .fillMaxWidth()
                        .padding(top = 22.dp, bottom = 14.dp),
                ) {
                    val steps = keeper.steps()
                    val at = steps.indexOf(step) + 1
                    if (at > 0) {
                        Row(Modifier.padding(start = 24.dp, end = 24.dp, bottom = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                            Say("Make it yours, $at of ${steps.size}", size = 15, weight = 600, color = colors.soft)
                            Row(Modifier.clearAndSetSemantics {}, Arrangement.spacedBy(6.dp)) {
                                for (peg in 1..steps.size) Box(Modifier.size(26.dp, 7.dp).background(if (peg <= at) GOLD else colors.line, RoundedCornerShape(4.dp)))
                            }
                        }
                    }
                    Title(title, Modifier.padding(horizontal = 24.dp))
                    Say(says, Modifier.padding(start = 24.dp, end = 24.dp, top = 10.dp, bottom = 18.dp), 17, color = colors.soft)
                    content()
                }
            }
            if (yes == null) return@Column
            Column(
                Modifier
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
                    .widthIn(max = 560.dp)
                    .padding(start = 24.dp, end = 24.dp, top = 6.dp, bottom = 12.dp),
                Arrangement.spacedBy(4.dp),
            ) {
                Press(yes, Modifier.fillMaxWidth(), onClick = act)
                if (no != null) Link(no, Modifier.fillMaxWidth(), onClick = skip)
            }
        }
    }
}

/** One of several ways to go on. */
@Composable
private fun Way(icon: String, name: String, says: String, first: Boolean = false, onClick: () -> Unit) {
    val colors = LocalColors.current
    Row(
        Modifier
            .fillMaxWidth()
            .ruled(top = first)
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 76.dp)
            .padding(24.dp, 10.dp),
        Arrangement.spacedBy(14.dp),
        Alignment.CenterVertically,
    ) {
        Box(Modifier.size(40.dp).background(colors.tonal, ROUND), Alignment.Center) { Icon(icon, colors.wheel, 22.dp, 1.9f) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Say(name, size = 17, weight = 650)
            Say(says, size = 15, color = colors.soft)
        }
        Icon(RIGHT, colors.edge, 20.dp)
    }
}

@Composable
private fun State(name: String, now: String, color: Color, first: Boolean = false) = Row(
    Modifier
        .fillMaxWidth()
        .ruled(top = first)
        .heightIn(min = 60.dp)
        .padding(24.dp, 8.dp)
        .semantics(mergeDescendants = true) {},
    Arrangement.spacedBy(12.dp),
    Alignment.CenterVertically,
) {
    Say(name, Modifier.weight(1f), 17, 650)
    Say(now, size = 16, weight = 600, color = color, align = TextAlign.End)
}

@Composable
private fun Beware(says: String) = Say(says, Modifier.padding(24.dp, 14.dp), 15, 600, LocalColors.current.warning)

/** Steps in another app, with their numbers. */
@Composable
internal fun Numbered(steps: List<String>, side: Dp) = Column {
    steps.forEachIndexed { at, step ->
        Row(
            Modifier.fillMaxWidth().ruled(top = at == 0).heightIn(min = 56.dp).padding(side, 8.dp),
            Arrangement.spacedBy(16.dp),
            Alignment.CenterVertically,
        ) {
            Say("${at + 1}", Modifier.widthIn(min = 18.dp), 20, 700, LocalColors.current.wheel)
            Say(step, Modifier.weight(1f), 17)
        }
    }
}

// The door of the approved icon, as it is and wide open.

private fun DrawScope.spokes(middle: Offset, long: Float, wide: Float) {
    for (spoke in 0..2) rotate(60f * spoke, middle) {
        drawLine(GOLD, middle - Offset(0f, long), middle + Offset(0f, long), wide, StrokeCap.Round)
    }
}

/** Something that was drawn 390 wide and this high. More room only shows more of the wall. */
@Composable
private fun Drawing(high: Float, height: Dp, draw: DrawScope.() -> Unit) =
    Canvas(Modifier.fillMaxWidth().height(height).background(NAVY).clearAndSetSemantics {}) {
        val by = size.height / high
        translate((size.width - 390f * by) / 2) { scale(by, Offset.Zero) { draw() } }
    }

@Composable
private fun WholeDoor(height: Dp) = Drawing(352f, height) {
    for ((x, y) in listOf(280f to 100f, 290f to 173f, 280f to 246f)) drawRoundRect(GOLD, Offset(x, y), Size(92f, 42f), CornerRadius(21f))
    for (y in listOf(98f, 232f)) drawRoundRect(STEEL, Offset(-14f, y), Size(82f, 58f), CornerRadius(17f))
    val middle = Offset(184f, 194f)
    drawCircle(NAVY, 158f, middle)
    drawCircle(RING, 145f, middle)
    drawCircle(NIGHT, 114f, middle)
    spokes(middle, 72f, 35f)
}

@Composable
private fun OpenDoor(step: Step, height: Dp) {
    val print = remember { PathParser().parsePathString(PRINT).toPath() }
    Drawing(244f, height) {
        for (y in listOf(66f, 158f)) drawRoundRect(STEEL, Offset(98f, y), Size(60f, 32f), CornerRadius(9f))
        val hole = Offset(226f, 128f)
        drawCircle(NAVY, 101f, hole)
        drawCircle(RING, 93f, hole)
        drawCircle(NIGHT, 76f, hole)
        fun leaf(color: Color, x: Float, wide: Float, high: Float) = drawOval(color, Offset(x - wide, 128f - high), Size(2 * wide, 2 * high))
        leaf(NAVY, 78f, 35f, 98f)
        leaf(STEEL, 85f, 31f, 93f)
        leaf(RING, 78f, 31f, 93f)
        leaf(NIGHT, 76f, 23f, 73f)
        for ((from, to) in listOf(Offset(76f, 84f) to Offset(76f, 172f), Offset(63f, 106f) to Offset(89f, 150f), Offset(89f, 106f) to Offset(63f, 150f))) {
            drawLine(GOLD, from, to, 10f, StrokeCap.Round)
        }
        when (step) {
            Step.FINGER -> translate(172f, 74f) { scale(4.5f, Offset.Zero) { drawPath(print, GOLD, style = Stroke(1.35f, cap = StrokeCap.Round)) } }
            Step.WEBSITES -> aWebsite()
            else -> shelves(full = step == Step.DONE)
        }
    }
}

private fun DrawScope.aWebsite() {
    drawRoundRect(STEEL, Offset(176f, 92f), Size(100f, 70f), CornerRadius(8f), Stroke(5f))
    drawLine(STEEL, Offset(176f, 110f), Offset(276f, 110f), 5f)
    for (x in listOf(187f, 195f)) drawCircle(STEEL, 2.2f, Offset(x, 101.3f))
    val (bow, shaft, bit) = Triple(Offset(216f, 130f), Offset(228f, 142f) to Offset(262f, 176f), Offset(248f, 162f) to Offset(257f, 153f))
    drawCircle(NIGHT, 25f, bow)
    for ((from, to) in listOf(shaft, bit)) drawLine(NIGHT, from, to, 17f, StrokeCap.Butt)
    drawCircle(GOLD, 16f, bow, style = Stroke(7f))
    for ((from, to) in listOf(shaft, bit)) drawLine(GOLD, from, to, 7f, StrokeCap.Round)
}

private fun DrawScope.shelves(full: Boolean) {
    fun thing(color: Color, x: Float, y: Float, wide: Float, high: Float, style: Stroke? = null) =
        if (style == null) drawRoundRect(color, Offset(x, y), Size(wide, high), CornerRadius(5f))
        else drawRoundRect(color, Offset(x, y), Size(wide, high), CornerRadius(6f), style)
    drawLine(STEEL, Offset(166f, 112f), Offset(286f, 112f), 5f, StrokeCap.Round)
    drawLine(STEEL, Offset(156f, 152f), Offset(296f, 152f), 5f, StrokeCap.Round)
    thing(GOLD, 182f, 85f, 24f, 24f)
    if (!full) {
        val dashed = Stroke(2.5f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f, 5f)))
        for (x in listOf(214f, 246f)) thing(SHELF, x, 85f, 24f, 24f, dashed)
        for (x in listOf(176f, 208f, 240f)) thing(SHELF, x, 125f, 24f, 24f, dashed)
        return
    }
    thing(STEEL, 214f, 91f, 34f, 18f)
    thing(RING, 256f, 81f, 17f, 28f)
    thing(RING, 174f, 121f, 19f, 28f)
    thing(STEEL, 201f, 125f, 24f, 24f)
    thing(GOLD, 233f, 131f, 34f, 18f)
    val tick = PathParser().parsePathString("M206 176L220 189L248 163").toPath()
    drawPath(tick, FINE, style = Stroke(9f, cap = StrokeCap.Round, join = StrokeJoin.Round))
}
