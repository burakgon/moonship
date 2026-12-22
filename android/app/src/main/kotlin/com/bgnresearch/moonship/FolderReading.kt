package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.GitReview
import com.bgnresearch.moonship.bridge.ProjectException
import com.bgnresearch.moonship.bridge.ProjectIssue
import com.bgnresearch.moonship.bridge.Repository
import com.bgnresearch.moonship.bridge.ShellReview
import com.bgnresearch.moonship.bridge.ShipStatus
import java.time.LocalDate
import java.time.temporal.ChronoUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Git's own list of the changes in the folder a Terminal is in, where the computer does not count them itself: one with an older Moonship,
 * one that is reached by SSH alone, and a folder that is in no workspace. */
@Stable
internal class FolderReading(val session: Session) {
    private val host = session.host

    /** The Terminal, its folder and the connection the list was read with: what is done with it holds for these alone. */
    var anchor by mutableStateOf(ProjectAnchor(session))
        private set
    var repo by mutableStateOf<Repository?>(null)
        private set

    /** Why there is no list. */
    var failure by mutableStateOf<Say?>(null)
        private set

    /** There is no Git repository in the folder. */
    var bare by mutableStateOf(false)
        private set

    /** The commits of the branch since its base, newest first. */
    var history by mutableStateOf<List<ChangesBook.Commits.Row>>(emptyList())
        private set

    /** The lines of the files whose patches were read. */
    private var lines by mutableStateOf<Map<String, Pair<Int, Int>>>(emptyMap())
    private var chosen by mutableStateOf<String?>(null)

    /** Over SSH alone the shell may not say where it is: then the person says which folder is meant. */
    val folder get() = chosen ?: session.facts.folder.ifEmpty { "." }

    private var job: Job? = null
    private var counting: Job? = null

    val files: List<ChangedFile> by derivedStateOf { repo?.let { ChangedFile.of(it.changes, lines) }.orEmpty() }

    /** What is staged there can be committed, in the way of a computer that takes no step of Changes for this folder. */
    val commits get() = !session.raw && host.profile.greeting != null && repo?.changes?.any(Change::staged) == true

    fun choose(folder: String, book: ChangesBook) {
        if (!session.raw || folder.isBlank()) return
        chosen = folder.trim()
        empty()
        read(book)
    }

    private fun empty() {
        repo = null
        failure = null
        bare = false
        history = emptyList()
        lines = emptyMap()
    }

    /** Reads the list where the computer does not count for [book]. The one on the page stays until another is there. */
    fun read(book: ChangesBook) {
        job?.cancel()
        counting?.cancel()
        job = host.scope.launch {
            host.ships.looked(book.id)
            if (book.ship?.changes != null) {
                empty()
                return@launch
            }
            if (!host.interactive) return@launch
            val origin = ProjectAnchor(session)
            // Of a folder that the Terminal left it says nothing.
            if (origin.folder != anchor.folder) empty()
            try {
                val git = origin.review(folder)
                val list = git.list()
                origin.check()
                anchor = origin
                repo = list
                failure = null
                bare = false
                counting = host.scope.launch { count(git, list) }
                history = commits(git, book.ship)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val none = (error as? ProjectException)?.reason == ProjectIssue.NotRepo
                // Nothing stays in sight of a repository that is gone.
                if (none) empty()
                bare = none
                if (!none) failure = Say.of(error.projectMessage())
            }
        }
    }

    /** Returns once what was asked last is read. */
    suspend fun settled() {
        job?.join()
    }

    /** The branch's own commits. The computer names none of them, so they are told from the base's tip. */
    private suspend fun commits(git: GitReview, ship: ShipStatus?): List<ChangesBook.Commits.Row> {
        if (!git.hasHistory || ship?.commits != null || !ship?.recent.isNullOrEmpty()) return emptyList()
        return try {
            val all = git.history()
            val own = sinceBase(all.commits.map { it.short }, all.branches.map { it.name to it.short }, ship?.base?.ifEmpty { null } ?: "main",
                ship?.ahead, ship?.published ?: false)
            val now = System.currentTimeMillis() / 1000
            all.commits.take(own.coerceAtMost(LISTED)).map { commit ->
                // A day is all that is known of when.
                ChangesBook.Commits.Row(commit.key, commit.name, age(commit.detail)?.takeIf { it > 0 }?.let { now - it * DAY } ?: 0)
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            emptyList()
        }
    }

    /** Counts the lines of each file from its patches, one after another. */
    private suspend fun count(git: GitReview, list: Repository) {
        for ((path, rows) in list.changes.groupBy { it.path }.entries.take(COUNTED)) {
            val counted = try {
                val patches = rows.map { row -> git.preview(list, row).let { withContext(Dispatchers.Default) { ReviewPatch(it.text) } } }
                patches.sumOf { it.additions } to patches.sumOf { it.deletions }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // One without a patch that can be read shows none.
                null
            }
            if (repo !== list) return
            lines = if (counted == null) lines - path else lines + (path to counted)
        }
    }

    private companion object {
        const val COUNTED = 25
        const val LISTED = 50
        const val DAY = 86_400L
    }
}

/** Git in the folder of this Terminal, over whichever connection reaches it. Over SSH alone it is the [folder] the person chose. */
internal fun ProjectAnchor.review(folder: String): GitReview {
    check()
    if (!terminal.raw) return project.review
    return ShellReview(folder) { command, bytes, limit ->
        check()
        val ssh = terminal.host.service()
        check()
        ssh.run(command, bytes, limit).also { check() }
    }
}

/** How old a commit is, in days from the review's date: 0 today, null unknown. */
internal fun age(detail: String, today: LocalDate = LocalDate.now()): Long? {
    val date = try { LocalDate.parse(detail.substringAfterLast('·').trim()) } catch (_: Exception) { return null }
    return ChronoUnit.DAYS.between(date, today).coerceAtLeast(0)
}

/** How many of HEAD's newest commits ([commits], short ids) are this branch's
 * since its base: down to the base's tip. Where that tip is not among them,
 * the commits only here while the branch was never pushed; otherwise none. */
internal fun sinceBase(commits: List<String>, branches: List<Pair<String, String>>, base: String, ahead: Int?, published: Boolean): Int {
    val tip = (branches.firstOrNull { it.first == "origin/$base" } ?: branches.firstOrNull { it.first == base })?.second
    val at = if (tip == null) -1 else commits.indexOf(tip)
    return when {
        at >= 0 -> at
        ahead != null && !published -> ahead.coerceAtMost(commits.size)
        else -> 0
    }
}
