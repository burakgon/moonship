package com.bgnresearch.moonship

/** The computer's rule for new work that is named after its task (`names.rs`): this phone names it so before the computer answers, and knows
 * it by that name where no answer comes. */
internal object WorkName {
    /** Words that only lead on to the next one. */
    private val leading = setOf("a", "an", "the", "of", "for", "to", "in", "on", "at", "by", "and", "or", "with", "from", "into", "so", "that",
        "then", "is", "as", "if", "ve", "ile", "için", "bir", "bu")

    /** Without what stands before something that is to come. */
    private fun ended(title: String) = title.trimEnd(' ', ',', ';', ':', '-', '–', '—', '(')

    /** Whether a word ends its sentence: not "e.g.", "v1.2." or an initial. */
    private fun ends(word: String) = word.isNotEmpty() && word.last() in ".!?" && word.codePointCount(0, word.length) > 3 && '.' !in word.dropLast(1)

    /** Where the outermost bracket is that never closes; none: -1. */
    private fun opened(title: String): Int {
        val open = ArrayDeque<Int>()
        title.forEachIndexed { at, char -> if (char in "([{") open.addLast(at) else if (char in ")]}") open.removeLastOrNull() }
        return open.firstOrNull() ?: -1
    }

    /** The older signs that are drawn as pictures by themselves; any other one is with the mark for it after it. Android itself tells them
     * apart only since version 15. */
    private const val PICTURES = "⌚⌛⏩⏪⏫⏬⏰⏳◽◾☔☕♈♉♊♋♌♍♎♏♐♑♒♓♿⚓⚡⚪⚫⚽⚾⛄⛅⛎⛔⛪⛲⛳⛵⛺⛽✅✊✋✨❌❎❓❔❕❗➕➖➗➰➿⬛⬜⭐⭕"

    /** How many columns of a Terminal a character takes. */
    internal fun width(cluster: String) = if (cluster.any { it == '\uFE0F' || it in PICTURES } || cluster.codePoints().anyMatch {
            it in 0x1100..0x115F || it in 0x2E80..0xA4CF || it in 0xAC00..0xD7A3 || it in 0xF900..0xFAFF || it in 0xFF00..0xFF60 ||
                it == 0x1F004 || it == 0x1F0CF || it in 0x1F18E..0x1F202 || it in 0x1F210..0x1F64F || it in 0x1F680..0x1F6FF ||
                it in 0x1F7E0..0x1F7FF || it in 0x1F90C..0x1F9FF || it in 0x1FA70..0x1FAFF
        }) 2 else 1

    /** The characters of [word] as a person sees them. */
    private fun clusters(word: String): List<String> {
        val breaks = java.text.BreakIterator.getCharacterInstance().apply { setText(word) }
        val all = ArrayList<String>()
        var from = breaks.first()
        while (true) {
            val to = breaks.next()
            if (to == java.text.BreakIterator.DONE) return all
            all += word.substring(from, to)
            from = to
        }
    }

    private fun bytes(text: CharSequence) = text.toString().encodeToByteArray().size

    /** The name of a task: its first line, cut at a word where it is long. */
    fun of(task: String): String {
        val line = task.split('\n', '\r', '\u2028', '\u2029').firstOrNull(String::isNotBlank).orEmpty()
            .filter { it.isWhitespace() || !it.isISOControl() && it !in '\u202A'..'\u202E' && it !in '\u2066'..'\u2069' }
        val all = line.split(Regex("\\s+")).filter(String::isNotEmpty)
        val title = StringBuilder()
        var columns = 0
        for ((at, word) in all.withIndex()) {
            val before = title.length
            if (before > 0) {
                title.append(' ')
                columns++
            }
            val long = clusters(word).any { cluster ->
                columns += width(cluster)
                (columns > 36 || bytes(title) + bytes(cluster) > 58).also { if (!it) title.append(cluster) }
            }
            if (long) {
                if (before > 0) title.setLength(before)
                return named(shortened(title.toString()))
            }
            // The first sentence names the work, what follows explains it.
            if (before > 0 && ends(word) && all.getOrNull(at + 1)?.first()?.isUpperCase() == true) break
        }
        return named(ended(title.toString()))
    }

    /** What stays of a name that had to be cut. */
    private fun shortened(cut: String): String {
        // It does not end inside what stood in brackets.
        val open = opened(cut)
        var title = ended(if (open >= 0 && ' ' in cut.substring(0, open)) cut.substring(0, open) else cut)
        // A name cut after "for the" reads as if it went on.
        while (true) {
            val space = title.lastIndexOf(' ')
            if (space < 0 || ' ' !in title.substring(0, space) || title.substring(space + 1).lowercase() !in leading) return title
            title = ended(title.substring(0, space))
        }
    }

    private fun named(title: String): String {
        val whole = if (ends(title.substringAfterLast(' '))) title.trimEnd('.') else title
        return if (whole.any(Char::isLetterOrDigit)) whole else "Task"
    }

    /** What work is called for which nothing was written. */
    private const val PLAIN = "Workspace"

    /** What work is called before its computer says so. */
    fun before(words: String) = if (words.isBlank()) PLAIN else of(words)

    /** The names to try for new work, one after the other, until one is free: [used] ones, in small letters, are left out. A branch stays when
     * its workspace goes, and the list does not know of it: past the first few they lie further and further apart. */
    fun tries(words: String, used: Set<String>): List<String> {
        val base = before(words)
        val names = ArrayList<String>()
        var number = 1
        while (names.size < 20) {
            val name = if (number == 1 && words.isNotBlank()) base else "$base $number"
            if (name.lowercase() !in used) names += name
            number += if (names.size < 4) 1 else number
        }
        return names
    }
}
