package com.bgnresearch.moonship

/* What stands apart from the words around it in an answer: a remark, as `> [!NOTE]` writes one and as Claude Code writes what there is to learn from what it did, between two
 * rules it draws for a terminal (`★ Insight ─────`); a part that is folded under its title until one opens it, as `<details>` writes one; and what `[^1]: …` says for the `[^1]`
 * in the words. The rules are the window's (`talk/apart.rs`, `talk/footnotes.rs`), the cases those of every client (`more` in `tests/markdown/cases.json`).
 *
 * What is a remark or an Insight is as in T3 Code's `assistantInsights.ts`, under the MIT License: see LICENSE-T3CODE. */

/** What a remark is. */
internal enum class Remark(val said: String) {
    Note("note"), Tip("tip"), Important("important"), Warning("warning"), Caution("caution"),
    /** What there is to learn from what was done. */
    Insight("insight");

    companion object {
        private fun mark(line: String) = line.trim().lowercase()
        private val marks = entries.filter { it != Insight }.associateBy { "[!${it.said}]" }

        /** What the first line of a quote makes of it: its mark, alone and in letters of any size. */
        fun marked(line: String): Remark? = marks[mark(line)]
        /** Whether more of the line may still make it such a mark. */
        fun half(line: String): Boolean = mark(line).let { half -> half.isNotEmpty() && marks.keys.any { it.startsWith(half) } }
    }
}

/** The mark that begins code on lines of its own. */
private class Fence(private val mark: Char, private val size: Int) {
    fun closes(line: String): Boolean {
        val text = line.trimStart(' ', '\t')
        val run = text.takeWhile { it == mark }.length
        return ChatMarkdown.indent(line) <= 3 && run >= size && text.drop(run).isBlank()
    }

    companion object {
        fun of(line: String): Fence? {
            if (ChatMarkdown.indent(line) > 3) return null
            val text = line.trimStart(' ', '\t')
            val mark = text.firstOrNull()?.takeIf { it == '`' || it == '~' } ?: return null
            val size = text.takeWhile { it == mark }.length
            return if (size < 3 || mark == '`' && '`' in text.drop(size)) null else Fence(mark, size)
        }
    }
}

/** Between two rules that are drawn for a terminal. */
internal object MdInsight {
    private const val NAME = "★ Insight"

    /** The blanks before what stands on a line, and that: without the backticks around it, or the one before it where the other is still to come. */
    private fun ruled(line: String, open: Boolean): Pair<Int, String>? {
        val blanks = line.takeWhile { it == ' ' }.length
        if (blanks > 3) return null
        val words = line.substring(blanks).trimEnd()
        if (!words.startsWith('`')) return blanks to words
        if (words.length > 1 && words.endsWith('`')) return blanks to words.substring(1, words.length - 1)
        return if (open) blanks to words.substring(1) else null
    }

    private fun isRule(words: String, least: Int) = words.length >= least && words.all { it == '─' }

    /** The blanks before the rule that begins one, where [line] is that: also one whose end is still to come, where it is the last of a text that streams. */
    fun begins(line: String, open: Boolean): Int? {
        val (blanks, words) = ruled(line, open) ?: return null
        if (!words.startsWith(NAME)) return null
        val rest = words.substring(NAME.length)
        val rule = rest.trimStart(' ', '\t')
        return blanks.takeIf { rule.length < rest.length && isRule(rule, 3) || open && isRule(rule, 0) }
    }

    fun interrupts(line: String) = ruled(line, open = true)?.second?.startsWith(NAME) == true

    /** Whether the last line of a text that streams may come to be one. */
    fun isBegun(line: String): Boolean = line.trim().removePrefix("`").let { it.isNotEmpty() && it.length < NAME.length && NAME.startsWith(it) }

    /** The lines of the one whose first rule, after so many [blanks], is the line before [from]; and the line after the rule that ends it. One without that goes to the end of its text. */
    fun lines(lines: List<String>, from: Int, blanks: Int, open: Boolean): Pair<List<String>, Int?> {
        var fence: Fence? = null
        val inner = ArrayList<String>()
        for (at in from until lines.size) {
            val line = lines[at]
            val begun = fence
            if (begun != null) {
                if (begun.closes(line)) fence = null
            } else if (ruled(line, open = false)?.let { (own, words) -> own == blanks && isRule(words, 3) } == true) return inner to at + 1
            else fence = Fence.of(line)
            inner += ChatMarkdown.dedent(line, blanks)
        }
        // The rule that will end it is not shown while it is being written.
        if (open && fence == null && inner.lastOrNull()?.let { !ChatMarkdown.blank(it) && ruled(it, open = true)?.let { (_, words) -> isRule(words, 0) } == true } == true) inner.removeAt(inner.lastIndex)
        return inner to null
    }
}

/** A part that folds, as it is written. */
internal class MdFolded private constructor(
    /** Whether it is open at first. */
    val open: Boolean, lines: List<String>, first: Int,
    /** Whether it ends, what stands behind that on the same line, and the line after it. */
    val closed: Boolean, val after: String?, val next: Int, streams: Boolean,
) {
    /** What its title says, and whether more of that may come. */
    var title = ""
        private set
    var more = false
        private set
    var lines = lines
        private set
    /** The number of the first of its lines among those it is in. */
    var first = first
        private set

    /** Whether nothing is there to be shown of it yet. */
    val comes get() = !closed && title.isEmpty() && lines.all(ChatMarkdown::blank)

    init { title(streams && !closed) }

    /** Takes its `<summary>` out of its lines, the first thing in them. */
    private fun title(open: Boolean) {
        val begins = lines.indexOfFirst { !ChatMarkdown.blank(it) }
        if (begins < 0) return
        var from = tag(lines[begins], lines[begins].indexOfFirst { it != ' ' && it != '\t' }, "<summary") ?: return
        val words = ArrayList<String>()
        for (at in begins until lines.size) {
            val line = lines[at]
            val close = line.indexOf("</summary>", from, ignoreCase = true)
            line.substring(from, if (close < 0) line.length else close).trim().let { if (it.isNotEmpty()) words += it }
            if (close >= 0) {
                title = words.joinToString("\n")
                lines = listOf(line.substring(close + "</summary>".length)) + lines.drop(at + 1)
                first += at
                return
            }
            from = 0
        }
        // One that does not end is in the words, unless its end is to come.
        if (!open) return
        title = words.joinToString("\n")
        more = true
        lines = emptyList()
    }

    /** Where one ends: that line, and where in it its last tag stands. */
    class End(val line: Int, val tag: IntRange)

    companion object {
        /** A tag in a line, in letters of any size, which begins [at] a letter: where it ends. */
        private fun tag(line: String, at: Int, name: String): Int? {
            if (!line.startsWith(name, at, ignoreCase = true)) return null
            val past = at + name.length
            if (past >= line.length || line[past] !in " \t>") return null
            return line.indexOf('>', past).takeIf { it >= 0 }?.plus(1)
        }

        /** Where the `<details>` that a line begins with stands. */
        private fun details(line: String): IntRange? {
            if (ChatMarkdown.indent(line) > 3) return null
            val at = line.indexOfFirst { it != ' ' && it != '\t' }
            return if (at < 0 || line[at] != '<') null else tag(line, at, "<details")?.let { at until it }
        }

        fun interrupts(line: String) = details(line) != null

        /** Whether the last line of a text that streams may come to be one of its tags. */
        fun isBegun(line: String): Boolean {
            val tag = line.trim().lowercase()
            if (tag.length < 2 || tag[0] != '<') return false
            return listOf("<details", "<summary", "</summary>", "</details>").any { it.startsWith(tag) } ||
                (tag.startsWith("<details ") || tag.startsWith("<summary ")) && '>' !in tag
        }

        /** Which of [lines] begins a part that ends. A tag in code is none. */
        fun ends(lines: List<String>): Map<Int, End> {
            val ends = HashMap<Int, End>()
            val begun = ArrayList<Int?>()
            var fence: Fence? = null
            for ((number, line) in lines.withIndex()) {
                val open = fence
                if (open != null) {
                    if (open.closes(line)) fence = null
                    continue
                }
                fence = Fence.of(line)
                if (fence != null || '<' !in line) continue
                val first = details(line)?.first
                var code = false
                var at = 0
                while (at < line.length) {
                    if (line[at] == '`') {
                        code = !code
                        while (at < line.length && line[at] == '`') at++
                        continue
                    }
                    if (line[at] != '<' || code) { at++; continue }
                    val begins = tag(line, at, "<details")
                    val closes = tag(line, at, "</details")
                    if (begins != null) begun += number.takeIf { at == first }
                    else if (closes != null && begun.isNotEmpty()) begun.removeAt(begun.lastIndex)?.let { ends[it] = End(number, at until closes) }
                    at = begins ?: closes ?: (at + 1)
                }
            }
            return ends
        }

        /** The one that begins on line [at]: none where it does not end, but in a text that streams ([open]). [ends]: what [ends] says of these lines. */
        fun of(lines: List<String>, at: Int, open: Boolean, ends: () -> Map<Int, End>): MdFolded? {
            val line = lines[at]
            val begins = details(line) ?: return null
            val end = ends()[at]
            if (end == null && !open) return null
            val behind = line.substring(begins.last + 1)
            val said = line.substring(begins).lowercase().removeSuffix(">").split(' ', '\t').drop(1).any { it == "open" || it.startsWith("open=") }
            if (end == null) return MdFolded(said, listOf(behind) + lines.drop(at + 1), at, false, null, lines.size, open)
            val inner = if (end.line == at) listOf(line.substring(begins.last + 1, end.tag.first))
                else listOf(behind) + lines.subList(at + 1, end.line) + lines[end.line].substring(0, end.tag.first)
            return MdFolded(said, inner, at, true, lines[end.line].substring(end.tag.last + 1).takeIf { !ChatMarkdown.blank(it) }, end.line + 1, open)
        }
    }
}

/** The lines that begin a note, and what is in it. */
internal object MdNotes {
    /** How the link of a name in the words begins, which leads to its note. */
    const val TO = "#^"

    fun isName(name: CharSequence) = name.isNotEmpty() && name.none { it.isWhitespace() || it in "[]^`" }

    /** The name of the note that a line begins, and what the note says there. */
    fun begins(line: String): Pair<String, String>? {
        if (ChatMarkdown.indent(line) > 3) return null
        val text = line.trimStart(' ', '\t')
        if (!text.startsWith("[^")) return null
        val end = text.indexOf("]:").takeIf { it >= 0 } ?: return null
        val name = text.substring(2, end)
        return if (isName(name)) name to text.substring(end + 2).trimStart() else null
    }

    /** Whether the last line of a text that streams may come to begin one. */
    fun isBegun(line: String): Boolean = line.trim().let { it.startsWith("[^") && it.indexOf(']').let { end -> end < 0 || end == it.lastIndex } }

    /** The lines of the one that begins [at] a line and [says] that there, and the line after them: what goes on in its paragraph, which [ends] tells, and what is set in by four after that. */
    fun lines(lines: List<String>, at: Int, says: String, ends: (Int) -> Boolean): Pair<List<String>, Int> {
        val inner = arrayListOf(says)
        var next = at + 1
        while (next < lines.size) {
            val line = lines[next]
            if (ChatMarkdown.blank(line)) inner += "" else if (ChatMarkdown.indent(line) >= 4) inner += ChatMarkdown.dedent(line, 4)
            else if (!ChatMarkdown.blank(inner.last()) && !ends(next)) inner += line else break
            next++
        }
        // Blank lines at its end belong to none.
        while (inner.size > 1 && ChatMarkdown.blank(inner.last())) { inner.removeAt(inner.lastIndex); next-- }
        return inner to next
    }

    /** The name of a note that nobody wrote is what it was in the text, as `[^a-z]` is. In one that streams ([open]) a number waits for its note. */
    fun settled(blocks: List<MdBlock>, open: Boolean): List<MdBlock> {
        val written = HashSet<String>()
        fun names(blocks: List<MdBlock>) { for (block in blocks) { if (block is MdBlock.Notes) block.notes.forEach { written += it.name.lowercase() }; names(block.inside.map { it.second }) } }
        names(blocks)
        return blocks.map { block -> block.each { settled(it, written, open) } }
    }

    fun settled(spans: List<MdSpan>, written: Set<String> = emptySet(), open: Boolean = false): List<MdSpan> {
        if (spans.none { it.note }) return spans
        return merged(spans.map { one ->
            val waits = open && one.text.all { it in '0'..'9' }
            if (one.note && !waits && one.text.lowercase() !in written) one.copy(text = "[^${one.text}]", note = false, link = null) else one
        })
    }
}

/** The blocks in it, each with its way from here: the numbers of a list's item, of a note, and of what a part that folds has under its title, which is 1. */
internal val MdBlock.inside: List<Pair<List<Int>, MdBlock>> get() = when (this) {
    is MdBlock.Quote -> blocks.mapIndexed { at, block -> listOf(at) to block }
    is MdBlock.Callout -> blocks.mapIndexed { at, block -> listOf(at) to block }
    is MdBlock.Folded -> blocks.mapIndexed { at, block -> listOf(1, at) to block }
    is MdBlock.Listing -> items.flatMapIndexed { number, item -> item.blocks.mapIndexed { at, block -> listOf(number, at) to block } }
    is MdBlock.Notes -> notes.flatMapIndexed { number, note -> note.blocks.mapIndexed { at, block -> listOf(number, at) to block } }
    else -> emptyList()
}

/** The same with the blocks in it as [with] has them. */
internal fun MdBlock.within(with: (List<MdBlock>) -> List<MdBlock>): MdBlock = when (this) {
    is MdBlock.Quote -> MdBlock.Quote(with(blocks))
    is MdBlock.Callout -> copy(blocks = with(blocks))
    is MdBlock.Folded -> copy(blocks = with(blocks))
    is MdBlock.Listing -> copy(items = items.map { it.copy(blocks = with(it.blocks)) })
    is MdBlock.Notes -> MdBlock.Notes(notes.map { it.copy(blocks = with(it.blocks)) })
    else -> this
}

/** The same with all its words, a paragraph, a title or a cell at a time, as [with] has them. */
internal fun MdBlock.each(with: (List<MdSpan>) -> List<MdSpan>): MdBlock = when (this) {
    is MdBlock.Paragraph -> MdBlock.Paragraph(with(spans))
    is MdBlock.Heading -> copy(spans = with(spans))
    is MdBlock.Table -> copy(head = head.map(with), rows = rows.map { row -> row.map(with) })
    is MdBlock.Folded -> copy(title = with(title), blocks = blocks.map { it.each(with) })
    else -> within { blocks -> blocks.map { it.each(with) } }
}

/** What small HTML says in a line of an answer: a link and a picture, by where they lead, whatever else they say. */
internal object MdTag {
    /** What the tag [name] that begins [at] a letter says beside its name, and where the tag ends, before [end]. None where it is no such tag, or does not end. */
    fun said(src: String, at: Int, end: Int, name: String): Pair<Map<String, String>, Int>? {
        var i = at + 1 + name.length
        if (!src.startsWith(name, at + 1, ignoreCase = true) || i >= end || !(src[i].isWhitespace() || src[i] in ">/")) return null
        val said = HashMap<String, String>()
        while (true) {
            while (i < end && (src[i].isWhitespace() || src[i] == '/')) i++
            if (i < end && src[i] == '>') return said to i + 1
            val from = i
            while (i < end && !src[i].isWhitespace() && src[i] !in "=>/<\"'") i++
            if (i == from) return null
            val key = src.substring(from, i).lowercase()
            var value = ""
            if (i < end && src[i] == '=') {
                i++
                val quote = if (i < end && src[i] in "\"'") src[i] else null
                val begins = if (quote == null) i else i + 1
                var past = begins
                while (past < end && if (quote == null) !src[past].isWhitespace() && src[past] != '>' else src[past] != quote) past++
                if (past >= end) return null
                value = src.substring(begins, past)
                i = if (quote == null) past else past + 1
            }
            said.putIfAbsent(key, value)
        }
    }

    /** Where one leads, a sign that HTML spells out as the sign it is. */
    fun target(value: String?): String? = value.orEmpty().replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").trim().ifEmpty { null }
}
