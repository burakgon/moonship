package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextRange

/** One text of a message as it can be marked: a paragraph, a heading, the words of a list's item, a block of code, a cell of a table. */
internal data class ChatPiece(
    /** Where it stands in its row: the number of its block, of an item in that, of a cell. */
    val path: List<Int>,
    /** Its words as they are read. */
    val words: String,
    /** What its list puts before it. */
    val lead: String = "",
    /** What parts it from the one before it where both are copied. */
    val gap: String = PARAGRAPH,
    /** It is code with tabs in it, which is seen with spaces in their place: this is what was written. */
    val tabs: String? = null,
) {
    /** The part of it from one place to another, as it is copied. */
    fun part(from: Int, to: Int): String =
        if (tabs == null) words.substring(minOf(from, words.length), minOf(to, words.length)) else tabs.substring(untabbed(tabs, from), untabbed(tabs, to))

    companion object {
        const val PARAGRAPH = "\n\n"
        private const val LINE = "\n"
        private const val CELL = "\t"

        /** Those of a row of the chat: what was said or thought in it, and what the chat has to say of itself, in the phone's [words]. Its steps and buttons are none. */
        fun of(row: ChatRow, words: EngineWords? = null): List<ChatPiece> = when (row) {
            is ChatRow.Said -> if (partOf(row.item) != null) of(readCached(row.item.text, open = false)) else row.item.ownWords.let { own -> if (own.isEmpty()) emptyList() else ChatTyped.looks(own).let { if (it.isEmpty()) listOf(ChatPiece(listOf(0), own)) else of(it) } }
            is ChatRow.Words -> of(row.item.answerBlocks)
            is ChatRow.Thought -> of(readCached(row.item.text, row.item.open))
            is ChatRow.Note -> noteWords(row.item, words).mapIndexed { at, said -> ChatPiece(listOf(at), said) }
            else -> emptyList()
        }

        /** The texts of an answer, in the order they are read. [path] is that of what holds these [blocks], [inset] how far in their list stands. */
        fun of(blocks: List<MdBlock>, path: List<Int> = emptyList(), inset: String = ""): List<ChatPiece> = blocks.flatMapIndexed { at, block ->
            val here = path + at
            when (block) {
                is MdBlock.Paragraph -> listOf(ChatPiece(here, block.spans.words, inset))
                is MdBlock.Heading -> listOf(ChatPiece(here, block.spans.words, inset))
                is MdBlock.Code -> listOf(ChatPiece(here, tabbed(block.text), tabs = block.text.takeIf { '\t' in it }))
                is MdBlock.Formula -> listOf(ChatPiece(here, block.written))
                is MdBlock.Quote -> of(block.blocks, here, inset)
                is MdBlock.Callout -> of(block.blocks, here, inset)
                is MdBlock.Folded -> (if (block.title.isEmpty()) emptyList() else listOf(ChatPiece(here + 0, block.title.words, inset))) + of(block.blocks, here + 1, inset)
                is MdBlock.Notes -> block.notes.flatMapIndexed { number, note ->
                    of(note.blocks, here + number, inset).mapIndexed { first, piece -> if (first > 0) piece else piece.copy(lead = "$inset[^${note.name}]: ", gap = if (number > 0) LINE else piece.gap) }
                }
                is MdBlock.Listing -> block.items.flatMapIndexed { number, item ->
                    val mark = if (item.mark.isNotEmpty()) item.mark + " " else if (block.ordered) "${block.start + number}. " else "- "
                    val check = when (item.check) { null -> ""; true -> "[x] "; false -> "[ ] " }
                    of(item.blocks, here + number, inset + " ".repeat(mark.length)).mapIndexed { first, piece ->
                        // The first item of a list in another follows what that one says.
                        if (first > 0) piece else piece.copy(lead = inset + mark + check, gap = if (number > 0 || inset.isNotEmpty()) LINE else piece.gap)
                    }
                }
                MdBlock.Rule, is MdBlock.Page, is MdBlock.Pictures -> emptyList()
                is MdBlock.Table -> (listOf(block.head) + block.rows).flatMapIndexed { row, cells ->
                    block.head.indices.map { column ->
                        ChatPiece(here + row + column, cells.getOrNull(column).orEmpty().words, gap = if (column > 0) CELL else if (row > 0) LINE else PARAGRAPH)
                    }
                }
            }
        }

        private val List<MdSpan>.words get() = joinToString("") { it.text }
    }
}

/** What is marked in a chat: from one place in its words to another, over all that was said between them. A place is a row's, by its key: rows that come in over it, or
 * under it, change nothing. */
@Stable
internal class ChatMarks(
    /** A row with all that came of what it says until now. */
    private val live: (ChatRow) -> ChatRow = { it },
    /** What lights up in one of its rows, as it was looked for. */
    val lights: () -> Lights? = { null },
    /** What is read aloud of it. */
    val aloud: () -> AloudReading? = { null },
    private val read: (ChatRow) -> List<ChatPiece> = { ChatPiece.of(it) },
) {
    /** A text of the chat: its row, and where in that it stands. */
    data class Key(val row: String, val path: List<Int>)
    /** Before the character of a text that has this number. */
    data class Place(val text: Key, val offset: Int)
    /** From one place to a later one, in the order they are read. */
    data class Span(val first: Place, val last: Place)

    var span by mutableStateOf<Span?>(null)
        private set
    /** Something is marked. */
    val stands by derivedStateOf { span != null }

    /** The texts on the screen, and the ground of what is marked of them. */
    val views = HashSet<ChatPieceNode>()
    var ground = Color.Unspecified
    /** That of a word that is read aloud, and of the block it is in. */
    var word = Color.Unspecified
    var block = Color.Unspecified

    /** The rows of the chat now, the newest first, and the number of each by its key. */
    private var rows = emptyList<ChatRow>()
    private var numbers: Map<String, Int>? = null
    /** The texts of the rows that were asked for, until those change, each with what they were read from. */
    private val pieces = HashMap<String, Pair<ChatRow, List<ChatPiece>>>()

    private fun number(row: String): Int? = (numbers ?: rows.withIndex().associate { it.value.key to it.index }.also { numbers = it })[row]
    private fun pieces(row: ChatRow): List<ChatPiece> = live(row).let { now ->
        pieces[row.key]?.takeIf { it.first == now }?.second ?: read(now).also { pieces[row.key] = now to it }
    }

    /** The chat has these [rows] now. What is marked goes away with those it begins and ends in. */
    fun has(rows: List<ChatRow>) {
        if (rows === this.rows) return
        this.rows = rows
        numbers = null
        pieces.clear()
        val span = span ?: return
        if (number(span.first.text.row) == null || number(span.last.text.row) == null) clear()
    }

    /** Marks all between two places, whichever is the earlier one: nothing where they are the same. */
    fun mark(a: Place?, b: Place?) {
        val next = if (a == null || b == null || a == b) null else if (compare(a, b) < 0) Span(a, b) else Span(b, a)
        if (next == span) return
        span = next
        for (view in views) view.shows(part(view.key))
    }

    fun clear() = mark(null, null)

    /** The row that all of it is in; none where it is in several. */
    val row: ChatRow? get() = span?.let { (first, last) -> if (first.text.row == last.text.row) number(first.text.row)?.let(rows::get) else null }

    /** All of the messages that it is in, and once that is marked, all of the chat. */
    fun markAll() {
        val span = span ?: return
        val (from, to) = listOf(span.first, span.last).map { rows[number(it.text.row) ?: return] }
        val first = edge(from, last = false)
        val last = edge(to, last = true)
        if (first != span.first || last != span.last) mark(first, last)
        else mark(rows.asReversed().firstNotNullOfOrNull { edge(it, last = false) }, rows.firstNotNullOfOrNull { edge(it, last = true) })
    }

    /** Where what was said in a row begins, or ends. */
    fun edge(row: ChatRow, last: Boolean): Place? {
        val piece = pieces(row).let { if (last) it.lastOrNull() else it.firstOrNull() } ?: return null
        return Place(Key(row.key, piece.path), if (last) piece.words.length else 0)
    }

    fun compare(a: Place, b: Place): Int = compare(a.text, b.text).let { if (it != 0) it else a.offset.compareTo(b.offset) }

    private fun compare(a: Key, b: Key): Int = if (a.row == b.row) compare(a.path, b.path) else (number(b.row) ?: 0).compareTo(number(a.row) ?: 0)

    private fun compare(a: List<Int>, b: List<Int>): Int {
        for (at in 0 until minOf(a.size, b.size)) if (a[at] != b[at]) return a[at].compareTo(b[at])
        return a.size.compareTo(b.size)
    }

    /** How long a text is. */
    fun length(text: Key): Int = number(text.row)?.let { row -> pieces(rows[row]).firstOrNull { it.path == text.path } }?.words?.length ?: 0

    /** What is marked of a text, if anything is: up to its end, however long it is by then, where the one after it is marked too. */
    fun part(text: Key): TextRange? {
        val (first, last) = span ?: return null
        if (compare(text, first.text) < 0 || compare(last.text, text) < 0) return null
        val from = if (text == first.text) first.offset else 0
        val to = if (text == last.text) last.offset else Int.MAX_VALUE
        return if (from < to) TextRange(from, to) else null
    }

    /** All that is marked, as it is read: also what is not on the screen. An item has the mark of its list where it is marked from its beginning on, with others. */
    val copied: String get() {
        val (first, last) = span ?: return ""
        val parts = ((number(first.text.row) ?: return "") downTo (number(last.text.row) ?: return "")).flatMap { row ->
            pieces(rows[row]).mapNotNull { piece ->
                val range = part(Key(rows[row].key, piece.path)) ?: return@mapNotNull null
                // Of one whose very edge is marked there is nothing. An empty cell is there all the same.
                if (range.min >= piece.words.length && piece.words.isNotEmpty()) null else Triple(row, piece, range)
            }
        }
        return buildString {
            parts.forEachIndexed { at, (row, piece, range) ->
                if (at > 0) append(if (parts[at - 1].first == row) piece.gap else ChatPiece.PARAGRAPH)
                if (range.min == 0 && parts.size > 1) append(piece.lead)
                append(piece.part(range.min, range.max))
            }
        }
    }
}
