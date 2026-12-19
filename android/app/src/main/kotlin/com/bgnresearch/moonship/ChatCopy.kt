package com.bgnresearch.moonship

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatState
import kotlinx.coroutines.delay
import java.util.Locale
import kotlin.math.roundToInt
import kotlin.math.roundToLong

/** What is copied of it: its words as they were written, or what a step ran or looked at, as its line shows it. */
internal val ChatItem.copied: String
    get() = if (kind == "step") json.optString("short").ifEmpty { json.optString("what") } else text

/** Copies what stands beside it, and says so for a moment: as large as a finger, in the room of its sign. */
@Composable
internal fun ChatCopyButton(words: String, modifier: Modifier = Modifier, label: String = t(R.string.copy), named: Boolean = false) {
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
    // Under an answer (0.31) the button says its word beside its sign.
    if (named) {
        androidx.compose.foundation.layout.Row(modifier.heightIn(min = 40.dp).clip(CircleShape).clickable(role = Role.Button) { context.copy(words); done = true; times++ }
            .padding(horizontal = 11.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
            Glyph(if (done) G.Check else G.Copy, tint = if (done) ink.text else ink.muted, size = 16.dp)
            androidx.compose.material3.Text(said, color = ink.muted, fontSize = 14.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.Medium, maxLines = 1)
        }
        return
    }
    Box(modifier.size(40.dp), contentAlignment = Alignment.Center) {
        Box(Modifier.requiredSize(48.dp).clip(CircleShape).clickable(role = Role.Button) { context.copy(words); done = true; times++ }
            .semantics { contentDescription = said }, contentAlignment = Alignment.Center) {
            Glyph(if (done) G.Check else G.Copy, tint = if (done) ink.text else ink.muted, size = 17.dp)
        }
    }
}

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

/** A ring that fills as the conversation does, where its agent tells it: amber once it is nearly full, its numbers on a press. */
@Composable
internal fun ChatFullness(state: ChatState?, open: (() -> Unit)? = null) {
    val used = state?.used?.takeIf { it > 0 } ?: return
    val of = state.of?.takeIf { it > 0 } ?: return
    val locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]
    val (held, most, part) = remember(used, of, locale) { fullness(used, of, locale) }
    val words = t(R.string.chat_fullness, held, most, part)
    val name = t(R.string.chat_fullness_name)
    var told by remember { mutableStateOf(false) }
    Box {
        // Where the agent tells what fills it, a press opens the Context panel (0.29); else the numbers.
        Box(Modifier.size(38.dp).clip(CircleShape).clickable(role = Role.Button) { if (open != null) open() else told = true }
            .semantics { contentDescription = name; stateDescription = words }.testTag("chat-fullness"), contentAlignment = Alignment.Center) {
            val track = ink.text.copy(alpha = .18f)
            val arc = if (part >= 80) ink.warning else ink.muted
            Canvas(Modifier.size(17.dp)) {
                val line = Stroke(2.dp.toPx(), cap = StrokeCap.Round)
                val inset = line.width / 2
                val size = Size(size.width - line.width, size.height - line.width)
                drawArc(track, 0f, 360f, false, Offset(inset, inset), size, style = line)
                drawArc(arc, -90f, (360f * used / of).coerceIn(10f, 360f), false, Offset(inset, inset), size, style = line)
            }
        }
        Menu(told, { told = false }) {
            Text(words, Modifier.padding(horizontal = 16.dp, vertical = 8.dp).testTag("chat-fullness-words"), color = ink.text, fontSize = 15.sp)
        }
    }
}
