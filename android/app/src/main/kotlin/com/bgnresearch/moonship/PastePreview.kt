package com.bgnresearch.moonship

/** Display only. The terminal receives the original string.
 * Index bounded blocks so even a very long line fits a single Compose text layout.
 * Keep offsets rather than expanding every invisible character in a large paste. */
internal class PastePreview(text: String) {
    private val source = text.replace("\r\n", "\n").replace('\r', '\n')
    private val starts = mutableListOf(0)
    val size get() = starts.size
    var escaped = false
        private set

    init {
        var width = 0
        var breaks = 0
        var line = 0
        var i = 0
        while (i < source.length) {
            val value = source.codePointAt(i)
            i += Character.charCount(value)
            if (value == '\n'.code) {
                breaks++
                line = i
            }
            if (hidden(value)) {
                escaped = true
                width += 10
            } else width += Character.charCount(value)
            if (i < source.length && (breaks >= 16 || width >= 320 && source[i] != '\n')) {
                // Prefer a real line break to an extra wrap within a command.
                if (line > starts.last()) i = line
                starts.add(i)
                breaks = 0
                width = 0
            }
        }
    }

    private fun hidden(code: Int) = code != '\n'.code && (Character.isISOControl(code) ||
        Character.getType(code) == Character.FORMAT.toInt() || code == 0x2028 || code == 0x2029)

    operator fun get(index: Int) = buildString {
        var i = starts[index]
        val end = starts.getOrNull(index + 1) ?: source.length
        while (i < end) {
            val value = source.codePointAt(i)
            if (hidden(value)) append("⟨U+${value.toString(16).uppercase().padStart(4, '0')}⟩")
            else appendCodePoint(value)
            i += Character.charCount(value)
        }
        // The next block already begins on a new line.
        if (end < source.length && endsWith('\n')) deleteCharAt(lastIndex)
    }
}
