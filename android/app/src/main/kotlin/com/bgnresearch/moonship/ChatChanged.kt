package com.bgnresearch.moonship

import java.text.BreakIterator
import java.util.Locale

/** A change as a step of a chat shows it: its [files], the places in each that are told, and their lines, each with the number it has there, the colours of its words and what
 * changed within it. It has [count] lines in all, of which [more] are not among these. */
internal class ChatChanged private constructor(val files: List<File>, val count: Int, val more: Int) {
    /** [number]: of one that was taken out the number it had, of any other the one it has now; none where only its words are known. [text]: as it is seen, with four blanks for a tab
     * and by its name what is not seen or turns the text around. */
    class Line(val tone: Tone, val number: Int?, val text: String) {
        /** What came or went of it, where the line in its place before is much the same. */
        var part: IntRange? = null
            internal set
        var tones: List<CodeToken> = emptyList()
            internal set
    }

    /** Lines that follow one another in a file. [name]: what an agent called the place that knows no numbers. */
    class Place(val name: String, val lines: List<Line>) {
        /** The same in as many texts as it needs: none of them is endless. */
        val texts: List<List<Line>> = lines.chunked(TEXT)
    }

    /** [path]: where it is; empty where the change does not say. [was]: where it was before it moved. */
    class File(val path: String, val was: String?, val gone: Boolean, val places: List<Place>) {
        /** Where in it one sees first what changed. */
        val first: Int? = places.flatMap { it.lines }.let { lines -> (lines.firstOrNull { it.tone == Tone.Added } ?: lines.firstOrNull { it.tone == Tone.Same })?.number }
    }

    /** How many signs the longest of its numbers has. */
    val digits: Int = files.maxOfOrNull { file -> file.places.maxOfOrNull { place -> place.lines.maxOfOrNull { it.number ?: 0 } ?: 0 } ?: 0 }?.takeIf { it > 0 }?.toString()?.length ?: 0

    private class Builds(val path: String, val was: String?, val gone: Boolean) {
        val places = ArrayList<Pair<String, ArrayList<Line>>>()
    }

    companion object {
        /** So many lines of a change stand in the conversation; what is longer is read in Changes. */
        const val MOST = 400
        private const val TEXT = 40

        /** Those that were read last: what is drawn again is not read again. */
        private val read = object : LinkedHashMap<String, ChatChanged>(32, .75f, true) {
            override fun removeEldestEntry(eldest: Map.Entry<String, ChatChanged>) = size > 24
        }

        fun of(diff: String): ChatChanged = read.getOrPut(diff) { read(diff, MOST) }

        /** The unified [diff] of one file or of several, up to so many of its lines. */
        fun read(diff: String, most: Int): ChatChanged {
            val files = ArrayList<Builds>()
            var count = 0
            var old: Int? = null
            var new: Int? = null
            fun begins(file: Builds) {
                files += file
                old = null
                new = null
            }
            for (line in changeLines(diff)) when (line.tone) {
                Tone.File, Tone.Gone -> begins(Builds(line.path, line.was, line.tone == Tone.Gone))
                Tone.Place -> {
                    if (files.isEmpty()) begins(Builds("", null, false))
                    val starts = STARTS.find(line.text)?.destructured
                    old = starts?.component1()?.toIntOrNull()
                    new = starts?.component2()?.toIntOrNull()
                    files.last().places += (if (starts == null) visible(line.text.removePrefix("@@").removeSuffix("@@").trim(), breaks = false) else "") to ArrayList()
                }
                // That a file has no break at its end is no line of it.
                Tone.Note -> Unit
                Tone.Same, Tone.Added, Tone.Removed -> if (!line.git) {
                    if (count++ < most) {
                        if (files.isEmpty()) begins(Builds("", null, false))
                        val file = files.last()
                        if (file.places.isEmpty()) file.places += "" to ArrayList()
                        file.places.last().second += Line(line.tone, if (line.tone == Tone.Removed) old else new, seen(line.text))
                    }
                    if (line.tone != Tone.Added) old = old?.plus(1)
                    if (line.tone != Tone.Removed) new = new?.plus(1)
                }
            }
            return ChatChanged(files.map { file ->
                File(file.path, file.was, file.gone, file.places.filter { it.second.isNotEmpty() }.map { (name, lines) ->
                    compare(lines)
                    color(lines, file.path)
                    Place(name, lines)
                })
            }, count, (count - most).coerceAtLeast(0))
        }

        private val STARTS = Regex("^@@ -(\\d+)(?:,\\d+)? \\+(\\d+)(?:,\\d+)? @@")

        /** A line as it is seen. One of Windows ends with half of a break. */
        private fun seen(line: String): String = if (line.all { it in ' '..'~' }) line else visible(tabbed(line.removeSuffix("\r")), breaks = false)

        /** Its lines with their signs, as they are copied. */
        fun copied(diff: String): String = changeLines(diff).filter { !it.git && (it.tone == Tone.Same || it.tone == Tone.Added || it.tone == Tone.Removed) }.joinToString("\n") { it.words }

        /** Marks what changed within lines that came in the place of others: each with the one at its own place among those that went. */
        private fun compare(lines: List<Line>) {
            var at = 0
            while (at < lines.size) {
                if (lines[at].tone != Tone.Removed) { at++; continue }
                val came = (at until lines.size).firstOrNull { lines[it].tone != Tone.Removed } ?: lines.size
                val end = (came until lines.size).firstOrNull { lines[it].tone != Tone.Added } ?: lines.size
                for (n in 0 until minOf(came - at, end - came)) {
                    val (gone, new) = difference(lines[at + n].text, lines[came + n].text)
                    lines[at + n].part = gone
                    lines[came + n].part = new
                }
                at = end
            }
        }

        /** The colours of each line, read in all of its own side: what a line before it began goes on in it. */
        private fun color(lines: List<Line>, path: String) {
            for (side in listOf(Tone.Removed, Tone.Added)) {
                if (side == Tone.Removed && lines.none { it.tone == side }) continue
                val own = lines.filter { it.tone == Tone.Same || it.tone == side }
                val tokens = ProjectSyntax.tokens(path, own.joinToString("\n") { it.text })
                if (tokens.isEmpty()) continue
                var from = 0
                var next = 0
                for (line in own) {
                    val end = from + line.text.length
                    while (next < tokens.size && tokens[next].end <= from) next++
                    if (side == Tone.Added || line.tone == side) line.tones = buildList {
                        var at = next
                        while (at < tokens.size && tokens[at].start < end) {
                            val token = tokens[at++]
                            add(CodeToken(maxOf(token.start, from) - from, minOf(token.end, end) - from, token.tone))
                        }
                    }
                    from = end + 1
                }
            }
        }
    }
}

/** What changed between two lines that have at least a third of their letters in common: the smallest part of each, no sign of either cut in two; none where that says nothing. The
 * rule is the window's, `difference` in app/changes/rows.rs. */
internal fun difference(old: String, new: String): Pair<IntRange?, IntRange?> {
    if (old.length + new.length > 8_192 || old == new) return null to null
    val a = edges(old)
    val b = edges(new)
    fun same(one: Int, other: Int): Boolean {
        val long = a[one + 1] - a[one]
        return long == b[other + 1] - b[other] && old.regionMatches(a[one], new, b[other], long)
    }
    val (many, others) = a.lastIndex to b.lastIndex
    var first = 0
    while (first < many && first < others && same(first, first)) first++
    var last = 0
    while (last < many - first && last < others - first && same(many - 1 - last, others - 1 - last)) last++
    val before = a[first]
    val after = old.length - a[many - last]
    fun letters(text: String, from: Int = 0, to: Int = text.length): Int = text.codePoints(from, to).count { !Character.isWhitespace(it) }
    if ((letters(old, 0, before) + letters(old, old.length - after)) * 3 < maxOf(letters(old), letters(new))) return null to null
    fun part(text: String) = (before until text.length - after).takeIf { !it.isEmpty() }
    return part(old) to part(new)
}

private fun String.codePoints(from: Int, to: Int): List<Int> {
    val all = ArrayList<Int>(to - from)
    var at = from
    while (at < to) {
        val point = codePointAt(at)
        all += point
        at += Character.charCount(point)
    }
    return all
}

/** Where each sign of [text] begins, one with what is joined to it, and after them its end. */
private fun edges(text: String): IntArray {
    if (text.all { it in ' '..'~' }) return IntArray(text.length + 1) { it }
    val signs = BreakIterator.getCharacterInstance(Locale.ROOT).apply { setText(text) }
    val all = ArrayList<Int>()
    var at = signs.first()
    while (at != BreakIterator.DONE) {
        all += at
        at = signs.next()
    }
    return all.toIntArray()
}
