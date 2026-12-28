package com.bgnresearch.moonship

import android.graphics.Paint
import android.graphics.Typeface
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.Printed
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.terminal.TerminalTheme

/** How the words that a command printed are drawn in a chat: in the colours and the looks its program gave them, each as far as it can be read on the [ground] it lies on. Programs choose
 * their colours for a Terminal: one that could not be read here is as much nearer to the [strong] ink as it needs, and words on a colour of their own, as a badge's, are black or white
 * where theirs do not show. [plain] is the ink of words without a look. */
internal data class PrintedLook(private val terminal: TerminalTheme, val plain: Color, val ground: Color, private val strong: Color) {
    private fun rgb(tint: Printed.Tint) = Color((when (tint) { is Printed.Tint.Named -> terminal.indexed(tint.n); is Printed.Tint.Mixed -> tint.rgb }) or (0xff shl 24))

    /** The colour of a word, and that of the ground under it, where it has one of its own. */
    fun inks(pen: Printed.Pen): Pair<Color, Color?> {
        var own = pen.ink?.let(::rgb)
        var under = pen.ground?.let(::rgb)
        if (pen.inverse) (under ?: ground).let { was ->
            under = own ?: plain
            own = was
        }
        val on = under ?: ground
        val color = own.let { own -> when {
            own == null && under == null -> plain
            under == null -> readable(own!!, on, strong, 4.5f)
            own != null && contrast(own, on) >= 3 -> own
            else -> if (on.luminance() > .3f) Color(0xFF1F2328) else Color.White
        } }
        return (if (pen.dim) readable(between(on, color, .65f), on, color, 3f) else color) to under
    }

    /** Lines as they are drawn, one under the other. */
    fun words(lines: List<List<Printed.Run>>): AnnotatedString = buildAnnotatedString {
        for ((n, line) in lines.withIndex()) {
            if (n > 0) append('\n')
            var column = 0
            var begins = true
            for (run in line) {
                val from = length
                for (letter in run.words) {
                    begins = begins && (letter == ' ' || letter == '\t')
                    val blank = if (begins) TIED else ' '
                    if (letter == '\t') repeat(TAB - column % TAB) { append(blank); column++ } else { append(if (letter == ' ') blank else letter); column++ }
                }
                if (run.pen != Printed.Pen()) addStyle(style(run.pen), from, length)
            }
        }
    }

    private fun style(pen: Printed.Pen): SpanStyle {
        val (color, under) = inks(pen)
        val lines = listOfNotNull(TextDecoration.Underline.takeIf { pen.underline }, TextDecoration.LineThrough.takeIf { pen.strike })
        return SpanStyle(color, fontWeight = FontWeight.Bold.takeIf { pen.bold }, fontStyle = FontStyle.Italic.takeIf { pen.italic }, background = under ?: Color.Unspecified,
            textDecoration = lines.takeIf { it.isNotEmpty() }?.let(TextDecoration::combine))
    }

    companion object {
        private const val TAB = 8

        fun contrast(one: Color, other: Color): Float {
            val (a, b) = one.luminance() to other.luminance()
            return (maxOf(a, b) + .05f) / (minOf(a, b) + .05f)
        }

        /** [ink], or as little of the way from it to [strong] as it takes to be read on a ground. */
        private fun readable(ink: Color, ground: Color, strong: Color, least: Float): Color =
            (0..20).firstNotNullOfOrNull { step -> between(ink, strong, step / 20f).takeIf { contrast(it, ground) >= least } } ?: strong

        /** The colour so much of the way from [one] to [other], channel by channel. */
        private fun between(one: Color, other: Color, share: Float): Color {
            val (a, b) = one.toArgb() to other.toArgb()
            fun of(shift: Int): Int = (a shr shift and 255).let { from -> Math.round(from + share * ((b shr shift and 255) - from)) }
            return Color(of(16), of(8), of(0))
        }
    }
}

/** The look of what was printed, on the plane of a step or, [sheet], on the page of all of it. */
@Composable
internal fun printedLook(plain: Color, sheet: Boolean = false): PrintedLook {
    val palette = ink
    val ground = if (sheet) palette.sheet else Plane.raised
    return remember(palette, plain, ground) { PrintedLook(palette.terminal, plain, ground, palette.text) }
}

/** What a step printed, without the line that its agent puts before that of how it ended, where the step's own line says the same. */
internal val ChatItem.printed: String get() {
    val first = "Exit code ${(json.opt("exit") as? Number ?: return out).toLong()}"
    return if (out == first) "" else if (out.startsWith(first + "\n")) out.substring(first.length + 1) else out
}

/** What of an output stands in the conversation: its [pieces] in their order, and so many lines [after] them that do not. [cut]: of a line longer than all of that only a part is there. */
internal class PrintedPart(val pieces: List<Piece>, val after: Int = 0, val cut: Boolean = false) {
    /** Lines that follow one another, and how many are left out [before] them. */
    class Piece(val lines: List<List<Printed.Run>>, val before: Int)
}

/** So many rows of its end stand under those that say why a command failed. */
private const val LAST = 5

/** The last lines of an output, where a command says how it went, or its first, of anything else: as many as fill so many [rows] of about so many [letters] each, for one that is longer than
 * the conversation is wide goes on in the next row. Of a command that [failed] those that say why stand over a few of the last. Nothing is left out for one line alone. */
internal fun List<List<Printed.Run>>.part(end: Boolean, letters: Int, rows: Int = FIT, failed: Boolean = false): PrintedPart {
    if (all { it.isEmpty() }) return PrintedPart(emptyList())
    fun rowsOf(line: List<Printed.Run>) = maxOf(1, (line.columns() + letters - 1) / letters)
    /** How many of these lines, from the first on, so many rows have room for. */
    fun List<List<Printed.Run>>.fit(rows: Int): Int {
        var room = rows
        val over = indexOfFirst { line -> room -= rowsOf(line); room < 0 }
        return if (over < 0) size else over
    }
    val fit = (if (end) asReversed() else this).fit(rows)
    if (fit == size || fit == size - 1 && rowsOf(if (end) first() else last()) == 1) return PrintedPart(listOf(PrintedPart.Piece(this, 0)))
    // One line alone may be as long as a file.
    if (fit == 0) return PrintedPart(listOf(PrintedPart.Piece(listOf((if (end) last() else first()).cut(rows * letters - 1, end)), if (end) size - 1 else 0)), if (end) 0 else size - 1, cut = true)
    if (!end) return PrintedPart(listOf(PrintedPart.Piece(subList(0, fit), 0)), size - fit)
    val plain = PrintedPart(listOf(PrintedPart.Piece(takeLast(fit), size - fit)))
    val why = (if (failed) causeOf(map { line -> line.joinToString("") { it.words } }) else null)?.takeIf { it.first < size - fit } ?: return plain
    val from = if (why.first == 1) 0 else why.first
    val said = subList(from, why.last + 1).let { lines -> lines.take(lines.fit(rows)) }
    // The first of them is so long that nothing else would be seen.
    if (said.isEmpty()) return plain
    val last = size - asReversed().fit(LAST).coerceAtLeast(1)
    return if (from + said.size + 1 >= last) PrintedPart(listOf(PrintedPart.Piece(drop(from), from)))
        else PrintedPart(listOf(PrintedPart.Piece(said, from), PrintedPart.Piece(drop(last), last - from - said.size)))
}

/** How many letters of a fixed type it is as wide as. */
internal fun List<Printed.Run>.columns(): Int {
    var column = 0
    for (run in this) {
        var at = 0
        while (at < run.words.length) {
            val sign = run.words.codePointAt(at)
            at += Character.charCount(sign)
            column += if (sign == '\t'.code) 8 - column % 8 else wide(sign)
        }
    }
    return column
}

private fun wide(sign: Int): Int = when {
    sign < 0x300 -> 1
    Character.getType(sign).toByte() == Character.NON_SPACING_MARK || sign == 0x200d || sign in 0xfe00..0xfe0f -> 0
    sign in 0x1100..0x115f || sign in 0x2e80..0xa4cf || sign in 0xac00..0xd7a3 || sign in 0xf900..0xfaff || sign in 0xfe30..0xfe6f || sign in 0xff00..0xff60 || sign in 0xffe0..0xffe6 ||
        sign in 0x1f000..0x3fffd -> 2
    else -> 1
}

/** Its last or its first [letters], with a sign for the rest. */
private fun List<Printed.Run>.cut(letters: Int, end: Boolean): List<Printed.Run> {
    val out = ArrayList<Printed.Run>()
    var room = letters
    for (run in if (end) asReversed() else this) {
        if (room <= 0) break
        val words = run.words
        out += when {
            words.length <= room -> run
            end -> run.copy(words = words.substring((words.length - room).let { if (words[it].isLowSurrogate()) it + 1 else it }))
            else -> run.copy(words = words.substring(0, room.let { if (words[it - 1].isHighSurrogate()) it - 1 else it }))
        }
        room -= words.length
    }
    val rest = listOf(Printed.Run("…", Printed.Pen()))
    return if (end) rest + out.asReversed() else out + rest
}

/** So many rows of a command that runs stand under its step. */
internal const val LIVE = 5
/** Of an output that is printed now no more than these last letters are read. */
private const val NEAR = 2_000

/** The end of an output that still comes: of its last lines alone, however long all of it is. */
internal fun lastOf(out: String, rows: Int): List<List<Printed.Run>> {
    var near = out
    if (out.length > NEAR) {
        var from = out.length - NEAR
        // From a line's beginning on, or in the middle of one that is longer than that.
        val line = out.indexOf('\n', from)
        if (line in 0 until out.length - 1) from = line + 1 else if (out[from].isLowSurrogate()) from++
        near = out.substring(from)
    }
    return Printed.lines(near).takeLast(rows)
}

/** The last [rows] rows of what a command printed so far, as they come. A line that is longer than there is room goes on in the next, and once there are so many of them nothing under them
 * moves any more. Of one that printed nothing yet nothing is there. [press]: there are more of them, or fewer. */
@Composable
internal fun LiveLines(item: ChatItem, rows: Int = LIVE, wide: Boolean = true, press: (() -> Unit)? = null) {
    val lines = remember(item.out, rows) { lastOf(item.out, rows) }
    if (lines.all { line -> line.all { it.words.isBlank() } }) return
    val look = printedLook(ink.muted)
    val laid = remember { arrayOfNulls<TextLayoutResult>(1) }
    val state = folded(rows > LIVE)
    WorkBox((if (press == null) Modifier else Modifier.semantics { stateDescription = state }).testTag("live-${item.id}"), wide = wide) {
        Text(remember(lines, look) { look.words(lines) }, Modifier.fillMaxWidth().then(if (press == null) Modifier else Modifier.clickable(role = Role.Button, onClick = press))
            .padding(horizontal = 12.dp, vertical = 8.dp).clipToBounds().layout { measurable, constraints ->
                val whole = measurable.measure(constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity))
                val over = laid[0]?.takeIf { it.lineCount > rows }?.let { it.getLineTop(it.lineCount - rows).toInt() } ?: 0
                layout(whole.width, whole.height - over) { whole.place(0, -over) }
            }, color = ink.muted, style = Type.code, onTextLayout = { laid[0] = it })
    }
}

/** What a step ran, whole, as its line has no room for it; and what that printed, as much of it as stands in a conversation. */
@Composable
internal fun PrintedBox(room: ChatRoom, item: ChatItem) {
    val command = item.json.optString("verb") == "run"
    val ran = if (command) item.copied else ""
    val all = remember(item) { Printed.lines(item.printed) }
    val nothing = all.all { it.isEmpty() }
    if (ran.isEmpty() && nothing) return
    // Nothing is said of one that runs still, or whose computer does not tell what it printed.
    val silent = nothing && command && item.state in setOf("done", "failed") && item.json.has("out") && item.missing == 0L
    val plain = if (ran.isEmpty()) ink.text else ink.muted
    WorkBox(wide = true) {
        if (ran.isNotEmpty()) Row {
            CodeSelection(Modifier.weight(1f).padding(start = 12.dp, top = 11.dp, bottom = 10.dp)) { Command(ran, Modifier.testTag("ran-${item.id}")) }
            ChatCopyButton(ran, Modifier.testTag("copy-${item.id}"), t(R.string.chat_copy_command))
        }
        if (ran.isNotEmpty() && (!nothing || silent)) Box(Modifier.padding(horizontal = 12.dp).fillMaxWidth().height(1.dp).background(Plane.line))
        if (silent) Text(t(R.string.ran_no_output), Modifier.padding(horizontal = 12.dp, vertical = 10.dp), color = ink.muted, style = Type.second)
        if (!nothing) BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 12.dp)) {
            val density = LocalDensity.current
            val letter = remember(density) { fixedLetter(density) }
            val letters = (constraints.maxWidth / letter).toInt().coerceAtLeast(16)
            val part = remember(all, letters, command, item.state) { all.part(command, letters, failed = item.state == "failed") }
            val look = printedLook(plain)
            Column {
                part.pieces.forEachIndexed { at, piece ->
                    val led = if (at == 0) Earlier(room, item, piece.before, part.cut && command) else { MoreLines(room, item, piece.before); true }
                    val ends = at == part.pieces.lastIndex
                    CodeSelection {
                        Text(remember(piece, look) { look.words(piece.lines) }, Modifier.fillMaxWidth().padding(top = if (led) 0.dp else 12.dp, bottom = if (ends && (part.after == 0 && (command || !part.cut))) 12.dp else 0.dp)
                            .testTag(if (at == 0) "printed-${item.id}" else "printed-end-${item.id}"), color = plain, style = Type.code)
                    }
                }
                if (part.after > 0 || part.cut && !command) MoreLines(room, item, part.after)
            }
        }
    }
}

/** A command in the colours of the shell. */
@Composable
private fun Command(ran: String, modifier: Modifier) {
    val palette = ink
    val sought = LocalSought.current
    val words = remember(ran, palette, sought) { buildAnnotatedString {
        val code = tabbed(ran)
        append(held(code))
        for (token in ProjectSyntax.tokens("x.sh", code)) addStyle(SpanStyle(token.tone.tint(palette)), token.start, token.end)
        for (place in code.places(sought)) addStyle(SpanStyle(background = FOUND_TINT), place.min, place.max)
    } }
    Text(words, modifier, color = ink.text, style = Type.code, maxLines = FIT, overflow = TextOverflow.Ellipsis)
}

/** How wide each letter of the fixed type is, in pixels. */
internal fun fixedLetter(density: Density): Float = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    typeface = Typeface.MONOSPACE
    textSize = with(density) { Type.code.fontSize.toPx() }
}.measureText("0")
