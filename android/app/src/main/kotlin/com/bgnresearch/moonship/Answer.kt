package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentMessage

/** Text from the computer is untrusted data. No HTML, embedded downloads,
 * custom schemes or executable spans. Every parse has a plain-text fallback. */
internal sealed interface AnswerBlock {
    data class Body(val text: String, val heading: Int = 0, val quoted: Boolean = false) : AnswerBlock
    data class Code(val language: String, val text: String) : AnswerBlock
    data object Divider : AnswerBlock
    data class Table(val columns: List<Align>, val cells: List<List<String>>, val source: String) : AnswerBlock
    enum class Align { Left, Center, Right }
}

internal fun answerBlocks(text: String): List<AnswerBlock> {
    fun plain() = listOf(AnswerBlock.Body(text))
    if (text.length > 192 * 1024 || text.toByteArray().size > 192 * 1024) return plain()
    val lines = text.lines()
    if (lines.size > 16_384) return plain()
    val blocks = ArrayList<AnswerBlock>()
    val body = ArrayList<String>()
    var quoted = false
    var cells = 512
    fun flush() {
        if (body.isNotEmpty()) blocks.add(AnswerBlock.Body(body.joinToString("\n"), quoted = quoted))
        body.clear()
    }
    var i = 0
    while (i < lines.size) {
        if (blocks.size >= 512) return plain()
        val line = lines[i]
        val left = line.trimStart(' ')
        val isQuote = left.startsWith('>')
        if (quoted != isQuote) { flush(); quoted = isQuote }
        val first = left.firstOrNull()
        val delimiter = if (first == '`' || first == '~') left.takeWhile { it == first } else ""
        val title = if (first == '#') left.takeWhile { it == '#' }.length else 0
        val grid = if (!isQuote && '|' in left) answerTable(lines, i, cells) else null
        when {
            delimiter.length >= 3 -> {
                flush()
                val language = left.drop(delimiter.length).trimStart().takeWhile { !it.isWhitespace() }
                    .filter { it.isLetterOrDigit() || it in "+#-." }.take(24)
                val start = ++i
                while (i < lines.size) {
                    val end = lines[i].trimStart(' ')
                    if (end.startsWith(delimiter) && end.all { it.isWhitespace() || it == first }) break
                    i++
                }
                blocks += AnswerBlock.Code(language, lines.subList(start, i).joinToString("\n"))
            }
            isQuote -> body += left.drop(1).trimStart(' ')
            left.isEmpty() -> flush()
            grid != null -> {
                flush()
                blocks += grid
                cells -= grid.columns.size * grid.cells.size
                i += grid.cells.size
            }
            left == "---" || left == "***" -> {
                flush()
                blocks += AnswerBlock.Divider
            }
            title in 1..6 && left.getOrNull(title) == ' ' -> {
                flush()
                blocks += AnswerBlock.Body(left.drop(title + 1), heading = title)
            }
            left.startsWith("- ") || left.startsWith("* ") -> {
                flush()
                blocks += AnswerBlock.Body("• " + left.drop(2))
            }
            else -> body += line
        }
        i++
    }
    flush()
    return blocks.ifEmpty { plain() }
}

private fun answerTable(lines: List<String>, at: Int, budget: Int): AnswerBlock.Table? {
    val rule = lines.getOrNull(at + 1) ?: return null
    if (budget < 4 || rule.length > 1024 || '-' !in rule || rule.any { it !in "-:| \t" }) return null
    val header = cells(lines[at]) ?: return null
    val rules = cells(rule) ?: return null
    if (header.size != rules.size || header.all(String::isEmpty)) return null
    val columns = rules.map { spec ->
        val middle = spec.removePrefix(":").removeSuffix(":")
        if (middle.isEmpty() || middle.any { it != '-' }) return null
        when {
            !spec.endsWith(':') -> AnswerBlock.Align.Left
            spec.startsWith(':') -> AnswerBlock.Align.Center
            else -> AnswerBlock.Align.Right
        }
    }
    val matrix = arrayListOf(header)
    var end = at + 2
    while (end < lines.size) {
        val row = cells(lines[end]) ?: break
        if (row.size != header.size) break
        if (matrix.size >= 96 || (matrix.size + 1) * row.size > budget) return null
        matrix += row
        end++
    }
    if (matrix.size == 1) return null
    return AnswerBlock.Table(columns, matrix, lines.subList(at, end).joinToString("\n"))
}

private fun cells(line: String): List<String>? {
    if (line.length > 8192 || '|' !in line || line.toByteArray().size > 8192) return null
    val raw = line.trim().removePrefix("|")
    val result = ArrayList<String>()
    val cell = StringBuilder()
    var escaped = false
    var split = false
    for (ch in raw) {
        split = ch == '|' && !escaped
        when {
            escaped -> {
                if (ch != '|') cell.append('\\')
                cell.append(ch)
                escaped = false
            }
            ch == '\\' -> escaped = true
            split -> {
                if (result.size >= 16) return null
                result += cell.toString().trim()
                cell.clear()
            }
            else -> cell.append(ch)
        }
    }
    if (escaped) cell.append('\\')
    if (!split) result += cell.toString().trim()
    return result.takeIf { it.size in 2..16 }
}

internal enum class InlineStyle { Code, Bold, Italic, Strike, Link, Plain }
internal data class InlineText(val content: String, val style: InlineStyle, val url: String? = null)

/** Delimiters have a short, bounded search window. Malformed markdown is
 * rendered literally. A destination must still be confirmed before opening. */
internal fun answerInline(text: String): List<InlineText> {
    fun plain() = listOf(InlineText(text, InlineStyle.Plain))
    if (text.length > 24_576 || text.toByteArray().size > 24_576) return plain()
    val out = ArrayList<InlineText>()
    var start = 0
    var index = 0
    var scans = 96 * 1024
    fun find(delimiter: String, from: Int): Int {
        var cursor = from
        while (cursor < text.length && scans > 0 && text[cursor] != '\n') {
            scans--
            if (text.startsWith(delimiter, cursor)) return cursor
            cursor++
        }
        return -1
    }
    while (index < text.length) {
        if (out.size > 512 || scans <= 0) return plain()
        val mark = when (text[index]) {
            '`' -> "`"
            '*' -> if (text.startsWith("**", index)) "**" else "*"
            '_' -> if (text.startsWith("__", index) && text.getOrNull(index - 1)?.isLetterOrDigit() != true) "__" else ""
            '~' -> if (text.startsWith("~~", index)) "~~" else ""
            '[' -> "["
            else -> ""
        }
        if (mark.isEmpty() || text.getOrNull(index - 1) == '\\') { index++; continue }
        val first = index + mark.length
        val close = find(if (mark == "[") "](" else mark, first)
        if (close <= first) { index += mark.length; continue }
        val link = if (mark == "[") find(")", close + 2) else -1
        val url = if (link > close + 2) text.substring(close + 2, link) else null
        if (mark == "[" && (url == null || !webLink(url))) { index++; continue }
        val style = when (mark) {
            "`" -> InlineStyle.Code
            "**", "__" -> InlineStyle.Bold
            "*" -> InlineStyle.Italic
            "~~" -> InlineStyle.Strike
            else -> InlineStyle.Link
        }
        if (index > start) out += InlineText(text.substring(start, index), InlineStyle.Plain)
        out += InlineText(text.substring(first, close), style, url)
        index = if (link >= 0) link + 1 else close + mark.length
        start = index
    }
    if (start < text.length) out += InlineText(text.substring(start), InlineStyle.Plain)
    return out
}

internal fun answerQuote(source: String, comment: String, existing: String): String? {
    val maximum = AgentMessage.MAX_BYTES
    if (source.length > maximum || comment.length > maximum || existing.length > maximum || source.isBlank()) return null
    val lines = source.trim().lines().joinToString("\n") { "> $it" }
    val draft = (if (existing.isEmpty()) "" else existing + "\n\n") + lines + "\n\n" + comment.trim()
    return draft.takeIf { it.toByteArray().size <= maximum }
}

internal data class ConversationItem(val id: String, val prompt: String, val answer: String)
internal data class ConversationMatch(val item: ConversationItem, val excerpt: String, val index: Int, val count: Int)

internal fun searchConversation(items: List<ConversationItem>, term: String): List<ConversationMatch> {
    val query = term.trim()
    return items.asReversed().mapNotNull { item ->
        val inAnswer = item.answer.indexOf(query, ignoreCase = true)
        val text = if (inAnswer >= 0) item.answer else item.prompt
        val found = if (inAnswer >= 0) inAnswer else item.prompt.indexOf(query, ignoreCase = true)
        if (found < 0) return@mapNotNull null
        var from = (found - 54).coerceAtLeast(0)
        if (from > 0 && text.getOrNull(from)?.isLowSurrogate() == true) from--
        var to = (found + query.length + 104).coerceAtMost(text.length)
        if (text.getOrNull(to)?.isLowSurrogate() == true) to++
        val excerpt = text.substring(from, to).replace('\n', ' ')
        ConversationMatch(item, excerpt, found - from, query.length)
    }
}
