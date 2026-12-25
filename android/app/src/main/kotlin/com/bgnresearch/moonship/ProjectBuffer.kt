package com.bgnresearch.moonship

import androidx.compose.runtime.*
import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.ProjectDocuments
import java.util.ArrayDeque
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** Logical source lines, independent of soft wrapping and window posture.
 * Android selections use UTF-16 offsets. Source and wire limits use UTF-8. */
internal class SourceLines(private val text: String) {
    private val starts: IntArray
    val count get() = starts.size

    init {
        starts = IntArray(text.count { it == '\n' } + 1)
        var line = 1
        for (i in text.indices) if (text[i] == '\n') starts[line++] = i + 1
    }

    fun start(line: Int) = starts[line.coerceIn(1, count) - 1]
    fun end(line: Int) = if (line >= count) text.length else starts[line.coerceAtLeast(1)] - 1
    fun line(offset: Int): Int {
        val result = starts.binarySearch(offset.coerceIn(0, text.length))
        return if (result >= 0) result + 1 else -result - 1
    }

    fun selected(selection: TextRange): IntRange {
        val first = line(selection.min)
        val last = if (selection.collapsed) first else line(selection.max - 1)
        return first..last
    }
}

internal class CodeExcerpt(val reference: String, val content: String) {
    fun quote(kind: String, draft: String): String? {
        val room = AgentMessage.MAX_BYTES - 1024
        if (content.isBlank() || content.length + draft.length > room) return null
        val body = buildString {
            if (draft.isNotEmpty()) append(draft).append("\n\n")
            append(kind).append(" · ").append(reference).append('\n')
            for (line in content.removeSuffix("\n").split('\n')) append("> ").append(line).append('\n')
            append('\n')
        }
        val bytes = body.encodeToByteArray()
        return body.takeIf { bytes.size <= room && bytes.decodeToString() == body }
    }
}

/** Edits survive a view being detached, including switching to the remote
 * version while reviewing a conflict. Bound undo by payload and edit count. */
internal class ProjectBuffer(initial: String, line: Int = 1) {
    private class Edit(
        val at: Int,
        val before: String,
        val after: String,
        val oldSelection: TextRange,
        val newSelection: TextRange,
    ) {
        val size = before.length + after.length
    }

    private val past = ArrayDeque<Edit>()
    private val future = ArrayDeque<Edit>()
    private var used = 0
    var body by mutableStateOf(initial)
        private set
    val lines by derivedStateOf { SourceLines(body) }
    var selection by mutableStateOf(TextRange(lines.start(line)))
        private set
    val span get() = lines.selected(selection)
    var canUndo by mutableStateOf(false)
        private set
    var canRedo by mutableStateOf(false)
        private set
    var viewport: Int? = null

    /** Told of every change of the text, also of one that is taken back. */
    var onChange: (() -> Unit)? = null
    var movement by mutableLongStateOf(0)
        private set

    fun select(value: TextRange, reveal: Boolean = true) {
        selection = TextRange(value.start.coerceIn(0, body.length), value.end.coerceIn(0, body.length))
        if (reveal) movement++
    }

    fun goto(line: Int) = select(TextRange(lines.start(line)))

    /** The caret stands at [offset] again, where it was left. */
    fun stand(offset: Int) = select(TextRange(offset))

    fun selectLines(first: Int, last: Int, reveal: Boolean = true) {
        val a = minOf(first, last).coerceIn(1, lines.count)
        val b = maxOf(first, last).coerceIn(a, lines.count)
        select(TextRange(lines.start(a), lines.end(b)), reveal)
    }

    fun excerpt(path: String): CodeExcerpt {
        val (a, b) = span.let { it.first to it.last }
        val reference = if (a == b) "$path:$a" else "$path:$a-$b"
        val content = if (selection.collapsed) body.substring(lines.start(a), lines.end(a))
            else body.substring(selection.min, selection.max)
        return CodeExcerpt(reference, content)
    }

    fun replace(value: String): Boolean {
        val start = selection.min
        if (body.length - selection.length + value.length > ProjectDocuments.MAX_TEXT) return false
        edited(body.replaceRange(start, selection.max, value), start, selection.length, value.length,
            TextRange(start + value.length))
        movement++
        return true
    }

    /** An edit arrives from Android's input method with the exact replacement
     * range. A reset from a different editor never enters this history. */
    fun edited(value: String, at: Int, removed: Int, inserted: Int, cursor: TextRange) {
        if (value != body) {
            val delta = at >= 0 && removed >= 0 && inserted >= 0 && removed <= body.length - at &&
                inserted <= value.length - at && value.length - inserted == body.length - removed
            val edit = if (delta) Edit(at, body.substring(at, at + removed), value.substring(at, at + inserted),
                selection, cursor) else Edit(0, body, value, selection, cursor)
            past.addLast(edit)
            used += edit.size
            while (used > ProjectDocuments.MAX_TEXT * 2 || past.size > 256) used -= past.removeFirst().size
            future.clear()
            canUndo = past.isNotEmpty()
            canRedo = false
            body = value
            onChange?.invoke()
        }
        select(cursor, reveal = false)
    }

    fun undo(redo: Boolean = false) {
        val edit = (if (redo) future else past).pollLast() ?: return
        if (redo) {
            past.addLast(edit)
            used += edit.size
            body = body.replaceRange(edit.at, edit.at + edit.before.length, edit.after)
            select(edit.newSelection)
        } else {
            future.addLast(edit)
            used -= edit.size
            body = body.replaceRange(edit.at, edit.at + edit.after.length, edit.before)
            select(edit.oldSelection)
        }
        canUndo = past.isNotEmpty()
        canRedo = future.isNotEmpty()
        onChange?.invoke()
    }
}

internal class CodeMatches private constructor(
    val query: String, private val hits: IntArray, val count: Int,
) {
    operator fun get(n: Int) = TextRange(hits[2 * n], hits[2 * n + 1])

    fun next(selection: TextRange, backwards: Boolean = false): Int? {
        if (count == 0) return null
        var low = 0
        var high = count
        while (low < high) {
            val mid = (low + high) ushr 1
            val before = if (backwards) get(mid).min < selection.min else get(mid).min < selection.max
            if (before) low = mid + 1 else high = mid
        }
        return (if (backwards) low + count - 1 else low) % count
    }

    companion object {
        /** Map folded search offsets back to the original UTF-16 range.
         * Decomposed marks are kept with the preceding base character. */
        suspend fun find(text: String, query: String, sensitive: Boolean): CodeMatches {
            val term = if (sensitive) query else query.fileFold()
            if (term.isEmpty()) return CodeMatches(query, IntArray(0), 0)
            val context = currentCoroutineContext()
            var offsets: IntArray? = null
            val target = when {
                sensitive -> text
                text.all { it.code < 128 } -> text.lowercase()
                else -> {
                    val lookup = HashMap<Int, String>()
                    var mapping = IntArray(text.length + 1)
                    val result = StringBuilder(text.length)
                    var at = 0
                    while (at < text.length) {
                        if (at % 2048 == 0) context.ensureActive()
                        val scalar = text.codePointAt(at)
                        val letters = lookup[scalar] ?: String(Character.toChars(scalar)).fileFold().also {
                            if (lookup.size < 4096) lookup[scalar] = it
                        }
                        if (result.length + letters.length >= mapping.size)
                            mapping = mapping.copyOf(mapping.size * 2 + letters.length)
                        for (char in letters) {
                            mapping[result.length] = at
                            result.append(char)
                        }
                        at += Character.charCount(scalar)
                    }
                    mapping[result.length] = text.length
                    offsets = mapping
                    result.toString()
                }
            }
            var hits = IntArray(128)
            var count = 0
            var start = 0
            while (start < target.length) {
                if (count % 512 == 0) context.ensureActive()
                val at = target.indexOf(term, start)
                if (at < 0) break
                start = at + term.length
                if (offsets != null) while (start < target.length && offsets[start] == offsets[start - 1]) start++
                if (hits.size < 2 * (count + 1)) hits = hits.copyOf(hits.size * 2)
                hits[2 * count] = offsets?.get(at) ?: at
                hits[2 * count + 1] = offsets?.get(start) ?: start
                count++
            }
            return CodeMatches(query, hits, count)
        }
    }
}
