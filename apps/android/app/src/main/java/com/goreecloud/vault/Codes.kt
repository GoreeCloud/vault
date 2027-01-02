// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.content.pm.PackageManager.FEATURE_CAMERA_ANY
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.json.JSONObject

/** On the way to a new code, until Vault says what it found. */
internal enum class Coding { ADD, SCAN, TYPE, NO_CAMERA }

private const val CAMERA = "M4 7.5H7.5L9.3 5H14.7L16.5 7.5H20V19H4ZM12 16A3.2 3.2 0 1 0 12 9.6A3.2 3.2 0 0 0 12 16Z"
private const val PICTURE = "M4 5H20V19H4ZM4 15.5L9 11L13 15L15.5 12.8L20 16.5M15.5 9.2V9.3"
private const val KEYS = "M3.5 6.5H20.5V17.5H3.5ZM7 10H7.1M10.3 10H10.4M13.6 10H13.7M17 10H17.1M8 14H16"
private const val PAPER = "M6 3.5H18V20.5H6ZM9 8H15M9 12H15M9 16H12.5"
private const val SQUARE = "M4 4H10V10H4ZM14 4H20V10H14ZM4 14H10V20H4ZM14 14H17V17H14ZM20 14V14.1M20 20V17.5M14 20V20.1M17 20V20.1"

/** From here on the next code is shown too, because this one hardly lasts long enough to type it. */
private const val HURRY = 5

/** So many logins are offered at once. The others come when somebody asks for them. */
private const val OFFERED = 4

// The time.

/** Seconds since 1970, and Vault is asked once a code has run out. */
@Composable
private fun rememberTime(codes: List<OneTime>): Long {
    val keeper = LocalKeeper.current
    var now by remember { mutableLongStateOf(System.currentTimeMillis() / 1_000) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(1_000 - System.currentTimeMillis() % 1_000)
            now = System.currentTimeMillis() / 1_000
        }
    }
    val over = codes.any { it.until <= now }
    // Once a second is enough, should the answer not come.
    LaunchedEffect(over, if (over) now else 0) { if (over) keeper.ask("tick", quiet = true) }
    return now
}

/** The code of this second, even before Vault said it. */
private fun OneTime.at(time: Long) = if (time < until) now else next

private fun OneTime.left(time: Long) = ((until - time).mod(seconds.toLong())).toInt().let { if (it == 0) seconds else it }

/** `482 913`, and `2058 8314`. */
private fun apart(code: String) = code.chunked(if (code.length == 8) 4 else 3).let {
    // Seven digits are three and four, not three and three and one.
    if (code.length == 7) "${code.take(3)} ${code.drop(3)}" else it.joinToString(" ")
}

/** One digit after the other. How long it lasts is said once, and roughly: nobody wants to hear it count. */
private fun OneTime.spoken(time: Long) =
    "Code of $service: ${at(time).toList().joinToString(" ")}. About ${(left(time) + 9) / 10 * 10} seconds left."

@Composable
private fun Ring(code: OneTime, time: Long, size: Dp = 34.dp) {
    val colors = LocalColors.current
    val left = code.left(time)
    val tone = if (left <= HURRY) colors.warning else colors.wheel
    Canvas(Modifier.size(size)) {
        val wide = this.size.width / 34f * 4f
        val (from, all) = Offset(wide, wide) * 0.75f to Size(this.size.width - 1.5f * wide, this.size.height - 1.5f * wide)
        drawArc(colors.line, 0f, 360f, false, from, all, style = Stroke(wide))
        drawArc(tone, -90f, 360f * left / code.seconds, false, from, all, style = Stroke(wide, cap = StrokeCap.Round))
    }
}

/** The code, and the next one if this one is almost over. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Digits(code: OneTime, time: Long, size: Int = 27) = FlowRow(
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    verticalArrangement = Arrangement.Center,
    itemVerticalAlignment = Alignment.CenterVertically,
) {
    Say(apart(code.at(time)), size = size, weight = 600, mono = true)
    if (code.left(time) <= HURRY && time < code.until) {
        Say("then ${apart(code.next)}", size = 15, weight = 600, color = LocalColors.current.soft)
    }
}

// Seeing them.

@Composable
private fun Disc(icon: String, modifier: Modifier = Modifier, color: Color = LocalColors.current.wheel, size: Dp = 116.dp) = Box(
    modifier.size(size).clip(CircleShape).background(LocalColors.current.tonal), Alignment.Center,
) { Icon(icon, color, size * 0.52f, 1.6f) }

@Composable
internal fun OneTimeCodes(keeper: Keeper, shown: Shown) {
    val codes = shown.codes
    when {
        codes.lock == "shut" -> Inner(over = 0.dp) { ClosedCodes(keeper, shown) }
        codes.lock == "missing" || codes.rows.isEmpty() && codes.unreadable == 0 -> Inner {
            Column(Modifier.fillMaxWidth().padding(top = 34.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
                Disc(Spot.Totp.icon)
                Title("There are no codes yet", size = 24)
                Say(
                    "Many websites ask for a code after the password. Vault makes these codes, without the internet.",
                    color = LocalColors.current.soft, align = TextAlign.Center,
                )
                Press("Add a code", Modifier.fillMaxWidth()) { keeper.code(Coding.ADD) }
            }
        }
        else -> Inner(sides = false, over = 0.dp) { Open(keeper, codes) }
    }
}

@Composable
private fun Open(keeper: Keeper, codes: Codes) {
    val colors = LocalColors.current
    val time = rememberTime(codes.rows)
    for (code in codes.rows) {
        Row(
            Modifier.fillMaxWidth().ruled().padding(horizontal = SIDE),
            Arrangement.spacedBy(6.dp),
            Alignment.CenterVertically,
        ) {
            Row(
                Modifier.weight(1f)
                    .clickable(role = Role.Button, onClickLabel = "Copy the code") { keeper.ask("code-copy", "id" to code.id) }
                    .heightIn(min = 80.dp).padding(vertical = 9.dp)
                    .semantics(mergeDescendants = true) { contentDescription = "${named(code)}. ${code.spoken(time)}" },
                Arrangement.spacedBy(14.dp),
                Alignment.CenterVertically,
            ) {
                Box(Modifier.size(40.dp).background(colors.tonal, ROUND).clearAndSetSemantics {}, Alignment.Center) {
                    Say(code.service.trim().take(1).uppercase(), size = 18, weight = 700, color = colors.wheel)
                }
                Column(Modifier.weight(1f).clearAndSetSemantics {}, Arrangement.spacedBy(2.dp)) {
                    Say(named(code), size = 15, color = colors.soft)
                    Digits(code, time)
                }
                Ring(code, time)
            }
            ManageButton(keeper, code)
        }
    }
    val more = when (codes.unreadable) {
        0 -> ""
        1 -> " One more is there, which this version of Vault cannot read."
        else -> " ${codes.unreadable} more are there, which this version of Vault cannot read."
    }
    Say("Tap a code to copy it. A new one comes when the ring is empty.$more", Modifier.padding(SIDE, 14.dp), 15, color = colors.soft)
}

private fun named(code: OneTime) = if (code.account.isEmpty()) code.service else "${code.service}, ${code.account}"

/** The lock of the codes, in its place or on a page of its own. */
@Composable
internal fun ClosedCodes(keeper: Keeper, shown: Shown, modifier: Modifier = Modifier, waiting: Waiting? = null) {
    val colors = LocalColors.current
    val codes = shown.codes
    if (codes.copies.isNotEmpty()) {
        OldCodes(keeper, shown, modifier)
        return
    }
    var typing by remember { mutableStateOf(false) }
    val finger = codes.finger == "ready" && !typing
    val changing = keeper.changing
    Column(modifier.fillMaxWidth().padding(top = 30.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        if (finger) {
            Disc(
                PRINT,
                modifier = Modifier.clip(CircleShape).clickable(role = Role.Button, onClick = keeper::openCodesWithFinger)
                    .semantics { contentDescription = if (waiting == null) "Show your codes with your fingerprint" else "Use your fingerprint" },
            )
        }
        Title(
            when {
                changing -> "First open your codes"
                waiting != null && finger -> "Touch to ${does(waiting)}"
                waiting != null -> "Open the lock of your codes"
                finger -> "Touch to see your codes"
                else -> "Open your codes"
            },
            size = 24,
        )
        Say(
            when {
                changing -> "They get the new passphrase and the new recovery key too."
                waiting == null -> "Your passwords are open. The codes have a lock of their own, and stay open until Vault locks."
                else -> why(waiting)
            },
            color = colors.soft, align = TextAlign.Center,
        )
        if (shown.note.isNotEmpty()) Said(shown, align = TextAlign.Center)
        if (finger) {
            Link("Use the passphrase") { typing = true }
        } else {
            val field = rememberText()
            val open = { keeper.openCodes(field.text.toString()) }
            Field("Passphrase", field, Typing.HIDDEN, onDone = open) { keeper.touch() }
            Press(
                if (keeper.busy) "Opening" else if (waiting == null) "Open the codes" else "Open it and ${does(waiting)}",
                Modifier.fillMaxWidth(), onClick = open,
            )
            if (codes.finger == "ready") Link("Use the fingerprint") { typing = false }
        }
    }
}

/** As for the vault itself: Vault never goes on with an old file by itself. */
@Composable
private fun OldCodes(keeper: Keeper, shown: Shown, modifier: Modifier) = Column(modifier.padding(top = 18.dp), Arrangement.spacedBy(12.dp)) {
    Title("These are not your latest codes", size = 24)
    Say(
        "An old file may have been put back, or it is gone. Vault stopped, so nothing was overwritten. Choose the copy to go on with.",
        color = LocalColors.current.soft,
    )
    Column(Modifier.selectableGroup()) {
        shown.codes.copies.forEachIndexed { at, copy ->
            Choice(copy.title, copy.text, at == shown.codes.pickedCopy, at == 0) { keeper.ask("codes-pick-copy", "index" to at) }
        }
    }
    Said(shown)
    Press(if (keeper.busy) "Working" else "Restore this copy", Modifier.fillMaxWidth()) { keeper.ask("codes-restore", slow = true, then = keeper::follow) }
}

/** On the page of a login: that it has a code, or the code itself. */
@Composable
internal fun CodeOfLogin(keeper: Keeper, shown: Shown, item: Entry) {
    val colors = LocalColors.current
    val mine = shown.codes.rows.filter { it.login == item.id }
    val has = (shown.rows + shown.hidden.orEmpty()).any { it.id == item.id && it.code }
    if (mine.isEmpty() && !(has && shown.codes.lock == "shut")) return
    if (mine.isEmpty()) {
        Row(Modifier.fillMaxWidth().ruled(top = true, bottom = false).heightIn(min = 84.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                Say("One-time code", size = 14, weight = 600, color = colors.soft)
                Say("Has a lock of its own", size = 18, color = colors.soft)
            }
            Row(
                Modifier
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(colors.tonal)
                    .clickable(role = Role.Button, onClick = keeper::showCode)
                    .semantics { contentDescription = "Show the one-time code" }
                    .padding(horizontal = 16.dp),
                Arrangement.spacedBy(8.dp),
                Alignment.CenterVertically,
            ) {
                Icon(PRINT, colors.text, 22.dp, 1.8f)
                Say("Show", size = 16, weight = 650)
            }
        }
        return
    }
    val time = rememberTime(mine)
    for (code in mine) {
        Row(
            Modifier.fillMaxWidth().ruled(top = true, bottom = false),
            Arrangement.spacedBy(6.dp),
            Alignment.CenterVertically,
        ) {
            Row(
                Modifier.weight(1f)
                    .clickable(role = Role.Button, onClickLabel = "Copy the code") { keeper.ask("code-copy", "id" to code.id) }
                    .heightIn(min = 84.dp).padding(vertical = 8.dp)
                    .semantics(mergeDescendants = true) { contentDescription = code.spoken(time) },
                Arrangement.spacedBy(12.dp),
                Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f).clearAndSetSemantics {}, Arrangement.spacedBy(3.dp)) {
                    Say(if (mine.size == 1) "One-time code" else "One-time code, ${named(code)}", size = 14, weight = 600, color = colors.soft)
                    Digits(code, time)
                }
                Ring(code, time)
            }
            ManageButton(keeper, code)
        }
    }
}

// Managing one. Copy stays on its own tap target.
private const val MANAGE = "M5 12H5.1M12 12H12.1M19 12H19.1"

@Composable
private fun ManageButton(keeper: Keeper, code: OneTime) {
    Tool(MANAGE, "Manage code: ${named(code)}", LocalColors.current.text) { keeper.manageCode(code.id) }
}

@Composable
internal fun ManagedCodePage(keeper: Keeper, shown: Shown, selected: ManagedCode) {
    // A selection or confirmation change must forget fields from the prior one.
    androidx.compose.runtime.key(selected.handle) {
        when {
            selected.removing -> RemovingCode(keeper, shown, selected)
            keeper.editingCode -> EditingCode(keeper, shown, selected)
            else -> CodeDetail(keeper, shown, selected)
        }
    }
}

@Composable
private fun CodeDetail(keeper: Keeper, shown: Shown, selected: ManagedCode) = Beneath("One-time code", keeper::managedCodeBefore) {
    val code = selected.code
    val colors = LocalColors.current
    val time = rememberTime(listOf(code))
    Column(Modifier.padding(SIDE, 18.dp), Arrangement.spacedBy(16.dp)) {
        Title(code.service, size = 26)
        if (code.account.isNotEmpty()) Say(code.account, color = colors.soft)
        Row(
            Modifier.fillMaxWidth().background(colors.canvas, RoundedCornerShape(22.dp)).padding(18.dp)
                .semantics(mergeDescendants = true) { contentDescription = code.spoken(time) },
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f).clearAndSetSemantics {}, Arrangement.spacedBy(8.dp)) {
                // Keep the action buttons below this card still when the next
                // code arrives. At large text sizes FlowRow would add a line
                // five seconds before rollover, moving a person's tap target.
                Say(apart(code.at(time)), size = 32, weight = 600, mono = true)
                val hurry = code.left(time) <= HURRY && time < code.until
                val waiting = apart("0".repeat(code.next.length))
                Say(
                    "then ${if (hurry) apart(code.next) else waiting}",
                    size = 15, weight = 600, mono = true,
                    color = if (hurry) colors.soft else Color.Transparent,
                )
                Box {
                    // Reserve the longest countdown even if the number of
                    // digits changes. The parent supplies the accessible text.
                    Say("${code.seconds} seconds left", color = Color.Transparent, mono = true)
                    Say("${code.left(time)} seconds left", color = colors.soft, mono = true)
                }
            }
            Ring(code, time, 42.dp)
        }
        Press("Copy code", Modifier.fillMaxWidth()) { keeper.ask("code-copy", "id" to code.id) }
        Say("Linked login", color = colors.soft, weight = 600)
        val linked = selected.logins.find { it.id == code.login }
        Say(linked?.name ?: if (selected.linked) "Not on the lists" else "No login", size = 18)
        if (linked != null && linked.user.isNotEmpty()) Say(linked.user, color = colors.soft)
        if (shown.note.isNotEmpty()) Said(shown)
        Press("Edit code", Modifier.fillMaxWidth(), loud = false) { keeper.editManagedCode(true) }
        Link("Remove code", Modifier.fillMaxWidth(), color = colors.bad) {
            keeper.ask("code-prepare-remove", "handle" to selected.handle)
        }
    }
}

@Composable
private fun EditingCode(keeper: Keeper, shown: Shown, selected: ManagedCode) = Beneath("Edit code", keeper::managedCodeBefore) {
    val code = selected.code
    val service = rememberText(code.service)
    val account = rememberText(code.account)
    var picked by remember { mutableStateOf(code.login) }
    var chosen by remember { mutableStateOf(!selected.linked || selected.logins.any { it.id == code.login }) }
    val colors = LocalColors.current
    Column(Modifier.padding(SIDE, 18.dp), Arrangement.spacedBy(16.dp)) {
        Field("Service", service) { keeper.touch() }
        Field("Account (optional)", account) { keeper.touch() }
        Title("Linked login", size = 18)
        Column(Modifier.selectableGroup()) {
            selected.logins.forEachIndexed { at, login ->
                Pick(login.name, login.user, chosen && picked == login.id, at == 0) { picked = login.id; chosen = true }
            }
            Pick("No login", "It stands by itself", chosen && picked == null, selected.logins.isEmpty()) { picked = null; chosen = true }
        }
        if (!chosen) Say("Choose a visible login or No login before saving.", color = colors.warning)
        Say("The key and code settings stay the same.", color = colors.soft)
        if (shown.note.isNotEmpty()) Said(shown)
        Press(if (keeper.busy) "Saving" else "Save changes", Modifier.fillMaxWidth()) {
            if (chosen && service.text.isNotBlank()) {
                keeper.ask(
                    "code-edit", "handle" to selected.handle, "service" to service.text.toString(),
                    "account" to account.text.toString(), "login" to (picked ?: JSONObject.NULL), slow = true,
                )
            } else keeper.say("bad", "Give it a service and choose its login.")
        }
        Press("Cancel", Modifier.fillMaxWidth(), loud = false) { keeper.managedCodeBefore() }
    }
}

@Composable
private fun RemovingCode(keeper: Keeper, shown: Shown, selected: ManagedCode) = Beneath("Remove code?", keeper::managedCodeBefore) {
    val colors = LocalColors.current
    Column(Modifier.padding(SIDE, 18.dp), Arrangement.spacedBy(16.dp)) {
        Title(selected.code.service, size = 24)
        if (selected.code.account.isNotEmpty()) Say(selected.code.account, color = colors.soft)
        Say("This removes the code from Vault. It does not turn off two-step sign-in at the website.", size = 18)
        Say("Earlier backups may still contain this code.", color = colors.warning)
        Say("Your password and other codes stay as they are.", color = colors.soft)
        if (shown.note.isNotEmpty()) Said(shown)
        Box(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(18.dp)).background(colors.bad)
                .clickable(enabled = !keeper.busy, role = Role.Button) {
                    keeper.ask("code-remove", "handle" to selected.handle, slow = true)
                }.semantics {
                    // This confirms a destructive action, unlike the detail's
                    // link that only opens this warning. Keep them distinct
                    // for assistive technology even though the visible words match.
                    contentDescription = if (keeper.busy) "Removing code" else "Confirm removal of code"
                }.padding(16.dp, 8.dp),
            Alignment.Center,
        ) { Say(if (keeper.busy) "Removing" else "Remove code", color = colors.surface, size = 18, weight = 650) }
        Press("Cancel", Modifier.fillMaxWidth(), loud = false) { keeper.managedCodeBefore() }
    }
}

// Adding one.

@Composable
internal fun AddingCode(keeper: Keeper, shown: Shown, window: MainActivity) {
    val codes = shown.codes
    when {
        codes.new?.kept == true -> Kept(keeper, shown, codes.new)
        codes.new != null -> Check(keeper, shown, codes.new)
        codes.wrong != null -> NoCode(keeper, codes.wrong)
        codes.lock == "missing" -> SecondLock(keeper, shown)
        else -> when (keeper.coding) {
            Coding.SCAN -> Scan(keeper, window)
            Coding.TYPE -> TypeKey(keeper, shown)
            Coding.NO_CAMERA -> NoCamera(keeper, window)
            Coding.ADD, null -> ThreeWays(keeper, shown, window)
        }
    }
}

@Composable
private fun Way(icon: String, title: String, text: String, first: Boolean = false, onClick: () -> Unit) {
    val colors = LocalColors.current
    Row(
        Modifier.fillMaxWidth().ruled(top = first).clickable(role = Role.Button, onClick = onClick).heightIn(min = 84.dp).padding(vertical = 10.dp),
        Arrangement.spacedBy(16.dp),
        Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp).background(colors.tonal, RoundedCornerShape(16.dp)), Alignment.Center) { Icon(icon, colors.wheel, 26.dp, 1.8f) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
            Say(title, size = 18, weight = 650)
            Say(text, size = 15, color = colors.soft)
        }
        Icon(RIGHT, colors.edge, 20.dp)
    }
}

@Composable
private fun ThreeWays(keeper: Keeper, shown: Shown, window: MainActivity) = Beneath("Add a code", keeper::codeBefore) {
    val soft = LocalColors.current.soft
    Column(Modifier.padding(SIDE, 22.dp)) {
        Say("Turn on “two-step sign-in” on the website. It then shows a square code, and a key to type.", size = 17, color = soft)
        if (shown.note.isNotEmpty()) Said(shown, Modifier.padding(top = 12.dp))
        Column(Modifier.padding(top = 20.dp, bottom = 18.dp)) {
            val camera = remember { window.packageManager.hasSystemFeature(FEATURE_CAMERA_ANY) }
            if (camera) Way(CAMERA, "Scan with the camera", "For a code on another screen.", true, window::scan)
            Way(PICTURE, if (keeper.busy) "Working" else "Choose a picture", "For a screenshot of the code. Vault sees only that one.", !camera, window::choosePicture)
            Way(KEYS, "Type the key", "If there is no square code.") { keeper.code(Coding.TYPE) }
        }
        Say("If the website is open on this phone, look for a link to your authenticator app. It opens Vault.", size = 15, color = soft)
    }
}

/** What was found. Whoever made the code chose the names in it, so somebody has to look at them. */
@Composable
private fun Check(keeper: Keeper, shown: Shown, new: NewCode) = Beneath("Is this right?", keeper::codeBefore) {
    val colors = LocalColors.current
    val code = new.code
    val time = rememberTime(listOf(code))
    val fits = new.logins.filter { it.fits }.take(OFFERED)
    var all by remember { mutableStateOf(false) }
    // The one that is most like it, if the website is the same. A person has the last word.
    var picked by remember { mutableStateOf(fits.firstOrNull()?.id) }
    Column(Modifier.padding(SIDE, 22.dp)) {
        if (code.account.isNotEmpty()) Say(code.service, size = 15, weight = 600, color = colors.soft)
        Say(code.account.ifEmpty { code.service }, size = 21, weight = 700)
        Row(
            Modifier
                .fillMaxWidth()
                .padding(top = 14.dp, bottom = 4.dp)
                .background(colors.canvas, RoundedCornerShape(22.dp))
                .padding(20.dp, 16.dp)
                .semantics(mergeDescendants = true) { contentDescription = code.spoken(time) },
            Arrangement.SpaceBetween,
            Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f).clearAndSetSemantics {}) { Say(apart(code.at(time)), size = 36, weight = 600, mono = true) }
            Ring(code, time, 42.dp)
        }
        Title("Which login is it for?", Modifier.padding(top = 18.dp, bottom = 8.dp), 18)
        Column(Modifier.selectableGroup()) {
            val offered = if (all) new.logins else fits
            offered.forEachIndexed { at, login -> Pick(login.name, login.user, picked == login.id, at == 0) { picked = login.id } }
            Pick("None of them", "It stands by itself", picked == null, offered.isEmpty()) { picked = null }
        }
        if (!all && fits.size < new.logins.size) Link(if (fits.isEmpty()) "Choose a login" else "Another login", IN_LINE) { all = true }
        Say("Keep a code only if you asked a website for it just now.", Modifier.padding(top = 16.dp, bottom = 18.dp), 15, 600, colors.warning)
        if (shown.note.isNotEmpty()) Said(shown, Modifier.padding(bottom = 12.dp))
        Press("Keep it", Modifier.fillMaxWidth()) { keeper.ask("code-keep", "login" to (picked ?: JSONObject.NULL)) }
    }
}

@Composable
private fun Pick(name: String, says: String, on: Boolean, first: Boolean, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().ruled(top = first).selectable(on, role = Role.RadioButton, onClick = onClick).heightIn(min = 64.dp).padding(vertical = 8.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    Dot(on)
    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
        Say(name, size = 17, weight = 650)
        if (says.isNotEmpty()) Say(says, size = 15, color = LocalColors.current.soft)
    }
}

@Composable
private fun Kept(keeper: Keeper, shown: Shown, new: NewCode) = Beneath("Almost done", keeper::codeBefore) {
    val colors = LocalColors.current
    val time = rememberTime(listOf(new.code))
    val copy = { keeper.ask("code-copy", "id" to new.code.id) }
    Column(Modifier.padding(SIDE, 12.dp)) {
        Column(Modifier.fillMaxWidth().padding(top = 14.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
            Disc(DONE, color = colors.good, size = 84.dp)
            Title("Now give the website this code", size = 24)
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(24.dp))
                    .background(colors.canvas)
                    .clickable(role = Role.Button, onClickLabel = "Copy the code", onClick = copy)
                    .padding(22.dp, 20.dp)
                    .semantics(mergeDescendants = true) { contentDescription = new.code.spoken(time) },
                Arrangement.SpaceBetween,
                Alignment.CenterVertically,
            ) {
                Box(Modifier.weight(1f).clearAndSetSemantics {}) { Say(apart(new.code.at(time)), size = 40, weight = 600, mono = true) }
                Ring(new.code, time, 46.dp)
            }
            Say(
                "The website turns two-step on only after that. If it says no, wait for the next code.",
                color = colors.soft, align = TextAlign.Center,
            )
            if (shown.note.isNotEmpty()) Said(shown, align = TextAlign.Center)
            Press("Copy the code", Modifier.fillMaxWidth(), onClick = copy)
        }
        Title("In case you lose this phone", Modifier.padding(top = 26.dp, bottom = 8.dp), 18)
        Way(PAPER, "Keep the recovery codes too", "Most websites show some now. Each works once.", true, keeper::keepRecoveryCodes)
        Link("Done", Modifier.fillMaxWidth().padding(top = 12.dp)) { keeper.leaveCode(null) }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Option(name: String, all: List<String>, on: String, onPick: (String) -> Unit) = FlowRow(
    Modifier.fillMaxWidth().ruled().heightIn(min = 60.dp).padding(vertical = 6.dp).selectableGroup(),
    Arrangement.spacedBy(8.dp),
    Arrangement.spacedBy(8.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalColors.current
    Say(name, Modifier.weight(1f).widthIn(min = 70.dp))
    for (one in all) {
        val chosen = one == on
        Box(
            Modifier
                .heightIn(min = 48.dp)
                .clip(ROUND)
                .selectable(chosen, role = Role.RadioButton) { onPick(one) }
                .padding(vertical = 4.dp),
            Alignment.Center,
        ) {
            Box(
                Modifier
                    .heightIn(min = 40.dp)
                    .widthIn(min = 46.dp)
                    .background(if (chosen) colors.brand else colors.surface, ROUND)
                    .border(1.5.dp, if (chosen) colors.brand else colors.edge, ROUND)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                Alignment.Center,
            ) { Say(one, size = 15, weight = if (chosen) 700 else 500, color = if (chosen) colors.onBrand else colors.text) }
        }
    }
}

@Composable
private fun TypeKey(keeper: Keeper, shown: Shown) = Beneath("Type the key", keeper::codeBefore) {
    val colors = LocalColors.current
    val service = rememberText()
    val account = rememberText()
    val key = rememberText()
    var digits by remember { mutableIntStateOf(6) }
    var seconds by remember { mutableIntStateOf(30) }
    var way by remember { mutableStateOf("SHA-1") }
    val on = { keeper.typeCode(service.text.toString(), account.text.toString(), key.text.toString(), digits, seconds, way) }
    Column(Modifier.padding(SIDE)) {
        Column(verticalArrangement = Arrangement.spacedBy(15.dp)) {
            Say("This is a preview. Use made-up data only.", size = 15, weight = 600, color = colors.warning)
            Field("Service", service) { keeper.touch() }
            Field("Account", account) { keeper.touch() }
            Field("Key from the website", key, Typing.SECRET, mono = true, onDone = on) { keeper.touch() }
        }
        Say("Spaces and small letters do not matter.", Modifier.padding(top = 8.dp, bottom = 14.dp), 15, color = colors.soft)
        Title("Only if the website says so", Modifier.padding(top = 6.dp, bottom = 8.dp), 18)
        Column(Modifier.ruled(top = true, bottom = false)) {
            Option("Digits", listOf("6", "7", "8"), "$digits") { digits = it.toInt(); keeper.touch() }
            Option("Seconds", listOf("30", "60"), "$seconds") { seconds = it.toInt(); keeper.touch() }
            Option("Way", listOf("SHA-1", "SHA-256", "SHA-512"), way) { way = it; keeper.touch() }
        }
        if (shown.note.isNotEmpty()) Said(shown, Modifier.padding(top = 14.dp))
        Press("Go on", Modifier.fillMaxWidth().padding(top = 20.dp), onClick = on)
    }
}

/** A page that says one thing, with what can be done about it. */
@Composable
private fun Told(name: String, icon: String, title: String, text: String, keeper: Keeper, ways: @Composable ColumnScope.() -> Unit) =
    Beneath(name, keeper::codeBefore) {
        Column(Modifier.fillMaxWidth().padding(SIDE, 22.dp).padding(top = 24.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
            Disc(icon)
            Title(title, size = 24)
            Say(text, color = LocalColors.current.soft, align = TextAlign.Center)
            Column(Modifier.padding(top = 14.dp), Arrangement.spacedBy(12.dp), content = ways)
        }
    }

@Composable
private fun NoCode(keeper: Keeper, wrong: Wrong) {
    val icon = when (wrong.what) {
        "wifi" -> KINDS.first { it.word == "wifi" }.icon
        "website" -> KINDS[0].icon
        "passkey" -> KEY
        else -> SQUARE
    }
    Told("Not a one-time code", icon, wrong.title, wrong.text, keeper) {
        if (keeper.coding == Coding.SCAN) {
            Press("Scan again", Modifier.fillMaxWidth()) { keeper.leaveCode(Coding.SCAN) }
        } else {
            Press("Choose another way", Modifier.fillMaxWidth()) { keeper.leaveCode() }
        }
        Press("Type the key", Modifier.fillMaxWidth(), loud = false) { keeper.leaveCode(Coding.TYPE) }
    }
}

@Composable
private fun NoCamera(keeper: Keeper, window: MainActivity) = Told(
    "Scan the code", CAMERA, "Vault may not use the camera",
    "That is fine. You can choose a picture of the code, or type the key. Vault asks for the camera only when you scan.", keeper,
) {
    Press("Choose a picture", Modifier.fillMaxWidth(), onClick = window::choosePicture)
    Press("Type the key", Modifier.fillMaxWidth(), loud = false) { keeper.code(Coding.TYPE) }
    Link("Allow it in Android’s settings", Modifier.fillMaxWidth(), onClick = window::openAppSettings)
}

/** For a vault that is older than its codes. */
@Composable
private fun SecondLock(keeper: Keeper, shown: Shown) = Beneath("A lock for your codes", keeper::codeBefore) {
    Column(Modifier.padding(SIDE, 22.dp), Arrangement.spacedBy(16.dp)) { MakeTheLock(keeper, shown) }
}

@Composable
internal fun MakeTheLock(keeper: Keeper, shown: Shown) {
    val soft = LocalColors.current.soft
    val phrase = rememberText()
    val paper = rememberText()
    val make = { keeper.makeCodes(phrase.text.toString(), paper.text.toString()) }
    Say(
        "This vault is from an earlier preview. Before the first code, Vault makes a second lock for the codes. The same passphrase and the same paper open it.",
        size = 17, color = soft,
    )
    Field("Your passphrase", phrase, Typing.HIDDEN) { keeper.touch() }
    Field("The recovery key from your paper", paper, Typing.SECRET, mono = true, onDone = make) { keeper.touch() }
    Say("Eight groups of four. Spaces, dashes and small letters do not matter.", size = 15, color = soft)
    if (shown.note.isNotEmpty()) Said(shown)
    Press(if (keeper.busy) "Working" else "Make the lock", Modifier.fillMaxWidth(), onClick = make)
}
