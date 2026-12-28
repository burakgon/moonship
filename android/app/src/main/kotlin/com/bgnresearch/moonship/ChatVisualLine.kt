package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem

/** A page that an answer shows: the name of its file alone, in the folder of the conversation's pages, and what it is called. */
internal data class ChatVisual(val file: String, val title: String)

/** The line of an answer that shows a page, `::moonship-visual{file="…" title="…"}`, as every Moonship client reads it: the rule is the program's, `chat/visuals/line.rs`, and the cases are
 * those of `crates/moonship/tests/markdown/pages.json`, which the tests run. The answer's words stay as the agent wrote them: who draws them, copies them or tells them elsewhere asks here. */
internal object VisualLines {
    private const val MARK = "::moonship-visual{"
    /** The longest line that is looked at, the longest name and the longest title, in characters. */
    private const val LINE = 512
    private const val NAME = 128
    private const val TITLE = 120
    /** No more of one answer are shown: the lines after them stay words. */
    private const val MOST = 8

    /** The page that the whole of [line] shows; none where it is any other line. */
    fun named(line: String): ChatVisual? {
        val whole = line.removeSuffix("\n").removeSuffix("\r")
        val said = whole.trimStart(' ')
        if (whole.length - said.length > 3 || !said.startsWith(MARK) || whole.codePointCount(0, whole.length) > LINE) return null
        var rest = said.substring(MARK.length).trimEnd(' ', '\t').takeIf { it.endsWith('}') }?.dropLast(1)?.trimStart(' ', '\t') ?: return null
        val all = LinkedHashMap<String, String>()
        while (rest.isNotEmpty()) {
            val begins = rest.indexOf("=\"")
            val ends = if (begins < 0) -1 else rest.indexOf('"', begins + 2)
            if (ends < 0) return null
            val name = rest.substring(0, begins)
            val value = rest.substring(begins + 2, ends)
            val after = rest.substring(ends + 1)
            rest = after.trimStart(' ', '\t')
            if (name.isEmpty() || !name.all { it in 'a'..'z' } || value.any { it == '\\' || it.isISOControl() } || name in all || rest.isNotEmpty() && rest.length == after.length) return null
            all[name] = value
        }
        val file = all["file"]?.takeIf(::isFile) ?: return null
        val title = all["title"].orEmpty().trim()
        return if (title.codePointCount(0, title.length) > TITLE) null else ChatVisual(file, title.ifEmpty { titled(file) })
    }

    /** Whether [name] is that of a page's file: letters, marks and digits of any script, `.`, `_` and `-`, a letter or digit first; none that leads out of its folder, and none that a system
     * keeps for something else. */
    fun isFile(name: String): Boolean {
        val base = name.removeSuffix(".html")
        if (base.length == name.length || base.isEmpty() || ".." in name || name.codePointCount(0, name.length) > NAME) return false
        return isLetter(base.codePointAt(0)) && base.codePoints().allMatch { isLetter(it) || it == '.'.code || it == '_'.code || it == '-'.code || isMark(it) } && !kept(base.substringBefore('.').lowercase())
    }

    private fun isLetter(char: Int) = Character.isAlphabetic(char) || when (Character.getType(char).toByte()) {
        Character.DECIMAL_DIGIT_NUMBER, Character.LETTER_NUMBER, Character.OTHER_NUMBER -> true
        else -> false
    }

    /** A mark that is written on the letter before it, and nothing that only joins letters or turns them. */
    private fun isMark(char: Int) = when (Character.getType(char).toByte()) {
        Character.NON_SPACING_MARK, Character.ENCLOSING_MARK, Character.COMBINING_SPACING_MARK -> true
        else -> false
    }

    /** A name that Windows gives to a device, whatever ends it: a page may be written on a disk of its. */
    private fun kept(base: String) = base in listOf("con", "prn", "aux", "nul") || base.length == 4 && (base.startsWith("com") || base.startsWith("lpt")) && base[3] in "0123456789¹²³"

    /** What a page without a title goes by: its file's name, without the four letters at its end that make it a new one. */
    private fun titled(file: String): String {
        val name = file.removeSuffix(".html")
        val at = name.lastIndexOfAny(charArrayOf('-', '_', '.'))
        return if (at > 0 && name.length - at == 5 && name.substring(at + 1).all { it in '0'..'9' || it in 'a'..'f' }) name.substring(0, at) else name
    }

    /** A page where an answer shows it: the place of its line, with the line's end. */
    data class Placed(val line: IntRange, val visual: ChatVisual)

    /** The pages that [text] shows, each with where it does. */
    fun placed(text: String): List<Placed> {
        if (MARK !in text) return emptyList()
        val all = ArrayList<Placed>()
        Lines(text).each { from, end, visual -> if (visual != null) all += Placed(from until end, visual) }
        return all
    }

    /** [text] without its last line where that may yet become one that shows a page: what is shown of words that still come. */
    fun coming(text: String): String {
        val from = text.lastIndexOf('\n') + 1
        val said = text.substring(from).trimStart(' ')
        val begun = said.isNotEmpty() && text.length - from - said.length <= 3 && '\r' !in said && text.codePointCount(from, text.length) <= LINE && (MARK.startsWith(said) || said.startsWith(MARK))
        if (!begun) return text
        // In code it is as it stands there.
        val before = text.substring(0, from)
        return if (Lines(before).apply { each { _, _, _ -> } }.inCode) text else before
    }

    /** [text] without the lines that show a page, each with a blank line beside it: how an answer is copied, quoted, and told elsewhere. */
    fun without(text: String): String {
        if (placed(text).isEmpty()) return text
        val kept = StringBuilder(text.length)
        // Whether what stands before the next line is nothing, or ends in a blank one; and whether a page stood there.
        var blank = true
        var gone = false
        Lines(text).each { from, end, visual ->
            val nothing = (from until end).all { text[it].isWhitespace() }
            when {
                visual != null -> gone = blank
                nothing && gone -> gone = false
                else -> {
                    kept.append(text, from, end)
                    blank = nothing
                    gone = false
                }
            }
        }
        val first = kept.indexOfFirst { !it.isWhitespace() }.let { if (it < 0) kept.length else it }
        val begins = kept.lastIndexOf("\n", first - 1).let { if (first == 0) 0 else it + 1 }
        return kept.substring(begins, maxOf(kept.trimEnd().length, begins))
    }

    /** A text line by line, each with its line end, and the page that it shows: in no code, list or quote, and [MOST] in all. */
    private class Lines(private val text: String) {
        /** The mark that opened the code the next line is in, and from which column on it is code of a list's item. */
        private var code: Pair<String, Int>? = null
        /** Where the words of the list's item begin that the next line may be in. */
        private var item = 0
        /** Whether the line before had nothing in it. */
        private var gap = true
        private var shown = 0
        /** The text ends in code that is not closed. */
        val inCode get() = code != null

        fun each(line: (from: Int, end: Int, visual: ChatVisual?) -> Unit) {
            var from = 0
            while (from < text.length) {
                val end = text.indexOf('\n', from).let { if (it < 0) text.length else it + 1 }
                line(from, end, page(text.substring(from, end)))
                from = end
            }
        }

        private fun page(line: String): ChatVisual? {
            val said = line.trim()
            val indent = line.length - line.trimStart(' ').length
            val fence = said.trimStart('`', '~')
            val mark = said.substring(0, said.length - fence.length).takeIf { mark -> indent <= 3 && mark.length >= 3 && mark.all { it == mark[0] } }
            code?.let { (opened, from) ->
                if (said.isEmpty() || indent >= from) {
                    if (mark != null && fence.isEmpty() && mark[0] == opened[0] && mark.length >= opened.length) code = null
                    return null
                }
                // Out of the item it was in.
                code = null
                item = 0
            }
            val gap = gap
            this.gap = said.isEmpty()
            if (said.isEmpty()) return null
            val within = item > 0 && indent >= item
            if (mark != null && (mark[0] == '~' || '`' !in fence)) {
                if (!within) item = 0
                code = mark to item
                return null
            }
            if (within) return null
            words(line)?.let {
                item = it
                return null
            }
            val visual = if (shown < MOST) named(line) else null
            // A line right under an item's words goes on with them.
            if (visual != null || gap || said[0] == '>' || said[0] == '#' || rule(said)) item = 0
            if (visual != null) shown++
            return visual
        }

        /** Whether [said] is a line across the page. */
        private fun rule(said: String) = said[0] in "-*_" && said.all { it == said[0] || it == ' ' || it == '\t' } && said.count { it == said[0] } >= 3

        /** Where the words of the list's item begin that [line] begins with. */
        private fun words(line: String): Int? {
            val whole = line.trimEnd()
            val said = whole.trimStart(' ')
            val digits = said.takeWhile { it in '0'..'9' }.length
            val mark = when (digits) {
                0 -> if (said[0] in "-*+") 1 else 0
                in 1..9 -> digits + if (said.getOrNull(digits).let { it == '.' || it == ')' }) 1 else 0
                else -> 0
            }
            val words = said.substring(mark).trimStart(' ', '\t')
            val blanks = said.length - mark - words.length
            if (rule(said) || mark == digits || blanks == 0 && words.isNotEmpty()) return null
            return whole.length - said.length + mark + if (blanks in 1..4) blanks else 1
        }
    }
}

/** What an answer reads as, with each page that it shows as a block of its own where its line is: the words before it and after it are read by themselves, as [read] does. [open]: it is
 * still written, and its last line is held back where that may yet become a page. */
internal fun answerBlocks(text: String, open: Boolean, read: (String, Boolean) -> List<MdBlock>): List<MdBlock> {
    val words = if (open) VisualLines.coming(text) else text
    val placed = VisualLines.placed(words)
    if (placed.isEmpty()) return read(words, open)
    return buildList {
        var from = 0
        placed.forEachIndexed { at, (line, page) ->
            addAll(read(words.substring(from, line.first), false))
            add(MdBlock.Page(page, at))
            from = line.last + 1
        }
        addAll(read(words.substring(from), open))
    }
}

/** Whether pages are shown in it: in what an agent said, and not in a plan. */
private val ChatItem.showsPages get() = kind == "text" && json.opt("plan") != true

/** The blocks of what an agent said in the chat. */
internal val ChatItem.answerBlocks: List<MdBlock> get() = if (showsPages) answerBlocks(text, open, ::readCached) else readCached(text, open)

/** Its words as they are told elsewhere: an answer's without the lines that show a page. Who wrote such a line in a message meant the words of it. */
internal val ChatItem.plainWords: String get() = if (showsPages) VisualLines.without(text) else text
