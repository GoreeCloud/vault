// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicSecureTextField
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldDecorator
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.editableText
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.drop

/** The colors of the approved screens. The first five are those of the icon. */
internal val NAVY = Color(0xFF1B2A52)
internal val GOLD = Color(0xFFFFC857)
internal val STEEL = Color(0xFF94A6CF)
internal val RING = Color(0xFFEEF2FA)
internal val NIGHT = Color(0xFF0D1530)

internal class Colors(
    val canvas: Color,
    val surface: Color,
    val tonal: Color,
    val text: Color,
    val soft: Color,
    val line: Color,
    val edge: Color,
    val brand: Color,
    val onBrand: Color,
    val link: Color,
    val wheel: Color,
    val good: Color,
    val warning: Color,
    val bad: Color,
    val digit: Color,
    val sign: Color,
    val bar: Color,
    val pick: Color,
)

internal val LIGHT = Colors(
    canvas = Color(0xFFF3F5FB),
    surface = Color(0xFFFFFFFF),
    tonal = Color(0xFFE3E9F6),
    text = Color(0xFF141B2E),
    soft = Color(0xFF4B556F),
    line = Color(0xFFCFD7E8),
    edge = Color(0xFF6D7894),
    brand = NAVY,
    onBrand = Color(0xFFFFFFFF),
    link = Color(0xFF24408A),
    wheel = NAVY,
    good = Color(0xFF166B4B),
    warning = Color(0xFF8A4B00),
    bad = Color(0xFFB3261E),
    digit = Color(0xFF1D5BB8),
    sign = Color(0xFFA03A12),
    bar = Color(0xFFFFFFFF),
    pick = Color(0xFFE3E9F6),
)

internal val DARK = Colors(
    canvas = Color(0xFF0B1124),
    surface = Color(0xFF101831),
    tonal = Color(0xFF24315A),
    text = RING,
    soft = Color(0xFFB9C4E0),
    line = Color(0xFF2B3862),
    edge = Color(0xFF7F8DB4),
    brand = GOLD,
    onBrand = NIGHT,
    link = Color(0xFFB9CBFF),
    wheel = GOLD,
    good = Color(0xFF95E0BB),
    warning = Color(0xFFFFCE83),
    bad = Color(0xFFFFB4AB),
    digit = Color(0xFF93BBFF),
    sign = Color(0xFFFFB08A),
    bar = Color(0xFF1B2650),
    pick = Color(0xFF3D4F88),
)

internal val LocalColors = staticCompositionLocalOf { LIGHT }

/** The parts of a screen keep this distance from its sides. */
internal val SIDE = 20.dp

@Composable
internal fun Say(
    text: String,
    modifier: Modifier = Modifier,
    size: Int = 16,
    weight: Int = 400,
    color: Color = LocalColors.current.text,
    align: TextAlign = TextAlign.Start,
    mono: Boolean = false,
) = BasicText(text, modifier, style = style(size, weight, color, align, mono))

private fun style(size: Int, weight: Int, color: Color, align: TextAlign = TextAlign.Start, mono: Boolean = false) =
    TextStyle(
        color = color,
        fontSize = size.sp,
        fontWeight = FontWeight(weight),
        fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
        letterSpacing = if (size >= 28 && !mono) (-0.02).em else 0.em,
        lineHeight = if (size >= 28) 1.15.em else 1.4.em,
        textAlign = align,
    )

@Composable
internal fun Title(text: String, modifier: Modifier = Modifier, size: Int = 30, color: Color = LocalColors.current.text) =
    Say(text, modifier.semantics { heading() }, size, 700, color)

/** What just happened. A screen reader says it by itself. */
@Composable
internal fun Said(shown: Shown, modifier: Modifier = Modifier, align: TextAlign = TextAlign.Start) {
    val colors = LocalColors.current
    val color = when (shown.tone) {
        "good" -> colors.good
        "bad" -> colors.bad
        else -> colors.soft
    }
    Say(shown.note, modifier.semantics { liveRegion = LiveRegionMode.Polite }, 15, 600, color, align)
}

/** Vault wants the same button pressed once more, because what it does cannot be undone. */
internal val Shown.asks get() = "once more to agree" in note

/**
 * What Vault asks, right under the button that it is about. So the button stays
 * where it is, and the page moves if the question would not be on the screen.
 */
@Composable
internal fun Asked(shown: Shown) {
    if (!shown.asks) return
    val place = remember { BringIntoViewRequester() }
    LaunchedEffect(shown.note) { place.bringIntoView() }
    Said(shown, Modifier.bringIntoViewRequester(place).padding(bottom = 12.dp))
}

/** `loud` for the one thing that a screen is for, otherwise calm. */
@Composable
internal fun Press(text: String, modifier: Modifier = Modifier, loud: Boolean = true, icon: String? = null, onClick: () -> Unit) {
    val colors = LocalColors.current
    val ink = if (loud) colors.onBrand else colors.text
    Row(
        modifier
            .heightIn(min = 56.dp)
            .clip(RoundedCornerShape(18.dp))
            .background(if (loud) colors.brand else colors.tonal)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, ink, 22.dp, 2.1f)
        Say(text, size = 18, weight = 650, color = ink, align = TextAlign.Center)
    }
}

/** Puts the words of a Link in line with what is above it: its own edge reaches a little further. */
internal val IN_LINE = Modifier.offset(x = (-8).dp)

@Composable
internal fun Link(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = LocalColors.current.link,
    says: String? = null,
    onClick: () -> Unit,
) {
    Box(
        modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { if (says != null) contentDescription = says }
            .padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) { Say(text, size = 17, weight = 600, color = color, align = TextAlign.Center) }
}

/** Back to where this screen was opened from. */
@Composable
internal fun Back(to: String, onClick: () -> Unit) {
    val color = LocalColors.current.link
    Row(
        Modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .padding(end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon("M15 5L8 12L15 19", color)
        Say(to, size = 17, weight = 600, color = color)
    }
}

/** `HIDDEN` shows dots. A secret that somebody has to check while typing is seen. */
internal enum class Typing { WORDS, SECRET, HIDDEN }

/** Not `rememberTextFieldState`: that one lets Android store what was typed. */
@Composable
internal fun rememberText(text: String = "") = remember { TextFieldState(text) }

@Composable
internal fun Field(
    label: String,
    state: TextFieldState,
    typing: Typing = Typing.WORDS,
    mono: Boolean = false,
    lines: Boolean = false,
    bad: Boolean = false,
    onDone: (() -> Unit)? = null,
    onChange: (String) -> Unit,
) {
    val colors = LocalColors.current
    val changed by rememberUpdatedState(onChange)
    LaunchedEffect(state) { snapshotFlow { state.text.toString() }.drop(1).collect { changed(it) } }
    val modifier = Modifier.fillMaxWidth().semantics { contentDescription = label }
    val words = style(18, 400, colors.text, mono = mono)
    // Keyboards do not learn what is typed into a field for passwords.
    val keyboard = KeyboardOptions(
        autoCorrectEnabled = false,
        keyboardType = if (typing == Typing.WORDS) KeyboardType.Text else KeyboardType.Password,
        imeAction = if (onDone != null) ImeAction.Done else if (lines) ImeAction.Default else ImeAction.Next,
    )
    val action = onDone?.let { KeyboardActionHandler { _ -> it() } }
    val cursor = SolidColor(colors.text)
    val frame = TextFieldDecorator { field ->
        Box(
            Modifier
                .heightIn(min = 52.dp)
                .background(colors.surface, RoundedCornerShape(16.dp))
                .border(2.dp, if (bad) colors.bad else colors.edge, RoundedCornerShape(16.dp))
                .padding(horizontal = 16.dp, vertical = 12.dp),
            contentAlignment = if (lines) Alignment.TopStart else Alignment.CenterStart,
        ) { field() }
    }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Say(label, Modifier.clearAndSetSemantics {}, 15, 600)
        if (typing == Typing.HIDDEN) {
            // Compose would tell every service for accessibility what was typed.
            val dots = AnnotatedString("•".repeat(state.text.length))
            BasicSecureTextField(
                state, modifier.semantics { editableText = dots }, textStyle = words, keyboardOptions = keyboard, onKeyboardAction = action,
                cursorBrush = cursor, decorator = frame, textObfuscationMode = TextObfuscationMode.Hidden,
            )
        } else {
            BasicTextField(
                state, modifier, textStyle = words, keyboardOptions = keyboard, onKeyboardAction = action,
                lineLimits = if (lines) TextFieldLineLimits.MultiLine() else TextFieldLineLimits.SingleLine,
                cursorBrush = cursor, decorator = frame,
            )
        }
    }
}

/** A whole number from a range, by dragging, tapping, arrow keys or a screen reader. */
@Composable
internal fun Slide(label: String, value: Int, range: IntRange, says: String, onChange: (Int) -> Unit, onDone: () -> Unit) {
    val colors = LocalColors.current
    var wide by remember { mutableIntStateOf(1) }
    val set by rememberUpdatedState { new: Int -> onChange(new.coerceIn(range)) }
    val done by rememberUpdatedState(onDone)
    val steps = range.last - range.first
    fun at(x: Float) = range.first + (x / wide * steps).roundToInt()
    Canvas(
        Modifier
            .fillMaxWidth()
            .height(48.dp)
            .onSizeChanged { wide = it.width.coerceAtLeast(1) }
            .pointerInput(range) { detectTapGestures { set(at(it.x)); done() } }
            .pointerInput(range) { detectHorizontalDragGestures(onDragEnd = { done() }) { change, _ -> set(at(change.position.x)) } }
            .onKeyEvent {
                val by = when (it.key) {
                    Key.DirectionLeft -> -1
                    Key.DirectionRight -> 1
                    else -> return@onKeyEvent false
                }
                if (it.type == KeyEventType.KeyDown) set(value + by) else done()
                true
            }
            .focusable()
            .semantics {
                contentDescription = label
                stateDescription = says
                progressBarRangeInfo = ProgressBarRangeInfo(value.toFloat(), range.first.toFloat()..range.last.toFloat(), steps - 1)
                setProgress { set(it.roundToInt()); done(); true }
            },
    ) {
        val knob = 11.dp.toPx()
        val (left, right) = Offset(knob, center.y) to Offset(size.width - knob, center.y)
        val now = left.copy(x = left.x + (right.x - left.x) * (value - range.first) / steps)
        drawLine(colors.edge, now, right, 4.dp.toPx(), StrokeCap.Round)
        drawLine(colors.brand, left, now, 8.dp.toPx(), StrokeCap.Round)
        drawCircle(colors.brand, knob, now)
    }
}

/** A drawing of 24 by 24, made of lines. What it means is said beside it. */
@Composable
internal fun Icon(path: String, color: Color, size: Dp = 24.dp, width: Float = 2.2f) {
    val lines = remember(path) { PathParser().parsePathString(path).toPath() }
    Canvas(Modifier.size(size)) {
        scale(this.size.width / 24f, Offset.Zero) {
            drawPath(lines, color, style = Stroke(width, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

/** Lists are separated by lines, not put on cards. */
@Composable
internal fun Modifier.ruled(top: Boolean = false, bottom: Boolean = true, color: Color = LocalColors.current.line): Modifier {
    return drawBehind {
        if (top) drawLine(color, Offset.Zero, Offset(size.width, 0f), 2.dp.toPx())
        if (bottom) drawLine(color, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx())
    }
}

/** One of several choices, of which exactly one is on. */
@Composable
internal fun Choice(title: String, text: String, on: Boolean, first: Boolean, onClick: () -> Unit) {
    val colors = LocalColors.current
    Row(
        Modifier
            .fillMaxWidth()
            .ruled(top = first)
            .selectable(on, role = Role.RadioButton, onClick = onClick)
            .heightIn(min = 62.dp)
            .padding(vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Dot(on, Modifier.padding(top = 1.dp))
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Say(title, size = 17, weight = 650)
            Say(text, size = 15, color = colors.soft)
        }
    }
}

/** Whether this choice is on. */
@Composable
internal fun Dot(on: Boolean, modifier: Modifier = Modifier) {
    val colors = LocalColors.current
    Box(modifier.size(24.dp).border(if (on) 7.dp else 2.dp, if (on) colors.brand else colors.edge, CircleShape))
}

/** A row that does something. What is set now stands at its end. */
@Composable
internal fun Action(title: String, text: String, now: String? = null, first: Boolean = false, onClick: () -> Unit) {
    val colors = LocalColors.current
    Row(
        Modifier
            .fillMaxWidth()
            .ruled(top = first)
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 76.dp)
            .padding(PaddingValues(SIDE, 10.dp)),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Say(title, size = 17, weight = 650)
            Say(text, size = 15, color = colors.soft)
        }
        if (now != null) Say(now, Modifier.widthIn(max = 140.dp), 16, 650, colors.link, TextAlign.End)
    }
}

@Composable
internal fun Gap(height: Int) = Spacer(Modifier.height(height.dp))
