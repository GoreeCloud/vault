// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.view.inputmethod.EditorInfo
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.InterceptPlatformTextInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.PlatformTextInputMethodRequest
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import kotlinx.coroutines.delay

/** From this width on, the sidebar stays and the buttons are in it. */
private val WIDE = 840.dp
internal val ROUND = RoundedCornerShape(13.dp)
internal val SHADE = Color(0x8F080D1E)
internal val SIDE_LINE = Color(0xFF33457A)
internal val PALE = Color(0xFFC6D0E8)
internal val LocalKeeper = staticCompositionLocalOf<Keeper> { error("There is no Keeper.") }

/** Whatever Vault wants to be seen. */
@Composable
internal fun VaultScreen(keeper: Keeper, window: MainActivity) {
    val shown = keeper.shown
    CompositionLocalProvider(LocalColors provides if (shown?.dark == true) DARK else LIGHT, LocalKeeper provides keeper) {
        val hello = shown != null && keeper.saysHello(shown)
        val guided = shown != null && keeper.isGuiding(shown)
        val atTheDoor = shown == null || keeper.covered || !shown.open || shown.step > 0 || guided
        val pointing = remember { Buttons() }
        val dark = hello || guided && keeper.guide == Step.HELLO || pointing.shown
        val coding = shown != null && keeper.isCoding(shown)
        val framed = shown?.page != "edit" && shown?.page != "screenshots" && keeper.help == null && !keeper.reading ||
            coding || keeper.help == "codes" || keeper.help == "sites" || keeper.help == "support" || shown?.shared != null
        SideEffect {
            WindowCompat.getInsetsController(window.window, window.window.decorView).run {
                isAppearanceLightStatusBars = !(atTheDoor || framed || shown.dark)
                isAppearanceLightNavigationBars = shown != null && !(coding && keeper.coding == Coding.SCAN && shown.codes.new == null) && !keeper.covered && !shown.dark && !keeper.sidebar && !dark
            }
        }
        CompositionLocalProvider(LocalButtons provides pointing) { ForgetfulKeyboard { Screens(keeper, shown, window) } }
    }
}

/** Ask the keyboard not to learn anything in any field of Vault. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun ForgetfulKeyboard(content: @Composable () -> Unit) = InterceptPlatformTextInput({ request, next ->
    next.startInputMethod(
        PlatformTextInputMethodRequest { info ->
            val connection = request.createInputConnection(info)
            info.imeOptions = info.imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            connection
        },
    )
}, content)

/** On the way to a new one-time code. Its lock comes first. */
internal fun Keeper.isCoding(shown: Shown) = shown.open && shown.step == 0 && shown.page != "edit" && help == null && !reading &&
    (shown.codes.new != null || shown.codes.wrong != null || coding != null && (shown.codes.lock == "open" || shown.codes.lock == "missing"))

/** Only a new vault is greeted. */
private fun Keeper.saysHello(shown: Shown) = shown.place == "setting-up" && shown.step == 1 && !begun

/** The last page waits until somebody comes back from what they chose. */
private fun Keeper.isGuiding(shown: Shown): Boolean {
    val home = spot == Spot.Dashboard && shown.page != "edit" && help == null && !reading
    return shown.open && shown.step == 0 && guide != null && (guide != Step.DONE || home)
}

@Composable
private fun Screens(keeper: Keeper, shown: Shown?, window: MainActivity) {
    val trouble = keeper.trouble
    val covered = shown == null || keeper.covered
    val nothing = remember { MutableInteractionSource() }
    if (trouble != null) {
        Page { Title("Vault cannot start"); Gap(8); Say(trouble) }
    } else {
        // What somebody was writing stays, but is neither drawn nor read out before Vault said how much time passed.
        Box(if (covered) Modifier.drawWithContent {}.clearAndSetSemantics {} else Modifier) { if (shown != null) Now(keeper, shown, window) }
        if (covered) Box(Modifier.clickable(nothing, null, false) {}) { ClosedDoor() }
    }
    val up = keeper.spot.up
    val back: (() -> Unit)? = when {
        shown == null || trouble != null -> null
        keeper.busy -> ({}) // nothing can be taken back now
        shown.step > 1 || shown.replacing || shown.brought -> ({ keeper.ask("back-a-step") })
        shown.step == 1 && keeper.begun -> ({ keeper.begin(false) })
        !shown.open -> null
        keeper.isGuiding(shown) -> ({ keeper.guide?.let(keeper::stepBefore) })
        keeper.sidebar || keeper.profile -> ({ keeper.sidebar = false; keeper.profile = false })
        keeper.help == "report" -> ({ keeper.help = "support" })
        keeper.help == "join" -> keeper::leaveBoth
        keeper.help != null -> ({ keeper.help = null })
        shown.page == "edit" && keeper.over != null -> keeper.over
        shown.page == "edit" || shown.shared != null -> keeper::leaveForm
        keeper.managingCode && shown.codes.managed != null -> keeper::managedCodeBefore
        keeper.isCoding(shown) -> keeper::codeBefore
        shown.page == "screenshots" -> ({ keeper.go(Spot.Settings) })
        keeper.reading -> keeper::closeItem
        up != null -> ({ keeper.back(keeper.spot) })
        else -> null
    }
    BackHandler(back != null) { back?.invoke() }
}

@Composable
private fun Now(keeper: Keeper, shown: Shown, window: MainActivity) {
    when {
        keeper.saysHello(shown) -> Welcome(false, keeper.steps().size, { keeper.begin(true) }) {
            keeper.begin(true)
            window.chooseBackup()
        }
        shown.step > 0 -> SettingUp(keeper, shown, window::chooseBackup)
        shown.place == "locked" -> Locked(keeper, shown)
        shown.place == "old-file" -> OldFile(keeper, shown)
        keeper.isGuiding(shown) -> Guided(keeper, shown, keeper.guide ?: Step.DONE, window)
        keeper.help == "sites" -> ForSites(keeper, shown, window)
        keeper.help == "report" -> Report(keeper, window)
        keeper.help == "finger" -> WithFinger(keeper, shown)
        keeper.help == "codes" -> Beneath("Your codes", { keeper.help = null }) { ClosedCodes(keeper, shown, Modifier.padding(horizontal = SIDE)) }
        keeper.help == "sort" && shown.picked != null -> Sort(keeper, shown, shown.picked)
        keeper.help == "passkey" -> {
            val key = (shown.picked?.passkeys.orEmpty() + shown.loose).find { it.id == keeper.passkey }
            if (key != null) OnePasskeyPage(keeper, shown, key) else LaunchedEffect(Unit) { keeper.help = null }
        }
        keeper.help == "join" -> keeper.pair?.let { BecomeOne(keeper, shown, it) }
        keeper.help != null -> Support(keeper, shown, window)
        shown.page == "edit" -> key(shown.form) { if (shown.formName == null) Edit(keeper, shown) else ItemForm(keeper, shown) }
        shown.page == "screenshots" -> Screenshots(keeper, shown)
        shown.shared != null -> ShareWifi(keeper, shown, shown.shared, window)
        keeper.managingCode && shown.codes.managed != null && shown.codes.lock == "open" -> ManagedCodePage(keeper, shown, shown.codes.managed)
        keeper.isCoding(shown) -> AddingCode(keeper, shown, window)
        keeper.reading && shown.picked != null -> Item(keeper, shown, shown.picked)
        else -> Frame(keeper, shown) { Spots(keeper, shown, window, it) }
    }
}

@Composable
private fun Spots(keeper: Keeper, shown: Shown, window: MainActivity, wide: Boolean) {
    val rows = shown.rows
    when (val spot = keeper.spot) {
        Spot.Dashboard -> Dashboard(keeper, shown, wide)
        Spot.Logins -> Rows(keeper, rows.filter { it.kind == "password" }, "There are no logins yet. The plus button makes the first one.") {
            UnderLogins(keeper, shown)
        }
        Spot.Favorites -> Rows(keeper, rows.filter { it.favorite }, "Nothing is a favorite yet. Open something and tap the star.")
        is Spot.OfKind -> Rows(keeper, rows.filter { it.kind == spot.word }, "There is nothing of this kind yet.")
        is Spot.InFolder -> InFolder(keeper, shown, spot.id)
        Spot.Types -> Types(rows) { keeper.go(if (it == "password") Spot.Logins else Spot.OfKind(it)) }
        Spot.Adding -> Types(null, keeper::add)
        Spot.Folders -> Folders(keeper, shown)
        Spot.Hidden -> Hidden(keeper, shown)
        Spot.Search -> Search(keeper, shown)
        Spot.Generator -> Generator(keeper, shown)
        Spot.Settings -> Settings(keeper, shown)
        Spot.Backups -> Backups(keeper, shown, window)
        Spot.MoveIn -> MoveIn(keeper, shown, window)
        Spot.Found -> shown.found?.let { WhatWasFound(keeper, shown, it) }
        Spot.Moved -> shown.moved?.let { MovedIn(keeper, shown, it) }
        Spot.CodesIn -> shown.codesIn?.let { MoveCodesIn(keeper, shown, it) }
        Spot.CodesFirst, Spot.FileFirst -> shown.waiting?.let { CodesFirst(keeper, shown, it) }
        Spot.CodesMoved -> CodesMoved(keeper, shown, window)
        Spot.Totp -> OneTimeCodes(keeper, shown)
        Spot.Send -> Later(
            spot.icon, "Sending comes later",
            "Vault cannot use the internet yet, so nothing can leave this phone. Sending gets a design of its own first.",
        )
        Spot.Collections -> Later(
            spot.icon, "Sharing comes later",
            "A collection shares things with other people. That needs Vault on more than one device first. Folders sort things for you alone.",
        )
        Spot.Icons -> Later(
            KINDS[0].icon, "Website icons are off",
            "Vault shows the first letter of each login and asks no website for anything. Turning icons on comes later, when Vault can use the internet.",
        )
        Spot.Labs -> Labs(keeper, shown)
        Spot.Assistant -> Later(
            "M12 3.5L13.8 10.2L20.5 12L13.8 13.8L12 20.5L10.2 13.8L3.5 12L10.2 10.2Z", "AI is off",
            "Nothing is connected, and Vault asks nobody. Connecting an AI server or OpenRouter comes later, when Vault can use the internet.",
        )
    }
}

/** A screen that is read from top to bottom and has no frame around it. */
@Composable
internal fun Page(sides: Boolean = true, read: ScrollState = rememberScrollState(), content: @Composable ColumnScope.() -> Unit) {
    Box(Modifier.fillMaxSize().background(LocalColors.current.surface), Alignment.TopCenter) {
        Column(
            Modifier
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .verticalScroll(read)
                .widthIn(max = 640.dp)
                .fillMaxWidth()
                .padding(horizontal = if (sides) SIDE else 0.dp, vertical = 12.dp),
            content = content,
        )
    }
}

/** The same under a header with a way back. What is in `foot` stays in reach. */
@Composable
internal fun Beneath(
    title: String,
    back: () -> Unit,
    foot: (@Composable ColumnScope.() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) = Column(Modifier.fillMaxSize().background(LocalColors.current.surface), horizontalAlignment = Alignment.CenterHorizontally) {
    Bar {
        Tool(LEFT, "Back", RING, back)
        Title(title, Modifier.weight(1f), 26, RING)
    }
    val sides = Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).widthIn(max = 640.dp).fillMaxWidth()
    Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).then(sides).padding(bottom = if (foot == null) underNothing() else 16.dp), content = content)
    if (foot != null) Column(sides.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)).padding(SIDE, 12.dp), content = foot)
}

/** The same inside of the frame. */
@Composable
internal fun Inner(sides: Boolean = true, over: Dp = 14.dp, under: Dp = underBar(), content: @Composable ColumnScope.() -> Unit) {
    val keeper = LocalKeeper.current
    val read = remember(keeper.spot) { keeper.column() }
    Box(Modifier.fillMaxSize(), Alignment.TopCenter) {
        Column(
            Modifier
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
                .verticalScroll(read)
                .widthIn(max = 640.dp)
                .fillMaxWidth()
                .padding(start = if (sides) SIDE else 0.dp, end = if (sides) SIDE else 0.dp, top = over, bottom = under),
            content = content,
        )
    }
}

/** The bar floats, so the last line needs this much room under it. */
@Composable
internal fun underBar(): Dp = 188.dp + WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom).asPaddingValues().calculateBottomPadding()

/** The same without the bar. */
@Composable
internal fun underNothing(): Dp = 28.dp + WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom).asPaddingValues().calculateBottomPadding()

/** The sidebar, the header, the four buttons and the profile, around one place. */
@Composable
private fun Frame(keeper: Keeper, shown: Shown, content: @Composable (Boolean) -> Unit) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val colors = LocalColors.current
    val wide = maxWidth >= WIDE
    val spot = keeper.spot
    // What is behind an open sidebar or profile cannot be used, so nobody hears of it.
    val aside = keeper.sidebar && !wide || keeper.profile
    val buttons = LocalButtons.current
    // On a wide screen the sidebar is always there and needs no tip. What Vault just said comes first.
    val tip = keeper.tip?.let { if (it == Tip.SIDEBAR && wide) Tip.COPY else it }.takeUnless { aside || shown.note.isNotEmpty() }
    val lowest = with(LocalDensity.current) { (maxHeight - 110.dp).toPx() }
    val button = tip?.let { buttons.at[it] }?.takeIf { it.bottom < lowest && it.height > 0 }
    SideEffect { buttons.shown = button != null }
    DisposableEffect(Unit) { onDispose { buttons.shown = false } }
    val behind = aside || button != null
    Row((if (behind) Modifier.clearAndSetSemantics {} else Modifier).behindTip(button)) {
        if (wide) Sidebar(keeper, shown, true)
        Box(Modifier.weight(1f).fillMaxHeight().background(colors.surface)) {
            Column {
                when (spot) {
                    Spot.Dashboard, Spot.Search -> {}
                    else -> Header(keeper, shown, spot, wide)
                }
                content(wide)
            }
            if (spot == Spot.Dashboard || spot == Spot.Logins || spot == Spot.Favorites || spot == Spot.Types || spot is Spot.OfKind || spot is Spot.InFolder) {
                Add(keeper, wide)
            }
            if (!wide && spot != Spot.Search && !spot.isStep) Buttons(keeper)
            // The other places have room for it where something was done.
            val lists = spot in setOf(Spot.Dashboard, Spot.Logins, Spot.Favorites, Spot.Search) || spot is Spot.OfKind || spot is Spot.InFolder
            if (lists || spot == Spot.Hidden && shown.hidden != null || spot == Spot.Totp && shown.codes.lock == "open") Notice(keeper.news, shown, if (wide || spot == Spot.Search) 24.dp else 96.dp)
        }
    }
    if (!wide) {
        Shade(keeper.sidebar) { keeper.sidebar = false }
        AnimatedVisibility(keeper.sidebar, enter = slideInHorizontally { -it }, exit = slideOutHorizontally { -it }) { Sidebar(keeper, shown, false) }
    }
    Shade(keeper.profile) { keeper.profile = false }
    AnimatedVisibility(
        keeper.profile, Modifier.align(if (wide) Alignment.TopEnd else Alignment.BottomCenter),
        enter = slideInVertically { if (wide) -it else it }, exit = slideOutVertically { if (wide) -it else it },
    ) { Profile(keeper, shown, wide) }
    if (tip != null && button != null) {
        Pointing(tip, button, shown.clearAfter, { buttons.does[tip]?.invoke() }, { keeper.seen(tip) }) { keeper.seen(Tip.entries.last()) }
    }
}

@Composable
private fun Shade(on: Boolean, close: () -> Unit) = AnimatedVisibility(on, enter = fadeIn(), exit = fadeOut()) {
    val nothing = remember { MutableInteractionSource() }
    Box(
        Modifier.fillMaxSize().background(SHADE)
            .clickable(nothing, null, onClickLabel = "Close", role = Role.Button, onClick = close)
            .semantics { contentDescription = "Close" },
    )
}

/** What just happened, over the end of the list where it is seen. It goes away by itself. */
@Composable
private fun BoxScope.Notice(news: Int, shown: Shown, under: Dp) {
    var seen by remember(news) { mutableStateOf(true) }
    LaunchedEffect(news) {
        delay(10_000)
        seen = false
    }
    if (shown.note.isEmpty() || !seen) return
    val colors = LocalColors.current
    val (back, text) = when {
        shown.tone == "bad" -> colors.bad to colors.surface
        shown.dark -> RING to LIGHT.text
        else -> NIGHT to RING
    }
    Say(
        shown.note,
        Modifier
            .align(Alignment.BottomStart)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
            .padding(start = 16.dp, end = 92.dp, bottom = under)
            .shadow(10.dp, RoundedCornerShape(18.dp))
            .background(back)
            .padding(18.dp, 14.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
        16, 600, text,
    )
}

/** A button that is only a drawing. What it does is said to a screen reader. */
@Composable
internal fun Tool(icon: String, says: String, color: Color, onClick: () -> Unit) = Box(
    Modifier
        .size(48.dp)
        .clip(RoundedCornerShape(14.dp))
        .clickable(role = Role.Button, onClick = onClick)
        .semantics { contentDescription = says },
    Alignment.Center,
) { Icon(icon, color, 24.dp) }

@Composable
internal fun Bar(content: @Composable RowScope.() -> Unit) = Row(
    Modifier
        .fillMaxWidth()
        .background(NAVY)
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top))
        .padding(start = 8.dp, end = 10.dp, top = 8.dp, bottom = 14.dp),
    Arrangement.spacedBy(6.dp),
    Alignment.CenterVertically,
    content,
)

@Composable
private fun Header(keeper: Keeper, shown: Shown, spot: Spot, wide: Boolean) = Bar {
    val deep = spot.up.let { it != null && it != Spot.Dashboard } || spot == Spot.Adding || spot == Spot.Backups || spot.isStep
    when {
        deep -> Tool(LEFT, "Back", RING) { keeper.back(spot) }
        !wide -> Tool(MENU, "Open the sidebar", RING) { keeper.sidebar = true }
        else -> Box(Modifier.size(12.dp))
    }
    val name = if (spot is Spot.InFolder) shown.folders.find { it.id == spot.id }?.name ?: "Folder" else spot.name
    Title(name, Modifier.weight(1f), 26, RING)
    if (spot == Spot.Logins) Say("${shown.rows.count { it.kind == "password" }}", color = PALE)
    if (spot == Spot.Totp) Tool(PLUS, "Add a code", RING) { keeper.code(Coding.ADD) } else Tool(LENS, "Search", RING) { keeper.go(Spot.Search) }
}

@Composable
private fun BoxScope.Add(keeper: Keeper, wide: Boolean) = Box(
    Modifier
        .align(Alignment.BottomEnd)
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
        .padding(end = 18.dp, bottom = if (wide) 24.dp else 96.dp)
        .size(60.dp)
        .shadow(10.dp, RoundedCornerShape(22.dp))
        .background(LocalColors.current.brand)
        .clickable(role = Role.Button) {
            // Where only one kind is, that kind is meant.
            when (val spot = keeper.spot) {
                Spot.Logins -> keeper.add("password")
                is Spot.OfKind -> keeper.add(spot.word)
                else -> keeper.go(Spot.Adding)
            }
        }
        .semantics { contentDescription = "Add something" },
    Alignment.Center,
) { Icon(PLUS, LocalColors.current.onBrand, 28.dp, 2.4f) }

@Composable
private fun BoxScope.Buttons(keeper: Keeper) {
    val colors = LocalColors.current
    Row(
        Modifier
            .align(Alignment.BottomCenter)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
            .padding(horizontal = 16.dp, vertical = 12.dp)
            .widthIn(max = 560.dp)
            .shadow(10.dp, RoundedCornerShape(26.dp))
            .background(colors.bar)
            .selectableGroup()
            .padding(6.dp),
    ) { for (spot in BUTTONS) Tab(spot, spot == keeper.spot) { keeper.go(spot) } }
}

@Composable
private fun RowScope.Tab(spot: Spot, on: Boolean, onClick: () -> Unit) {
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
        Icon(spot.icon, colors.text, 22.dp, 2f)
        // Four words share one line. Above this size they would break apart.
        val usual = LocalDensity.current
        CompositionLocalProvider(LocalDensity provides Density(usual.density, usual.fontScale.coerceAtMost(1.15f))) {
            Say(spot.name, size = 13, weight = if (on) 700 else 550, align = TextAlign.Center)
        }
    }
}

@Composable
private fun Sidebar(keeper: Keeper, shown: Shown, stays: Boolean) = Column(
    Modifier
        .fillMaxHeight()
        .width(if (stays) 272.dp else 308.dp)
        .clip(if (stays) RoundedCornerShape(0.dp) else RoundedCornerShape(topEnd = 28.dp, bottomEnd = 28.dp))
        .background(NAVY)
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical))
        .semantics { paneTitle = "Sidebar" },
) {
    Row(Modifier.padding(SIDE, 16.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        // The approved icon, as the launcher shows it.
        Box(Modifier.size(50.dp).clip(ROUND).background(NAVY).border(1.dp, SIDE_LINE, ROUND), Alignment.Center) {
            Image(painterResource(R.drawable.vault_launcher_foreground), null, Modifier.requiredSize(75.dp))
        }
        Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Title("Vault", size = 20, color = RING)
            Say("On this phone", size = 15, color = PALE)
        }
    }
    Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 10.dp)) {
        if (stays) {
            Ruled()
            for (spot in BUTTONS) Entry(spot, spot == keeper.spot, null) { keeper.go(spot) }
        }
        Ruled()
        for (spot in PLACES) {
            val count = when (spot) {
                Spot.Favorites -> shown.rows.count { it.favorite }
                Spot.Folders -> shown.folders.size
                else -> 0
            }
            val here = keeper.spot == spot || keeper.spot.up == spot
            Entry(spot, here, count.takeIf { it > 0 }) { keeper.go(spot) }
        }
    }
    Row(
        Modifier
            .padding(SIDE, 16.dp)
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(GOLD)
            .clickable(role = Role.Button) { keeper.ask("lock") },
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        Bolts()
        Say("Lock now", size = 17, weight = 700, color = NIGHT)
    }
}

/** The three bolts of the door, slid shut. */
@Composable
private fun Bolts() = Canvas(Modifier.size(24.dp, 18.dp)) {
    val by = size.width / 26f
    listOf(Offset(0f, 0f) to 20f, Offset(4f, 7.5f) to 22f, Offset(0f, 15f) to 20f).forEach { (from, wide) ->
        drawRoundRect(NIGHT, from * by, Size(wide * by, 5f * by), CornerRadius(2.5f * by))
    }
}

@Composable
private fun Ruled() = Box(Modifier.padding(vertical = 8.dp).fillMaxWidth().heightIn(min = 1.dp).background(SIDE_LINE))

@Composable
private fun Entry(spot: Spot, on: Boolean, count: Int?, onClick: () -> Unit) = Row(
    Modifier
        .fillMaxWidth()
        .clip(RoundedCornerShape(16.dp))
        .background(if (on) SIDE_LINE else NAVY)
        .selectable(on, role = Role.Tab, onClick = onClick)
        .heightIn(min = 52.dp)
        .padding(horizontal = 14.dp),
    Arrangement.spacedBy(16.dp),
    Alignment.CenterVertically,
) {
    Icon(spot.icon, RING, 24.dp, 1.9f)
    Say(spot.name, Modifier.weight(1f), 17, if (on) 700 else 550, RING)
    if (count != null) Say("$count", size = 15, color = PALE)
}

@Composable
private fun Profile(keeper: Keeper, shown: Shown, wide: Boolean) = Column(
    Modifier
        .then(if (wide) Modifier.padding(top = 84.dp, end = 24.dp).width(400.dp) else Modifier.fillMaxWidth())
        .clip(if (wide) RoundedCornerShape(24.dp) else RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
        .background(LocalColors.current.surface)
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
        .padding(top = 24.dp, bottom = 8.dp)
        .semantics { paneTitle = "Your profile" },
) {
    Row(Modifier.padding(start = SIDE, end = SIDE, bottom = 18.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Box(Modifier.size(64.dp).background(GOLD, CircleShape), Alignment.Center) { Icon(KINDS[3].icon, NIGHT, 32.dp) }
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Title("Your vault", size = 22)
            Say("${things(shown.total)}, only on this phone", size = 15, color = LocalColors.current.soft)
        }
    }
    Action("Backups", "Keep one somewhere else.", first = true) { keeper.go(Spot.Backups) }
    Action("Passphrase and recovery key", "Changing one always changes both.") { keeper.go(Spot.Settings); keeper.changePassphrase() }
    Action("Settings", "Locking, fingerprint, screenshots and more.") { keeper.go(Spot.Settings) }
}

internal fun things(count: Int) = if (count == 1) "1 thing" else "$count things"

/** Says honestly that something is not here yet. */
@Composable
private fun Later(icon: String, title: String, text: String) = Inner {
    Column(Modifier.fillMaxWidth().padding(top = 44.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        Box(Modifier.size(116.dp).background(LocalColors.current.tonal, CircleShape), Alignment.Center) {
            Icon(icon, LocalColors.current.wheel, 56.dp, 1.6f)
        }
        Title(title, Modifier.padding(top = 8.dp), 24)
        Say(text, size = 16, color = LocalColors.current.soft, align = TextAlign.Center)
    }
}
