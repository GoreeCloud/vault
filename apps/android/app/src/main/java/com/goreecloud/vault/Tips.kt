// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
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
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** What is explained once, at the button itself. */
internal enum class Tip(val title: String, private val text: String, val does: String) {
    SEARCH(
        "Look for anything",
        "Type part of a name, a website or a user name. The sliders at the right narrow it down by kind or folder.",
        "Search",
    ),
    SIDEBAR("Everything else is here", "TOTP codes, favorites, folders, hidden items and the settings.", "Open the sidebar"),
    COPY("Copy without opening", "One tap copies the password. After # seconds Vault clears it again.", "Copy the password"),
    ;

    fun says(seconds: Int) = text.replace("#", "$seconds")
}

/** Where the real buttons are at this moment, and what they do. */
internal class Buttons {
    val at = mutableStateMapOf<Tip, Rect>()
    val does = HashMap<Tip, () -> Unit>()

    /** A tip is on the screen. */
    var shown by mutableStateOf(false)
}

internal val LocalButtons = staticCompositionLocalOf { Buttons() }

/** A tip can point at this. `act` is what a tap on it does. */
@Composable
internal fun Modifier.explained(tip: Tip?, act: () -> Unit): Modifier {
    if (tip == null) return this
    val buttons = LocalButtons.current
    SideEffect { buttons.does[tip] = act }
    DisposableEffect(tip) { onDispose { buttons.at -= tip; buttons.does -= tip } }
    return onGloballyPositioned { buttons.at[tip] = it.boundsInRoot() }
}

private val ROOM = 6.dp
private val CORNER = 20.dp
private val DIM = Color(0xFF0B122A)

/** Everything behind a tip goes out of focus, except for the button that it is about. */
@Composable
internal fun Modifier.behindTip(button: Rect?): Modifier {
    val (sharp, soft) = rememberGraphicsLayer() to rememberGraphicsLayer()
    if (button == null) return this
    return drawWithContent {
        val far = 6.dp.toPx()
        sharp.record { this@drawWithContent.drawContent() }
        soft.renderEffect = BlurEffect(far, far)
        soft.record { drawLayer(sharp) }
        drawLayer(soft)
        // Before Android 12 there is no blur, so the words need more of this.
        drawRect(DIM, alpha = if (android.os.Build.VERSION.SDK_INT >= 31) 0.84f else 0.97f)
        val round = CornerRadius(CORNER.toPx())
        clipPath(Path().apply { addRoundRect(RoundRect(button.inflate(ROOM.toPx()), round)) }) { drawLayer(sharp) }
    }
}

/** A ring and a line from the button to the words. The button works as always. */
@Composable
internal fun Pointing(tip: Tip, button: Rect, seconds: Int, act: () -> Unit, seen: () -> Unit, end: () -> Unit) {
    val nothing = remember { MutableInteractionSource() }
    val pulse = remember(tip) { Animatable(1f) }
    LaunchedEffect(tip) {
        repeat(3) {
            pulse.snapTo(0f)
            pulse.animateTo(1f, tween(1_800, easing = LinearOutSlowInEasing))
        }
    }
    BoxWithConstraints(
        // A tap beside it does nothing, so that nobody misses a tip by accident.
        Modifier.fillMaxSize().clickable(nothing, null, false) {}.semantics { paneTitle = "Tip: ${tip.title}" },
    ) {
        val density = LocalDensity.current
        val ring = button.inflate(with(density) { ROOM.toPx() })
        val under = with(density) { ring.bottom.toDp() }
        // On a low screen the words come closer, so that they fit.
        val over = with(density) { ring.top.toDp() }
        val above = maxHeight - under < 330.dp && over > maxHeight - under
        val gap = ((if (above) over else maxHeight - under) - 290.dp).coerceIn(28.dp, 132.dp)
        val words = if (above) over - gap else under + gap
        Canvas(Modifier.fillMaxSize()) {
            val corner = CornerRadius(CORNER.toPx())
            val grown = ring.inflate(12.dp.toPx() * pulse.value)
            drawRoundRect(GOLD, grown.topLeft, grown.size, corner, Stroke(3.dp.toPx()), alpha = (1f - pulse.value) * 0.7f)
            drawRoundRect(GOLD, ring.topLeft, ring.size, corner, Stroke(3.5.dp.toPx()))
            val wide = ring.width > 120.dp.toPx()
            val from = Offset(if (wide) ring.left + 54.dp.toPx() else ring.center.x, if (above) ring.top else ring.bottom)
            val end = Offset(if (!wide && ring.left < 24.dp.toPx()) from.x else 44.dp.toPx(), (if (above) words + 10.dp else words - 10.dp).toPx())
            val down = (end.y - from.y) * 0.6f
            val line = Path().apply {
                moveTo(from.x, from.y)
                cubicTo(from.x, from.y + down, end.x + (from.x - end.x) * 0.25f, end.y - down, end.x, end.y)
            }
            drawPath(line, GOLD, style = Stroke(3.dp.toPx(), cap = StrokeCap.Round))
            drawCircle(GOLD, 6.dp.toPx(), end)
        }
        Column(
            Modifier
                .then(if (above) Modifier.height(words).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top)) else Modifier.padding(top = words + 8.dp))
                .padding(horizontal = 28.dp)
                .widthIn(max = 480.dp)
                .verticalScroll(rememberScrollState()),
            if (above) Arrangement.Bottom else Arrangement.Top,
        ) {
            Say("Tip ${tip.ordinal + 1} of ${Tip.entries.size}", size = 15, weight = 600, color = GOLD)
            Title(tip.title, Modifier.padding(top = 4.dp), 30, RING)
            Say(tip.says(seconds), Modifier.padding(top = 8.dp, bottom = 20.dp), 17, color = Color(0xFFD3DCF0))
            Row(Modifier.padding(bottom = 24.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                Box(
                    Modifier
                        .heightIn(min = 52.dp)
                        .clip(RoundedCornerShape(17.dp))
                        .background(GOLD)
                        .clickable(role = Role.Button, onClick = seen)
                        .padding(28.dp, 8.dp),
                    Alignment.Center,
                ) { Say("Got it", size = 17, weight = 700, color = NIGHT) }
                Link("No more tips", color = Color(0xFFC9D6FF), onClick = end)
            }
        }
        with(density) {
            Box(
                Modifier
                    .offset(ring.left.toDp(), ring.top.toDp())
                    .size(ring.width.toDp(), ring.height.toDp())
                    .clip(RoundedCornerShape(CORNER))
                    .clickable(role = Role.Button) { seen(); act() }
                    .semantics { contentDescription = tip.does },
            )
        }
    }
}
