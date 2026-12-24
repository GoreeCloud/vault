// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.view.inputmethod.EditorInfo
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldDecorator
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.InterceptPlatformTextInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.PlatformTextInputMethodRequest
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import kotlinx.coroutines.flow.drop

private const val LINES = "M4 7H20M4 12H20M4 17H13"
private const val BOX = "M4 8H20V19H4ZM7 8V5H17V8M12 11.5V16M9.8 14L12 16.2L14.2 14"
private const val SLIDERS = "M4 7H11M17 7H20M4 17H7M13 17H20M14 4.5V9.5M10 14.5V19.5"
private const val STAR = "M12 3V21M4.2 7.5L19.8 16.5M19.8 7.5L4.2 16.5"

/** Whatever Vault wants to be seen. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun VaultScreen(keeper: Keeper, window: MainActivity) {
    val shown = keeper.shown
    CompositionLocalProvider(LocalColors provides if (shown?.dark == true) DARK else LIGHT) {
        val list = shown?.open == true && shown.step == 0 && shown.page == "passwords" && !keeper.reading
        val atTheDoor = shown == null || keeper.covered || !shown.open || shown.step > 0
        SideEffect {
            WindowCompat.getInsetsController(window.window, window.window.decorView).run {
                isAppearanceLightStatusBars = !(atTheDoor || list || shown?.dark == true)
                isAppearanceLightNavigationBars = shown != null && !keeper.covered && !shown.dark
            }
        }
        // Ask the keyboard not to learn anything in any field of Vault.
        InterceptPlatformTextInput({ request, next ->
            next.startInputMethod(
                PlatformTextInputMethodRequest { info ->
                    val connection = request.createInputConnection(info)
                    info.imeOptions = info.imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
                    connection
                },
            )
        }) {
            Screens(keeper, shown, window)
        }
    }
}

@Composable
private fun Screens(keeper: Keeper, shown: Shown?, window: MainActivity) {
    val trouble = keeper.trouble
    when {
        trouble != null -> Page { Title("Vault cannot start"); Gap(8); Say(trouble) }
        shown == null || keeper.covered -> ClosedDoor()
        shown.step > 0 -> SettingUp(keeper, shown, window::chooseBackup)
        shown.place == "locked" -> Locked(keeper, shown)
        shown.place == "old-file" -> OldFile(keeper, shown)
        keeper.help == "report" -> Report(keeper, window)
        keeper.help == "finger" -> WithFinger(keeper, shown)
        keeper.help != null -> Support(keeper, shown, window)
        shown.page == "edit" -> key(shown.form) { Edit(keeper, shown) }
        shown.page == "screenshots" -> Screenshots(keeper, shown)
        shown.page == "backups" -> WithBar(keeper, shown) { Backups(keeper, shown, window) }
        shown.page == "settings" -> WithBar(keeper, shown) { Settings(keeper, shown) }
        keeper.reading && shown.picked != null -> Item(keeper, shown, shown.picked)
        else -> WithBar(keeper, shown) { Passwords(keeper, shown) }
    }
    val back: (() -> Unit)? = when {
        shown == null || trouble != null -> null
        keeper.busy -> ({}) // nothing can be taken back now
        shown.step > 1 || shown.replacing || shown.brought -> ({ keeper.ask("back-a-step") })
        !shown.open -> null
        keeper.help == "report" -> ({ keeper.help = "support" })
        keeper.help != null -> ({ keeper.help = null })
        shown.page == "edit" -> ({ keeper.ask("go", "page" to "passwords") })
        shown.page == "screenshots" -> ({ keeper.go("settings") })
        shown.page != "passwords" || keeper.reading -> ({ keeper.go("passwords") })
        else -> null
    }
    BackHandler(back != null) { back?.invoke() }
}

/** A screen that is read from top to bottom. */
@Composable
internal fun Page(sides: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    Box(Modifier.fillMaxSize().background(LocalColors.current.surface), Alignment.TopCenter) {
        Column(
            Modifier
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .verticalScroll(rememberScrollState())
                .widthIn(max = 640.dp)
                .fillMaxWidth()
                .padding(horizontal = if (sides) SIDE else 0.dp, vertical = 12.dp),
            content = content,
        )
    }
}

/** A screen with the bar that leads to the others. */
@Composable
private fun WithBar(keeper: Keeper, shown: Shown, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize()) {
        content()
        Row(
            Modifier
                .align(Alignment.BottomCenter)
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
                .padding(horizontal = 16.dp, vertical = 12.dp)
                .widthIn(max = 560.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val colors = LocalColors.current
            val round = RoundedCornerShape(26.dp)
            Row(
                Modifier
                    .weight(1f)
                    .shadow(10.dp, round)
                    .background(colors.bar)
                    .selectableGroup()
                    .padding(6.dp),
            ) {
                Tab("Passwords", LINES, shown.page == "passwords") { keeper.go("passwords") }
                Tab("Backups", BOX, shown.page == "backups") { keeper.go("backups") }
                Tab("Settings", SLIDERS, shown.page == "settings") { keeper.go("settings") }
            }
            Box(
                Modifier
                    .size(68.dp)
                    .shadow(10.dp, round)
                    .background(colors.brand)
                    .clickable(role = Role.Button) {
                        keeper.reading = false
                        keeper.ask("edit", "existing" to false)
                    }
                    .semantics { contentDescription = "Add a password" },
                contentAlignment = Alignment.Center,
            ) { Icon("M12 4.5V19.5M4.5 12H19.5", colors.onBrand, 30.dp, 2.4f) }
        }
    }
}

@Composable
private fun RowScope.Tab(name: String, icon: String, on: Boolean, onClick: () -> Unit) {
    val colors = LocalColors.current
    Column(
        Modifier
            .weight(1f)
            .clip(RoundedCornerShape(20.dp))
            .background(if (on) colors.pick else colors.bar)
            .selectable(on, role = Role.Tab, onClick = onClick)
            .heightIn(min = 56.dp)
            .padding(vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(icon, colors.text, 22.dp, 2f)
        // Three words share one line. Above this size they would break apart.
        val usual = LocalDensity.current
        CompositionLocalProvider(LocalDensity provides Density(usual.density, usual.fontScale.coerceAtMost(1.2f))) {
            Say(name, size = 13, weight = if (on) 700 else 550, align = TextAlign.Center)
        }
    }
}

/** The bar floats, so the last line needs this much room under it. */
@Composable
private fun underBar() = 104.dp + WindowInsets.safeDrawing.asPaddingValues().calculateBottomPadding()

@Composable
private fun Passwords(keeper: Keeper, shown: Shown) {
    val colors = LocalColors.current
    Column(Modifier.fillMaxSize().background(colors.surface)) {
        Column(
            Modifier
                .background(NAVY)
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top))
                .padding(start = SIDE, end = 16.dp, top = 8.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Title("Passwords", Modifier.weight(1f), 28, RING)
                Box(
                    Modifier
                        .heightIn(min = 48.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(GOLD)
                        .clickable(role = Role.Button) { keeper.ask("lock") }
                        .padding(horizontal = 18.dp),
                    contentAlignment = Alignment.Center,
                ) { Say("Lock", weight = 700, color = NIGHT) }
            }
            val search = rememberText(keeper.query)
            LaunchedEffect(search) { snapshotFlow { search.text.toString() }.drop(1).collect(keeper::search) }
            LaunchedEffect(keeper.query) { if (keeper.query.isEmpty()) search.clearText() }
            BasicTextField(
                search,
                Modifier.fillMaxWidth().semantics { contentDescription = "Search passwords" },
                textStyle = TextStyle(color = LIGHT.text, fontSize = 17.sp),
                lineLimits = TextFieldLineLimits.SingleLine,
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false),
                decorator = TextFieldDecorator { field ->
                    Box(
                        Modifier.heightIn(min = 48.dp).background(RING, RoundedCornerShape(14.dp)).padding(horizontal = 16.dp, vertical = 10.dp),
                        Alignment.CenterStart,
                    ) {
                        if (search.text.isEmpty()) Say("Search", Modifier.clearAndSetSemantics {}, 17, color = LIGHT.soft)
                        field()
                    }
                },
            )
        }
        if (shown.note.isNotEmpty()) {
            Said(shown, Modifier.fillMaxWidth().background(colors.canvas).padding(SIDE, 14.dp))
        }
        if (keeper.tip && shown.rows.isNotEmpty()) {
            Row(
                Modifier.background(colors.tonal).padding(start = SIDE, end = 8.dp, top = 6.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Say("Tip: hold a password to copy it without opening it.", Modifier.weight(1f), 15)
                Link("Got it") { keeper.showTip(false) }
            }
        }
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = underBar())) {
            items(shown.rows, { it.id }) { row ->
                Row(
                    Modifier
                        .fillMaxWidth()
                        .ruled()
                        .combinedClickable(
                            role = Role.Button,
                            onLongClickLabel = "Copy the password",
                            onLongClick = { keeper.ask("copy-from", "id" to row.id) },
                        ) { keeper.read(row.id) }
                        .heightIn(min = 66.dp)
                        .padding(PaddingValues(SIDE, 10.dp)),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Say(row.name, size = 17, weight = 650)
                        if (row.user.isNotEmpty()) Say(row.user, size = 15, color = colors.soft)
                    }
                    Icon("M9 5L16 12L9 19", colors.edge, 20.dp)
                }
            }
            if (shown.rows.isEmpty()) {
                item {
                    val text = when {
                        shown.total > 0 -> "Nothing has that name, user name or website."
                        else -> "There are no passwords yet. The plus button makes the first one."
                    }
                    Say(text, Modifier.padding(SIDE, 36.dp), 17, color = colors.soft)
                }
            }
        }
    }
}

@Composable
private fun Item(keeper: Keeper, shown: Shown, item: Entry) {
    val colors = LocalColors.current
    Page {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Back("Passwords") { keeper.go("passwords") }
            if (item.readable) Link("Change") { keeper.ask("edit", "existing" to true) }
        }
        Title(item.name, Modifier.padding(top = 10.dp, bottom = 6.dp), 32)
        if (item.changed.isNotEmpty()) Say("Changed ${item.changed}", size = 15, color = colors.soft)
        Gap(20)
        if (item.readable) {
            Box(Modifier.fillMaxWidth().ruled(top = true, bottom = false).heightIn(min = 148.dp), Alignment.CenterStart) {
                if (shown.password == null) Hidden() else Characters(shown.password, numbered = true)
            }
            Row(Modifier.ruled(top = true, bottom = false).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Fact("User name", item.user, Modifier.weight(1f))
                if (item.user.isNotEmpty()) Link("Copy", says = "Copy the user name") { keeper.ask("copy-user") }
            }
            Fact("Website", item.site, Modifier.fillMaxWidth().ruled(top = true, bottom = false).padding(vertical = 12.dp))
            Fact("Note", item.note, Modifier.fillMaxWidth().ruled(top = true).padding(vertical = 12.dp))
        } else {
            Say(item.user, color = colors.soft)
        }
        Link("Remove", color = colors.bad) { keeper.remove() }
        Said(shown, Modifier.padding(vertical = 12.dp))
        if (item.readable) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                val hidden = shown.password == null
                Press(if (hidden) "Show" else "Hide", Modifier.weight(1f), loud = false) { keeper.ask("show", "on" to hidden) }
                Press("Copy password", Modifier.weight(2f)) { keeper.ask("copy-password") }
            }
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
private fun Edit(keeper: Keeper, shown: Shown) {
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
    val save = { keeper.save(name.text.toString(), user.text.toString(), site.text.toString(), note.text.toString()) }
    val typed = { _: String -> keeper.touch() }
    Page {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Link("Cancel") { keeper.ask("go", "page" to "passwords") }
            Title(if (shown.editing) "Change" else "New password", size = 19)
            Link("Save", onClick = save)
        }
        Said(shown, Modifier.padding(vertical = 4.dp))
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Field("Name", name, onChange = typed)
            Field("User name", user, onChange = typed)
            Column(Modifier.background(colors.canvas, RoundedCornerShape(18.dp)).padding(16.dp, 12.dp)) {
                Characters(shown.fresh.orEmpty(), numbered = false)
                Link("Make another", onClick = ::make)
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
            Field("Note", note, onDone = save, onChange = typed)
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
