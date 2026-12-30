package com.bgnresearch.moonship

import androidx.compose.runtime.Immutable
import kotlin.LazyThreadSafetyMode.NONE

/** The Markdown of a chat, read as every Moonship client reads it: the rules
 * are those of `crates/moonship/tests/markdown/cases.json`, whose cases the
 * tests run. Nothing here is drawn; [ChatText] draws what this gives. */
@Immutable
internal data class MdSpan(
    val text: String,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val strike: Boolean = false,
    val code: Boolean = false,
    /** "" while its target is still being written. */
    val link: String? = null,
    /** The formula it is, without its signs: its text has them, for where nothing draws it. */
    val formula: String? = null,
    /** What a picture is called, which stands for it. */
    val picture: Boolean = false,
    /** The same of one that is part of a link's words, as a badge is: it leads where they do. */
    val badge: Boolean = false,
    /** What small HTML says of it: a little lower or higher, underlined, marked, small. */
    val sub: Boolean = false,
    val sup: Boolean = false,
    val under: Boolean = false,
    val mark: Boolean = false,
    val small: Boolean = false,
    /** The name of a note at the foot of the answer ([MdBlock.Notes]), as `[^1]`: its link leads there. */
    val note: Boolean = false,
) {
    /** Whether the two are read as one. A formula is always one of its own, and so is the name of a note. */
    fun sameStyle(other: MdSpan) = sub == other.sub && sup == other.sup && under == other.under && mark == other.mark && small == other.small && !note && !other.note && bold == other.bold && italic == other.italic && strike == other.strike && code == other.code &&
        link == other.link && picture == other.picture && badge == other.badge && formula == null && other.formula == null
}

/** One that says what it said is not drawn again, though the answer it is of was read anew. */
@Immutable
internal sealed interface MdBlock {
    data class Paragraph(val spans: List<MdSpan>) : MdBlock
    data class Heading(val level: Int, val spans: List<MdSpan>) : MdBlock
    /** [open]: its fence is still to close, in a text that streams. [name]: the file that its fence names. */
    data class Code(val lang: String, val text: String, val open: Boolean = false, val name: String = "") : MdBlock
    /** A formula on lines of its own, between `$$` and `$$` or `\[` and `\]`: what stands between the signs, and all of it as written. */
    data class Formula(val text: String, val written: String) : MdBlock
    data class Quote(val blocks: List<MdBlock>) : MdBlock
    data class Listing(val ordered: Boolean, val start: Int, val items: List<Item>) : MdBlock
    /** [mark]: the sign or the number that a person typed before it, where the list would give it another. */
    data class Item(val check: Boolean?, val blocks: List<MdBlock>, val mark: String = "")
    /** A remark that stands apart from the words around it. */
    data class Callout(val of: Remark, val blocks: List<MdBlock>) : MdBlock
    /** A part under its title, which is empty where it has none; [open] at first, or folded. */
    data class Folded(val title: List<MdSpan>, val open: Boolean, val blocks: List<MdBlock>) : MdBlock
    /** What stands at the foot, each by the name that the words have for it. */
    data class Notes(val notes: List<Note>) : MdBlock
    data class Note(val name: String, val blocks: List<MdBlock>)
    data object Rule : MdBlock
    /** A page that the answer shows there. None is read out of Markdown alone: [answerBlocks] sets it where its line is. */
    data class Page(val page: ChatVisual, /** Which of its answer's. */ val at: Int = 0) : MdBlock
    /** Pictures where the answer has them, side by side. None is read out of Markdown alone: [ShownPicture.placed] sets it. */
    data class Pictures(val shown: List<ShownPicture>) : MdBlock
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

    /** Its words as one paragraph: the marks within a line are read, and nothing at a line's start makes a list or a heading of it. */
    fun words(text: String): List<MdSpan> = MdNotes.settled(Inline(text, open = false).read())

    /** The lines of a text, as they are counted and quoted. */
    fun lines(markdown: String): List<String> = markdown.split('\n').map { it.removeSuffix("\r") }

    /** The file that the words of a fence name, as agents write it: `rust:src/a.rs`, `src/a.rs`, `rust title="src/a.rs"`. Empty where they name none. */
    fun named(info: String): String {
        for (key in listOf("title=", "file=", "filename=", "path=")) {
            val at = info.indexOf(key)
            if (at < 0 || at > 0 && !info[at - 1].isWhitespace()) continue
            val rest = info.substring(at + key.length)
            val value = if (rest.startsWith('"') || rest.startsWith('\'')) rest.drop(1).substringBefore(rest[0]) else rest.trimStart().split(' ', '\t').first()
            if (value.isNotBlank()) return value.trim()
        }
        val first = info.split(' ', '\t').first()
        val lang = first.substringBefore(':', "")
        val name = first.substringAfter(':', "")
        return if (lang.isNotEmpty() && '/' !in lang && '.' !in lang && isFile(name)) name else if (isFile(first)) first else ""
    }

    private fun isFile(word: String): Boolean {
        if (word.any { it in "=\"'`" }) return false
        val name = word.substringAfterLast('/')
        val ending = name.substringAfterLast('.', "")
        return '/' in word || ending.length in 1..8 && name.length > ending.length + 1 && ending.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' }
    }

    /** Its blocks, and for each of them its place in the text. */
    fun placed(markdown: String, open: Boolean = false): Pair<List<MdBlock>, List<MdPlace>> {
        val lines = lines(markdown).toMutableList()
        if (lines.isNotEmpty() && lines.last().isEmpty()) lines.removeAt(lines.lastIndex)
        if (open && lines.isNotEmpty()) holdBack(lines)
        val all = Blocks(lines, open, 0)
        val read = all.read()
        // Which names in the words are those of notes is told by all of them.
        return (if ("[^" in markdown) MdNotes.settled(read, open) else read) to all.places
    }

    /**
     * Takes from the end of a text that streams what may still become something else than it looks
     * like: a line that is only begun; an item's words where they are only such a mark yet, as the
     * `*` of a bold word, which would be a list in the item; and the number of a list's next item
     * before its dot. The answer would grow by a row there and lose it again with the next word.
     */
    private fun holdBack(lines: MutableList<String>) {
        val whole = lines.last()
        val last = whole.trim()
        val isMark = { words: String -> words.length in 1..2 && words.all { it in "`~-*_+=" } }
        val blocks = Blocks(lines, true, 0)
        if (isMark(last) || MdInsight.isBegun(last) || MdFolded.isBegun(last) || MdNotes.isBegun(last) || isNextNumber(lines, blocks)) {
            lines.removeAt(lines.lastIndex)
            return
        }
        var words = last
        for (depth in 0 until DEEPEST) words = blocks.mark(words)?.takeIf { it.text }?.first?.trim() ?: break
        if (words != last && isMark(words)) lines[lines.lastIndex] = whole.trimEnd().dropLast(words.length)
    }

    /** Whether the last line is only a number yet, after a numbered list that it may go on. */
    private fun isNextNumber(lines: List<String>, blocks: Blocks): Boolean {
        val digits = lines.last().trim()
        if (digits.length !in 1..9 || digits.any { it !in '0'..'9' }) return false
        for (at in lines.lastIndex - 1 downTo 0) {
            val line = lines[at]
            val mark = blocks.mark(line.trimStart(' ', '\t'))
            if (mark != null) {
                if (mark.ordered) return true
            } else if (!blank(line) && indent(line) == 0 && (at == 0 || blank(lines[at - 1]))) {
                return false // A paragraph of its own: no list goes on past it.
            }
        }
        return false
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

/** The signs of a formula on lines of its own: what begins it, and what ends it. */
private val SIGNS = listOf("$$" to "$$", "\\[" to "\\]")

/** A cell under a table's head, and what stands between < and > where that is a link. */
private val DASHES = Regex(":?-+:?")
private val ADDRESS = Regex("[A-Za-z][A-Za-z0-9+.-]{1,31}:[^\\s<>]+")

/** What is read of HTML (0.49): a line break, a comment, and these in pairs, with nothing in them but their name. All else of it is text. */
private val TAGS = listOf("b", "strong", "h1", "h2", "h3", "h4", "h5", "h6", "i", "em", "cite", "dfn", "var", "s", "strike", "del", "u", "ins", "code", "kbd", "samp", "tt", "sub", "sup", "mark", "small")
/** A line across. */
private val RULES = listOf("<hr>", "<hr/>", "<hr />")
private val BREAKS = listOf("<br>", "<br/>", "<br />")
private const val COMMENT = "<!--"
private const val COMMENTED = "-->"
/** What any of them begins with: at the end of a text that streams it is no words yet. */
private val HALVES = TAGS + BREAKS.map { it.substring(1) } + COMMENT.substring(1) + listOf("a ", "img ")
private val LONGEST_HALF = HALVES.maxOf { it.length }

/** The cells that rows shorter than their table's head are given, all together: rows past that are text. */
private const val MOST_GIVEN = 10_000

/** Blocks of [lines]; when [open], only the end of the last one is open. [depth]
 * quotes and lists hold them; at the deepest their marks are text. So many lines of the text are [above] these. */
internal class Blocks(val lines: List<String>, val open: Boolean, val depth: Int, private val above: Int = 0) {
    /** Where the parts that fold end. */
    private val folds by lazy(NONE) { MdFolded.ends(lines) }
    private val nests = depth < ChatMarkdown.DEEPEST
    private val n = lines.size
    private val out = ArrayList<MdBlock>()
    /** For each pair of [SIGNS] the line before which no formula that begins closes on another. */
    private val none = IntArray(SIGNS.size)

    fun read(): List<MdBlock> {
        var i = 0
        while (i < n) {
            val line = lines[i]
            if (ChatMarkdown.blank(line)) { i++; continue }
            inside = null
            skipped = false
            val next = block(i)
            if (!skipped) places.add(inside ?: MdPlace(above + i + 1, above + next))
            i = next
        }
        return out
    }

    /** Where each of them was written. */
    val places = ArrayList<MdPlace>()
    /** The place of the one that is read, where that holds others. */
    private var inside: MdPlace? = null
    /** It is not to be seen yet. */
    private var skipped = false

    private fun isLastLine(i: Int) = open && i == n - 1

    /** Reads the block that starts at [i]; returns the line after it. */
    private fun block(i: Int): Int {
        val line = lines[i]
        val indent = ChatMarkdown.indent(line)
        if (indent <= 3) {
            val text = ChatMarkdown.dedent(line, indent)
            fence(text)?.let { return code(i, indent, it) }
            formula(i)?.let { (formula, next) -> out.add(formula); return next }
            heading(text)?.let { (level, words) ->
                out.add(MdBlock.Heading(level, inline(words, isLastLine(i))))
                return i + 1
            }
            if (rule(text)) { out.add(MdBlock.Rule); return i + 1 }
            if (nests) MdInsight.begins(line, isLastLine(i))?.let { return insight(i, it) }
            if (nests) MdFolded.of(lines, i, open) { folds }?.let { return folded(i, it) }
            if (nests && text.startsWith(">")) return quote(i)
            if (nests && MdNotes.begins(line) != null) return notes(i)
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
        if (fence(text) != null || formula(j) != null || heading(text) != null || rule(text) || (nests && (text.startsWith(">") || apart(line)))) return true
        if (nests) mark(line)?.let { m -> if (m.text && (!m.ordered || m.number == 1)) return true }
        return tableAt(j) || openHead(j)
    }

    /** Whether a line begins what stands apart from the words, or a paragraph of its own where it does not come to be that. */
    private fun apart(line: String) = MdInsight.interrupts(line) || MdFolded.interrupts(line) || MdNotes.begins(line) != null

    // What stands apart.

    private fun insight(start: Int, blanks: Int): Int {
        val (inner, next) = MdInsight.lines(lines, start + 1, blanks, open)
        val held = Blocks(inner, open && next == null, depth + 1, above + start + 1)
        out.add(MdBlock.Callout(Remark.Insight, held.read()))
        inside = MdPlace(above + start + 1, above + (next ?: n), held.places)
        return next ?: n
    }

    private fun folded(start: Int, part: MdFolded): Int {
        // Its tag alone is not shown yet.
        if (part.comes) { skipped = true; return part.next }
        val held = Blocks(part.lines, open && !part.closed, depth + 1, above + part.first)
        out.add(MdBlock.Folded(inline(part.title, part.more), part.open, held.read()))
        inside = MdPlace(above + start + 1, above + part.next, held.places)
        // What stands behind its end is a paragraph of its own.
        if (part.after != null) {
            places.add(inside!!)
            val rest = Blocks(listOf(part.after), open && part.next == n, depth + 1, above + part.next - 1)
            out.addAll(rest.read())
            places.addAll(rest.places.dropLast(1))
            inside = rest.places.last()
        }
        return part.next
    }

    private fun notes(start: Int): Int {
        val notes = ArrayList<MdBlock.Note>()
        val placed = ArrayList<MdPlace>()
        var at = start
        var next = start
        while (true) {
            val (name, says) = MdNotes.begins(lines[at]) ?: break
            val (inner, past) = MdNotes.lines(lines, at, says, ::interrupts)
            next = past
            val held = Blocks(inner, open && next == n, depth + 1, above + at)
            notes += MdBlock.Note(name, held.read())
            placed += MdPlace(above + at + 1, above + next, held.places)
            // The next may stand after an empty line.
            at = (next until n).firstOrNull { !ChatMarkdown.blank(lines[it]) } ?: break
        }
        out.add(MdBlock.Notes(notes))
        inside = MdPlace(above + start + 1, placed.last().to, items = placed)
        return next
    }

    // Fences.

    class Fence(val char: Char, val length: Int, val lang: String, val name: String)

    fun fence(text: String): Fence? {
        val char = text.firstOrNull()?.takeIf { it == '`' || it == '~' } ?: return null
        val length = text.takeWhile { it == char }.length
        if (length < 3) return null
        val info = text.substring(length).trim()
        if (char == '`' && '`' in info) return null
        return Fence(char, length, info.split(' ', '\t').firstOrNull().orEmpty(), ChatMarkdown.named(info))
    }

    fun closes(line: String, fence: Fence): Boolean {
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
        out.add(MdBlock.Code(fence.lang, body.joinToString("\n"), open && j == n, fence.name))
        return if (j < n) j + 1 else j
    }

    /** The formula that the signs at the start of line [i] begin, and the line after it: nothing stands beside its signs, no line in it is blank, and it does
     * close. */
    private fun formula(i: Int): Pair<MdBlock.Formula, Int>? {
        val first = lines[i].trim()
        val pair = SIGNS.indexOfFirst { first.startsWith(it.first) }
        if (pair < 0 || ChatMarkdown.indent(lines[i]) > 3) return null
        val close = SIGNS[pair].second
        val written = StringBuilder(first)
        var next = i + 1
        var inner = first.substring(2)
        while (true) {
            // Where the sign that closes stands in the line: at its end, or it is none of these.
            val at = inner.indexOf(close)
            if (at >= 0 && at + close.length < inner.length) return null
            if (at >= 0) break
            if (next < none[pair] || next >= n) {
                none[pair] = maxOf(none[pair], next)
                return null
            }
            inner = lines[next].trim()
            if (inner.isEmpty() || inner.indexOf(close).let { it >= 0 && it + close.length < inner.length }) {
                none[pair] = next
                return null
            }
            written.append('\n').append(inner)
            next++
        }
        val said = written.substring(2, written.length - 2).trim()
        // `\[!NOTE\]` is the mark of a remark, written so that it is none.
        return if (said.isEmpty() || pair == 1 && Remark.marked("[$said]") != null) null else MdBlock.Formula(said, written.toString()) to next
    }

    fun heading(text: String): Pair<Int, String>? {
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

    fun rule(text: String): Boolean {
        if (text.startsWith("<")) return text.trim().lowercase() in RULES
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
        val streams = open && j == n
        val marked = inner.indexOfFirst { !ChatMarkdown.blank(it) }
        val remark = if (marked < 0) null else Remark.marked(inner[marked])
        // Its mark is not shown, nor while it is being written.
        val skips = if (remark != null) marked + 1 else if (streams && marked >= 0 && marked == inner.lastIndex && Remark.half(inner[marked])) inner.size else 0
        val held = Blocks(inner.drop(skips), streams, depth + 1, above + start + skips)
        out.add(if (remark == null) MdBlock.Quote(held.read()) else MdBlock.Callout(remark, held.read()))
        inside = MdPlace(above + start + 1, above + j, held.places)
        return j
    }

    // Lists.

    class Mark(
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

    fun mark(line: String): Mark? {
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

    private fun startsBlock(j: Int): Boolean {
        val line = lines[j]
        val indent = ChatMarkdown.indent(line)
        if (indent > 3) return false
        val text = ChatMarkdown.dedent(line, indent)
        return fence(text) != null || formula(j) != null || heading(text) != null || rule(text) ||
            (nests && (text.startsWith(">") || mark(line) != null || apart(line)))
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
                if (blanks == 0 && text && other == null && !startsBlock(j) && !tableAt(j)) {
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

    /** A table's cell, and which of its letters are a `|` that was written `\|`. */
    private class Cell(val text: String, val pipes: Set<Int>)

    private fun cells(line: String): List<Cell> {
        var text = line.trim()
        if (text.startsWith("|")) text = text.substring(1)
        if (text.endsWith("|") && !text.endsWith("\\|")) text = text.dropLast(1)
        val cells = ArrayList<Cell>()
        val cell = StringBuilder()
        val pipes = HashSet<Int>()
        fun ends() {
            val lead = cell.indexOfFirst { !it.isWhitespace() }.coerceAtLeast(0)
            cells.add(Cell(cell.trim().toString(), pipes.mapTo(HashSet()) { it - lead }))
            cell.clear()
            pipes.clear()
        }
        var at = 0
        while (at < text.length) {
            val c = text[at]
            if (c == '\\' && at + 1 < text.length && text[at + 1] == '|') {
                pipes.add(cell.length)
                cell.append('|')
                at += 2
                continue
            }
            if (c == '|') ends() else cell.append(c)
            at++
        }
        ends()
        return cells
    }

    private fun hasPipe(line: String): Boolean {
        for (i in line.indices) if (line[i] == '|' && (i == 0 || line[i - 1] != '\\')) return true
        return false
    }

    private fun delimiter(line: String, count: Int): List<String>? {
        if (!hasPipe(line) && count > 1) return null
        val cells = cells(line).map(Cell::text)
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
                row.getOrNull(c)?.let { inline(it, lastRow && c == minOf(row.size, head.size) - 1) }.orEmpty()
            })
            j++
        }
        out.add(MdBlock.Table(align, head.map { inline(it, false) }, rows))
        return j
    }

    /** The table that begins on a line as a person typed it: as wide as its longest row, so that nothing of it is left out. */
    fun typedTable(start: Int): Pair<MdBlock.Table, Int>? {
        if (!tableAt(start)) return null
        val head = cells(lines[start])
        val align = delimiter(lines[start + 1], head.size) ?: return null
        val rows = ArrayList<List<Cell>>()
        var wide = head.size
        var real = 0
        var j = start + 2
        while (j < n && !ChatMarkdown.blank(lines[j]) && hasPipe(lines[j])) {
            val row = cells(lines[j])
            real += row.size
            if (maxOf(wide, row.size).toLong() * (rows.size + 1) - real > MOST_GIVEN) break
            wide = maxOf(wide, row.size)
            rows += row
            j++
        }
        fun whole(row: List<Cell>) = List(wide) { at -> row.getOrNull(at)?.let { ChatTyped.spans(it.text) }.orEmpty() }
        return MdBlock.Table(align + List(wide - head.size) { "none" }, whole(head), rows.map(::whole)) to j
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
    private fun inline(cell: Cell, open: Boolean) = Inline(cell.text, open, cell.pipes).read()
}

/** Where what begins at each letter of src[from, to) ends, [to] where it does not: found once for all of them,
 * from the last to the first, so that a text of many marks that close nothing is read in a time in step with its length. */
internal class Ends(private val src: String, private val from: Int, private val to: Int, private val formulas: IntArray? = null) {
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

    /** Where the next `</name>` begins, at or after each letter, and the next end of a comment. */
    private val closings = HashMap<String, Places>()
    fun closing(tag: String) = closings.getOrPut(tag) { nextOf("</$tag>") }
    val commented by lazy(NONE) { nextOf(COMMENTED) }

    private fun nextOf(words: String) = places { at -> if (at + words.length <= to && src.startsWith(words, at, ignoreCase = true)) at else this[at + 1] }

    private val closers = HashMap<Pair<Char, Int>, Places>()

    /** In an emphasis of [run] marks [c]: the first later run of exactly as many after no space, else the start of the
     * last [run] marks of the first longer one. Those in code and in a formula are none. */
    fun closer(c: Char, run: Int) = closers.getOrPut(c to run) {
        val longer = Places()
        val exact = Places()
        var marks = 0
        for (at in to - 1 downTo from) {
            val formula = formulas?.get(at) ?: 0
            if (formula in 1..to) {
                marks = 0
                exact[at] = exact[formula]
                longer[at] = longer[formula]
                continue
            }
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

/** The spans of a block's text. [pipes]: which of its letters are a `|` of a table's cell that was written `\|`. */
private class Inline(val src: String, val open: Boolean, val pipes: Set<Int> = emptySet()) {
    private val out = ArrayList<MdSpan>()
    /** Where the formula in a line that begins at each letter ends, 0 where none begins; none for a text without any. */
    private val formulas = Formulas(src, pipes).ends

    fun read(): List<MdSpan> {
        parse(0, src.length, Style(), links = true, depth = 0)
        return merged(out)
    }

    private data class Style(
        val bold: Boolean = false,
        val italic: Boolean = false,
        val strike: Boolean = false,
        val code: Boolean = false,
        val link: String? = null,
        val picture: Boolean = false,
        val sub: Boolean = false,
        val sup: Boolean = false,
        val under: Boolean = false,
        val mark: Boolean = false,
        val small: Boolean = false,
    )

    private fun Style.tagged(tag: String) = when (tag) {
        "b", "strong", "h1", "h2", "h3", "h4", "h5", "h6" -> copy(bold = true)
        "i", "em", "cite", "dfn", "var" -> copy(italic = true)
        "s", "strike", "del" -> copy(strike = true)
        "u", "ins" -> copy(under = true)
        "sub" -> copy(sub = true)
        "sup" -> copy(sup = true)
        "mark" -> copy(mark = true)
        "small" -> copy(small = true)
        else -> copy(code = true)
    }

    /** Whether what a text that streams ends with, from the `<` at [at] on, is a tag half written. */
    private fun halfTag(at: Int, end: Int): Boolean {
        // A link or a picture before its `>`.
        if ((src.startsWith("a ", at + 1, ignoreCase = true) || src.startsWith("img ", at + 1, ignoreCase = true)) && src.indexOf('>', at) < 0) return true
        if (end - at > LONGEST_HALF + 2) return false
        val written = src.substring(at + 1, end).lowercase().removePrefix("/")
        return HALVES.any { it.startsWith(written) }
    }

    private fun emit(text: CharSequence, style: Style) {
        if (text.isEmpty()) return
        out.add(span(text.toString(), style))
    }

    private fun span(text: String, style: Style) = MdSpan(text, style.bold, style.italic, style.strike, style.code, style.link, picture = style.picture, sub = style.sub, sup = style.sup,
        under = style.under, mark = style.mark, small = style.small)

    private fun isPunct(c: Char) = c.code in 33..47 || c.code in 58..64 || c.code in 91..96 || c.code in 123..126
    private fun word(c: Char) = c.isLetterOrDigit()

    /** Reads src[start, end); [end] is the text's open end only when it is src's end. */
    private fun parse(start: Int, end: Int, style: Style, links: Boolean, depth: Int) {
        val nests = depth < ChatMarkdown.DEEPEST
        val openEnd = open && end == src.length
        val ends by lazy(NONE) { Ends(src, start, end, formulas) }
        val text = StringBuilder()
        var i = start
        while (i < end) {
            val c = src[i]
            val formula = if (links && nests && formulas != null) formulas[i] else 0
            if (formula in 1..end) {
                emit(text, style); text.clear()
                val signs = if (c == '\\' || src[i + 1] == '$') 2 else 1
                out.add(MdSpan(src.substring(i, formula), style.bold, style.italic, style.strike, formula = src.substring(i + signs, formula - signs).trim()))
                i = formula
                continue
            }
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
                    emit(codeWords(src.substring(i + run, past - run)), style.copy(code = true))
                    i = past
                    continue
                }
                if (openEnd) {
                    // Unclosed while it streams: code to the end; marks at the very end are not drawn.
                    emit(text, style); text.clear()
                    emit(codeWords(src.substring(i + run, end)), style.copy(code = true))
                    return
                }
                text.append(src, i, i + run)
                i += run
                continue
            }
            if (links && nests && c == '[' && i + 1 < end && src[i + 1] == '^') {
                val close = ends.label[i + 1]
                if (close < end && MdNotes.isName(src.subSequence(i + 2, close)) && linkAt(src, i, end, ends) == null) {
                    emit(text, style); text.clear()
                    val name = src.substring(i + 2, close)
                    out.add(span(name, style.copy(link = MdNotes.TO + name)).copy(note = true))
                    i = close + 1
                    continue
                }
                // One that is being written.
                if (openEnd && (i + 2 == end || MdNotes.isName(src.subSequence(i + 2, end)))) break
            }
            if (links && nests && (c == '[' || (c == '!' && i + 1 < end && src[i + 1] == '['))) {
                val image = c == '!'
                val link = linkAt(src, if (image) i + 1 else i, end, ends)
                if (link != null) {
                    emit(text, style); text.clear()
                    val (labelEnd, target, after) = link
                    val labelStart = if (image) i + 2 else i + 1
                    if (image) {
                        val alt = src.substring(labelStart, labelEnd)
                        emit(alt.ifEmpty { target }, style.copy(link = target, picture = true))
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
            // A badge in a link: its words stand for it, and lead where the link does.
            if (!links && nests && c == '!' && i + 1 < end && src[i + 1] == '[') {
                val badge = linkAt(src, i + 1, end, ends)
                if (badge != null) {
                    emit(text, style); text.clear()
                    out.add(span(src.substring(i + 2, badge.first).trim().ifEmpty { placeOf(style.link.orEmpty()) }, style).copy(badge = true))
                    i = badge.third
                    continue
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
            if (nests && c == '<') {
                if (openEnd && halfTag(i, end)) break
                fun stands(words: String) = i + words.length <= end && src.startsWith(words, i, ignoreCase = true)
                val broken = BREAKS.firstOrNull(::stands)
                if (broken != null) {
                    // The line it ends in the source, too, is the same end.
                    i += broken.length
                    while (i < end && src[i] == ' ') i++
                    if (i < end && src[i] == '\n') i++
                    text.append('\n')
                    continue
                }
                if (stands(COMMENT)) {
                    val close = ends.commented[i + COMMENT.length]
                    if (close < end || openEnd) {
                        i = if (close < end) close + COMMENTED.length else end
                        continue
                    }
                }
                val image = MdTag.said(src, i, end, "img")
                val shown = image?.let { MdTag.target(it.first["src"]) }
                if (image != null && shown != null) {
                    emit(text, style); text.clear()
                    // In a link it is the words of that.
                    val words = image.first["alt"].orEmpty().ifEmpty { shown }
                    out.add(if (links) span(words, style.copy(link = shown, picture = true)) else span(words, style).copy(badge = true))
                    i = image.second
                    continue
                }
                val way = if (links) MdTag.said(src, i, end, "a") else null
                val leads = way?.let { MdTag.target(it.first["href"]) }
                if (way != null && leads != null) {
                    val close = ends.closing("a")[way.second]
                    if (close < end || openEnd) {
                        emit(text, style); text.clear()
                        parse(way.second, close, style.copy(link = leads), links = false, depth = depth + 1)
                        i = if (close < end) close + 4 else end
                        continue
                    }
                }
                val tag = TAGS.firstOrNull { stands("<$it>") }
                if (tag != null) {
                    val from = i + tag.length + 2
                    val close = ends.closing(tag)[from]
                    if (close < end || openEnd) {
                        emit(text, style); text.clear()
                        parse(from, close, style.tagged(tag), links, depth + 1)
                        i = if (close < end) close + tag.length + 3 else end
                        continue
                    }
                }
            }
            if (links && (c == 'h') && (i == 0 || !word(src[i - 1]))) {
                val address = addressEnd(src, i, end)?.let { src.substring(i, it) }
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

    /** A link that runs into the end: its label or its target has not ended. */
    private fun unended(open: Int, end: Int, ends: Ends): Boolean {
        val close = ends.label[open + 1]
        if (close + 1 >= end) return true
        return src[close + 1] == '(' && ends.round[close + 2] == end
    }
}

/** The formulas in the lines of a text: `\(…\)`; and `$…$` or `$$…$$` with no space inside its signs, and nothing beside them that makes one the sign of a price
 * or of a shell's variable. */
private class Formulas(private val src: String, private val pipes: Set<Int>) {
    private val n = src.length
    /** Up to where no `\)`, and no `$`, comes any more on the line. */
    private var noBracket = 0
    private var noSign = 0

    val ends: IntArray? = if ('$' in src || "\\(" in src) find() else null

    private fun find(): IntArray {
        val ends = IntArray(n)
        val code by lazy(NONE) { Ends(src, 0, n).code }
        var at = 0
        while (at < n) {
            val end = when (src[at]) {
                '`' -> { at = code[at]; continue }
                '\\' -> if (bracket(at, '(')) bracketed(at) else { at += 2; continue }
                '$' -> signed(at)
                else -> { at++; continue }
            }
            when {
                end > 0 -> { ends[at] = end; at = end }
                src[at] == '$' -> at += run(at)
                else -> at += 2
            }
        }
        return ends
    }

    private fun bracket(at: Int, bracket: Char) = src[at] == '\\' && at + 1 < n && src[at + 1] == bracket

    /** Where the formula that `\(` at [at] begins ends: before one of the [pipes], for what was not written as it reads is no formula. */
    private fun bracketed(at: Int): Int {
        if (at < noBracket) return 0
        var scan = at + 2
        while (scan < n && src[scan] != '\n' && scan !in pipes) {
            if (bracket(scan, ')')) return if (src.substring(at + 2, scan).isBlank()) 0 else scan + 2
            scan += escape(scan)
        }
        noBracket = scan
        return 0
    }

    /** Where the formula that the one or two `$` at [at] begin ends: at the very next of these signs, or it is none; before one of the [pipes] too. */
    private fun signed(at: Int): Int {
        val size = run(at)
        if (at < noSign || size > 2 || at > 0 && plain(src[at - 1]) || at + size >= n || src[at + size].isWhitespace()) return 0
        var scan = at + size
        while (scan < n && src[scan] !in "`\n$" && scan !in pipes) scan += escape(scan)
        if (scan >= n || src[scan] != '$') {
            noSign = scan
            return 0
        }
        val end = scan + size
        if (run(scan) != size || src[scan - 1].isWhitespace()) return 0
        // "$5-$10", "$HOME/bin:$PATH", "${a}${b}"; but the "$n$th" of many.
        val word = src.substring(end, minOf(end + 3, n)).takeWhile(::plain)
        return if (word !in AFTER || end < n && src[end] in "_{(") 0 else end
    }

    private fun plain(c: Char) = c in 'a'..'z' || c in 'A'..'Z' || c in '0'..'9'

    private fun run(at: Int): Int {
        var end = at
        while (end < n && src[end] == '$') end++
        return end - at
    }

    /** How many letters stand for one at [at]: two where a mark takes the other's meaning, but never the line's end. */
    private fun escape(at: Int) = if (src[at] == '\\' && at + 1 < n && src[at + 1] != '\n') 2 else 1

    private companion object {
        /** What may follow a formula's last sign without a space, of letters and digits. */
        val AFTER = setOf("", "th", "st", "nd", "rd", "s")
    }
}

/** The host a link leads to, as a person knows it; all of what it is written with where it has none. */
internal fun placeOf(link: String): String = link.substringAfter("://", "").substringBefore('/').substringBefore('?').substringBefore('#').substringAfterLast('@').removePrefix("www.").ifEmpty { link }

/** What stands in code, as it is read. */
internal fun codeWords(raw: String): String {
    val text = raw.replace('\n', ' ')
    return if (text.length >= 2 && text.startsWith(" ") && text.endsWith(" ") && text.isNotBlank()) text.substring(1, text.length - 1)
    else text
}

/** `[label](target "title")`: the label's end, the target, and the index after it. */
internal fun linkAt(src: String, open: Int, end: Int, ends: Ends): Triple<Int, String, Int>? {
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

/** Where a bare address ends that begins [at] a letter: up to a space or <, without the signs of the sentence it is in. */
internal fun addressEnd(src: String, at: Int, end: Int): Int? {
    if (at > 0 && src[at - 1].isLetterOrDigit()) return null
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
    return if (j > from) j else null
}

/** These, with those that are read as one as one. */
internal fun merged(spans: List<MdSpan>): List<MdSpan> {
    val merged = ArrayList<MdSpan>()
    var at = 0
    while (at < spans.size) {
        val first = spans[at++]
        if (at == spans.size || !spans[at].sameStyle(first)) {
            merged.add(first)
            continue
        }
        val text = StringBuilder(first.text)
        while (at < spans.size && spans[at].sameStyle(first)) text.append(spans[at++].text)
        merged.add(first.copy(text = text.toString()))
    }
    return merged
}
