package com.bgnresearch.moonship

import kotlin.LazyThreadSafetyMode.NONE

/** The Markdown of a chat, read as every Moonship client reads it: the rules
 * are those of `crates/moonship/tests/markdown/cases.json`, whose cases the
 * tests run. Nothing here is drawn; [ChatText] draws what this gives. */
internal data class MdSpan(
    val text: String,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val strike: Boolean = false,
    val code: Boolean = false,
    /** "" while its target is still being written. */
    val link: String? = null,
) {
    fun sameStyle(other: MdSpan) =
        bold == other.bold && italic == other.italic && strike == other.strike && code == other.code && link == other.link
}

internal sealed interface MdBlock {
    data class Paragraph(val spans: List<MdSpan>) : MdBlock
    data class Heading(val level: Int, val spans: List<MdSpan>) : MdBlock
    data class Code(val lang: String, val text: String) : MdBlock
    data class Quote(val blocks: List<MdBlock>) : MdBlock
    data class Listing(val ordered: Boolean, val start: Int, val items: List<Item>) : MdBlock
    data class Item(val check: Boolean?, val blocks: List<MdBlock>)
    data object Rule : MdBlock
    data class Table(val align: List<String>, val head: List<List<MdSpan>>, val rows: List<List<List<MdSpan>>>) : MdBlock
}

/** On which lines of the text a block was written, or an item of a list: the first and the last, counted from 1 in the whole text, wherever it is.
 * A blank line is no block's, and one at an item's end not the item's. */
internal data class MdPlace(
    val from: Int,
    val to: Int,
    /** Those of the blocks in a quote, or in an item. */
    val blocks: List<MdPlace> = emptyList(),
    /** Those of a list's items. */
    val items: List<MdPlace> = emptyList(),
) {
    val lines get() = from..to
}

internal object ChatMarkdown {
    /** [open]: the text still streams, so its end is read as what it will most likely be. */
    fun read(markdown: String, open: Boolean = false): List<MdBlock> = placed(markdown, open).first

    /** The lines of a text, as they are counted and quoted. */
    fun lines(markdown: String): List<String> = markdown.split('\n').map { it.removeSuffix("\r") }

    /** Its blocks, and for each of them its place in the text. */
    fun placed(markdown: String, open: Boolean = false): Pair<List<MdBlock>, List<MdPlace>> {
        val lines = lines(markdown).toMutableList()
        if (lines.isNotEmpty() && lines.last().isEmpty()) lines.removeAt(lines.lastIndex)
        if (open && lines.isNotEmpty()) {
            // A mark of a fence, list, rule or emphasis being typed is not drawn yet.
            val last = lines.last().trim()
            if (last.length in 1..2 && last.all { it in "`~-*_+=" }) lines.removeAt(lines.lastIndex)
        }
        val all = Blocks(lines, open, 0)
        return all.read() to all.places
    }

    /** Quotes and lists nest at most this deep together, spans too: a deeper mark is text. */
    const val DEEPEST = 8

    /** Columns of leading space, a tab reaching the next multiple of four. */
    internal fun indent(line: String): Int {
        var columns = 0
        for (c in line) {
            columns = when (c) {
                ' ' -> columns + 1
                '\t' -> columns + 4 - columns % 4
                else -> return columns
            }
        }
        return columns
    }

    /** The line without up to [columns] of its leading space; a tab cut in two leaves spaces. */
    internal fun dedent(line: String, columns: Int): String {
        var at = 0
        var column = 0
        while (at < line.length && column < columns) {
            when (line[at]) {
                ' ' -> { column++; at++ }
                '\t' -> {
                    val next = column + 4 - column % 4
                    if (next > columns) return " ".repeat(next - columns) + line.substring(at + 1)
                    column = next
                    at++
                }
                else -> break
            }
        }
        return line.substring(at)
    }

    internal fun blank(line: String) = line.isBlank()
}

/** A cell under a table's head, and what stands between < and > where that is a link. */
private val DASHES = Regex(":?-+:?")
private val ADDRESS = Regex("[A-Za-z][A-Za-z0-9+.-]{1,31}:[^\\s<>]+")

/** The cells that rows shorter than their table's head are given, all together: rows past that are text. */
private const val MOST_GIVEN = 10_000

/** Blocks of [lines]; when [open], only the end of the last one is open. [depth]
 * quotes and lists hold them; at the deepest their marks are text. So many lines of the text are [above] these. */
private class Blocks(val lines: List<String>, val open: Boolean, val depth: Int, private val above: Int = 0) {
    private val nests = depth < ChatMarkdown.DEEPEST
    private val n = lines.size
    private val out = ArrayList<MdBlock>()

    fun read(): List<MdBlock> {
        var i = 0
        while (i < n) {
            val line = lines[i]
            if (ChatMarkdown.blank(line)) { i++; continue }
            inside = null
            val next = block(i)
            places.add(inside ?: MdPlace(above + i + 1, above + next))
            i = next
        }
        return out
    }

    /** Where each of them was written. */
    val places = ArrayList<MdPlace>()
    /** The place of the one that is read, where that holds others. */
    private var inside: MdPlace? = null

    private fun isLastLine(i: Int) = open && i == n - 1

    /** Reads the block that starts at [i]; returns the line after it. */
    private fun block(i: Int): Int {
        val line = lines[i]
        val indent = ChatMarkdown.indent(line)
        if (indent <= 3) {
            val text = ChatMarkdown.dedent(line, indent)
            fence(text)?.let { return code(i, indent, it) }
            heading(text)?.let { (level, words) ->
                out.add(MdBlock.Heading(level, inline(words, isLastLine(i))))
                return i + 1
            }
            if (rule(text)) { out.add(MdBlock.Rule); return i + 1 }
            if (nests && text.startsWith(">")) return quote(i)
            if (nests) mark(line)?.let { return list(i, it) }
            if (tableAt(i)) return table(i)
            if (openHead(i)) return openTable(i)
        }
        return paragraph(i)
    }

    private fun paragraph(start: Int): Int {
        var j = start + 1
        while (j < n && !ChatMarkdown.blank(lines[j]) && !interrupts(j)) j++
        val text = (start until j).joinToString("\n") { lines[it].trim() }
        out.add(MdBlock.Paragraph(inline(text, open && j == n)))
        return j
    }

    /** Whether line [j] starts a block that ends a paragraph. */
    private fun interrupts(j: Int): Boolean {
        val line = lines[j]
        val indent = ChatMarkdown.indent(line)
        if (indent > 3) return false
        val text = ChatMarkdown.dedent(line, indent)
        if (fence(text) != null || heading(text) != null || rule(text) || (nests && text.startsWith(">"))) return true
        if (nests) mark(line)?.let { m -> if (m.text && (!m.ordered || m.number == 1)) return true }
        return tableAt(j) || openHead(j)
    }

    // Fences.

    private class Fence(val char: Char, val length: Int, val lang: String)

    private fun fence(text: String): Fence? {
        val char = text.firstOrNull()?.takeIf { it == '`' || it == '~' } ?: return null
        val length = text.takeWhile { it == char }.length
        if (length < 3) return null
        val info = text.substring(length).trim()
        if (char == '`' && '`' in info) return null
        return Fence(char, length, info.split(' ', '\t').firstOrNull().orEmpty())
    }

    private fun closes(line: String, fence: Fence): Boolean {
        val text = line.trim()
        return text.length >= fence.length && text.all { it == fence.char }
    }

    private fun code(start: Int, indent: Int, fence: Fence): Int {
        var j = start + 1
        val body = ArrayList<String>()
        while (j < n && !closes(lines[j], fence)) {
            body.add(ChatMarkdown.dedent(lines[j], indent))
            j++
        }
        out.add(MdBlock.Code(fence.lang, body.joinToString("\n")))
        return if (j < n) j + 1 else j
    }

    private fun heading(text: String): Pair<Int, String>? {
        val level = text.takeWhile { it == '#' }.length
        if (level !in 1..6 || (text.length > level && text[level] != ' ' && text[level] != '\t')) return null
        var words = text.substring(level).trim()
        // A closing run of # after a space goes.
        val closing = words.takeLastWhile { it == '#' }
        if (closing.isNotEmpty()) {
            val before = words.dropLast(closing.length)
            if (before.isEmpty()) words = "" else if (before.last() == ' ' || before.last() == '\t') words = before.trimEnd()
        }
        return level to words
    }

    private fun rule(text: String): Boolean {
        val marks = text.filter { it != ' ' && it != '\t' }
        return marks.length >= 3 && marks[0] in "-*_" && marks.all { it == marks[0] }
    }

    // Quotes.

    private fun quote(start: Int): Int {
        var j = start
        val inner = ArrayList<String>()
        while (j < n) {
            val line = lines[j]
            val indent = ChatMarkdown.indent(line)
            if (indent > 3) break
            val text = ChatMarkdown.dedent(line, indent)
            if (!text.startsWith(">")) break
            val rest = text.substring(1)
            inner.add(if (rest.startsWith(" ")) rest.substring(1) else if (rest.startsWith("\t")) ChatMarkdown.dedent(rest, 1) else rest)
            j++
        }
        val held = Blocks(inner, open && j == n, depth + 1, above + start)
        out.add(MdBlock.Quote(held.read()))
        inside = MdPlace(above + start + 1, above + j, held.places)
        return j
    }

    // Lists.

    private class Mark(
        val ordered: Boolean,
        val number: Int,
        /** Columns before the mark, and where its content starts. */
        val at: Int,
        val content: Int,
        /** The first line's content, after a box. */
        val first: String,
        val check: Boolean?,
        val text: Boolean,
    )

    private fun mark(line: String): Mark? {
        val at = ChatMarkdown.indent(line)
        if (at > 3) return null
        val text = ChatMarkdown.dedent(line, at)
        if (rule(text)) return null
        var length: Int
        var ordered = false
        var number = 0
        when {
            text.isNotEmpty() && text[0] in "-*+" -> length = 1
            text.isNotEmpty() && text[0].isDigit() -> {
                val digits = text.takeWhile { it.isDigit() }
                if (digits.length > 9 || text.length <= digits.length || text[digits.length] !in ".)") return null
                ordered = true
                number = digits.toInt()
                length = digits.length + 1
            }
            else -> return null
        }
        val after = text.substring(length)
        if (after.isNotEmpty() && after[0] != ' ' && after[0] != '\t') return null
        val end = at + length
        var content: Int
        var first: String
        if (after.isBlank()) {
            content = end + 1
            first = ""
        } else {
            val spaces = columnsAfter(text, length, end)
            content = if (spaces in 1..4) end + spaces else end + 1
            first = if (spaces in 1..4) after.trimStart() else after.substring(1)
        }
        var check: Boolean? = null
        if (first.length >= 3 && first[0] == '[' && first[2] == ']' && first[1] in " xX" && (first.length == 3 || first[3] == ' ' || first[3] == '\t')) {
            check = first[1] != ' '
            first = first.substring(3).trimStart()
        }
        return Mark(ordered, number, at, content, first, check, first.isNotBlank())
    }

    /** Columns of space after the mark, counted from where it ends. */
    private fun columnsAfter(text: String, length: Int, end: Int): Int {
        var column = end
        for (c in text.substring(length)) {
            column = when (c) {
                ' ' -> column + 1
                '\t' -> column + 4 - column % 4
                else -> break
            }
        }
        return column - end
    }

    private fun startsBlock(line: String): Boolean {
        val indent = ChatMarkdown.indent(line)
        if (indent > 3) return false
        val text = ChatMarkdown.dedent(line, indent)
        return fence(text) != null || heading(text) != null || rule(text) || (nests && (text.startsWith(">") || mark(line) != null))
    }

    private fun list(start: Int, first: Mark): Int {
        val items = ArrayList<MdBlock.Item>()
        val placed = ArrayList<MdPlace>()
        var mark = first
        var i = start
        while (true) {
            val own = ArrayList<String>()
            own.add(mark.first)
            var j = i + 1
            var text = mark.text
            var blanks = 0
            while (j < n) {
                val line = lines[j]
                if (ChatMarkdown.blank(line)) { blanks++; j++; continue }
                val indent = ChatMarkdown.indent(line)
                if (indent >= mark.content) {
                    repeat(blanks) { own.add("") }
                    blanks = 0
                    own.add(ChatMarkdown.dedent(line, mark.content))
                    text = true
                    j++
                    continue
                }
                val other = mark(line)
                if (other != null && indent > mark.at && blanks == 0) {
                    // A mark further in than this one's own nests in it.
                    own.add(ChatMarkdown.dedent(line, indent))
                    text = other.text
                    j++
                    continue
                }
                if (blanks == 0 && text && other == null && !startsBlock(line) && !tableAt(j)) {
                    own.add(line.trim())
                    j++
                    continue
                }
                break
            }
            val last = j >= n
            val held = Blocks(own, open && last, depth + 1, above + i)
            items.add(MdBlock.Item(mark.check, held.read()))
            placed.add(MdPlace(above + i + 1, above + i + own.size, held.places))
            // The list goes on, past blank lines too, while the next mark is of the same kind.
            if (j < n) {
                val next = mark(lines[j])
                if (next != null && next.ordered == first.ordered && next.at <= 3) {
                    mark = next
                    i = j
                    continue
                }
            }
            // Blank lines that ended the list belong to nothing.
            out.add(MdBlock.Listing(first.ordered, first.number, items))
            inside = MdPlace(above + start + 1, placed.last().to, items = placed)
            return j
        }
    }

    // Tables.

    private fun cells(line: String): List<String> {
        var text = line.trim()
        if (text.startsWith("|")) text = text.substring(1)
        if (text.endsWith("|") && !text.endsWith("\\|")) text = text.dropLast(1)
        val cells = ArrayList<String>()
        val cell = StringBuilder()
        var at = 0
        while (at < text.length) {
            val c = text[at]
            if (c == '\\' && at + 1 < text.length && text[at + 1] == '|') {
                cell.append('|')
                at += 2
                continue
            }
            if (c == '|') {
                cells.add(cell.toString().trim())
                cell.clear()
            } else cell.append(c)
            at++
        }
        cells.add(cell.toString().trim())
        return cells
    }

    private fun hasPipe(line: String): Boolean {
        for (i in line.indices) if (line[i] == '|' && (i == 0 || line[i - 1] != '\\')) return true
        return false
    }

    private fun delimiter(line: String, count: Int): List<String>? {
        if (!hasPipe(line) && count > 1) return null
        val cells = cells(line)
        if (cells.size != count || cells.any { !DASHES.matches(it) }) return null
        return cells.map {
            when {
                it.startsWith(":") && it.endsWith(":") -> "center"
                it.endsWith(":") -> "right"
                it.startsWith(":") -> "left"
                else -> "none"
            }
        }
    }

    private fun tableAt(i: Int): Boolean {
        if (i + 1 >= n || ChatMarkdown.indent(lines[i]) > 3 || !hasPipe(lines[i])) return false
        return delimiter(lines[i + 1], cells(lines[i]).size) != null
    }

    private fun table(start: Int): Int {
        val head = cells(lines[start])
        val align = delimiter(lines[start + 1], head.size)!!
        val rows = ArrayList<List<List<MdSpan>>>()
        var given = 0
        var j = start + 2
        while (j < n && !ChatMarkdown.blank(lines[j]) && hasPipe(lines[j])) {
            val row = cells(lines[j])
            given += maxOf(0, head.size - row.size)
            if (given > MOST_GIVEN) break
            val lastRow = open && j == n - 1
            rows.add(head.indices.map { c ->
                val cell = row.getOrNull(c).orEmpty()
                inline(cell, lastRow && c == minOf(row.size, head.size) - 1)
            })
            j++
        }
        out.add(MdBlock.Table(align, head.map { inline(it, false) }, rows))
        return j
    }

    /** While it streams: a last line that starts with |, with or without a last
     * line of only | - : under it, is the head of a table with no rows yet. */
    private fun openHead(i: Int): Boolean {
        if (!open || ChatMarkdown.indent(lines[i]) > 3 || !lines[i].trimStart().startsWith("|")) return false
        if (i == n - 1) return true
        return i == n - 2 && lines[n - 1].isNotBlank() && lines[n - 1].trim().all { it in "|-: " }
    }

    private fun openTable(i: Int): Int {
        val head = cells(lines[i])
        out.add(MdBlock.Table(head.map { "none" }, head.map { inline(it, false) }, emptyList()))
        return n
    }

    private fun inline(text: String, open: Boolean) = Inline(text, open).read()
}

/** Where what begins at each letter of src[from, to) ends, [to] where it does not: found once for all of them,
 * from the last to the first, so that a text of many marks that close nothing is read in a time in step with its length. */
private class Ends(private val src: String, private val from: Int, private val to: Int) {
    /** A place for each letter, and [to] past the last. */
    inner class Places {
        private val places = IntArray(to - from + 2) { to }
        operator fun get(at: Int) = places[at - from]
        operator fun set(at: Int, place: Int) { places[at - from] = place }
    }

    private inline fun places(of: Places.(Int) -> Int) = Places().apply { for (at in to - 1 downTo from) this[at] = of(at) }

    /** At a backtick: past the code that it and those after it begin, or past these alone where no run of as many follows. */
    val code by lazy(NONE) {
        val code = Places()
        // The next run of each length.
        val next = HashMap<Int, Int>()
        var at = to
        while (at > from) {
            val past = at--
            if (src[at] != '`') continue
            while (at > from && src[at - 1] == '`') at--
            // A backslash takes the first of a run: the others begin one.
            for (first in at until past) code[first] = next[past - first]?.plus(past - first) ?: past
            next[past - at] = at
        }
        code
    }

    /** In a link's label: the ] that closes it, past brackets in it, code and what a backslash takes. */
    val label by lazy(NONE) {
        places { at ->
            when (src[at]) {
                ']' -> at
                '[' -> this[this[at + 1] + 1]
                '\\' -> this[at + 2]
                '`' -> this[code[at]]
                else -> this[at + 1]
            }
        }
    }

    /** In a link's target written bare: the space after it, or the ) it did not open. */
    val target by lazy(NONE) {
        places { at ->
            val close = this[at + 1]
            when {
                src[at] == '\\' -> this[at + 2]
                src[at] == ')' || src[at].isWhitespace() -> at
                src[at] == '(' && close < to && src[close] == ')' -> this[close + 1]
                else -> close
            }
        }
    }

    /** The next of these at or after each letter. */
    val angle by lazy(NONE) { nextOf { it == '>' || it == '\n' } }
    val quote by lazy(NONE) { nextOf { it == '\'' } }
    val quotes by lazy(NONE) { nextOf { it == '"' } }
    val round by lazy(NONE) { nextOf { it == ')' } }
    val written by lazy(NONE) { nextOf { it != ' ' && it != '\t' } }

    private inline fun nextOf(wanted: (Char) -> Boolean) = places { at -> if (wanted(src[at])) at else this[at + 1] }

    private val closers = HashMap<Pair<Char, Int>, Places>()

    /** In an emphasis of [run] marks [c]: the first later run of exactly as many after no space, else the start of the
     * last [run] marks of the first longer one. */
    fun closer(c: Char, run: Int) = closers.getOrPut(c to run) {
        val longer = Places()
        val exact = Places()
        var marks = 0
        for (at in to - 1 downTo from) {
            marks = if (src[at] == c) marks + 1 else 0
            val after = at + marks
            val closes = marks > 0 && at > from && !src[at - 1].isWhitespace() && (c != '_' || after == to || !src[after].isLetterOrDigit())
            val next = when (src[at]) {
                '\\' -> at + 2
                '`' -> code[at]
                c -> after
                else -> at + 1
            }
            exact[at] = if (closes && marks == run) at else exact[next]
            longer[at] = if (closes && marks > run && c != '~') after - run else longer[next]
        }
        for (at in from until to) if (exact[at] == to) exact[at] = longer[at]
        exact
    }
}

/** The spans of a block's text. */
private class Inline(val src: String, val open: Boolean) {
    private val out = ArrayList<MdSpan>()

    fun read(): List<MdSpan> {
        parse(0, src.length, Style(), links = true, depth = 0)
        return merge(out)
    }

    private data class Style(
        val bold: Boolean = false,
        val italic: Boolean = false,
        val strike: Boolean = false,
        val code: Boolean = false,
        val link: String? = null,
    )

    private fun emit(text: CharSequence, style: Style) {
        if (text.isEmpty()) return
        out.add(MdSpan(text.toString(), style.bold, style.italic, style.strike, style.code, style.link))
    }

    private fun isPunct(c: Char) = c.code in 33..47 || c.code in 58..64 || c.code in 91..96 || c.code in 123..126
    private fun word(c: Char) = c.isLetterOrDigit()

    /** Reads src[start, end); [end] is the text's open end only when it is src's end. */
    private fun parse(start: Int, end: Int, style: Style, links: Boolean, depth: Int) {
        val nests = depth < ChatMarkdown.DEEPEST
        val openEnd = open && end == src.length
        val ends by lazy(NONE) { Ends(src, start, end) }
        val text = StringBuilder()
        var i = start
        while (i < end) {
            val c = src[i]
            if (c == '\\' && i + 1 < end) {
                val next = src[i + 1]
                if (next == '\n') { i++; continue }
                if (isPunct(next)) { text.append(next); i += 2; continue }
            }
            if (c == '`') {
                val run = run(i, end, '`')
                val past = ends.code[i]
                if (past > i + run) {
                    emit(text, style); text.clear()
                    emit(codeText(src.substring(i + run, past - run)), style.copy(code = true))
                    i = past
                    continue
                }
                if (openEnd) {
                    // Unclosed while it streams: code to the end; marks at the very end are not drawn.
                    emit(text, style); text.clear()
                    emit(codeText(src.substring(i + run, end)), style.copy(code = true))
                    return
                }
                text.append(src, i, i + run)
                i += run
                continue
            }
            if (links && nests && (c == '[' || (c == '!' && i + 1 < end && src[i + 1] == '['))) {
                val image = c == '!'
                val link = link(if (image) i + 1 else i, end, ends)
                if (link != null) {
                    emit(text, style); text.clear()
                    val (labelEnd, target, after) = link
                    val labelStart = if (image) i + 2 else i + 1
                    if (image) {
                        val alt = src.substring(labelStart, labelEnd)
                        emit(alt.ifEmpty { target }, style.copy(link = target))
                    } else parse(labelStart, labelEnd, style.copy(link = target), links = false, depth = depth + 1)
                    i = after
                    continue
                }
                if (openEnd && c == '[' && (i == 0 || !word(src[i - 1])) && unended(i, end, ends)) {
                    // A link still being written: its label so far, to "".
                    emit(text, style); text.clear()
                    parse(i + 1, ends.label[i + 1], style.copy(link = ""), links = false, depth = depth + 1)
                    return
                }
            }
            if (links && c == '<') {
                var close = i + 1
                while (close < end && src[close] != '<' && src[close] != '>' && !src[close].isWhitespace()) close++
                if (close < end && src[close] == '>') {
                    val inside = src.substring(i + 1, close)
                    if (ADDRESS.matches(inside)) {
                        emit(text, style); text.clear()
                        emit(inside, style.copy(link = inside))
                        i = close + 1
                        continue
                    }
                }
            }
            if (links && (c == 'h') && (i == 0 || !word(src[i - 1]))) {
                val address = address(i, end)
                if (address != null) {
                    emit(text, style); text.clear()
                    emit(address, style.copy(link = address))
                    i += address.length
                    continue
                }
            }
            if (c == '*' || c == '_' || c == '~') {
                val run = run(i, end, c)
                val opens = nests && (if (c == '~') run == 2 else run in 1..3) && i + run < end && !src[i + run].isWhitespace() &&
                    (c != '_' || i == 0 || !word(src[i - 1]))
                if (opens) {
                    val close = ends.closer(c, run)[i + run]
                    val inner = when {
                        run == 3 -> style.copy(bold = true, italic = true)
                        c == '~' -> style.copy(strike = true)
                        run == 2 -> style.copy(bold = true)
                        else -> style.copy(italic = true)
                    }
                    if (close < end) {
                        emit(text, style); text.clear()
                        parse(i + run, close, inner, links, depth + 1)
                        i = close + run
                        continue
                    }
                    if (openEnd) {
                        emit(text, style); text.clear()
                        parse(i + run, end, inner, links, depth + 1)
                        return
                    }
                } else if (openEnd && i + run == end) {
                    // Marks at the very end are not drawn.
                    break
                }
                text.append(src, i, i + run)
                i += run
                continue
            }
            text.append(c)
            i++
        }
        emit(text, style)
    }

    private fun run(at: Int, end: Int, c: Char): Int {
        var j = at
        while (j < end && src[j] == c) j++
        return j - at
    }

    private fun codeText(raw: String): String {
        val text = raw.replace('\n', ' ')
        return if (text.length >= 2 && text.startsWith(" ") && text.endsWith(" ") && text.isNotBlank()) text.substring(1, text.length - 1)
        else text
    }

    /** `[label](target "title")`: the label's end, the target, and the index after it. */
    private fun link(open: Int, end: Int, ends: Ends): Triple<Int, String, Int>? {
        val close = ends.label[open + 1]
        if (close + 1 >= end || src[close + 1] != '(') return null
        var j = ends.written[close + 2]
        val angled = j < end && src[j] == '<'
        val first = if (angled) j + 1 else j
        val last = if (angled) ends.angle[first] else ends.target[first]
        if (angled && (last == end || src[last] == '\n')) return null
        j = ends.written[if (angled) last + 1 else last]
        if (j < end && (src[j] == '"' || src[j] == '\'')) {
            val stop = (if (src[j] == '"') ends.quotes else ends.quote)[j + 1]
            if (stop == end) return null
            j = ends.written[stop + 1]
        }
        if (j >= end || src[j] != ')') return null
        return Triple(close, src.substring(first, last), j + 1)
    }

    /** A link that runs into the end: its label or its target has not ended. */
    private fun unended(open: Int, end: Int, ends: Ends): Boolean {
        val close = ends.label[open + 1]
        if (close + 1 >= end) return true
        return src[close + 1] == '(' && ends.round[close + 2] == end
    }

    /** A bare http:// or https:// address at [at], without what ends a sentence after it. */
    private fun address(at: Int, end: Int): String? {
        val scheme = when {
            src.startsWith("https://", at) -> 8
            src.startsWith("http://", at) -> 7
            else -> return null
        }
        val from = at + scheme
        var j = from
        // The ) in it that it did not open.
        var closed = 0
        while (j < end && !src[j].isWhitespace() && src[j] != '<') {
            if (src[j] == ')') closed++ else if (src[j] == '(') closed--
            j++
        }
        while (j > from && (src[j - 1] in ".,:;!?'\"*_~" || src[j - 1] == ')' && closed > 0)) {
            if (src[j - 1] == ')') closed--
            j--
        }
        return if (j > from) src.substring(at, j) else null
    }

    private fun merge(spans: List<MdSpan>): List<MdSpan> {
        val merged = ArrayList<MdSpan>()
        var at = 0
        while (at < spans.size) {
            val first = spans[at]
            val text = StringBuilder()
            while (at < spans.size && spans[at].sameStyle(first)) text.append(spans[at++].text)
            merged.add(first.copy(text = text.toString()))
        }
        return merged
    }
}
