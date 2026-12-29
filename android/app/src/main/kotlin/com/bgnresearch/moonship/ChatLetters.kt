package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OnOff
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import kotlinx.coroutines.delay
import org.json.JSONException
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.roundToInt

/** How the words of every chat stand on this phone, as a person set them. */
internal data class ChatReading(
    /** In percent of the size that the phone's own setting gives them. */
    val size: Int = 100,
    val code: Code = Code.Usual,
    val lines: Lines = Lines.Usual,
    val serif: Boolean = false,
    /** A line of code that is too long goes on under itself; else its block moves sideways. */
    val wraps: Boolean = true,
) {
    /** How large code is beside the words. */
    enum class Code(@StringRes val words: Int, val of: Float) { Smaller(R.string.reading_smaller, .92f), Usual(R.string.reading_as_words, 1f), Larger(R.string.reading_larger, 1.15f) }
    enum class Lines(@StringRes val words: Int, val of: Float) { Tight(R.string.reading_tight, .88f), Usual(R.string.reading_usual, 1f), Wide(R.string.reading_wide, 1.18f) }

    val face: FontFamily? get() = if (serif) FontFamily.Serif else null

    fun json(): String = JSONObject().put("size", size).put("code", code.name).put("lines", lines.name).put("serif", serif).put("wraps", wraps).toString()

    companion object {
        val SIZES = 80..200
        const val STEP = 5
        /** So near to the phone's own size two fingers hold on to it. */
        private const val HOLDS = 7

        fun of(kept: String?): ChatReading {
            val json = try { JSONObject(kept ?: return ChatReading()) } catch (_: JSONException) { return ChatReading() }
            return ChatReading(json.optInt("size", 100).coerceIn(SIZES), Code.entries.firstOrNull { it.name == json.optString("code") } ?: Code.Usual,
                Lines.entries.firstOrNull { it.name == json.optString("lines") } ?: Lines.Usual, json.optBoolean("serif"), json.optBoolean("wraps", true))
        }

        /** The size that two fingers make of [from], [by] so much further apart than they were. */
        fun pinched(from: Int, by: Float): Int {
            val wants = from * by
            if (abs(wants - 100) <= HOLDS) return 100
            return ((wants / STEP).roundToInt() * STEP).coerceIn(SIZES)
        }
    }
}

/** What stands in it is [by] so much larger than by the phone's own setting, however that makes large words. */
private class Larger(private val of: Density, private val by: Float) : Density {
    override val density get() = of.density
    override val fontScale get() = of.fontScale * by
    override fun TextUnit.toDp(): Dp = with(of) { this@toDp.toDp() } * by
    override fun Dp.toSp(): TextUnit = with(of) { (this@toSp / by).toSp() }
    override fun equals(other: Any?) = other is Larger && other.of == of && other.by == by
    override fun hashCode() = of.hashCode() * 31 + by.hashCode()
}

internal fun Density.reads(at: ChatReading): Density = if (at.size == 100) this else Larger(this, at.size / 100f)

/** Two fingers on a chat make its words larger or smaller. */
@Stable
internal class Pinching {
    /** What they are at now; it is said a moment longer. */
    var shows by mutableStateOf<Int?>(null)
    var holds by mutableStateOf(false)
}

internal fun Modifier.pinches(pinching: Pinching, size: () -> Int, change: (Int) -> Unit) = pointerInput(pinching) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        var from = 0
        var by = 1f
        do {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            if (event.changes.count { it.pressed } < 2) {
                // The finger that is left moves nothing any more.
                if (from != 0) event.changes.forEach { it.consume() }
                continue
            }
            if (from == 0) from = size()
            by *= event.calculateZoom()
            event.changes.forEach { it.consume() }
            // Two fingers that only rest there mean nothing yet.
            if (!pinching.holds && abs(by - 1f) < .04f) continue
            pinching.holds = true
            val next = ChatReading.pinched(from, by)
            pinching.shows = next
            if (next != size()) change(next)
        } while (event.changes.any { it.pressed })
        pinching.holds = false
    }
}

/** How large the words are by now, in the middle of the chat, while two fingers are at it. */
@Composable
internal fun PinchSays(pinching: Pinching, modifier: Modifier = Modifier) {
    val shows = pinching.shows ?: return
    LaunchedEffect(pinching.holds) {
        if (pinching.holds) return@LaunchedEffect
        delay(600)
        pinching.shows = null
    }
    Box(modifier.clip(RoundedCornerShape(16.dp)).background(ink.text.copy(alpha = .82f)).padding(horizontal = 20.dp, vertical = 12.dp).semantics { liveRegion = LiveRegionMode.Polite }.testTag("chat-pinch")) {
        Text(t(R.string.reading_percent, shows), color = ink.base, style = Type.title)
    }
}

/** The settings of it, among what is one choice for every chat on this phone: each a row of its own, by its name. */
internal val READING: List<Pair<String, @Composable () -> Unit>> = listOf("size" to { SizeRow() }, "code" to { CodeRow() }, "lines" to { LinesRow() }, "face" to { FaceRow() }, "wrap" to { WrapRow() })

@Composable
private fun SizeRow() {
    val settings = prefs
    val now = settings.chatReading
    RuledRow {
        WordsAndEnd(Type.body, Modifier.weight(1f), gap = Measure.margin, end = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Tool(G.Minus, t(R.string.reading_size_less), Modifier.testTag("reading-smaller"), enabled = now.size > ChatReading.SIZES.first) { settings.chatReading(now.copy(size = now.size - ChatReading.STEP)) }
                Text(t(R.string.reading_percent, now.size), Modifier.testTag("reading-size"), color = ink.muted, style = Type.body, maxLines = 1, softWrap = false)
                Tool(G.Plus, t(R.string.reading_size_more), Modifier.testTag("reading-larger"), enabled = now.size < ChatReading.SIZES.last) { settings.chatReading(now.copy(size = now.size + ChatReading.STEP)) }
            }
        }) { NameText(t(R.string.reading_size), style = Type.body) }
    }
}

@Composable
private fun CodeRow() {
    val settings = prefs
    val now = settings.chatReading
    Choice(t(R.string.reading_code), "reading-code", ChatReading.Code.entries.map { it to t(it.words) }, now.code) { settings.chatReading(now.copy(code = it)) }
}

@Composable
private fun LinesRow() {
    val settings = prefs
    val now = settings.chatReading
    Choice(t(R.string.reading_lines), "reading-lines", ChatReading.Lines.entries.map { it to t(it.words) }, now.lines) { settings.chatReading(now.copy(lines = it)) }
}

@Composable
private fun FaceRow() {
    val settings = prefs
    val now = settings.chatReading
    Choice(t(R.string.reading_face), "reading-face", listOf(false to t(R.string.reading_system), true to t(R.string.reading_serif)), now.serif) { settings.chatReading(now.copy(serif = it)) }
}

@Composable
private fun WrapRow() {
    val settings = prefs
    val now = settings.chatReading
    RuledSwitch(t(R.string.reading_wrap), now.wraps, "reading-wrap") { settings.chatReading(now.copy(wraps = it)) }
}

/** One thing that is on or off, in line with the rows over and under it. */
@Composable
internal fun RuledSwitch(name: String, on: Boolean, tag: String, change: (Boolean) -> Unit) = RuledRow {
    WordsAndEnd(Type.body, Modifier.weight(1f), gap = Measure.margin, end = { OnOff(on, name = name, tag = tag, change = change) }) { NameText(name, style = Type.body) }
}

@Composable
private fun <T> Choice(name: String, tag: String, all: List<Pair<T, String>>, now: T, choose: (T) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        FactRow(name, all.firstOrNull { it.first == now }?.second.orEmpty(), tag, sign = G.ChevronsUpDown) { open = true }
        Box(Modifier.align(Alignment.BottomEnd).padding(end = Measure.margin)) {
            MenuPopup(open, { open = false }) { group { all.forEachIndexed { at, (value, words) -> item(words, tag = "$tag-$at", chosen = value == now) { choose(value) } } } }
        }
    }
}
