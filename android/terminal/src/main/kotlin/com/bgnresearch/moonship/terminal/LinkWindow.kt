package com.bgnresearch.moonship.terminal

import kotlin.math.abs

/**
 * A phone pane may show only two rows of a very long URL. Keep a bounded
 * sequence of overlapping VT snapshots. The engine remains the sole parser
 * for URL schemes, punctuation, wide cells, wrap flags and explicit OSC 8.
 */
internal class LinkWindow private constructor(
    private val columns: Int,
    private val rows: Int,
    private val tap: Long,
    private val col: Int,
    private val original: Part,
    private val direct: String?,
    private var above: Boolean,
) {
    private class Part(val first: Long, val lines: List<String>, val bytes: ByteArray) {
        // The viewport writer canonicalizes OSC 8 with an empty ID.
        val hasLinks get() = hasLinks(bytes)
        fun namesDestination(url: String) = bytes.indexOf(']'.code.toByte()) >= 0 &&
            bytes.decodeToString().contains("\u001b]8;;" + url + "\u001b\\")
    }
    private val parts = ArrayDeque<Part>().apply { add(original) }
    private val step = maxOf(1, rows - 1)
    private var bytes = original.bytes.size
    private var link = direct
    private var done = false

    /** A null request means the window is complete. Never offer a known
     * truncated prefix if we cannot verify the page that follows it. */
    var request: Long? = null
        private set
    val result get() = if (request == null) link else null
    val likelyAddress get() = direct != null ||
        original.lines.take((tap - original.first).toInt() + 1).any { line ->
            line.any { it in "/?&=#%" } && (possibleFragment(line) || hasScheme(line))
        }

    /**
     * A single-row viewport cannot serialize its trailing soft wrap, and a
     * long token can cross dozens of small pages. For locally retained rows,
     * copy the logical lines once. VT removes only its own soft newlines
     * (including wide-glyph spacers). Replay plain text at the same width
     * and require the tapped page to match before using the engine's URL.
     */
    fun resolveRetained(screen: TerminalScreen): Boolean {
        if (screen.history == TerminalHistory.NONE || rows > 8 || screen.first > Long.MAX_VALUE - rows ||
            screen.synchronizedDrawing || original.first < screen.start ||
            original.hasLinks) return false
        val reach = minOf(255, 16_384 / columns)
        if (reach < rows) return false
        val end = screen.first + rows - 1
        if (tap > end) return false
        val first = maxOf(screen.start, tap - reach)
        val last = tap + minOf(end - tap, reach.toLong())
        val height = (last - first + 1).toInt()
        if (height <= rows) return false
        val text = screen.copyText(TerminalPosition(first, 0), TerminalPosition(last, columns - 1))
        if (text.length > MAX_BYTES || text.any { it != '\n' && it.isISOControl() }) return false
        val bytes = text.replace("\n", "\r\n").encodeToByteArray()
        if (bytes.size > MAX_BYTES) return false
        TerminalScreen(columns, height, initial = bytes, history = TerminalHistory.NONE).use { grid ->
            val lines = matchingLines(grid, first) ?: return false
            val row = (tap - first).toInt()
            val url = grid.link(row, col)
            // The prefix may live on the server, before the local ring.
            // Let the numbered request path look for it on an explicit tap.
            if (url == null && above && screen.history == TerminalHistory.RECENT &&
                first == screen.start && first > 0) return false
            // A plain copy forgets the boundary between a URL and the
            // visible label of a different OSC 8 link. In that case use the
            // exact VT path below, including for labels on adjacent pages.
            if (url != null && !plainContext(screen, first, lines, row)) return false
            link = url?.takeIf { (direct == null || it.startsWith(direct)) && (last == end || !needsMore(lines, it)) }
            return true
        }
    }

    private fun plainContext(screen: TerminalScreen, first: Long, lines: List<String>, row: Int): Boolean {
        var start = row
        var end = row
        while (start > 0 && lines[start - 1].isNotBlank()) start--
        while (end < lines.lastIndex && lines[end + 1].isNotBlank()) end++
        var budget = MAX_BYTES
        for (offset in start..end step rows) {
            val data = screen.viewport(first + offset)
            budget -= data.size
            if (budget < 0 || hasLinks(data)) return false
        }
        return true
    }

    fun advance(start: Long, end: Long, local: (Long) -> TerminalScreen?) {
        request = null
        while (!done) {
            val before = parts.first()
            val after = parts.last()
            val first = before.first
            val last = after.first
            val older = above && first > start && before.lines.first().isNotBlank()
            if (!older && above) {
                above = false
                link = resolve()
            }
            if (!older) {
                val tail = if (rows == 1 && link == null) parts.takeLast(8).map { it.lines.single() } else after.lines
                if (last >= end || !needsMore(tail, link)) return
            }
            val top = if (older) maxOf(start, first - step) else last + minOf(end - last, step.toLong())
            val count = maxOf(last, top) - minOf(first, top) + rows
            if (count > 511 || count * columns > 128 * 1024 || parts.size >= 32 || bytes > MAX_BYTES) {
                if (!older) link = null
                return
            }
            val source = local(top)
            if (source == null) {
                request = top
                return
            }
            val next = part(source)
            if (source.first != top || source.alternate || source.rows != rows || source.columns != columns ||
                next.bytes.size > MAX_BYTES - bytes || !matches(next, if (older) before else after)) {
                link = null
                done = true
                return
            }
            bytes += next.bytes.size
            if (older) {
                parts.addFirst(next)
                above = next.lines.take((first - top).toInt()).all { !hasScheme(it) && possibleFragment(it) }
                if (!above) link = resolve()
            } else {
                parts.addLast(next)
                link = resolve()
            }
        }
    }

    private fun matches(next: Part, edge: Part): Boolean {
        val overlap = rows - abs(next.first - edge.first).toInt()
        if (overlap <= 0) return rows == 1
        val a = if (next.first < edge.first) next else edge
        val b = if (a === next) edge else next
        for (i in 0 until overlap) if (a.lines[rows - overlap + i] != b.lines[i]) return false
        return true
    }

    private fun matchingLines(grid: TerminalScreen, first: Long): List<String>? {
        if (grid.first != 0L) return null
        val lines = grid.text.split('\n')
        val start = (original.first - first).toInt()
        if (original.lines.indices.any { lines.getOrNull(start + it) != original.lines[it] }) return null
        return lines
    }

    private fun resolve(): String? {
        if (parts.size == 1) return direct
        val first = parts.first().first
        val height = (parts.last().first - first).toInt() + maxOf(2, rows)
        // DECOM lets us replay the engine's own numbered viewports at
        // different origins without interpreting or editing escape codes.
        // A one-row overlap restores the last soft wrap of each viewport.
        TerminalScreen(columns, height, history = TerminalHistory.NONE).use { grid ->
            for (part in parts) {
                val origin = (part.first - first + 1).toInt()
                grid.feed(("\u001b[" + origin + ";" + height + "r\u001b[?6h").encodeToByteArray())
                grid.feed(part.bytes)
            }
            if (matchingLines(grid, first) == null) {
                done = true
                return null
            }
            val row = (tap - first).toInt()
            val exact = grid.link(row, col)
            val resolved = (if (rows == 1) singleRowLink(grid, row, exact) else exact) ?: return null
            // Replaying a later viewport restores the shared row's wrap
            // flag. It must never supply a new explicit destination for
            // the same visible label, even when the URL shares a prefix.
            if (parts.any { it.first > original.first && it.first <= tap && it.namesDestination(resolved) }) {
                done = true
                return null
            }
            return resolved.takeIf { direct == null || it.startsWith(direct) }
        }
    }

    /** A one-row remote viewport has no overlap and carries no trailing
     * wrap flag. Check both interpretations with the same VT parser. If
     * prose could be part of a longer token, never open the shorter prefix.
     * Only a split scheme or URL syntax can justify extending it. */
    private fun singleRowLink(grid: TerminalScreen, row: Int, exact: String?): String? {
        if (parts.any { it.hasLinks }) return exact
        val lines = parts.map { it.lines.single() }
        val text = buildString {
            for ((i, line) in lines.withIndex()) {
                if (i > 0 && (line.isEmpty() || grid.copy(i - 1, columns - 1, i - 1, columns - 1).isEmpty()))
                    append("\r\n")
                append(line)
            }
        }
        TerminalScreen(columns, lines.size, initial = text.encodeToByteArray(), history = TerminalHistory.NONE).use { soft ->
            if (soft.first != 0L || soft.text.split('\n') != lines) return null
            val joined = soft.link(row, col) ?: return null
            if (joined == exact || joined == link) return joined
            if (exact != null && !joined.startsWith(exact)) return null
            val tail = lines.last().takeWhile { !it.isWhitespace() && it !in BORDERS }
            // The parser trims a trailing dot or '?' until the domain or
            // query continues. Keep probing an incomplete, split scheme.
            if (tail == lines.last() && lines.none(::hasScheme) && needsMore(lines, joined)) return joined
            if (tail.isEmpty() || !joined.endsWith(tail)) return null
            val head = joined.dropLast(tail.length)
            return joined.takeIf {
                head.isNotEmpty() && head.last() in "?&#=-_~%" || tail.any { it in "/?&#=%" }
            }
        }
    }

    companion object {
        private fun hasLinks(bytes: ByteArray) =
            bytes.indexOf(']'.code.toByte()) >= 0 && bytes.decodeToString().contains("\u001b]8;;")

        private fun needsMore(lines: List<String>, address: String?): Boolean {
            val last = lines.last().trim { it.isWhitespace() || it in BORDERS }
            if (last.isEmpty()) return false
            val token = last.takeLastWhile { !it.isWhitespace() && it !in BORDERS }
            if (address == null) {
                // The scheme or authority can itself straddle a tiny pane.
                return partialScheme(lines.takeLast(8).joinToString(""))
            }
            return address.endsWith(token) || token.endsWith(address) ||
                token.trimEnd('.', ',', ':', ';', '!', '?', '\'', ')', ']', '}', '。', '，', '！', '？')
                    .let { it.isNotEmpty() && address.endsWith(it) }
        }

        private const val MAX_BYTES = 2 shl 20
        private const val BORDERS = "│┃┆┊║╎▏|"
        private fun hasScheme(line: String) = line.contains("https://", true) || line.contains("http://", true)
        private fun partialScheme(line: String) = (1..8).any {
            line.endsWith("https://".take(it), true) || line.endsWith("http://".take(it), true)
        }
        private fun possibleFragment(line: String): Boolean {
            val word = line.trim { it.isWhitespace() || it in BORDERS }
            return word.isNotEmpty() && word.none { it.isWhitespace() || it in BORDERS }
        }
        private fun part(page: TerminalScreen) = Part(page.first, page.text.split('\n'), page.viewport(page.first))

        /** A full terminal line may be a deliberate hard wrap. Once VT
         * autowrap is already carrying an address, a change to an explicit
         * newline followed by a standalone word is a stronger boundary. */
        fun checkBoundary(page: TerminalScreen, row: Int, url: String): String? {
            val lines = page.text.split('\n')
            val last = page.columns - 1
            for (i in maxOf(2, row) until lines.size) {
                val word = lines[i]
                if (word.isEmpty() || !word.all { it.isLetter() } || !url.endsWith(word)) continue
                val head = url.dropLast(word.length)
                if (head.isEmpty() || head.endsWith("://") || head.last() in "?&#=-_~%" ||
                    !head.endsWith(lines[i - 1])) continue
                if ('\n' !in page.copy(i - 1, last, i, 0) || '\n' in page.copy(i - 2, last, i - 1, 0)) continue
                val prior = page.copy(0, 0, i - 1, last).substringAfterLast('\n')
                if (!prior.endsWith(head) || row < i && '\n' in page.copy(row, 0, i - 1, last)) continue
                // An OSC 8 target has absolute priority over its visible label.
                if (page.viewport(page.first).decodeToString().contains("\u001b]8;;" + url + "\u001b\\")) return url
                return if (row == i) null else head
            }
            return url
        }

        fun start(page: TerminalScreen, row: Int, col: Int, direct: String?): LinkWindow? {
            if (page.alternate || page.rows * page.columns > 65536 || page.synchronizedDrawing ||
                row !in 0 until page.rows || col !in 0 until page.columns) return null
            var above = false
            if (direct == null) {
                val head = page.frame.cellAt(row, col)
                if (page.copy(row, head, row, head).isBlank()) return null
                // Text following the touched cell (e.g. "…/doc ok") is
                // irrelevant to whether the prefix is on an earlier page.
                val prefix = page.copy(row, 0, row, head)
                above = possibleFragment(prefix) && !hasScheme(prefix)
                if (!above) {
                    val line = page.copy(row, 0, row, page.columns - 1)
                    if (!hasScheme(line) && !partialScheme(line)) return null
                }
            }
            val lines = page.text.split('\n')
            if (lines.size != page.rows) return null
            above = above && (0 until row).all { possibleFragment(lines[it]) && !hasScheme(lines[it]) }
            // A URL wholly inside a historical page needs no serialized
            // VT snapshot, nor does unrelated text between hard breaks.
            if (!above && !needsMore(lines, direct)) return null
            val source = Part(page.first, lines, page.viewport(page.first))
            if (source.bytes.size > MAX_BYTES || direct != null && source.namesDestination(direct)) return null
            return LinkWindow(page.columns, page.rows, page.first + row, col, source, direct, above)
        }
    }
}
