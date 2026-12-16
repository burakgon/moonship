package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.CommitChoice
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PullAnswer
import com.bgnresearch.moonship.bridge.PushPreview
import com.bgnresearch.moonship.bridge.ReviewRevision
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.bridge.Shipping
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.time.LocalDate
import java.time.temporal.ChronoUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** One changed path, once, with what both of its patches add and remove. */
internal class ChangedFile(val path: String, val status: Char, val staged: Boolean, val unstaged: Boolean, val changes: List<Change>) {
    val name get() = path.substringAfterLast('/')
    val folder get() = path.substringBeforeLast('/', "")
    /** M amber, A green, D red, R secondary, as the desktop marks them. */
    val letter get() = if (status == '?') 'A' else status
}

internal fun files(changes: List<Change>): List<ChangedFile> = changes.groupBy { it.path }.map { (path, all) ->
    val status = all.firstOrNull { !it.staged }?.status ?: all.first().status
    ChangedFile(path, status, all.any { it.staged }, all.any { !it.staged }, all)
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

/** Commit, push, pull request and delete of the workspace in Changes. Each
 * write goes once; after it the next step is read again. */
internal class ShipDesk(private val page: ReviewPage) {
    private val host get() = page.host
    val workspace: WorkspaceInfo? = page.host.projects.listing.workspace(page.terminal.id)?.takeIf { it.id.isNotEmpty() }
    val status: ShipStatus? get() = workspace?.id?.let(host.ships.answers::get)
    /** Only a computer that answered `ship` gets the button; any other keeps Commit staged. */
    val supported get() = workspace != null && host.ships.supported == true
    val counts = mutableStateMapOf<String, Pair<Int, Int>>()
    var commits by mutableStateOf<List<ReviewRevision>?>(null)
        private set
    /** What the button says while it works: "Pushing…". */
    var working by mutableStateOf<Int?>(null)
        private set
    var note by mutableStateOf<String?>(null)
    var committing by mutableStateOf<CommitChoice?>(null)
    var pushing by mutableStateOf<PushPreview?>(null)
    var pulling by mutableStateOf<PullAnswer?>(null)
    var sheetProblem by mutableStateOf<String?>(null)
    /** What was typed into the commit message, kept for this workspace while the app lives. */
    var message by mutableStateOf("")
    private val api get() = Shipping(host::request)

    fun read(github: Boolean = true, force: Boolean = false) {
        val id = workspace?.id ?: return
        host.ships.read(id, github, force)
    }

    /** Line counts per file and the commits since the base, after the list. */
    fun details(files: List<ChangedFile>) {
        val repo = page.repo ?: return
        page.scope.launch {
            val ship = status
            val own = ship?.commits
            try {
                commits = if (own != null && own.list.isEmpty()) emptyList() else {
                    val history = page.api().history()
                    if (own != null) {
                        // The computer names this branch's own commits; the history opens them.
                        val byKey = history.commits.associateBy { it.key }
                        own.list.mapNotNull { byKey[it.reviewKey] }.take(50)
                    } else {
                        val count = sinceBase(history.commits.map { it.short }, history.branches.map { it.name to it.short },
                            ship?.base?.ifEmpty { null } ?: "main", ship?.ahead, ship?.published ?: false)
                        history.commits.take(count.coerceAtMost(50))
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                commits = emptyList()
            }
            val rows = ship?.changes
            if (rows != null) {
                // Lines per file as the computer counted them, no patch read for it.
                counts.clear()
                for (row in rows) if (row.added != null && row.removed != null) counts[row.path] = row.added!! to row.removed!!
                return@launch
            }
            for (file in files.take(25)) {
                if (page.repo !== repo) return@launch
                var added = 0
                var removed = 0
                try {
                    for (change in file.changes) {
                        val reviewed = page.api().preview(repo, change)
                        val patch = withContext(Dispatchers.Default) { ReviewPatch(reviewed.text) }
                        added += patch.additions
                        removed += patch.deletions
                    }
                    counts[file.path] = added to removed
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    // A file without a readable patch shows no counts.
                }
            }
        }
    }

    private fun act(label: Int, block: suspend () -> Unit) {
        if (working != null) return
        working = label
        note = null
        page.scope.launch {
            try {
                block()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                note = error.explanation() ?: host.app.getString(error.projectMessage())
            } finally {
                working = null
            }
        }
    }

    fun commit() = act(R.string.ship_reading) {
        val id = workspace?.id ?: return@act
        sheetProblem = null
        committing = api.commitPreview(id)
        if (message.isBlank()) message = committing?.message.orEmpty()
    }

    fun confirmCommit(choice: CommitChoice, text: String, paths: List<String>?) {
        if (committing !== choice) return
        act(R.string.ship_committing) {
            try {
                val answer = api.commit(choice, text, paths)
                committing = null
                message = ""
                host.notice = null
                note = null
                done(answer)
            } catch (error: Exception) {
                sheetProblem = (error as? LinkException)?.let { error.explanation() } ?: host.app.getString(error.projectMessage())
                throw error
            }
        }
    }

    fun push() = act(R.string.ship_pushing) {
        val id = workspace?.id ?: return@act
        val preview = api.pushPreview(id)
        // Only what a person would want to know first stops a push.
        if (preview.hooks) pushing = preview else done(api.push(preview))
    }

    fun confirmPush(preview: PushPreview) {
        if (pushing !== preview) return
        pushing = null
        act(R.string.ship_pushing) { done(api.push(preview)) }
    }

    fun pull() = act(R.string.ship_reading) {
        val id = workspace?.id ?: return@act
        sheetProblem = null
        val answer = api.pullForm(id)
        val existing = answer.existing
        if (existing != null) {
            read(force = true)
            note = host.app.getString(R.string.ship_pull_exists, existing.number)
        } else pulling = answer
    }

    fun confirmPull(answer: PullAnswer, draft: Boolean, title: String, body: String) {
        val form = answer.form ?: return
        if (pulling !== answer) return
        act(R.string.ship_opening) {
            try {
                val (_, pr) = api.openPull(form, draft, title, body)
                pulling = null
                read(force = true)
                host.notice = null
                note = null
                page.lastPull = pr
            } catch (error: Exception) {
                sheetProblem = error.explanation() ?: host.app.getString(error.projectMessage())
                // After a lost answer only a read is safe: never send it again.
                read(force = true)
                throw error
            }
        }
    }

    private fun done(answer: String) {
        if (answer.isNotBlank()) page.done = visibleText(answer.take(256))
        read(force = true)
        page.refresh()
    }
}
