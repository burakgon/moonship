package com.bgnresearch.moonship

import androidx.compose.runtime.mutableStateMapOf
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectException
import com.bgnresearch.moonship.bridge.ProjectIssue
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.WorkspaceInfo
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

    /** Where these lines are in the file, as the window tells it to an agent: "#2–#4", and "#5 (old)" for one that went. */
    fun place(range: IntRange): String {
        val told = range.mapNotNull { lines.getOrNull(it) }.mapNotNull { line -> line.after?.let { "#$it" } ?: line.before?.let { "#$it (old)" } }
        val from = told.firstOrNull() ?: return ""
        return if (from == told.last()) from else from + "–" + told.last()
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
    /** Its file and lines in the words of the window ("src/draw.rs#2"), for a message that numbers its notes. */
    val place: String = "",
) {
    val title get() = quote.substringBefore('\n')
    val message get() = quote + "\n\n" + text

    /** The same as one of several, by its [number] among them. */
    fun told(number: Int): String {
        val lines = quote.drop(title.length + 2).split('\n').joinToString("\n") { "> " + it.removePrefix("    ") }
        return "$number. ${place.ifEmpty { title }}\n$lines\n\n$text"
    }
}

/** Those on what [workspace] has now. The notes on a repository whose folder is not there, or that is no more of it, wait for it: they are not counted,
 * no agent gets them, and they are there again with it. */
internal fun List<ReviewComment>.there(workspace: WorkspaceInfo?): List<ReviewComment> = if (workspace == null) this else filter { note ->
    val one = workspace.repositories.firstOrNull { it.id == (note.source.beside ?: workspace.id) }
    if (one == null) note.source.beside == null else !one.missing
}

/** The notes on each repository of [workspace] that has any, in its order; together where it names none. */
internal fun List<ReviewComment>.by(workspace: WorkspaceInfo?): List<Pair<ProjectRepository?, List<ReviewComment>>> {
    val all = workspace?.repositories.orEmpty()
    val each = groupBy { note -> all.firstOrNull { it.id == (note.source.beside ?: workspace?.id) } }
    return (listOf(null) + all).mapNotNull { one -> each[one]?.let { one to it } }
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

    /** Keeps it, where the notes on its repository still go into one message: [workspace] is what that lies in. */
    fun save(folder: String, note: ReviewComment, workspace: WorkspaceInfo? = null) {
        val updated = note.copy(text = note.text.trim())
        if (updated.text.isEmpty()) throw LinkException(Failure.Invalid)
        val entries = notes(folder).toMutableList()
        val index = entries.indexOfFirst { it.id == updated.id }
        if (index < 0) entries.add(updated) else entries[index] = updated
        appendReview("", message(entries.filter { it.source.beside == updated.source.beside }, workspace).words)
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

    /** Words for an agent, and the notes they hold. */
    class Message(val words: String, val notes: List<ReviewComment>)

    companion object {
        private const val INTRO = "Please review these notes against the current files. The quoted lines are as they were when I wrote each note."

        /** Notes as an agent reads them: each with the lines it is about. Those on several repositories go together in the words of the window, numbered
         * through, each repository's under the line that says where its files are; where all of them are too much for one message, the last ones wait
         * for the next. Those on one of several end with which it is, as other words do. */
        fun message(notes: List<ReviewComment>, workspace: WorkspaceInfo? = null): Message {
            var parts = notes.by(workspace)
            while (parts.size > 1) {
                var number = 0
                val words = parts.flatMap { (one, its) -> listOfNotNull(one?.let(RepositoryWords::over)) + its.map { it.told(++number) } }
                val all = (listOf(INTRO) + words).joinToString("\n\n")
                if (all.toByteArray().size <= REVIEW_LIMIT) return Message(all, parts.flatMap { it.second })
                parts = parts.dropLast(1)
            }
            val (one, its) = parts.firstOrNull() ?: return Message("", emptyList())
            val words = its.joinToString("\n\n") { it.message }
            return Message(one?.let { RepositoryWords.about(it, words) } ?: words, its)
        }
    }
}
