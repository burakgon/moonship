package com.bgnresearch.moonship.kit

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t

/** Which match is in front, counted from 1, and how many there are, or [more]; both 0 where there is none. [line]: what is read aloud of it. */
internal data class Found(val index: Int, val of: Int, val more: Boolean = false, val line: String = "")

/** Find in what a page shows, at its foot over the keyboard: the words, which match of how many, the one before, the next, and the way
 * out, in one row of one height at every size of the words. It stands in the page's [PageFoot], which `holds` it, or alone in the row
 * at a Terminal's foot.
 *
 * [at] is null while the matches are looked for. Return goes to the next one ([move] by 1) and keeps the keyboard, with Shift to the one
 * before (−1); a Terminal is searched from its end [upwards], and there Return goes up. ✕, Back and Escape are [done]. */
@Composable
internal fun FindField(field: TextFieldState, hint: String, at: Found?, move: (Int) -> Unit, done: () -> Unit, modifier: Modifier = Modifier, tag: String = "find",
    upwards: Boolean = false, focus: FocusRequester = remember { FocusRequester() }) = OneRow {
    val able = at != null && at.of > 0
    val ahead = if (upwards) -1 else 1
    fun step(by: Int) {
        if (able) move(by)
    }
    BackHandler(onBack = done)
    Row(modifier.widthIn(max = Measure.page).hangs(), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).heightIn(min = Measure.target).background(Plane.field, CircleShape).padding(end = Measure.inset),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
            BasicTextField(field, Modifier.weight(1f).keepsFocus(field, asks = true, focus).onPreviewKeyEvent { key ->
                when (key.key) {
                    Key.Enter, Key.NumPadEnter -> if (key.type == KeyEventType.KeyDown) step(if (key.isShiftPressed) -ahead else ahead)
                    Key.Escape -> if (key.type == KeyEventType.KeyDown) done()
                    else -> return@onPreviewKeyEvent false
                }
                true
            }.semantics { contentDescription = hint }.tagged("$tag-field"), textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue),
                lineLimits = TextFieldLineLimits.SingleLine, keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search),
                onKeyboardAction = { step(ahead) }, decorator = { words ->
                    Row(Modifier.heightIn(min = Measure.target).padding(start = Measure.inset), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                        Glyph(G.Search, tint = ink.muted, size = 18.dp.grown())
                        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                            if (field.text.isEmpty()) Hint(hint)
                            words()
                        }
                    }
                })
            if (field.text.isNotEmpty()) {
                if (at == null) TurningRing(size = 16.dp.grown(), tint = ink.muted) else {
                    val said = if (at.of == 0) t(R.string.no_results) else t(R.string.kit_match, at.index, at.of) + if (at.line.isEmpty()) "" else ". " + at.line
                    Text("${at.index}/${at.of}" + if (at.more) "+" else "", Modifier.tells(said).semantics { contentDescription = said }.tagged("$tag-count"), color = ink.muted,
                        style = Type.small.copy(fontFeatureSettings = "tnum"), softWrap = false, maxLines = 1)
                }
            }
        }
        HeadControl(G.ChevronUp, t(R.string.previous), tag = "$tag-previous", enabled = able) { move(-1) }
        HeadControl(G.ChevronDown, t(R.string.kit_next), tag = "$tag-next", enabled = able) { move(1) }
        HeadControl(G.X, t(R.string.close), tag = "$tag-done", onClick = done)
    }
}

/** Lets the last icon of a row stand at the page's margin, as the words over it do: the finger's room round it goes beyond. */
private fun Modifier.hangs(): Modifier = layout { measurable, constraints ->
    val out = if (constraints.hasBoundedWidth) 12.dp.roundToPx() else 0
    val placed = measurable.measure(if (out > 0) constraints.copy(minWidth = constraints.maxWidth + out, maxWidth = constraints.maxWidth + out) else constraints)
    layout(placed.width - out, placed.height) { placed.placeRelative(0, 0) }
}
