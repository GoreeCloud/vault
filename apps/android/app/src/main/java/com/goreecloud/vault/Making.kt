// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import kotlin.math.ceil

/** `size` is what the slider sets, if there is something to set. */
private class Recipe(val word: String, val name: String, val size: String? = null, val range: IntRange = 0..0, val usual: Int = 0)

private val RECIPES = listOf(
    Recipe("password", "Password", "Length", 12..40, 20),
    Recipe("phrase", "Passphrase", "Words", 4..10, 6),
    Recipe("pin", "PIN", "Digits", 4..12, 6),
    Recipe("user-name", "User name"),
    Recipe("network", "Wi-Fi password"),
    Recipe("ssh-key", "SSH key"),
    Recipe("token", "Token"),
)

@Composable
internal fun Generator(keeper: Keeper, shown: Shown) = Inner(sides = false) {
    val colors = LocalColors.current
    var recipe by remember { mutableStateOf(RECIPES[0]) }
    val sizes = remember { mutableStateMapOf<String, Int>() }
    var kinds by remember { mutableStateOf(setOf("letters", "digits", "symbols")) }
    var style by remember { mutableStateOf(setOf("number")) }
    fun size() = sizes[recipe.word] ?: recipe.usual
    fun make() = when (recipe.word) {
        "password" -> keeper.make(
            "password", "length" to size(),
            "letters" to ("letters" in kinds), "digits" to ("digits" in kinds), "symbols" to ("symbols" in kinds),
        )
        "phrase" -> keeper.make("phrase", "words" to size(), "capitals" to ("capitals" in style), "number" to ("number" in style))
        "pin" -> keeper.make("pin", "length" to size())
        else -> keeper.make(recipe.word)
    }
    LaunchedEffect(recipe) { make() }
    // The chosen one is always seen whole, with a little of the one before it.
    val along = rememberScrollState()
    val starts = remember { mutableStateMapOf<String, Float>() }
    val peek = with(LocalDensity.current) { 48.dp.toPx() }
    LaunchedEffect(recipe) { along.animateScrollTo(((starts[recipe.word] ?: 0f) - peek).toInt().coerceAtLeast(0)) }
    Row(Modifier.horizontalScroll(along).padding(start = SIDE, end = SIDE, bottom = 12.dp), Arrangement.spacedBy(8.dp)) {
        for (each in RECIPES) {
            Chip(each.name, each == recipe, Modifier.onPlaced { starts[each.word] = it.positionInParent().x }) { recipe = each }
        }
    }
    Column(Modifier.fillMaxWidth().background(colors.canvas).padding(SIDE, 18.dp), Arrangement.spacedBy(12.dp)) {
        val made = shown.made
        Box(Modifier.fillMaxWidth().heightIn(min = 112.dp), Alignment.Center) { if (made != null) Result(made.text, recipe.word) }
        val tone = when (made?.tone) {
            "good" -> colors.good
            "bad" -> colors.bad
            else -> colors.soft
        }
        Say(made?.note.orEmpty(), Modifier.fillMaxWidth(), 15, 600, tone, TextAlign.Center)
        if (shown.note.isNotEmpty()) Said(shown, Modifier.fillMaxWidth(), TextAlign.Center)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Press("Another", Modifier.weight(1f), loud = false, onClick = ::make)
            Press(if (recipe.word == "ssh-key") "Copy public key" else "Copy", Modifier.weight(2f)) { keeper.ask("copy-made") }
        }
    }
    Column(Modifier.padding(SIDE, 14.dp)) {
        val name = recipe.size
        if (name != null) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                Say(name, weight = 650)
                Say("${size()}", color = colors.soft)
            }
            Slide(name, size(), recipe.range, "${size()}", { sizes[recipe.word] = it; keeper.touch() }, ::make)
        }
        if (recipe.word == "password") {
            for (kind in listOf("Letters", "Digits", "Symbols")) {
                val word = kind.lowercase()
                Switch(kind, word in kinds) {
                    // One kind is always left.
                    val new = if (word in kinds) kinds - word else kinds + word
                    if (new.isNotEmpty()) {
                        kinds = new
                        make()
                    }
                }
            }
        }
        if (recipe.word == "phrase") {
            for ((word, text) in listOf("capitals" to "Begin each word with a capital", "number" to "A digit at the end")) {
                Switch(text, word in style) {
                    style = if (word in style) style - word else style + word
                    make()
                }
            }
        }
        if (recipe.word != "user-name") Link("Save it in the vault", IN_LINE) { keeper.ask("keep-made") }
    }
}

/** On or off, over the whole width. */
@Composable
internal fun Switch(name: String, on: Boolean, text: String? = null, onClick: () -> Unit) {
    val colors = LocalColors.current
    Row(
        Modifier
            .fillMaxWidth()
            .ruled(top = false)
            .toggleable(on, role = Role.Switch) { onClick() }
            .heightIn(min = 56.dp)
            .padding(vertical = 8.dp),
        Arrangement.spacedBy(14.dp),
        Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Say(name, size = 17, weight = if (text == null) 400 else 650)
            if (text != null) Say(text, size = 15, color = colors.soft)
        }
        Box(
            Modifier.size(52.dp, 32.dp).background(if (on) colors.brand else colors.edge, RoundedCornerShape(16.dp)).padding(4.dp),
            if (on) Alignment.CenterEnd else Alignment.CenterStart,
        ) { Box(Modifier.size(24.dp).background(if (on) colors.onBrand else colors.surface, RoundedCornerShape(12.dp))) }
    }
}

/** Large, with a color for digits and one for signs. Words stay in one piece. */
@Composable
private fun Result(text: String, recipe: String) {
    val colors = LocalColors.current
    val size = when {
        recipe == "ssh-key" -> 15
        recipe == "pin" -> 44
        text.length > 40 -> 21
        else -> 27
    }
    // Lines of about the same length, unless there are words.
    val across = if (size == 21) 24 else 17
    val lines = if (recipe in setOf("password", "token")) {
        text.chunked(ceil(text.length / ceil(text.length / across.toDouble())).toInt()).joinToString("\n")
    } else if (recipe == "network") {
        text.replace(Regex("[0-9](?=.)"), "$0\u200b")
    } else {
        text.replace("-", "-\u200b")
    }
    val seen = buildAnnotatedString {
        for (sign in lines) {
            val color = if (sign.isDigit()) colors.digit else if (sign.isLetter()) colors.text else colors.sign
            pushStyle(SpanStyle(if (recipe == "ssh-key") colors.text else color))
            append(sign)
            pop()
        }
    }
    BasicText(
        seen, Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = text },
        style = TextStyle(
            fontSize = size.sp, fontFamily = FontFamily.Monospace, fontWeight = FontWeight(600), lineHeight = 1.35.em, textAlign = TextAlign.Center,
        ),
    )
}
