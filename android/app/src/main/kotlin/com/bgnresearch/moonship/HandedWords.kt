package com.bgnresearch.moonship

/** Words that left their field for a Terminal, and of which the computer has not said yet that it has them. The field is empty by then,
 * so they are kept here until that word comes. Where the connection ends first they are given back, in front of what was written since.
 * They may have arrived even then, so nothing here is ever sent again by itself. */
internal class HandedWords {
    /** One text, on its way in as many [writes] as it took. */
    class Handed(val text: String) {
        var writes = 0
        /** The connection ended with it while it was still being handed over: it never left its field. */
        var lost = false
    }

    private val waiting = mutableListOf<Handed>()

    fun hand(text: String) = Handed(text).also { waiting += it }

    /** The computer has one more write of [words]; true once it has them all. */
    fun arrived(words: Handed): Boolean = --words.writes <= 0 && forget(words)

    /** Nobody waits for [words] any more: they arrived, or never left. */
    fun forget(words: Handed): Boolean = waiting.removeAll { it === words }

    /** [draft] with all that is on its way before it, each on a line of its own: how it is saved, for the app can end meanwhile. */
    fun before(draft: String): String = (waiting.map { it.text } + draft).filter(String::isNotEmpty)
        .reduceOrNull { all, next -> if (all.endsWith('\n')) all + next else all + "\n" + next }.orEmpty()

    /** All of it back in front of [draft]; null where nothing was on its way. What goes on one connection is lost together. */
    fun back(draft: String): String? = if (waiting.isEmpty()) null else before(draft).also { waiting.clear() }
}
