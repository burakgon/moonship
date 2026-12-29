package com.bgnresearch.moonship

import android.content.ClipData
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.input.OutputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.AndroidClipboard
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.grown

// What a field's words name ([PieceNames]) is drawn as one thing, with its sign. The words stay as they were written: for the draft, for what is copied and for who gets the message. Only how they
// are drawn, gone through and taken away goes by the whole of a thing. The window has the same (`app/multiline/pieces.rs`).

/** The things in the words of a [field]. */
@Stable
internal class FieldPieces(private val field: TextFieldState) {
    /** What its words may name, as far as that is known by now. */
    var names by mutableStateOf(PieceNames.None)
    /** The words as they were put there, and not typed: all in them is whole. */
    private var put by mutableStateOf(field.text.toString())
    /** The words that were one of them: they stay one with the caret right behind them. */
    private val were = mutableStateSetOf<String>()
    /** What is drawn for the words of one, and back. */
    private val drawn = HashMap<String, String>()
    private val words = HashMap<String, String>()

    /** Those of [text] that are drawn with [chosen] in it. One that is being written is none before a blank stands behind it or the caret is elsewhere: it may go on. */
    private fun of(text: String, chosen: TextRange): List<WordPiece> {
        val all = names.pieces(text)
        if (all.isEmpty() || text == put) return all
        fun ends(from: Int): Int {
            var at = from
            while (at < text.length && !text[at].isWhitespace()) at++
            return at
        }
        return all.filter { one -> !one.goesOn || !chosen.collapsed || chosen.start <= one.from || chosen.start > ends(one.to) || text.substring(one.from, one.to) in were }
    }

    /** The words of the field were put there. */
    fun put(text: String) {
        put = text
        follow(text, TextRange(text.length))
    }

    /** Keeps in mind which there are. */
    private fun follow(text: String, chosen: TextRange) {
        val all = of(text, chosen)
        if (all.isEmpty()) return
        if (were.size > REMEMBERED) were.clear()
        for (one in all) were += text.substring(one.from, one.to)
    }

    /** Whether the caret stands right behind one of them, or one begins [at] a place: nothing more is looked for there. */
    fun stands(text: String, caret: Int, at: Int) = of(text, TextRange(caret)).any { caret > it.from && caret <= it.to || it.from == at }

    /** What a person's hand does to the words: one Backspace takes a thing whole, and the caret goes past it. */
    fun hold(change: TextFieldBuffer) = with(change) {
        val was = originalText.toString()
        val now = asCharSequence().toString()
        val all = of(was, originalSelection)
        if (all.isNotEmpty()) if (now == was) passes(all) else takes(all, was, now)
        follow(asCharSequence().toString(), selection)
    }

    private fun TextFieldBuffer.passes(all: List<WordPiece>) {
        fun past(at: Int, on: Boolean) = all.firstOrNull { at > it.from && at < it.to }?.let { if (on) it.to else it.from } ?: at
        val to = if (selection.collapsed) TextRange(past(selection.start, selection.start > originalSelection.start))
            else if (selection.start < selection.end) TextRange(past(selection.start, false), past(selection.end, true))
            else TextRange(past(selection.start, true), past(selection.end, false))
        if (to != selection) selection = to
    }

    private fun TextFieldBuffer.takes(all: List<WordPiece>, was: String, now: String) {
        val from = was.commonPrefixWith(now).length
        val to = was.length - was.substring(from).commonSuffixWith(now.substring(from)).length
        // Letters were taken away, and none came.
        if (now.length != was.length - (to - from)) return
        val hit = all.filter { it.from < to && it.to > from }
        if (hit.isEmpty() || hit.first().from >= from && hit.last().to <= to) return
        val start = minOf(from, hit.first().from)
        revertAllChanges()
        replace(start, maxOf(to, hit.last().to), "")
        selection = TextRange(start)
    }

    /** What is drawn for one that stands there as [written]: room for its sign, and its name, in which no line ends where one has the room for it. */
    private fun shown(one: WordPiece, written: String): String = drawn.getOrPut(written + "\n" + one.name) {
        if (drawn.size > REMEMBERED) {
            drawn.clear()
            words.clear()
        }
        val name = if (one.name.length > LONG) one.name.take(LONG * 3 / 5) + "…" + one.name.takeLast(LONG * 2 / 5) else one.name
        var all = (if (one.sort == PieceSort.Skill) EDGE else SIGN) + name.replace(BLANKS, "\u00A0").replace(BREAKS) { it.value + JOINER } + EDGE
        // Two that are called the same are told apart where they are copied.
        while (words[all].let { it != null && it != written }) all = JOINER + all
        words[all] = written
        all
    }

    /** One of them where it stands in the text as it is drawn. */
    class Shown(val piece: WordPiece, val from: Int, val to: Int)

    /** All of them in the text as it is drawn now. */
    fun shown(): List<Shown> = field.text.toString().let { text -> shown(text, of(text, field.selection)) }

    private fun shown(text: String, all: List<WordPiece>): List<Shown> {
        var moved = 0
        return all.map { one ->
            val long = shown(one, text.substring(one.from, one.to)).length
            Shown(one, one.from + moved, one.from + moved + long).also { moved += long - (one.to - one.from) }
        }
    }

    /** The field's words as they are drawn: to be measured. */
    fun drawn(): String {
        val text = field.text.toString()
        val all = of(text, field.selection)
        if (all.isEmpty()) return text
        val out = StringBuilder()
        var at = 0
        for (one in all) {
            out.append(text, at, one.from).append(shown(one, text.substring(one.from, one.to)))
            at = one.to
        }
        return out.append(text, at, text.length).toString()
    }

    fun draws(ink: (PieceSort) -> Color) = OutputTransformation {
        val text = originalText.toString()
        val all = of(text, selection)
        if (all.isEmpty()) return@OutputTransformation
        for (one in all.asReversed()) replace(one.from, one.to, shown(one, text.substring(one.from, one.to)))
        for (one in shown(text, all)) addStyle(SpanStyle(color = ink(one.piece.sort)), one.from, one.to)
    }

    /** What was copied as it is drawn, in the words that are written. */
    fun written(text: String): String = words.entries.filter { it.key in text }.sortedByDescending { it.key.length }.fold(text) { all, (drawn, words) -> all.replace(drawn, words) }

    private companion object {
        /** The words of so many are remembered, and so many letters of a name are drawn. */
        const val REMEMBERED = 500
        const val LONG = 26
        /** Blanks at which no line ends: two as wide as a figure for the sign, and a narrow one at each edge. */
        const val SIGN = "\u2007\u2007"
        const val EDGE = "\u202F"
        /** Where this stands no line ends. */
        const val JOINER = "\u2060"
        val BLANKS = Regex("\\s")
        /** What a line may end behind. */
        val BREAKS = Regex("[^\\p{L}\\p{N}\\p{M}._\u00A0](?=.)")
    }
}

/** The colour of each sort on its own ground, readable there in the light and in the dark. */
internal fun pieceInk(sort: PieceSort, dark: Boolean): Color = when (sort) {
    PieceSort.File, PieceSort.Folder, PieceSort.Mark, PieceSort.Key -> if (dark) Color(0xFF6FD6E8) else Color(0xFF005A6B)
    PieceSort.Skill -> if (dark) Color(0xFFE3A9EC) else Color(0xFF7D3489)
    PieceSort.Talk, PieceSort.Agent -> if (dark) Color(0xFF5FD8D0) else Color(0xFF005F5B)
    PieceSort.Computer -> if (dark) Color(0xFF8FD79C) else Color(0xFF1F5F2C)
}

internal fun pieceGround(sort: PieceSort, dark: Boolean): Color = when (sort) {
    PieceSort.File, PieceSort.Folder, PieceSort.Mark, PieceSort.Key -> Color(0xFF0096AF)
    PieceSort.Skill -> Color(0xFFB261BE)
    PieceSort.Talk, PieceSort.Agent -> Color(0xFF009C96)
    PieceSort.Computer -> Color(0xFF3F9A4F)
}.copy(alpha = if (dark) .26f else .16f)

/** How a field draws its [pieces]: what stands in its words for each, how these lie, and how far they are scrolled. */
@Stable
internal class PiecesDrawn(val pieces: FieldPieces, val output: OutputTransformation, val scroll: ScrollState) {
    var laid by mutableStateOf<(() -> TextLayoutResult?)?>(null)

    /** Where one of them lies: a part for each line it is in. */
    fun parts(one: FieldPieces.Shown): List<Rect> = laid?.invoke()?.boxes(one.from, one.to).orEmpty().map { it.translate(0f, -scroll.value.toFloat()) }
}

@Composable
internal fun rememberDrawn(pieces: FieldPieces): PiecesDrawn {
    val dark = ink.dark
    val scroll = rememberScrollState()
    return remember(pieces, scroll, dark) { PiecesDrawn(pieces, pieces.draws { pieceInk(it, dark) }, scroll) }
}

/** The grounds and the signs of the things in a field's words, which [words] draws in this place. A tap on a thing that [opens] something does that, and nothing else. */
@Composable
internal fun PieceSigns(drawn: PiecesDrawn, opens: (WordPiece) -> (() -> Unit)?, words: @Composable () -> Unit) {
    val dark = ink.dark
    val pieces = drawn.pieces
    val press by rememberUpdatedState(opens)
    val signed by remember(pieces) { derivedStateOf { pieces.shown().map { it.piece }.filter { it.sort != PieceSort.Skill }.map { it.copy(from = 0, to = 0) } } }
    Layout({
        words()
        for (one in signed) PieceSign(one, pieceInk(one.sort, dark))
    }, Modifier.clipToBounds().drawBehind {
        val round = CornerRadius(6.dp.toPx())
        for (one in pieces.shown()) for (part in drawn.parts(one))
            drawRoundRect(pieceGround(one.piece.sort, dark), Offset(part.left, part.top + 1.dp.toPx()), part.size.copy(height = part.height - 2.dp.toPx()), round)
    }.pointerInput(drawn) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val one = pieces.shown().firstOrNull { one -> drawn.parts(one).any { down.position in it } } ?: return@awaitEachGesture
            val does = press(one.piece) ?: return@awaitEachGesture
            // A longer press is the field's, which chooses words by it.
            val up = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation() } ?: return@awaitEachGesture
            up.consume()
            does()
        }
    }) { all, room ->
        val text = all.first().measure(room)
        val signs = all.drop(1).map { it.measure(Constraints()) }
        layout(text.width, text.height) {
            text.place(0, 0)
            val places = pieces.shown().filter { it.piece.sort != PieceSort.Skill }
            for ((at, sign) in signs.withIndex()) {
                val part = places.getOrNull(at)?.let(drawn::parts)?.firstOrNull() ?: continue
                sign.place((part.left + 3.dp.toPx()).toInt(), (part.center.y - sign.height / 2f).toInt())
            }
        }
    }
}

@Composable
private fun PieceSign(piece: WordPiece, tint: Color) {
    val size = 14.dp.grown()
    val agent = piece.reached?.agent
    when {
        agent != null -> AgentMark(agent.substringBefore('@'), size, tint)
        piece.sort == PieceSort.Folder -> Glyph(G.Folder, tint = tint, size = size)
        piece.sort == PieceSort.Key -> Glyph(G.KeyRound, tint = tint, size = size)
        piece.sort == PieceSort.Computer -> Glyph(G.Monitor, tint = tint, size = size)
        else -> Glyph(G.FileText, tint = tint, size = size)
    }
}

/** What is copied out of a field are its words as they are written, and not what is drawn for them. */
@Composable
internal fun CopiesWords(pieces: FieldPieces, copied: (String) -> Unit = {}, content: @Composable () -> Unit) {
    // The library asks a clipboard of its own for this kind of one, which has the system's in it.
    val board = LocalClipboard.current as? AndroidClipboard ?: return content()
    val told by rememberUpdatedState(copied)
    val words = remember(board, pieces) {
        object : AndroidClipboard by board {
            override suspend fun setClipEntry(clipEntry: ClipEntry?) {
                val clip = clipEntry?.clipData?.takeIf { it.itemCount == 1 }
                val text = clip?.getItemAt(0)?.text?.toString()
                val written = text?.let(pieces::written)
                board.setClipEntry(if (clip == null || written == null || written == text) clipEntry else ClipEntry(ClipData.newPlainText(clip.description.label, written)))
                if (written != null) told(written)
            }
        }
    }
    CompositionLocalProvider(LocalClipboard provides words, content = content)
}
