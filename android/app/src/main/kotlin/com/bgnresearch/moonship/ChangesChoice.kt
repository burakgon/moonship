package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.ShipFile

/** One changed file, once, however Git splits it between index and folder. */
internal data class ChangedFile(
    val path: String,
    /** Its name before, where it was renamed. */
    val from: String = "",
    /** Git's letter for what happened to it; a file Git does not know yet is a new one. */
    val code: Char = 'M',
    val staged: Boolean = false, val unstaged: Boolean = true,
    /** Its lines; none where nobody counted them. */
    val added: Int? = null, val removed: Int? = null,
) {
    val name get() = path.substringAfterLast('/')
    val folder get() = path.substringBeforeLast('/', "")

    /** Git waits for a person to settle it: it goes into no commit yet. */
    val unmerged get() = code == 'U'

    /** It with the name it had: Git counts a renamed file as both. */
    val names get() = if (from.isEmpty()) listOf(path) else listOf(path, from)

    companion object {
        /** As the computer counts it. */
        fun of(file: ShipFile) = ChangedFile(file.path, file.from, letter(file.status), file.staged, file.unstaged, file.added, file.added?.let { file.removed ?: 0 })

        /** From Git's own list, its rows for one path joined, each with the [lines] of its patches where they were counted. */
        fun of(changes: List<Change>, lines: Map<String, Pair<Int, Int>> = emptyMap()): List<ChangedFile> = changes.groupBy { it.path }.map { (path, rows) ->
            val said = rows.firstOrNull { !it.staged } ?: rows.first()
            ChangedFile(path, rows.firstNotNullOfOrNull { it.from }.orEmpty(), letter(said.status), rows.any { it.staged }, rows.any { !it.staged },
                lines[path]?.first, lines[path]?.second)
        }

        private fun letter(status: Char) = if (status == '?') 'A' else status
    }
}

/** What of a changed file goes into the next commit. */
internal enum class Tick { On, Part, Off }

/** The files with what of each the next commit takes. */
internal data class Choice(
    val files: List<Pair<ChangedFile, Tick>> = emptyList(),
    /** Nothing is staged, and so every file goes in. */
    val all: Boolean = false,
) {
    val taken: List<ChangedFile> get() = files.filter { it.second != Tick.Off }.map { it.first }

    /** Every file goes in that can. */
    val whole: Boolean get() = files.all { (file, tick) -> tick == Tick.On || file.unmerged }

    /** What a commit names for the files that are ticked, where the computer has [staged] by now and [unstaged] beside them. A computer
     * from before the choice of files says none of those, and commits what is staged. */
    fun names(staged: List<String>, unstaged: List<String>?): CommitNames {
        if (staged.isNotEmpty() && shows(staged)) return CommitNames.Staged
        if (unstaged == null) return CommitNames.Moved
        val names = taken.flatMapTo(HashSet()) { it.names }
        val named = (staged + unstaged).distinct().filter { it in names }
        // A file that is staged in part would be taken whole by its name.
        return if (named.isEmpty() || files.any { it.second == Tick.Part }) CommitNames.Moved else CommitNames.Files(named)
    }

    /** The marks show exactly what is [staged]; a renamed file is both its names. */
    fun shows(staged: List<String>): Boolean {
        val there = staged.toSet()
        return taken.flatMapTo(HashSet()) { it.names }.containsAll(there) && taken.all { it.path in there }
    }

    companion object {
        /** Where nothing is staged the next commit takes every file, as the computer proposes it, until a person takes one out
         * ([none]). An amend takes only what is staged. [wanted]: what was put in or taken out here and the computer has not told yet. */
        fun of(files: List<ChangedFile>, wanted: Map<String, Boolean> = emptyMap(), none: Boolean = false, amends: Boolean = false): Choice {
            val own = files.map { it to stands(it, wanted) }
            if (none || amends || own.any { it.second != Tick.Off }) return Choice(own)
            return Choice(files.map { it to if (it.unmerged) Tick.Off else Tick.On }, all = true)
        }

        /** Staged now, or on its way there. */
        fun stands(file: ChangedFile, wanted: Map<String, Boolean>): Tick = when {
            file.unmerged -> Tick.Off
            wanted[file.path] != null -> if (wanted[file.path] == true) Tick.On else Tick.Off
            !file.staged -> Tick.Off
            file.unstaged -> Tick.Part
            else -> Tick.On
        }
    }
}

/** What a commit names. */
internal sealed interface CommitNames {
    /** Nothing: exactly the ticked files are staged, and a file staged in part keeps its parts. */
    data object Staged : CommitNames
    data class Files(val paths: List<String>) : CommitNames

    /** The index holds something else by now, and naming the files would take more of them than was shown. */
    data object Moved : CommitNames
}
