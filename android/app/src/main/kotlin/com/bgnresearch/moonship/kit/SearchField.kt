package com.bgnresearch.moonship.kit

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t

/** The search of a page, right under its head and over the rows it finds, at the page's margins. [name] says what is looked for, in the
 * empty field and to TalkBack.
 *
 * The keyboard does not come with the page but once the field is touched, or where [focus] is asked for it; [typing] is told whether the
 * field has it. Return puts it away, and what was found stays. ✕ and Escape empty the field, and in an empty one Escape puts the keyboard
 * away. A field for no more than [most] letters does not take what would make it longer. Where Return does more than that, it is [done]. */
@Composable
internal fun SearchField(field: TextFieldState, name: String, tag: String = "search", most: Int? = null,
    focus: FocusRequester = remember { FocusRequester() }, done: (() -> Unit)? = null, typing: (Boolean) -> Unit = {}) {
    val manager = LocalFocusManager.current
    val within = remember(most) { most?.let { letters -> InputTransformation { if (length > letters) revertAllChanges() } } }
    Row(Modifier.padding(start = Measure.margin, end = Measure.margin, bottom = Measure.gap).fillMaxWidth().heightIn(min = Measure.target)
        .background(Plane.field, CircleShape), verticalAlignment = Alignment.CenterVertically) {
        BasicTextField(field, Modifier.weight(1f).keepsFocus(field, asks = false, focus, told = typing).onPreviewKeyEvent { key ->
            if (key.key != Key.Escape) return@onPreviewKeyEvent false
            if (key.type == KeyEventType.KeyDown) if (field.text.isEmpty()) manager.clearFocus() else field.clearText()
            true
        }.semantics { contentDescription = name }.tagged(tag), inputTransformation = within, textStyle = Type.body.copy(color = ink.text),
            cursorBrush = SolidColor(Brand.blue), lineLimits = TextFieldLineLimits.SingleLine,
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search), onKeyboardAction = { if (done != null) done() else manager.clearFocus() },
            decorator = { words ->
                // Its words begin where those of the rows do.
                Row(Modifier.heightIn(min = Measure.target).padding(start = Measure.inset, end = 8.dp), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                    Glyph(G.Search, tint = ink.muted, size = 18.dp)
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                        if (field.text.isEmpty()) Hint(name)
                        words()
                    }
                }
            })
        if (field.text.isNotEmpty()) HeadControl(G.X, t(R.string.clear), tag = "$tag-clear") { field.clearText() }
    }
}
