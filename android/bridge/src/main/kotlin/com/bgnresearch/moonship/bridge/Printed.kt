package com.bgnresearch.moonship.bridge

/** What a program printed, as a chat shows it: in its colours, and a line that redraws itself as the line it is at last. A chat is no Terminal: what moves between rows, speaks with
 * a screen or gives a window its title is left out, and no code ever stands there as letters. It comes in pieces that may be cut anywhere, and only its last line can still change: what
 * is added costs no more than that line and itself. The end of it is kept, of at most [most] letters.
 *
 * The rules and their cases are those of T3 Code's `terminalOutput.ts`, under the MIT License: see LICENSE-T3CODE. The program reads the same so (`chat/printed.rs`). */
class Printed(private val most: Int = Int.MAX_VALUE) {
    /** A colour a program asked for: one of the 256 of a terminal, whose first sixteen are the theme's own, or one it mixed itself. */
    sealed interface Tint {
        data class Named(val n: Int) : Tint
        data class Mixed(val rgb: Int) : Tint
    }

    /** How words are drawn: as the program last said. [inverse]: their [ink] and their [ground] change places. */
    data class Pen(val bold: Boolean = false, val dim: Boolean = false, val italic: Boolean = false, val underline: Boolean = false, val strike: Boolean = false, val inverse: Boolean = false,
        val ink: Tint? = null, val ground: Tint? = null)

    /** Words of one look. */
    data class Run(val words: String, val pen: Pen)

    /** Its words so far, with the codes of their colours and no other. */
    private val shown = StringBuilder()
    /** Where the cursor is in a last line that was written over, and a code that is not whole yet. */
    private var pending = ""
    /** The pen its last line begins with. */
    private var pen = PLAIN

    val text: String get() = shown.toString()

    fun add(more: String) {
        val settled = shown.lastIndexOf("\n") + 1
        // Only a tab asks whether the line was written over: for all else it need not be gone through again.
        val over = pending.startsWith(WRITTEN_OVER) && '\t' !in more
        val raw = StringBuilder(shown.length - settled + pending.length + more.length).append(shown, settled, shown.length).append(if (over) pending.substring(WRITTEN_OVER.length) else pending).append(more).toString()
        shown.setLength(settled)
        val told = withoutControls(raw)
        val end = unfinished(told)
        val whole = told.substring(0, end)
        val rest = told.substring(end)
        if (moves(whole)) {
            val lines = whole.split('\n')
            var cursor = ""
            for ((n, line) in lines.withIndex()) {
                val folded = fold(line, pen)
                shown.append(folded.text)
                if (n < lines.lastIndex) {
                    shown.append('\n')
                    pen = folded.pen
                } else cursor = if (line.endsWith('\r')) "\r" else folded.cursor
            }
            pending = cursor + rest
        } else {
            val lines = whole.lastIndexOf('\n') + 1
            pen = penAfter(whole.substring(0, lines), pen)
            pending = if (over && lines == 0) WRITTEN_OVER + rest else rest
            shown.append(if ('\r' in whole) whole.replace("\r\n", "\n") else whole)
        }
        shorten()
    }

    /** Keeps the end, from the beginning of a line where one is near, in the colours that held there, and never from within a code. */
    private fun shorten() {
        if (shown.length <= most) return
        var start = shown.length - most
        val line = shown.indexOf("\n", maxOf(start - 1, 0))
        if (line >= 0 && line < start + (most + 3) / 4) start = line + 1
        else {
            val code = shown.lastIndexOf(ESC.toString(), start - 1)
            if (code >= 0) start = maxOf(start, endOf(shown, code).takeIf { it >= 0 } ?: start)
            while (start < shown.length && shown[start].isLowSurrogate()) start++
        }
        val before = penAfter(shown.substring(0, start), PLAIN)
        shown.delete(0, start)
        if (before != PLAIN) shown.insert(0, code(before))
    }

    companion object {
        /** After this many pieces the rest of a text has one look. */
        const val PIECES = 2_000
        /** How far beyond a line's end the cursor can be moved. */
        private const val FARTHEST = 256
        private const val TAB = 8
        /** A code with more than this many signs before its last is broken. */
        private const val LONGEST = 65
        private const val ESC = '\u001b'
        private const val BACK = '\b'
        private const val BELL = '\u0007'
        private val PLAIN = Pen()
        /** What stays of a line written over whose cursor is at its end: to erase there changes nothing, and tells a tab that comes later that this line moves. */
        private const val WRITTEN_OVER = "$ESC[K"

        /** All that a program printed, as it is shown: most of it is as it came. */
        fun settled(raw: String): String = if (raw.none { it < ' ' && it != '\t' && it != '\n' || it == '\u007f' }) raw else Printed().also { it.add(raw) }.text

        /** What a program printed in letters alone, as it is copied and found. */
        fun words(raw: String): String = plain(settled(raw))

        /** Without the colours: a text whose codes are all of colours. */
        private fun plain(text: String): String = if (ESC !in text) text else runs(text, Int.MAX_VALUE).joinToString("") { it.words }

        /** The pieces of what [Printed] tells, each with its look, from the pen on that it [begins] with. After [most] of them the rest is one, without a look. */
        fun runs(text: String, most: Int = PIECES, begins: Pen = PLAIN): List<Run> {
            val out = ArrayList<Run>()
            var pen = begins
            var from = 0
            while (true) {
                val at = text.indexOf(ESC, from)
                if (at < 0) break
                if (at > from) out += Run(text.substring(from, at), pen)
                val end = endOf(text, at)
                if (end < 0) return out
                pen = then(pen, text.substring(at + 2, end - 1))
                from = end
                if (out.size >= most) {
                    val rest = plain(text.substring(from))
                    if (rest.isNotEmpty()) out += Run(rest, PLAIN)
                    return out
                }
            }
            if (from < text.length) out += Run(text.substring(from), pen)
            return out
        }

        /** The lines of an output, each in pieces with their looks: one that holds none is empty. The empty lines at its end are none. */
        fun lines(raw: String): List<List<Run>> = linesOf(settled(raw).trimEnd('\n'))

        /** The same of a part of what [settled] gave, that [begins] with the pen which what is before it left. */
        fun linesOf(text: String, begins: Pen = PLAIN): List<List<Run>> {
            val out = arrayListOf(ArrayList<Run>())
            for (run in runs(text, begins = begins)) for ((n, part) in run.words.split('\n').withIndex()) {
                if (n > 0) out += ArrayList<Run>()
                if (part.isNotEmpty()) out.last() += Run(part, run.pen)
            }
            return out
        }

        /** The one code that sets exactly this pen, whatever held before. */
        private fun code(pen: Pen): String = buildString {
            append(ESC).append("[0")
            for ((on, n) in listOf(pen.bold to 1, pen.dim to 2, pen.italic to 3, pen.underline to 4, pen.inverse to 7, pen.strike to 9)) if (on) append(';').append(n)
            fun tint(tint: Tint?, more: Int) {
                when (tint) {
                    null -> return
                    is Tint.Named -> append(';').append(when (tint.n) { in 0..7 -> "${30 + tint.n + more}"; in 8..15 -> "${82 + tint.n + more}"; else -> "${38 + more};5;${tint.n}" })
                    is Tint.Mixed -> append(";${38 + more};2;${tint.rgb shr 16 and 255};${tint.rgb shr 8 and 255};${tint.rgb and 255}")
                }
            }
            tint(pen.ink, 0)
            tint(pen.ground, 10)
            append('m')
        }

        /** The pen after the code between `ESC[` and `m`. */
        private fun then(before: Pen, code: String): Pen {
            var pen = before
            val codes = numbers(code)
            var at = 0
            while (at < codes.size) {
                val n = codes[at++]
                pen = when (n) {
                    0 -> PLAIN
                    1 -> pen.copy(bold = true)
                    2 -> pen.copy(dim = true)
                    3 -> pen.copy(italic = true)
                    4 -> pen.copy(underline = true)
                    7 -> pen.copy(inverse = true)
                    9 -> pen.copy(strike = true)
                    22 -> pen.copy(bold = false, dim = false)
                    23 -> pen.copy(italic = false)
                    24 -> pen.copy(underline = false)
                    27 -> pen.copy(inverse = false)
                    29 -> pen.copy(strike = false)
                    in 30..37 -> pen.copy(ink = Tint.Named(n - 30))
                    in 90..97 -> pen.copy(ink = Tint.Named(n - 82))
                    in 40..47 -> pen.copy(ground = Tint.Named(n - 40))
                    in 100..107 -> pen.copy(ground = Tint.Named(n - 92))
                    39 -> pen.copy(ink = null)
                    49 -> pen.copy(ground = null)
                    // 58 is the colour of an underline, which nobody sees here.
                    38, 48, 58 -> {
                        val mixed = codes.getOrNull(at) == 2
                        val needs = if (mixed) 3 else 1
                        val values = codes.drop(at + 1).take(needs).filter { it in 0..255 }
                        at += 1 + needs
                        val tint = if (values.size < needs) null else if (mixed) Tint.Mixed(values[0] shl 16 or (values[1] shl 8) or values[2]) else Tint.Named(values[0])
                        when {
                            tint == null -> pen
                            n == 38 -> pen.copy(ink = tint)
                            n == 48 -> pen.copy(ground = tint)
                            else -> pen
                        }
                    }
                    else -> pen
                }
            }
            return pen
        }

        /** The numbers of a code of colours, one an entry. A colour written with colons also names the space it is of, which is left out. */
        private fun numbers(code: String): List<Int> {
            val out = ArrayList<Int>()
            for (part in code.split(';')) {
                val parts = part.split(':').toMutableList()
                if (parts[0] == "4" && parts.size > 1) {
                    // An underline of some kind, or none.
                    out += if (parts[1] == "0") 24 else 4
                    continue
                }
                if (parts.getOrNull(1) == "2" && parts.size > 5) parts.removeAt(2)
                parts.mapTo(out) { if (it.isEmpty()) 0 else it.toIntOrNull() ?: Int.MAX_VALUE }
            }
            return out
        }

        /** What begins a text for the terminal itself, as a title: OSC, DCS, SOS, PM and APC. */
        private fun opens(c: Char) = c == ']' || c == 'P' || c == 'X' || c == '^' || c == '_'

        /** No letter, and none of those that a line is made of. */
        private fun control(c: Char) = c < BACK || c == '\u000b' || c == '\u000c' || c in '\u000e'..'\u001f' && c != ESC || c == '\u007f'

        /** Without every code but those a line is made of: its colours, and the moves within it. A line's end or a new code ends a text for the terminal that never ends, and whatever is
         * no part of a code ends that, so that something broken never hides what comes after it. What is not whole yet at the end stays, a text for the terminal as its first sign alone. */
        private fun withoutControls(raw: String): String {
            val first = raw.indexOfFirst { it == ESC || control(it) }
            if (first < 0) return raw
            val out = StringBuilder(raw.length).append(raw, 0, first)
            var from = first
            var at = first
            while (at < raw.length) {
                val code = if (raw[at] == ESC) codeAt(raw, at) else if (control(raw[at])) Code(at + 1) else null
                if (code == null) {
                    at++
                    continue
                }
                out.append(raw, from, at).append(code.instead)
                from = code.end
                at = code.end
            }
            return out.append(raw, from, raw.length).toString()
        }

        /** Where a code ends, and what stands in its place. */
        private class Code(val end: Int, val instead: String = "")

        /** The code that begins at [at]; none where the rest of it may still come. */
        private fun codeAt(s: String, at: Int): Code? {
            fun run(from: Int, of: CharRange): Int {
                var to = from
                while (to < s.length && s[to] in of) to++
                return to
            }
            val kind = s.getOrNull(at + 1) ?: return null
            if (opens(kind)) {
                // A whole picture may span lines.
                if (kind == 'P') {
                    val end = s.indexOf(ESC, at + 2)
                    if (end >= 0 && s.getOrNull(end + 1) == '\\') return Code(end + 2)
                }
                var end = at + 2
                while (end < s.length && s[end] != BELL && s[end] != ESC && s[end] != '\n') end++
                return when {
                    end == s.length -> Code(end, "$ESC$kind")
                    s[end] == BELL -> Code(end + 1)
                    s[end] == ESC && end + 1 == s.length -> Code(s.length, "$ESC$kind$ESC")
                    s[end] == ESC && s[end + 1] == '\\' -> Code(end + 2)
                    else -> Code(end)
                }
            }
            if (kind == '[') {
                val end = run(at + 2, ' '..'?')
                val last = s.getOrNull(end) ?: return if (end - (at + 2) >= LONGEST) Code(end) else null
                if (last !in '@'..'~') return Code(end)
                val says = s.substring(at + 2, end)
                val kept = when (last) {
                    'm' -> says.all { it in '0'..'9' || it == ';' || it == ':' }
                    'C', 'D', 'G', 'K' -> says.all { it in '0'..'9' }
                    else -> false
                }
                // All below is erased: of that a line knows its own end.
                return Code(end + 1, if (kept) "$ESC[$says$last" else if (last == 'J' && (says.isEmpty() || says == "0")) WRITTEN_OVER else "")
            }
            val end = run(at + 1, ' '..'/')
            val last = s.getOrNull(end) ?: return if (run(at + 1, ' '..'?') - (at + 1) >= LONGEST) Code(end) else null
            return if (last in '0'..'~' && end > at + 1) Code(end + 1) else if (last !in ' '..'~') Code(end) else Code(at + 2)
        }

        /** Where a code that is not whole yet begins at the end of a text; the text's end where none does. */
        private fun unfinished(text: String): Int {
            val last = text.lastIndexOf(ESC)
            if (last < 0) return text.length
            if (last + 1 == text.length && last >= 2 && text[last - 2] == ESC && opens(text[last - 1])) return last - 2
            val kind = text.getOrNull(last + 1)
            val open = when {
                kind == '[' -> (last + 2 until text.length).all { text[it] in ' '..'?' }
                kind != null && opens(kind) -> last + 2 == text.length
                else -> (last + 1 until text.length).all { text[it] in ' '..'/' }
            }
            return if (open) last else text.length
        }

        /** Whether a line of it is written over: a return that ends no line, a step back, or a move or an erasure within the line. */
        private fun moves(text: String): Boolean {
            for (at in text.indices) when (text[at]) {
                '\r' -> if (text.getOrNull(at + 1) != '\n') return true
                BACK -> return true
                ESC -> if (endOf(text, at).let { it < 0 || text[it - 1] != 'm' }) return true
            }
            return false
        }

        /** Where the code at [at] ends in a text that holds only whole ones; -1 where it does not. */
        private fun endOf(text: CharSequence, at: Int): Int {
            for (end in at + 2 until text.length) if (text[end] in '@'..'~') return end + 1
            return -1
        }

        /** The pen after all the colours of a text that begins with [pen]. */
        fun penAfter(text: String, pen: Pen): Pen {
            var now = pen
            var at = text.indexOf(ESC)
            while (at >= 0) {
                val end = endOf(text, at)
                if (end < 0) break
                if (text[end - 1] == 'm') now = then(now, text.substring(at + 2, end - 1))
                at = text.indexOf(ESC, end)
            }
            return now
        }

        /** A line that was written over, as it stands at last: its words, where its [cursor] is, as the moves that bring it there from its end, and the pen. */
        private class Line(val text: String, val cursor: String, val pen: Pen)

        /** The signs of a line, each with its pen. */
        private class Cells {
            var signs = IntArray(128)
            var pens = arrayOfNulls<Pen>(128)
            var size = 0

            fun set(at: Int, sign: Int, pen: Pen) {
                if (at == signs.size) {
                    signs = signs.copyOf(at * 2)
                    pens = pens.copyOf(at * 2)
                }
                signs[at] = sign
                pens[at] = pen
                if (at == size) size++
            }
            fun reaches(to: Int) { while (size < to) set(size, ' '.code, PLAIN) }
        }

        /** Carries out what moves and erases within one line, so that what was written later stands over what was there. It begins with [begins]. */
        private fun fold(raw: String, begins: Pen): Line {
            // Returns at its end may be the first half of a line's end: only what is written after them makes it one that is written over.
            val line = raw.trimEnd('\r')
            if (!moves(line)) return Line(line, "", penAfter(line, begins))
            var pen = begins
            val cells = Cells()
            var column = 0
            var at = 0
            while (at < line.length) {
                when (line[at]) {
                    '\r' -> { column = 0; at++ }
                    BACK -> { column = maxOf(column - 1, 0); at++ }
                    '\t' -> {
                        column += TAB - column % TAB
                        // Blanks beyond the line's end keep the cursor on it.
                        cells.reaches(column)
                        at++
                    }
                    ESC -> {
                        val end = endOf(line, at)
                        if (end < 0) break
                        val says = line.substring(at + 2, end - 1)
                        at = end
                        val n = if (says.isEmpty()) 0 else says.toIntOrNull() ?: Int.MAX_VALUE
                        val count = maxOf(n, 1)
                        when (line[end - 1]) {
                            'm' -> pen = then(pen, says)
                            'K' -> if (says == "1") for (k in 0 until minOf(cells.size, column + 1)) cells.set(k, ' '.code, PLAIN) else cells.size = if (n == 0) minOf(cells.size, column) else 0
                            else -> {
                                val to = when (line[end - 1]) { 'G' -> count - 1L; 'C' -> column.toLong() + count; else -> column.toLong() - count }
                                column = to.coerceIn(0, maxOf(cells.size, FARTHEST).toLong()).toInt()
                            }
                        }
                    }
                    else -> {
                        cells.reaches(column)
                        while (at < line.length && line[at] != '\r' && line[at] != BACK && line[at] != '\t' && line[at] != ESC) {
                            val sign = line.codePointAt(at)
                            cells.set(column++, sign, pen)
                            at += Character.charCount(sign)
                        }
                    }
                }
            }
            val text = StringBuilder(line.length)
            var written = begins
            for (k in 0 until cells.size) {
                val own = cells.pens[k] ?: PLAIN
                if (own != written) {
                    written = own
                    text.append(code(own))
                }
                text.appendCodePoint(cells.signs[k])
            }
            if (pen != written) text.append(code(pen))
            return Line(text.toString(), when {
                column == cells.size -> WRITTEN_OVER
                column == 0 -> "\r"
                column < cells.size -> "$ESC[${cells.size - column}D"
                else -> "$ESC[${column - cells.size}C"
            }, pen)
        }
    }
}
