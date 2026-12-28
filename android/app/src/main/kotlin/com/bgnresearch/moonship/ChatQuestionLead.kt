package com.bgnresearch.moonship

/** A question that came in one piece with what explains it ("Which store should I use? SQLite is there already, but …"), taken apart: what is asked, and
 * the [rest] that stands under it in plain words. */
internal data class QuestionLead(val asks: String, val rest: String) {
    companion object {
        /** As many letters as what is asked has at most; a longer one is no line to begin with. */
        private const val MOST = 160
        /** Marks that reach from what is asked into what follows it: taken apart, neither half would read as it was meant. */
        private const val MARKS = "`$[]*_<>|~"
        private val LISTED = Regex("^(?:#|[-+]\\s|\\d+[.)]\\s)")
        private val OPEN = Regex("[(（][^)）]*$")
        private val ADDRESS = Regex("://\\S*$")
        /** The line under a title, as Markdown knows one. */
        private val UNDERLINE = Regex("^\\s*(?:=+|-+)\\s*(?:\\n|$)")
        private const val CLOSES = "?？!！」』”’）)"

        /** None where [asked] does not begin with a plain question, or has nothing after it but another one. */
        fun of(asked: String): QuestionLead? {
            val text = asked.trim()
            val end = end(text) ?: return null
            val asks = text.substring(0, end)
            if (asks.any { it in MARKS } || LISTED.containsMatchIn(asks) || OPEN.containsMatchIn(asks) || ADDRESS.containsMatchIn(asks)) return null
            // What it goes on with keeps the blanks its own first line begins with, for those of code say something.
            val rest = text.substring(end).let { after -> after.indexOfFirst { it !in " \t" }.let { at -> if (after[at] in "\r\n") lines(after) else after.substring(at) } }
            if (UNDERLINE.containsMatchIn(rest) || '\n' !in rest.trim() && rest.trim().last().let { it == '?' || it == '？' }) return null
            return QuestionLead(asks, rest)
        }

        /** Behind the first mark of a question that ends a word on the first line, where something follows it. */
        private fun end(text: String): Int? {
            for (at in 1 until minOf(text.length, MOST + 1)) {
                if (text[at] == '\n') return null
                if (text[at] != '?' && text[at] != '？' || text[at - 1].isWhitespace() || text[at - 1] == '\\') continue
                val next = text.getOrNull(at + 1) ?: return null
                // A wide mark has its own room behind it: the words go on right there.
                if (next.isWhitespace() || text[at] == '？' && next !in CLOSES) return at + 1
            }
            return null
        }

        /** What stands behind the breaks that [after] begins with. */
        private fun lines(after: String): String {
            var from = 0
            for (at in after.indices) if (after[at] == '\n') from = at + 1 else if (!after[at].isWhitespace()) break
            return after.substring(from)
        }
    }
}
