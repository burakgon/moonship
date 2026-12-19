package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.CommitChoice
import com.bgnresearch.moonship.bridge.Discarded
import com.bgnresearch.moonship.bridge.GitPreview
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

/** A question before a Git step: its words, made from [preview], and the yes said with [more] (or the [paths] of a discard). */
internal class GitQuestion(
    val preview: GitPreview, val title: String, val lines: List<Pair<String, Boolean>>, val accept: String, val danger: Boolean,
    val more: List<String> = emptyList(), val paths: List<String> = emptyList(), val all: Boolean = false,
)

/** The computer's refusal where the branch or its remote moved while the person was asked: asked again, as it is now. */
internal fun movedMeanwhile(words: String) = "changed since the preview" in words || "changed while you were asked" in words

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
    /** A question before a Git step of 0.29 that rewrites or throws away; its yes is to the preview it was built from. */
    var asking by mutableStateOf<GitQuestion?>(null)
    /** The last discard, for Undo while it is the last thing done here. */
    var discarded by mutableStateOf<Discarded?>(null)
    /** How many files that discard put away. */
    var discardedCount by mutableStateOf(0)
        private set
    /** What was typed into the commit message, kept for this workspace while the app lives. */
    var message by mutableStateOf("")
    /** The commit sheet amends the last commit (0.31: Amend Last Commit). */
    var amending by mutableStateOf(false)
    /** After the commit: push, and then the pull request's form (Commit and Push; Commit, Push and Open Pull Request…). */
    var then by mutableStateOf(After.Nothing)
    /** Switch Branch…: the branches as they were read. */
    var branches by mutableStateOf<com.bgnresearch.moonship.bridge.Branches?>(null)
    /** Whether the folder can change its branch: the project's own folder; a workspace with a folder of its own keeps its
     * branch, as the Core says. */
    val switchable: Boolean get() = workspace?.let { it.folder == it.root } == true
    /** How many of the branch's commits the list shows; Show more adds 20. */
    var shownCommits by mutableStateOf(10)

    enum class After { Nothing, Push, Open }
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
                // A step of 0.31 that the computer's Moonship does not know yet says so, never its bare refusal.
                note = error.explanation()?.let { if (it == "Unknown Projects command.") host.app.getString(R.string.git_update_there) else it }
                    ?: host.app.getString(error.projectMessage())
                // "Changed while you were asked": what holds now is read, to be looked at again.
                read(force = true)
            } finally {
                working = null
            }
        }
    }

    fun commit(after: After = After.Nothing) = act(R.string.ship_reading) {
        val id = workspace?.id ?: return@act
        sheetProblem = null
        amending = false
        then = after
        committing = api.commitPreview(id)
        if (message.isBlank()) message = committing?.message.orEmpty()
    }

    /** Amend Last Commit: the sheet with the last commit's message, made anew with what is staged. */
    fun amend() = act(R.string.ship_reading) {
        val id = workspace?.id ?: return@act
        sheetProblem = null
        then = After.Nothing
        val choice = api.amendPreview(id)
        amending = true
        message = choice.message
        committing = choice
    }

    /** Stages whole files or takes them out (0.31); an older computer's refusal says to update it there. */
    fun stage(paths: List<String>, on: Boolean) = act(R.string.git_working) {
        val id = workspace?.id ?: return@act
        done(api.stage(id, paths, on))
    }

    fun stageAll(on: Boolean) = act(R.string.git_working) {
        val id = workspace?.id ?: return@act
        done(api.stageAll(id, on))
    }

    /** Rebase onto the base: the branch's own commits put on top of what the base has now. */
    fun rebase() = act(R.string.git_updating) {
        val id = workspace?.id ?: return@act
        discarded = null
        done(api.take("update", id, "rebase"))
    }

    /** Switch Branch…: the branches read, for the sheet. */
    fun readBranches() = act(R.string.ship_reading) {
        val id = workspace?.id ?: return@act
        sheetProblem = null
        branches = api.branches(id)
    }

    fun switch(to: String, new: Boolean, keep: Boolean) {
        val seen = branches ?: return
        act(R.string.git_working) {
            try {
                val answer = api.switch(seen, to, new, keep)
                branches = null
                done(answer)
            } catch (error: Exception) {
                sheetProblem = (error as? LinkException)?.let { error.explanation() } ?: host.app.getString(error.projectMessage())
                throw error
            }
        }
    }

    fun confirmCommit(choice: CommitChoice, text: String, paths: List<String>?) {
        if (committing !== choice) return
        act(R.string.ship_committing) {
            try {
                val answer = if (amending) api.amend(choice, text) else api.commit(choice, text, paths)
                committing = null
                amending = false
                message = ""
                host.notice = null
                note = null
                done(answer)
                val after = then
                then = After.Nothing
                // Commit and Push goes on at once; Commit, Push and Open Pull Request… then opens its form.
                if (after != After.Nothing) {
                    val id = workspace?.id ?: return@act
                    val preview = api.pushPreview(id)
                    // A push that runs the repository's hooks asks first, as Push does alone.
                    if (preview.hooks) { pushing = preview; return@act }
                    done(api.push(preview))
                    if (after == After.Open) {
                        val form = api.pullForm(id)
                        if (form.existing == null) pulling = form else note = host.app.getString(R.string.ship_pull_exists, form.existing!!.number)
                    }
                }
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

    /** Pull and Update from the base go at once, as the window's do: the preview read, and yes to it. */
    fun bring(update: Boolean) = act(if (update) R.string.git_updating else R.string.git_pulling) {
        val id = workspace?.id ?: return@act
        discarded = null
        done(if (update) api.take("update", id, "merge") else api.take("pull", id))
    }

    /** Asks the remote what it has now; the line under the button says what came. */
    fun fetch() = act(R.string.git_fetching) {
        val id = workspace?.id ?: return@act
        done(api.fetch(id))
    }

    /** Brings back what Git's stash kept when the person last switched away from this branch. */
    fun restoreKept() = act(R.string.git_working) {
        val id = workspace?.id ?: return@act
        val stash = status?.kept ?: return@act
        discarded = null
        done(api.restore(id, stash))
    }

    /** Continue asks first only where it runs the repository's hooks. */
    fun proceed() = act(R.string.git_continuing) { askContinue() }

    private suspend fun askContinue() {
        val id = workspace?.id ?: return
        val preview = api.preview("continue", id)
        val verb = preview.json.optString("operation", "merge").ifEmpty { "merge" }
        if (preview.json.optBoolean("hooks")) {
            asking = GitQuestion(preview, host.app.getString(R.string.git_continue_title, verb),
                listOf(host.app.getString(if (verb == "merge") R.string.git_continue_hooks_merge else R.string.git_continue_hooks) to false),
                host.app.getString(R.string.git_continue, verb), danger = false)
        } else done(api.confirm(preview))
    }

    fun abort() = act(R.string.ship_reading) { askAbort() }

    private suspend fun askAbort() {
        val id = workspace?.id ?: return
        val paused = status?.paused ?: return
        val preview = api.preview("abort", id)
        val verb = paused.operation
        val lines = mutableListOf(host.app.getString(R.string.git_abort_line, verb) to false)
        val resolved = (preview.json.optJSONArray("resolved")?.length() ?: 0) > 0
        if (resolved || paused.unresolved.size < paused.conflicts.size || paused.settled.isNotEmpty()) {
            lines += host.app.getString(R.string.git_abort_lost) to true
        }
        asking = GitQuestion(preview, host.app.getString(R.string.git_abort_title, verb), lines,
            host.app.getString(R.string.git_abort, verb.replaceFirstChar { it.uppercase() }), danger = true)
    }

    /** Settles one file of a paused operation: `ours`, `theirs`, `keep`, `delete`, or `undo` to put it back in conflict. */
    fun resolve(path: String, how: String) = act(R.string.git_resolving) {
        val id = workspace?.id ?: return@act
        done(api.take("resolve", id, how, path))
    }

    /** Push in the place of a rewritten remote branch: asks with how many commits it takes away. */
    fun replace() = act(R.string.ship_reading) { askReplace() }

    private suspend fun askReplace() {
        val id = workspace?.id ?: return
        val preview = api.preview("push", id)
        val lease = preview.json.optString("lease", "")
        if (lease.isEmpty() || preview.json.optBoolean("replaces") != true) {
            note = host.app.getString(R.string.git_replace_nothing)
            return
        }
        val target = preview.json.optString("remote", "") + "/" + preview.json.optString("target", "")
        val count = preview.json.optInt("replacing", 0).coerceAtLeast(0)
        val theirs = host.app.resources.getQuantityString(R.plurals.git_commits, count, count)
        asking = GitQuestion(preview, host.app.getString(R.string.git_replace_title),
            listOf(host.app.getString(R.string.git_replace_line, visibleText(target), theirs) to true,
                host.app.getString(R.string.git_replace_safe) to false),
            host.app.getString(R.string.git_replace), danger = true, more = listOf("replace", lease))
    }

    /** Discard asks first and names the files; the changes are kept in Git's stash, with Undo. */
    fun discard(paths: List<String>, all: Boolean) = act(R.string.ship_reading) { askDiscard(paths, all) }

    private suspend fun askDiscard(paths: List<String>, all: Boolean) {
        val id = workspace?.id ?: return
        if (paths.isEmpty()) return
        val preview = api.preview("discard", id)
        val rows = status?.changes.orEmpty().filter { it.path in paths || it.from in paths }
        val restores = rows.isNotEmpty() && rows.all { it.status == 'D' }
        val name = { path: String -> "\u201c" + visibleText(path.substringAfterLast('/')) + "\u201d" }
        val count = paths.size
        val title = when {
            count == 1 && restores -> host.app.getString(R.string.git_restore_title, name(paths[0]))
            count == 1 -> host.app.getString(R.string.git_discard_one, name(paths[0]))
            all -> host.app.resources.getQuantityString(R.plurals.git_discard_all, count, count)
            else -> host.app.resources.getQuantityString(R.plurals.git_discard_some, count, count)
        }
        val lines = mutableListOf<Pair<String, Boolean>>()
        if (count > 1) lines += (paths.take(8).map(name) + listOfNotNull(
            (count - 8).takeIf { it > 0 }?.let { host.app.getString(R.string.git_and_more, it) })).joinToString(", ") + "." to false
        var back = host.app.getString(if (restores) R.string.git_restore_back else R.string.git_discard_back)
        if (rows.any { (it.status == 'A' || it.status == '?') && !it.staged }) back += " " + host.app.getString(R.string.git_discard_new)
        lines += back to false
        lines += host.app.getString(R.string.git_discard_kept) to false
        asking = GitQuestion(preview, title, lines, host.app.getString(if (restores) R.string.git_restore else R.string.git_discard),
            danger = true, paths = paths, all = all)
    }

    /** The person said yes to [question]: done to what it showed, or refused where that changed. */
    fun answer(question: GitQuestion) {
        if (asking !== question) return
        asking = null
        act(R.string.git_working) {
            val preview = question.preview
            try {
                if (preview.verb == "discard") {
                    val kept = api.discard(preview, question.paths)
                    discarded = kept
                    discardedCount = question.paths.size
                    page.done = null
                    note = null
                    read(force = true)
                    page.refresh()
                    return@act
                }
                discarded = null
                done(api.confirm(preview, *question.more.toTypedArray()))
            } catch (error: LinkException) {
                // What changed while it was asked is asked again, as it is now, with the computer's words above the question.
                val words = error.explanation()?.takeIf(::movedMeanwhile) ?: throw error
                page.done = visibleText(words.take(256))
                read(force = true)
                page.refresh()
                when (preview.verb) {
                    "discard" -> askDiscard(question.paths, question.all)
                    "abort" -> askAbort()
                    "continue" -> askContinue()
                    "push" -> askReplace()
                }
            }
        }
    }

    /** Undo of the last discard: brings the files back from Git's stash. */
    fun undoDiscard() {
        val kept = discarded ?: return
        val id = workspace?.id ?: return
        act(R.string.git_working) {
            discarded = null
            done(api.restore(id, kept.stash))
        }
    }

    private fun done(answer: String) {
        if (answer.isNotBlank()) page.done = visibleText(answer.take(256))
        read(force = true)
        page.refresh()
    }
}
