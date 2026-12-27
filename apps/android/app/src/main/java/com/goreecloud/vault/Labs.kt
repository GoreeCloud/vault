// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp

/** The half of the wheel that is not made yet. */
private const val PLANNED = "M0 -37A8 8 0 0 1 8 -29V-13.9L21.1 -21.4A8 8 0 0 1 29.1 -7.6L16 0L29.1 7.6A8 8 0 0 1 21.1 21.4L8 13.9V29A8 8 0 0 1 0 37"
private const val BOLTS = "M79 -44H103A11 11 0 0 1 103 -22H84M84 22H103A11 11 0 0 1 103 44H79"

/**
 * What can be tried before it is finished. There is nothing now, so nothing here
 * can be turned on. Whatever comes stays off until somebody wants it, never
 * weakens the protection of a vault, and leaves nothing behind.
 */
@Composable
internal fun Labs(keeper: Keeper, shown: Shown) {
    val colors = LocalColors.current
    val sides = Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).widthIn(max = 640.dp).fillMaxWidth()
    Column(
        Modifier.fillMaxSize().verticalScroll(remember(keeper.spot) { keeper.column() }).padding(bottom = underBar()),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.fillMaxWidth().background(NAVY), Alignment.Center) {
            Row(sides.padding(start = SIDE, end = 14.dp, bottom = 12.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Say("Try it before it's finished", Modifier.weight(1f), 18, color = PALE)
                HalfADoor()
            }
        }
        Column(sides.padding(horizontal = SIDE, vertical = 18.dp)) {
            Title("Nothing to try right now", Modifier.padding(bottom = 6.dp), 22)
            Say("New ideas appear here first. Each one stays off until you turn it on.", size = 17, color = colors.soft)
            Column(Modifier.padding(top = 20.dp, bottom = 18.dp).ruled(top = true, bottom = false)) {
                Switch("Tell me about new ones", shown.labsDot, "A dot in the settings, no message.") { keeper.ask("labs-dot") }
            }
            if (shown.note.isNotEmpty()) Said(shown, Modifier.padding(bottom = 12.dp))
            Say("An update never turns one on, and none of them weakens the protection of your vault.", size = 15, color = colors.soft)
        }
    }
}

/** On the left it is made, and on the right it is still a drawing. */
@Composable
private fun HalfADoor() {
    val (wheel, bolts) = remember { listOf(PLANNED, BOLTS).map { PathParser().parsePathString(it).toPath() } }
    // Drawn 262 wide and 184 high, around the middle of the door.
    Canvas(Modifier.size(188.dp, 132.dp).clearAndSetSemantics {}) {
        scale(size.width / 262f, Offset.Zero) {
            translate(120f, 92f) {
                clipRect(-120f, -92f, 0f, 92f) { made() }
                clipRect(0f, -92f, 142f, 92f) {
                    paper()
                    val dashes = PathEffect.dashPathEffect(floatArrayOf(6f, 5f))
                    for (wide in listOf(76f, 57f)) drawCircle(STEEL, wide, Offset.Zero, style = Stroke(2f, pathEffect = dashes))
                    drawPath(bolts, STEEL, style = Stroke(2f, pathEffect = dashes))
                    drawPath(wheel, GOLD, style = Stroke(2.4f, join = StrokeJoin.Round, pathEffect = dashes))
                }
                drawLine(GOLD, Offset(0f, -91f), Offset(0f, 91f), 2.4f, StrokeCap.Round)
            }
        }
    }
}

private fun DrawScope.made() {
    for (y in listOf(-44f, 17f)) drawRoundRect(STEEL, Offset(-108f, y), Size(40f, 27f), CornerRadius(9f))
    drawCircle(NAVY, 82f, Offset.Zero)
    drawCircle(RING, 76f, Offset.Zero)
    drawCircle(NIGHT, 57f, Offset.Zero)
    for (spoke in 0..2) rotate(60f * spoke, Offset.Zero) { drawLine(GOLD, Offset(0f, -29f), Offset(0f, 29f), 16f, StrokeCap.Round) }
}

/** The squares of the paper, and how high the door is going to be. */
private fun DrawScope.paper() {
    for (at in 1..4) drawLine(SIDE_LINE, Offset(22f * at, -88f), Offset(22f * at, 88f), 1f)
    for (at in -4..4) drawLine(SIDE_LINE, Offset(0f, 22f * at), Offset(88f, 22f * at), 1f)
    drawLine(STEEL, Offset(126f, -76f), Offset(126f, 76f), 2f, StrokeCap.Round)
    for (y in listOf(-76f, 76f)) drawLine(STEEL, Offset(121f, y), Offset(131f, y), 2f, StrokeCap.Round)
}
