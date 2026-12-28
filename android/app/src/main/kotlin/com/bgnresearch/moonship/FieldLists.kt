package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.ui.text.TextRange

// Lists in words that are being written, read as Markdown, as who gets them reads them: a Return goes on with the next item's sign, or lifts an empty item one level and leaves the list from the
// outermost, and the numbers that follow go by what became of them. In a block of code it begins a line set in as the one before. The window has the same (`app/multiline/lists.rs`, `code.rs`).
//
// The rules and their cases are those of T3 Code's composer, under the MIT License: see LICENSE-T3CODE.

/** A piece of a text that becomes another, and where the caret stands after that. */
internal data class TextEdit(val from: Int, val to: Int, val text: String, val caret: Int)

internal object FieldLists {
    /** The most digits a number of a list has, and the highest it says. */
    private const val DIGITS = 9
    private const val HIGHEST = 999_999_999L

    /** What an item begins with: the blanks before its sign, its number where it has one, the sign, and whether a box stands behind it: "3. [ ]", "- ". */
    private data class Sign(val setIn: String, val digits: String?, val mark: Char, val boxed: Boolean) {
        val width get() = wide(setIn, 0)
        /** What the next item begins with: a task is still to be done. */
        fun next() = setIn + digits?.let(::after).orEmpty() + mark + " " + if (boxed) "[ ] " else ""
    }

    private class Item(val sign: Sign, /** A blank stands behind the sign: "-" alone is none yet. */ val spaced: Boolean, /** Where its words begin in its line. */ val words: Int,
        /** The column that what belongs to it is set in to. */ val column: Int)

    private fun blanks(text: String) = text.substring(0, text.length - text.trimStart(' ', '\t').length)

    /** How many columns the blanks at the head of [text] take, from a column on: a tab goes to the next that four divides. */
    private fun wide(text: String, from: Int): Int {
        var column = from
        for (letter in text) when (letter) {
            ' ' -> column++
            '\t' -> column += 4 - column % 4
            else -> break
        }
        return column - from
    }

    /** The line that [at] is in, without its break. */
    private fun lineAt(text: String, at: Int): Pair<Int, Int> = text.lastIndexOf('\n', at - 1) + 1 to text.indexOf('\n', at).let { if (it < 0) text.length else it }

    /** The box of a task at the head of [text], with the blanks behind it: how long both are, and whether there are such. */
    private fun boxed(text: String): Pair<Int, Boolean>? {
        val behind = listOf("[ ]", "[x]", "[X]").firstOrNull(text::startsWith)?.let(text::removePrefix) ?: return null
        val space = blanks(behind)
        return (3 + space.length to space.isNotEmpty()).takeIf { space.isNotEmpty() || behind.isEmpty() }
    }

    /** Whether [line] is a rule across the text, as "* * *" is. */
    private fun rule(line: String): Boolean {
        val signs = line.filter { it != ' ' && it != '\t' }
        return signs.length > 2 && signs[0] in "-*_" && signs.all { it == signs[0] }
    }

    /** What a [line] that is an item of a list begins with. */
    private fun item(line: String): Item? {
        val setIn = blanks(line)
        val rest = line.substring(setIn.length)
        val digits = rest.indexOfFirst { it !in '0'..'9' }.let { if (it < 0) rest.length else it }
        val sign = if (digits in 1..DIGITS) digits + 1 else 1
        val last = rest.getOrNull(sign - 1) ?: return null
        if (last !in (if (sign > 1) ".)" else "-*+") || rule(line)) return null
        val behind = rest.substring(sign)
        val space = blanks(behind)
        if (space.isEmpty() && behind.isNotEmpty()) return null
        // Up to four columns are the room before its words. More are words set in as code is, and a box in them is no task's.
        val at = wide(setIn, 0) + sign
        val room = wide(space, at)
        val task = if (space.isEmpty() || sign == 1 && room > 4) null else boxed(behind.substring(space.length))
        return Item(Sign(setIn, if (sign > 1) rest.substring(0, digits) else null, last, task != null), task?.second ?: space.isNotEmpty(), setIn.length + sign + space.length + (task?.first ?: 0),
            at + if (room in 1..4) room else 1)
    }

    /** The number after this one, with as many digits at least: "10" follows "09". After the highest there is none. */
    private fun after(digits: String): String = (number(digits) + 1).toString().padStart(digits.length, '0').let { if (it.length <= DIGITS) it else digits }
    private fun number(digits: String) = digits.toLongOrNull() ?: 0

    /** The sign of the item that one set in as [sign] belongs to, looked for over the line that begins at [start], as far as its list goes: a line of more words, set in under its item, is the item's. */
    private fun parent(text: String, start: Int, sign: Sign): Sign? {
        var from = start
        while (from > 0) {
            val (begins, ends) = lineAt(text, from - 1)
            from = begins
            val line = text.substring(begins, ends)
            val over = item(line)
            if (over != null) { if (over.sign.width < sign.width) return over.sign } else if (line.isBlank() || line[0] != ' ' && line[0] != '\t') return null
        }
        return null
    }

    /** An item whose number or place changed, and with it the column of what is under it: how far that moves, and the blanks it had and has. */
    private class Over(val column: Int, val by: Int, val from: String, val to: String)

    /** The text behind [end], the end of an item's line, with the numbers of the items that follow it counted from [first] on, and what is under them set in as they are: as far as it changes, and what
     * it is then. The list ends at an empty line, at one that is set in less, and at another kind of sign. Those that are under another item now begin their words at its [column]. */
    private fun counted(text: String, end: Int, sign: Sign, first: Long, column: Int = 0): Pair<Int, String>? {
        if (sign.digits == null) return null
        val base = sign.width
        var room: Int? = null
        val out = StringBuilder()
        var touched = false
        val over = ArrayList<Over>()
        // The items moved so far that the next line could be under, by the blanks each had and has.
        val open = ArrayList<Pair<String, String>>()
        var next = first
        var at = end
        var copied = end
        while (at < text.length && next <= HIGHEST) {
            val (start, stop) = lineAt(text, at + 1)
            at = stop
            val line = text.substring(start, stop)
            val width = wide(line, 0)
            if (line.isBlank() || width < base) break
            while (over.isNotEmpty() && over.last().column > width) over.removeAt(over.lastIndex)
            if (width > base) {
                // One under the lifted item that does not reach its words would take the items after it, set in to them, for its own.
                if (width < column && room == null) room = 0
                if (over.isEmpty()) continue
                val setIn = blanks(line)
                // It is under the item whose blanks it begins with, and takes that one's new ones for them.
                val nearest = over.indexOfLast { setIn.startsWith(it.from) }
                var to = setIn
                if (nearest >= 0) {
                    while (over.lastIndex > nearest) over.removeAt(over.lastIndex)
                    to = over[nearest].to + " ".repeat((width + over[nearest].by - wide(over[nearest].to, 0)).coerceAtLeast(0))
                }
                // One that stood beside another by a tab stays beside it.
                while (open.isNotEmpty()) {
                    val (from, now) = open.last()
                    if (setIn != from && setIn.startsWith(from)) break
                    if (to.startsWith(now)) to = now
                    open.removeAt(open.lastIndex)
                }
                touched = true
                out.append(text, copied, start).append(to)
                copied = start + setIn.length
                val child = item(line) ?: continue
                open += setIn to to
                if (nearest >= 0) item(to + line.substring(setIn.length))?.let { over += Over(child.column, it.column - child.column, setIn, to) }
                continue
            }
            val found = item(line)?.takeIf { it.sign.digits != null && it.sign.mark == sign.mark } ?: break
            val setIn = found.sign.setIn
            val digits = found.sign.digits.orEmpty()
            val behind = start + setIn.length + digits.length
            val more = room ?: (column - base).coerceAtLeast(0).also { room = it }
            // The room must not set it in under a line it was never under.
            val padded = setIn + " ".repeat(more)
            val to = if (open.any { padded.startsWith(it.second) }) setIn else padded
            open.clear()
            val counts = next.toString().let { if (digits.startsWith('0')) it.padStart(digits.length, '0') else it }
            if (to != setIn || counts != digits) {
                touched = true
                out.append(text, copied, start).append(to).append(counts)
                copied = behind
                if (to != setIn) over += Over(base + 1, more, setIn, to)
                if (more > 0 || counts.length != digits.length) {
                    val by = item(to + counts + text.substring(behind, at))?.let { it.column - found.column } ?: 0
                    if (more > 0 || by != 0) over += Over(found.column, by, setIn, to)
                }
            }
            next++
        }
        return if (touched) copied to out.toString() else null
    }

    /** What a Return at [at] makes of a text there, where that is in the words of an item, right behind its sign, or in a block of code. */
    fun goesOn(text: String, at: Int): TextEdit? {
        val (from, to) = lineAt(text, at)
        if (inCode(text, at)) return blanks(text.substring(from, at)).takeIf { it.isNotEmpty() }?.let { TextEdit(at, at, "\n" + it, at + 1 + it.length) }
        val found = item(text.substring(from, to))?.takeIf { it.spaced } ?: return null
        val words = from + found.words
        if (at < words) return null
        val sign = found.sign
        if (text.substring(words, to).isBlank()) {
            val parent = parent(text, from, sign)
            val becomes = parent?.next().orEmpty()
            val end = maxOf(at, words)
            val later = parent?.digits?.let { counted(text, to, parent, number(it) + 2) }
            // Its later neighbours are under it now, and begin at one again.
            val left = item(becomes + text.substring(end, to))?.let { counted(text, to, sign, 1, it.column) }
            val rest = if (left != null && later != null) later.first to left.second + later.second.drop(left.first - to) else left ?: later
            return if (rest == null) TextEdit(from, end, becomes, from + becomes.length)
                else TextEdit(from, rest.first, becomes + text.substring(end, to) + rest.second, from + becomes.length)
        }
        // Right before the words of a task that is done, the new item is the one above: the tick goes along with the words.
        val tick = text.substring(from, at).trimEnd(' ', '\t')
        val ticked = if (at == words && (tick.endsWith("[x]") || tick.endsWith("[X]"))) from + tick.length - 3 else null
        val start = ticked ?: at
        val new = if (ticked == null) "\n" + sign.next()
            else "[ ]" + text.substring(ticked + 3, at) + "\n" + sign.next().replace("[ ]", text.substring(ticked, ticked + 3))
        val rest = sign.digits?.let { counted(text, to, sign, number(it) + 2) }
        return if (rest == null) TextEdit(start, at, new, start + new.length) else TextEdit(start, rest.first, new + text.substring(at, to) + rest.second, start + new.length)
    }

    /** The row that opens a block of code: its ticks or tildes, how far they are set in, and how far the words are of the item of a list it is in. */
    private class Row(val sign: Char, val long: Int, val column: Int, val item: Int)

    private fun row(text: String): Pair<Char, Int>? {
        val sign = text.firstOrNull()?.takeIf { it == '`' || it == '~' } ?: return null
        return (sign to text.length - text.trimStart(sign).length).takeIf { it.second > 2 }
    }

    /** Whether what is written at [at] is code: its line lies between two rows of ticks, or of tildes, or after one that nothing closes yet. */
    fun inCode(text: String, at: Int): Boolean {
        if ("```" !in text && "~~~" !in text) return false
        var code = false
        lines(text) { _, end, here ->
            if (at <= end) code = here
            at > end
        }
        return code
    }

    /** Each line of [text], where it begins, where it ends, and whether it is code, as long as [goes] says so. The rows that open and close a block are none of it. */
    fun lines(text: String, goes: (Int, Int, Boolean) -> Boolean) {
        var open: Row? = null
        var item = 0
        var start = 0
        while (true) {
            val (_, end) = lineAt(text, start)
            val line = text.substring(start, end)
            val setIn = wide(line, 0)
            val here = open
            // One in an item of a list ends with the item.
            val code = here != null && (line.isBlank() || setIn >= here.item)
            if (here != null && code) {
                val bare = line.trim(' ', '\t').let { words -> row(words)?.takeIf { it.second == words.length } }
                val closes = bare != null && bare.first == here.sign && bare.second >= here.long && setIn <= maxOf(here.column, here.item + 3)
                if (!goes(start, end, !closes)) return
                if (closes) open = null
            } else {
                if (!goes(start, end, false)) return
                // It may stand behind the sign of an item.
                val there = item(line)?.column
                var words = line.trimStart(' ', '\t')
                var column = setIn
                if (there != null) {
                    words = words.dropWhile { it != ' ' && it != '\t' }.trimStart(' ', '\t')
                    item = there
                    column = there
                } else if (line.isNotBlank() && setIn < item) item = 0
                // Ticks that end in the same line are code in the words, and what is set in by four is code whatever it says.
                open = row(words)?.takeIf { (sign, long) -> column < item + 4 && !(sign == '`' && '`' in words.drop(long)) }?.let { (sign, long) -> Row(sign, long, column, item) }
            }
            start = end + 1
            if (start > text.length) return
        }
    }
}

/** Where a Return was written by this change, and nothing else but what the keyboard mended of the word before it, and that was in a list, the list goes on. One Undo takes back both. */
internal fun TextFieldBuffer.goOnInList() {
    val caret = selection.min
    if (!selection.collapsed || caret == 0 || charAt(caret - 1) != '\n' || length > LONGEST) return
    val now = asCharSequence().toString()
    val was = originalText
    val behind = now.length - caret
    if (was.length < behind || !was.endsWith(now.substring(caret))) return
    val (before, head) = was.substring(0, was.length - behind) to now.substring(0, caret - 1)
    val same = before.commonPrefixWith(head).length
    if (before.drop(same).any(Char::isWhitespace) || head.drop(same).any(Char::isWhitespace)) return
    // Where no word stood before the caret a keyboard has none to mend: a whole word that comes with its break was pasted.
    if (head.length > same && (before.length == same && before.lastOrNull()?.isWhitespace() != false)) return
    val edit = FieldLists.goesOn(head + now.substring(caret), caret - 1) ?: return
    replace(edit.from, edit.to + 1, edit.text)
    selection = TextRange(edit.caret)
}

/** A text longer than this is none that somebody writes a list in. */
private const val LONGEST = 100_000
