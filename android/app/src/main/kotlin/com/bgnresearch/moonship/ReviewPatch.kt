package com.bgnresearch.moonship

import androidx.compose.runtime.mutableStateMapOf
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectException
import com.bgnresearch.moonship.bridge.ProjectIssue
import com.bgnresearch.moonship.bridge.base64
import com.bgnresearch.moonship.bridge.sha256
import java.text.Normalizer
import java.util.UUID

internal enum class PatchKind { Header, Hunk, Context, Addition, Deletion, Note }

internal data class PatchLine(
    val index: Int, val text: String, val kind: PatchKind, val before: Int?, val after: Int?,
) {
    val number get() = after ?: before
    val display get() = visibleText(text.replace("\t", "    "))
}

private fun String.reviewSearch() = Normalizer.normalize(this, Normalizer.Form.NFD)
    .filterNot { it.category == CharCategory.NON_SPACING_MARK }.lowercase()

/** A presentation of the exact approved bytes. Line coordinates are logical
 * diff records and never indices into a filtered or partially displayed list. */
internal class ReviewPatch(val original: String) {
    val fingerprint = original.toByteArray().sha256().base64()
    val lines: List<PatchLine>
    val hunks: List<Int>
    val additions: Int
    val deletions: Int
    val header: Int
    val firstChange: Int?
    val numberWidth: Int

    init {
        val rows = ArrayList<PatchLine>()
        val starts = ArrayList<Int>()
        var added = 0
        var deleted = 0
        var start = 0
        var old = 0
        var new = 0
        var maximum = 1
        while (start < original.length) {
            if (rows.size >= 100_000) throw ProjectException(ProjectIssue.Large)
            val lf = original.indexOf('\n', start).takeIf { it >= 0 } ?: original.length
            val text = original.substring(start, lf).removeSuffix("\r")
            start = lf + 1
            val index = rows.size
            val pair = if (text.startsWith("@@ ")) coordinates(text) else null
            var left: Int? = null
            var right: Int? = null
            val kind = when {
                pair != null -> {
                    old = pair.first
                    new = pair.second
                    starts.add(index)
                    PatchKind.Hunk
                }
                starts.isEmpty() -> PatchKind.Header
                text.startsWith('+') -> { right = new++; added++; PatchKind.Addition }
                text.startsWith('-') -> { left = old++; deleted++; PatchKind.Deletion }
                text.startsWith(' ') -> { left = old++; right = new++; PatchKind.Context }
                else -> PatchKind.Note
            }
            if (old < 0 || new < 0) throw LinkException(Failure.Invalid)
            maximum = maxOf(maximum, left ?: 0, right ?: 0)
            rows.add(PatchLine(index, text, kind, left, right))
        }
        lines = rows
        hunks = starts
        additions = added
        deletions = deleted
        header = starts.firstOrNull()?.takeIf { n ->
            n in 1..4 && rows.take(n).all { line -> headers.any(line.text::startsWith) }
        } ?: 0
        firstChange = rows.firstOrNull { it.kind == PatchKind.Addition || it.kind == PatchKind.Deletion }?.index
        numberWidth = maximum.toString().length
    }

    fun matches(text: String): List<Int> {
        val search = text.reviewSearch()
        if (search.isEmpty()) return emptyList()
        return lines.mapNotNull { if (it.text.reviewSearch().contains(search)) it.index else null }
    }

    fun selection(start: Int, end: Int = start): IntRange? {
        val range = minOf(start, end)..maxOf(start, end)
        if (lines.getOrNull(start)?.number == null || lines.getOrNull(end)?.number == null) return null
        if (hunks.any { it in range }) return null
        return range
    }

    fun hunk(index: Int): IntRange {
        val first = hunks.lastOrNull { it <= index } ?: throw LinkException(Failure.Invalid)
        return first until (hunks.firstOrNull { it > first } ?: lines.size)
    }

    fun excerpt(title: String, range: IntRange): String {
        if (range.isEmpty() || range.first !in lines.indices || range.last !in lines.indices) {
            throw LinkException(Failure.Invalid)
        }
        return buildString {
            append(visibleText(title))
            append('\n')
            var used = toString().encodeToByteArray().size
            for (index in range) {
                val line = visibleText(lines[index].text.replace("\t", "    "))
                used += line.encodeToByteArray().size + 5
                if (used > REVIEW_LIMIT) throw LinkException(Failure.Overflow)
                append("\n    ")
                append(line)
            }
        }
    }

    private companion object {
        // Mechanical lines only: a rename or a mode change is the change itself and stays.
        val headers = listOf("diff --git ", "index ", "--- ", "+++ ", "new file mode ", "deleted file mode ")
        val marker = Regex("""^@@ -([0-9]+)(?:,[0-9]+)? \+([0-9]+)(?:,[0-9]+)? @@(?: |$)""")
        fun coordinates(text: String): Pair<Int, Int>? {
            val parts = marker.find(text)?.groupValues ?: return null
            return (parts[1].toIntOrNull() ?: return null) to (parts[2].toIntOrNull() ?: return null)
        }
    }
}

internal const val REVIEW_LIMIT = 16_384

/** The changes of a file that a note is on. [beside] is the id of the repository it is in, where that is another than the workspace's own. */
internal data class ReviewSource(val file: String, val staged: Boolean, val revision: String?, val beside: String? = null)
internal data class ReviewComment(
    val source: ReviewSource, val fingerprint: String, val range: IntRange, val quote: String,
    val text: String = "", val id: String = UUID.randomUUID().toString(),
) {
    val title get() = quote.substringBefore('\n')
    val message get() = quote + "\n\n" + text
}

internal fun appendReview(existing: String, addition: String): String {
    val body = if (existing.isEmpty()) addition else existing + "\n\n" + addition
    if (body.toByteArray().size > REVIEW_LIMIT) throw LinkException(Failure.Overflow)
    return body
}

internal class ReviewBook {
    private data class Collection(val notes: List<ReviewComment>, val removed: Pair<Int, ReviewComment>? = null)
    private val groups = mutableStateMapOf<String, Collection>()

    fun notes(folder: String) = groups[folder]?.notes.orEmpty()
    fun canUndo(folder: String) = groups[folder]?.removed != null

    fun save(folder: String, note: ReviewComment) {
        val updated = note.copy(text = note.text.trim())
        if (updated.text.isEmpty()) throw LinkException(Failure.Invalid)
        val entries = notes(folder).toMutableList()
        val index = entries.indexOfFirst { it.id == updated.id }
        if (index < 0) entries.add(updated) else entries[index] = updated
        appendReview("", message(entries))
        groups[folder] = Collection(entries)
    }

    fun remove(folder: String, note: ReviewComment) {
        val entries = notes(folder).toMutableList()
        val index = entries.indexOfFirst { it.id == note.id }
        if (index >= 0) groups[folder] = Collection(entries, index to entries.removeAt(index))
    }

    fun restore(folder: String) {
        val (index, note) = groups[folder]?.removed ?: return
        val entries = notes(folder).toMutableList()
        entries.add(index.coerceAtMost(entries.size), note)
        groups[folder] = Collection(entries)
    }

    /** An agent has [those]; what was written since stays. */
    fun handed(folder: String, those: List<ReviewComment>) {
        val left = notes(folder).filterNot { note -> those.any { it.id == note.id } }
        if (left.isEmpty()) groups.remove(folder) else groups[folder] = Collection(left)
    }

    companion object {
        /** Notes as an agent reads them: each with the lines it is about. */
        fun message(notes: List<ReviewComment>) = notes.joinToString("\n\n") { it.message }
    }
}
