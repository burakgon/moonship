package com.bgnresearch.moonship

/** Where sentences end, and words, in the scripts that voices read. The rules, and the cases of the tests, are those of `crates/moonship/src/chat/aloud/sentences.rs`, most of them T3 Code's
 * `readAloud.ts` under the MIT License: see LICENSE-T3CODE. */
internal object AloudSentences {
    /** The marks a line may end with as a sentence does. */
    private const val LAST = ".!?؟۔।॥…:;。！？：；"
    /** Those that end a sentence where a blank comes after. */
    private const val SPACED = ".!?۔।॥"
    /** Those of Chinese and Japanese, after which none comes. */
    private const val CLOSE = "。！？"
    /** The question mark of Arabic, after which one may be left out. */
    private const val ARABIC = '؟'
    /** What closes after them: quotes and brackets. */
    private const val CLOSERS = "\"'”’“)]）」』"

    private fun String.has(at: Int, of: String) = at < length && this[at] in of

    private fun closed(text: String, from: Int): Int {
        var at = from
        while (text.has(at, CLOSERS)) at++
        return french(text, at)
    }

    /** The closing quote of French, with a blank before it or without, and what closes after that. */
    private fun french(text: String, at: Int): Int {
        var after = at
        while (text.has(after, " \u00a0\u202f")) after++
        if (!text.has(after, "»")) return at
        after++
        while (text.has(after, "\"'”’)]")) after++
        return after
    }

    /** One mark that closes, of [any] kind, then [only] those that cannot open: a second straight quote may open the next sentence. */
    private fun closedOnce(text: String, from: Int, any: String, only: String): Int {
        var at = from
        if (text.has(at, any)) {
            at++
            while (text.has(at, only)) at++
        }
        return at
    }

    private fun blanks(text: String, from: Int): Int {
        var at = from
        while (at < text.length && text[at].isWhitespace()) at++
        return at
    }

    /** Where the sentence ends that the mark at [at] may end, with what closes after it; [true] where the next one may begin right there, without a blank. */
    private fun endAt(text: String, at: Int): Pair<Int, Boolean>? = when (text[at]) {
        in CLOSE -> closedOnce(text, at + 1, "\"'”’）」』", "”’）」』") to true
        ARABIC -> french(text, closedOnce(text, at + 1, "\"'”’)]", "”’)]")) to true
        in SPACED -> closed(text, at + 1) to false
        else -> null
    }

    /** Whether [line] ends as a sentence does. */
    fun ended(line: String): Boolean = (line.length - 1 downTo maxOf(0, line.length - 16)).any { line[it] in LAST && closed(line, it + 1) == line.length }

    /** Where each sentence of [text] ends, after the blanks that follow it; the last is where the text does. */
    fun ends(text: String): List<Int> = buildList {
        var at = 0
        var last = 0
        while (at < text.length) {
            val mark = endAt(text, at)
            val end = when {
                text[at] == '\n' -> at + 1
                mark != null && (mark.second || mark.first < text.length && text[mark.first].isWhitespace()) -> blanks(text, mark.first)
                else -> { at++; continue }
            }
            if (end < text.length && (last until end).any { !text[it].isWhitespace() }) {
                add(end)
                last = end
            }
            at = end
        }
        add(text.length)
    }

    /** [text] in pieces of at most [most] letters, each up to the end of a sentence, or of a word where one is longer. */
    fun split(text: String, most: Int): List<IntRange> = buildList {
        val to = text.trimEnd().length
        var from = minOf(blanks(text, 0), to)
        while (to - from > most) {
            var cut = from
            var at = from
            while (at < from + most) {
                val mark = endAt(text, at)
                val blank = mark != null && (mark.first >= text.length || text[mark.first].isWhitespace())
                if (mark == null || !blank && !(mark.second && text[at] != ARABIC)) { at++; continue }
                if (mark.first <= from + most) cut = mark.first
                at = mark.first
            }
            if (cut == from) cut = (from + most - 1 downTo from + 1).firstOrNull { text[it] == ' ' } ?: (from + most)
            // Not between the two halves of one sign.
            if (cut < to && cut > from + 1 && text[cut].isLowSurrogate()) cut--
            var end = cut
            while (end > from && text[end - 1].isWhitespace()) end--
            add(from until end)
            from = minOf(blanks(text, cut), to)
        }
        if (from < to) add(from until to)
    }

    /** The word of [text] at [place], or the next: from blank to blank, and in Chinese, Japanese and Arabic also to where a sentence ends. */
    fun wordAt(text: String, place: Int): IntRange {
        val at = blanks(text, place.coerceIn(0, text.length))
        var from = at
        while (from > 0 && !text[from - 1].isWhitespace()) from--
        var to = at
        while (to < text.length && !text[to].isWhitespace()) to++
        val word = text.substring(from, to)
        fun ends(c: Char) = c in CLOSE || c == ARABIC
        var first = 0
        while (first < word.length) {
            var last = first
            while (last < word.length && !ends(word[last])) last++
            while (last < word.length && ends(word[last])) last++
            last = closedOnce(word, last, if (last > first && ends(word[last - 1])) "\"'”’)]）」』" else "", "”’)]）」』")
            if (from + last > at) return from + first until from + last
            first = last
        }
        return from until to
    }
}
