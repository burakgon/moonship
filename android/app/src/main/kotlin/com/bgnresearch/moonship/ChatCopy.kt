package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.delay
import java.util.Locale
import kotlin.math.roundToInt
import kotlin.math.roundToLong

/** What a step ran or looked at, as its line has it, while it is at work too: a command without the way into the chat's own folder, or with a short one into
 * another repository. */
internal val ChatItem.acted: String
    get() = json.optString("short").ifEmpty { json.optString("what") }

/** What the agent says a step is for, in its own words (0.48): the step's line, in the place of its title and its command. */
internal val ChatItem.about: String?
    get() = if (kind != "step") null else (json.opt("about") as? String)?.trim()?.takeIf { it.isNotEmpty() }

/** Whether what a step acted on is words, as what a sub-agent is asked or a message says, and no command, path or pattern (0.48). */
internal val ChatItem.worded: Boolean get() = json.optString("verb") in setOf("agent", "tool", "ask")

/** What is copied of it: its words as they were written, without the lines that show a page, or what a step ran or looked at. A command leaves out the way into the chat's own folder, as its
 * line does; one whose line has the way into another repository is copied as it ran. */
internal val ChatItem.copied: String
    get() {
        if (kind != "step") return plainWords
        val (what, short) = json.optString("what") to json.optString("short")
        return if (short.isNotEmpty() && (what.isEmpty() || what.endsWith(short))) short else what
    }

/** Copies what stands beside it, and says so for a moment: as large as a finger, in the room of its sign. [named]: the button of an answer, with its word
 * beside the sign. [enabled]: not while the words are still on their way. [tooLong]: what is done where the system does not take that much. */
@Composable
internal fun ChatCopyButton(words: String, modifier: Modifier = Modifier, label: String = t(R.string.copy), named: Boolean = false, tint: Color = ink.muted, enabled: Boolean = true,
    tooLong: () -> Unit = {}) {
    val context = LocalContext.current
    var times by remember { mutableIntStateOf(0) }
    var done by remember { mutableStateOf(false) }
    LaunchedEffect(times) {
        if (times > 0) {
            delay(1_600)
            done = false
        }
    }
    val said = if (done) t(R.string.copied) else label
    val copy: () -> Unit = {
        if (context.copies(words)) {
            done = true
            times++
        } else tooLong()
    }
    if (named) return AnswerButton(if (done) G.Check else G.Copy, said, said, modifier, if (done) ink.text else tint, enabled, copy)
    Box(modifier.size(40.dp), contentAlignment = Alignment.Center) {
        Box(Modifier.requiredSize(48.dp).clip(CircleShape).clickable(enabled, role = Role.Button, onClick = copy)
            .semantics { contentDescription = said }, contentAlignment = Alignment.Center) {
            Glyph(if (done) G.Check else G.Copy, tint = if (done) ink.text else tint, size = 17.dp)
        }
    }
}

/** A quiet button under an answer: its [sign] and the [word] beside it, which is there whole or, where the row has no room for it, not at all; one without a word
 * is its sign alone. [name] is what it is called either way. */
@Composable
internal fun AnswerButton(sign: G, word: String, name: String, modifier: Modifier = Modifier, tint: Color = ink.muted, enabled: Boolean = true, press: () -> Unit) {
    Row(modifier.sizeIn(minWidth = Measure.target, minHeight = Measure.target).clip(CircleShape).clickable(enabled, role = Role.Button, onClick = press)
        .semantics { contentDescription = name }.padding(horizontal = ANSWER_SIDE), Arrangement.Center, Alignment.CenterVertically) {
        Glyph(sign, tint = tint, size = ANSWER_SIGN.grown())
        if (word.isNotEmpty()) Text(word, Modifier.layout { measurable, constraints ->
            val placed = measurable.measure(Constraints())
            val wide = 6.dp.roundToPx() + placed.width
            if (wide > constraints.maxWidth) layout(0, 0) {} else layout(wide, placed.height) { placed.placeRelative(wide - placed.width, 0) }
        }, color = tint, style = Type.second.copy(fontWeight = FontWeight.Medium), maxLines = 1, softWrap = false)
    }
}

/** From a side of such a button to its sign, and that. */
internal val ANSWER_SIDE = 10.dp
internal val ANSWER_SIGN = 16.dp

/** How full a conversation is, in numbers: `84K` and `1M`, and the part in a hundred. */
internal fun fullness(used: Long, of: Long, locale: Locale): Triple<String, String, Int> =
    Triple(shortCount(used, locale), shortCount(of, locale), (used * 100.0 / of).roundToInt())

/** A count of tokens in a few letters: `412K`, `1.2M`. */
internal fun shortCount(count: Long, locale: Locale): String = when {
    count >= 999_500 -> {
        val tenths = (count / 100_000.0).roundToLong()
        if (tenths % 10 == 0L) "${tenths / 10}M" else String.format(locale, "%.1fM", tenths / 10.0)
    }
    count >= 1_000 -> "${(count / 1_000.0).roundToLong()}K"
    else -> "$count"
}
