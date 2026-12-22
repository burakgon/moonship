package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState

/** As much as a Terminal is given at once. */
internal const val PASTE_LIMIT = 1_048_576

/** Whether a second line follows. A break at the very end begins none. */
internal fun CharSequence.hasSeveralLines(): Boolean {
    val at = indexOfFirst { it == '\n' || it == '\r' }
    if (at < 0) return false
    val next = if (this[at] == '\r' && getOrNull(at + 1) == '\n') at + 2 else at + 1
    return next < length
}

/** Without the break at the end: Return ends the last line there, or nothing does. */
internal fun String.withoutLastBreak(): String = when {
    endsWith("\r\n") -> dropLast(2)
    endsWith('\n') || endsWith('\r') -> dropLast(1)
    else -> this
}

/** With [next] on a line of its own after what stands there, and never over it. */
internal fun String.followedBy(next: String): String = when {
    isEmpty() -> next
    next.isEmpty() -> this
    endsWith('\n') || endsWith('\r') -> this + next
    else -> this + "\n" + next
}

/** With [next] in the same line, as another word of it. */
internal fun String.goingOn(next: String): String = if (isEmpty() || last().isWhitespace()) this + next else "$this $next"

/** Takes what was typed for the program in the moment before this field had the keyboard: its letters, where the caret is. A key that is no
 * letter, Return above all, speaks to nobody then. */
internal fun TextFieldState.typed(bytes: ByteArray) {
    val letters = bytes.decodeToString()
    if (letters.isEmpty() || letters.any { it.isISOControl() || it == '\uFFFD' }) return
    edit {
        val at = selection.min
        replace(at, selection.max, letters)
        placeCursorBeforeCharAt(at + letters.length)
    }
}
