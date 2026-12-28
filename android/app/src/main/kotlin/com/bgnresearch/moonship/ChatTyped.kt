package com.bgnresearch.moonship

/* What a person wrote to an agent, read so that it looks as it was meant and says all that was typed. Read are code between its fences or backticks, lists, quotes, tables,
 * headings, links and what stands between `**` or `*`: where both signs are there, and each line on its own. A list keeps the numbers it was typed with, for they may be answers to
 * as many questions, and a line the blanks before it, for it may be code nobody put in a fence. HTML, a formula, an escape and what only an agent writes are text here. The rules
 * are the window's (`talk/markdown/typed.rs`), the cases the list `typed` in `tests/markdown/cases.json`. */
internal object ChatTyped {
    fun read(text: String): List<MdBlock> = Typed(ChatMarkdown.lines(text), 0).read()

    private val read = object : android.util.LruCache<String, List<MdBlock>>(200) {}

    /** What a message looks like where that is more than its words: code, a list, a table, a link or a mark in it. None where it is its words alone, or where they name a conversation. */
    fun looks(words: String): List<MdBlock> {
        if (words.none { it in "`*#>|/-+~" || it in '0'..'9' }) return emptyList()
        return read.get(words) ?: looked(words).also { read.put(words, it) }
    }

    fun looked(words: String): List<MdBlock> {
        val blocks = read(words)
        val plain = blocks.all { block -> block is MdBlock.Paragraph && block.spans.all { it == MdSpan(it.text) } }
        return if (plain || Reached.all(words).isNotEmpty()) emptyList() else blocks
    }

    /** The words of one line, or of a cell. */
    fun spans(text: String): List<MdSpan> = TypedLine(text).read()
}

private class Typed(private val lines: List<String>, private val depth: Int) {
    private val n = lines.size
    private val reader = Blocks(lines, open = false, depth)
    private val nests = depth < ChatMarkdown.DEEPEST
    /** For each of the two marks of a fence how many of it nothing closes any more. */
    private val unclosed = HashMap<Char, Int>()

    fun read(): List<MdBlock> {
        val out = ArrayList<MdBlock>()
        var i = 0
        while (i < n) {
            if (ChatMarkdown.blank(lines[i])) { i++; continue }
            val (block, next) = begins(i)?.invoke() ?: paragraph(i)
            out += block
            i = next
        }
        return out
    }

    /** What begins on a line that is no paragraph, to be read. */
    private fun begins(i: Int): (() -> Pair<MdBlock, Int>)? {
        val line = lines[i]
        val indent = ChatMarkdown.indent(line)
        if (indent > 3) return null
        val text = ChatMarkdown.dedent(line, indent)
        reader.fence(text)?.let { fence ->
            if (fence.length >= (unclosed[fence.char] ?: Int.MAX_VALUE)) return null
            // One that nothing closes is text.
            val end = (i + 1 until n).firstOrNull { reader.closes(lines[it], fence) }
            if (end == null) { unclosed[fence.char] = fence.length; return null }
            return { MdBlock.Code(fence.lang, lines.subList(i + 1, end).joinToString("\n") { ChatMarkdown.dedent(it, indent) }, false, fence.name) to end + 1 }
        }
        reader.heading(text)?.takeIf { it.second.isNotEmpty() }?.let { (level, words) -> return { MdBlock.Heading(level, ChatTyped.spans(words)) to i + 1 } }
        if (reader.rule(text) && !text.startsWith("<")) return { MdBlock.Rule to i + 1 }
        if (quotes(line)) return { quote(i) }
        mark(line)?.let { return { list(i, it) } }
        return reader.typedTable(i)?.let { (table, next) -> { table to next } }
    }

    /** A sign of a quote with nothing right behind it, as the prompts of a shell in a shell have it. */
    private fun quotes(line: String): Boolean {
        val text = line.trimStart(' ', '\t')
        return nests && ChatMarkdown.indent(line) <= 3 && text.startsWith('>') && (text.length == 1 || text[1].isWhitespace())
    }

    private fun quote(start: Int): Pair<MdBlock, Int> {
        var end = start
        while (end < n && quotes(lines[end])) end++
        return MdBlock.Quote(Typed(lines.subList(start, end).map { it.trimStart(' ', '\t').drop(1).let { rest -> if (rest.startsWith(' ') || rest.startsWith('\t')) rest.drop(1) else rest } }, depth + 1).read()) to end
    }

    private fun mark(line: String) = if (nests) reader.mark(line)?.takeIf { it.text } else null

    /** The list that begins on a line with a [first] sign, and the line after it. What is set in further than a sign is of its item, and nothing else. */
    private fun list(start: Int, first: Blocks.Mark): Pair<MdBlock, Int> {
        val items = ArrayList<MdBlock.Item>()
        var mark = first
        var i = start
        while (true) {
            val sign = lines[i].trimStart(' ', '\t').takeWhile { it != ' ' && it != '\t' }
            val usual = if (first.ordered) sign == "${first.number.toLong() + items.size}." else sign != "+"
            val own = arrayListOf(mark.first.trimEnd())
            i++
            while (i < n) {
                val at = ChatMarkdown.indent(lines[i])
                if (ChatMarkdown.blank(lines[i])) own += "" else if (at > mark.at) own += ChatMarkdown.dedent(lines[i], minOf(mark.content, at)) else break
                i++
            }
            while (own.size > 1 && ChatMarkdown.blank(own.last())) { own.removeAt(own.lastIndex); i-- }
            items += MdBlock.Item(mark.check, Typed(own, depth + 1).read(), if (usual) "" else sign)
            val next = (i until n).firstOrNull { !ChatMarkdown.blank(lines[it]) } ?: break
            mark = mark(lines[next])?.takeIf { it.ordered == first.ordered } ?: break
            i = next
        }
        return MdBlock.Listing(first.ordered, first.number, items) to i
    }

    /** The lines from one on that are one paragraph, each as it was typed, and the line after them. */
    private fun paragraph(start: Int): Pair<MdBlock, Int> {
        val spans = ArrayList<MdSpan>()
        // The words of the last of them, until another begins.
        val text = StringBuilder()
        var style: MdSpan? = null
        fun flush() { style?.let { spans += it.copy(text = text.toString()) }; text.clear() }
        fun add(span: MdSpan) {
            if (style?.sameStyle(span) != true) { flush(); style = span }
            text.append(span.text)
        }
        var i = start
        while (true) {
            ChatTyped.spans(lines[i].trimEnd()).forEach(::add)
            i++
            if (i >= n || ChatMarkdown.blank(lines[i]) || begins(i) != null) { flush(); return MdBlock.Paragraph(spans) to i }
            add(MdSpan("\n"))
        }
    }
}

/** The marks within one line that a person typed: those of which both are there, with no letter right outside them. */
private class TypedLine(private val src: String) {
    private val out = ArrayList<MdSpan>()
    private val ends by lazy(LazyThreadSafetyMode.NONE) { Ends(src, 0, src.length) }
    /** Signs that nothing closes from there on: so it is for what follows, too. */
    private val none = HashSet<String>()

    fun read(): List<MdSpan> {
        parse(0, src.length, MdSpan(""), 0)
        return out
    }

    private fun emit(text: String, style: MdSpan) {
        if (text.isEmpty()) return
        val span = style.copy(text = text)
        val last = out.lastOrNull()
        if (last != null && last.sameStyle(span)) out[out.lastIndex] = last.copy(text = last.text + text) else out += span
    }

    private fun parse(start: Int, end: Int, style: MdSpan, depth: Int) {
        val text = StringBuilder()
        fun flush() { emit(text.toString(), style); text.clear() }
        val deep = depth >= ChatMarkdown.DEEPEST
        var i = start
        while (i < end) {
            val c = src[i]
            if (c == '`') {
                val run = run(i, end)
                val past = ends.code[i]
                if (past > i + run && past <= end) {
                    flush()
                    emit(codeWords(src.substring(i + run, past - run)), style.copy(code = true))
                    i = past
                } else { text.append(src, i, i + run); i += run }
                continue
            }
            if (style.link == null) {
                val link = if (c == '[' && !deep && (i == 0 || !(src[i - 1].isLetterOrDigit() || src[i - 1] in "_)]"))) linkAt(src, i, end, ends)?.takeIf { it.third <= end } else null
                if (link != null) {
                    flush()
                    parse(i + 1, link.first, style.copy(link = link.second), depth + 1)
                    i = link.third
                    continue
                }
                val past = if (c == 'h') addressEnd(src, i, end) else if (c == '/' || c == '~') pathEnd(i, end) else null
                if (past != null) {
                    flush()
                    emit(src.substring(i, past), style.copy(link = src.substring(i, past)))
                    i = past
                    continue
                }
            }
            if (c == '*' || c == '~') {
                val run = run(i, end)
                val sign = src.substring(i, i + run)
                val opens = !deep && (if (c == '~') run == 2 else run <= 3) && i + run < end && !src[i + run].isWhitespace() && (i == 0 || !src[i - 1].isLetterOrDigit()) && sign !in none
                val close = if (opens) closer(i + run, c, run) else null
                if (opens && close == null) none += sign
                if (close != null && close < end) {
                    flush()
                    parse(i + run, close, if (c == '~') style.copy(strike = true) else style.copy(bold = style.bold || run > 1, italic = style.italic || run != 2), depth + 1)
                    i = close + run
                } else { text.append(sign); i += run }
                continue
            }
            text.append(c)
            i++
        }
        flush()
    }

    private fun run(at: Int, end: Int): Int { var past = at; while (past < end && src[past] == src[at]) past++; return past - at }

    private fun closer(from: Int, c: Char, size: Int): Int? {
        var at = from
        while (at < src.length) {
            if (src[at] == '`') { at = ends.code[at]; continue }
            if (src[at] == '\\') { at += 2; continue }
            if (src[at] != c) { at++; continue }
            val run = run(at, src.length)
            if (run == size && at > from && !src[at - 1].isWhitespace() && (at + run == src.length || !src[at + run].isLetterOrDigit())) return at
            at += run
        }
        return null
    }

    /** Where a whole path to a file ends that stands as it is at a letter, `/…/name.ext` or `~/…/name.ext`. */
    private fun pathEnd(at: Int, to: Int): Int? {
        if (at > 0 && !(src[at - 1].isWhitespace() || src[at - 1] in "\"'(“[`")) return null
        val from = if (src[at] == '~') { if (at + 1 < to && src[at + 1] == '/') at + 2 else return null } else if (at + 1 < to && src[at + 1] != '/') at + 1 else return null
        var end = from
        while (end < to && !src[end].isWhitespace() && src[end] !in "\"'<>()[]`“”") end++
        while (end > from && src[end - 1] in ".,:;!?*_") end--
        val path = src.substring(at, end)
        return end.takeIf { '/' in path.drop(1) && ChatLink.ends(path) }
    }
}
