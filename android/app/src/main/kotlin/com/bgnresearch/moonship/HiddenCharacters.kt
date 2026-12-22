package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState

/** Characters that change what words do, or how they look, without being seen: the marks that turn a line's direction, the separators that no
 * shell reads as a line's end, and control characters. Pasted words may bring them from a page that shows one command and copies another,
 * so they are told before the words go. */
internal object HiddenCharacters {
    fun hides(value: Char): Boolean = when (value) {
        '\t', '\n', '\r' -> false
        '\u061C', '\u200E', '\u200F', '\u2028', '\u2029', in '\u202A'..'\u202E', in '\u2066'..'\u2069' -> true
        else -> value.isISOControl()
    }

    fun any(words: CharSequence): Boolean = words.any(::hides)
    fun count(words: CharSequence): Int = words.count(::hides)
    fun removed(words: String): String = words.filterNot(::hides)
}

/** Takes them out of a field. The caret stays where it is among the rest. */
internal fun TextFieldState.dropHidden() {
    if (HiddenCharacters.any(text)) edit {
        val words = asCharSequence().toString()
        val caret = HiddenCharacters.removed(words.take(selection.max)).length
        replace(0, length, HiddenCharacters.removed(words))
        placeCursorBeforeCharAt(caret)
    }
}
