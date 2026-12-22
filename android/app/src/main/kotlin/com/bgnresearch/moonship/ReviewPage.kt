package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GitReview
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectException
import com.bgnresearch.moonship.bridge.ProjectIssue
import com.bgnresearch.moonship.bridge.Repository
import com.bgnresearch.moonship.bridge.ReviewRevision
import com.bgnresearch.moonship.bridge.ReviewedChange
import com.bgnresearch.moonship.bridge.ShellReview
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal data class PatchView(val reviewed: ReviewedChange, val patch: ReviewPatch) {
    val file get() = reviewed.file
    val repo get() = reviewed.repo
    val source get() = ReviewSource(file.path, file.staged, repo.revision?.key)
}

/** One turn of a chat to open Changes on (0.29): the trees its checkpoints kept, which turn it is, and its files' line. */
internal data class ChatTurn(val began: String, val ended: String, val number: Int, val files: String)

internal class ReviewPage(
    val terminal: Session, private val focus: String? = null, start: ReviewRevision? = null, turn: ChatTurn? = null,
) : TaskPanel() {
    val host = terminal.host
    /** Changes of the workspace itself is one page; a file, a commit and a turn of a chat are opened on their own. */
    override val subject = if (focus == null && start == null && turn == null) listOf("changes", terminal) else null
    override val unsent get() = desk.message.isNotBlank()
    override fun comesBack() = refresh()
    private val projectFolder = terminal.facts.folder
    private var rawFolder by mutableStateOf(projectFolder.ifEmpty { "." })
    var anchor by mutableStateOf(ProjectAnchor(terminal))
        private set
    val connected get() = anchor.valid && (terminal.raw || anchor.folder == projectFolder)
    val ready get() = connected && !busy
    val notes get() = terminal.review.notes(projectFolder)
    val canRestore get() = terminal.review.canUndo(projectFolder)
    var repo by mutableStateOf<Repository?>(null)
        private set
    var source by mutableStateOf<ReviewRevision?>(null)
        private set
    var detail by mutableStateOf<PatchView?>(null)
        private set
    var comment by mutableStateOf<ReviewComment?>(null)
    var editing by mutableStateOf("")
    var notesVisible by mutableStateOf(false)
    var composing by mutableStateOf(false)
    var choosingFolder by mutableStateOf(false)
    var query by mutableStateOf("")
    /** Older computers: the staged commit and staging of a file, as before shipping. */
    var confirming by mutableStateOf(false)
    var commitMessage by mutableStateOf("")
    val older get() = !desk.supported && !terminal.raw
    val canCommit get() = older && host.profile.greeting != null && source == null &&
        repo?.let { !it.readOnly && it.changes.any(Change::staged) } == true

    fun openCommit(fleet: Fleet) {
        if (!ready || !canCommit || !anchor.selected || fleet.panel !== this ||
            fleet.selected !== host || fleet.locked || terminal.ended) return
        fleet.open(CommitPage(this))
    }

    var uncertain by mutableStateOf(false)
        private set
    val status get() = when {
        !host.interactive -> R.string.project_offline
        terminal.facts.folder != projectFolder && !terminal.raw -> R.string.project_folder_changed
        !anchor.valid -> R.string.review_unavailable
        else -> problem
    }

    private var client: GitReview? = null
    /** The next step: commit, push, pull request, delete. */
    val desk = ShipDesk(this)
    /** The last write's answer, said once under the button. */
    var done by mutableStateOf<String?>(null)

    /** What the page was opened on and goes back from: a commit, or one turn of a chat, which only a computer of 0.29 with
     * that turn's checkpoints reads; else the workspace's Changes as before. */
    private val start: ReviewRevision? = start ?: turn?.let {
        runCatching { api().turn(it.began, it.ended, host.app.getString(R.string.review_turn, it.number), it.files) }.getOrNull()
    }

    init {
        refresh(start)
        desk.read()
    }

    fun folder() = rawFolder

    fun folder(path: String) {
        if (!terminal.raw || path.isBlank() || busy) return
        rawFolder = path
        choosingFolder = false
        client = null
        refresh()
    }

    internal fun api(): GitReview {
        val origin = anchor
        origin.check()
        if (!terminal.raw && terminal.facts.folder != projectFolder) throw ProjectException(ProjectIssue.FolderChanged)
        client?.let { return it }
        val fresh = if (terminal.raw) {
            ShellReview(rawFolder) { command, bytes, limit ->
                origin.check()
                val ssh = host.service()
                origin.check()
                val result = ssh.run(command, bytes, limit)
                origin.check()
                result
            }
        } else origin.project.review
        client = fresh
        return fresh
    }

    /** Reads the list again without a spinner, when the computer says the files changed. */
    fun reread() {
        val before = repo ?: return
        if (busy || source != null || detail != null || !anchor.valid) return
        scope.launch {
            try {
                val list = api().list(null)
                anchor.check()
                if (repo === before && source == null && detail == null && !busy) {
                    repo = list
                    desk.details(files(list.changes))
                }
            } catch (cancelled: kotlinx.coroutines.CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // The list on screen stays; a pull or the next change reads again.
            }
        }
    }

    fun refresh(revision: ReviewRevision? = source) {
        if (busy) return
        var selection = revision
        if (!anchor.valid) {
            anchor = ProjectAnchor(terminal)
            client = null
            selection = null
        }
        if (source !== selection) query = ""
        detail = null
        source = selection
        repo = null
        uncertain = false
        run(onError = { problem = it.projectMessage() }) {
            val list = api().list(selection)
            anchor.check()
            repo = list
            if (selection == null) desk.details(files(list.changes))
            // Opened at a file from the panel of a wide screen.
            list.changes.firstOrNull { it.path == focus && !it.staged }?.let { preview(it) }
                ?: list.changes.firstOrNull { it.path == focus }?.let { preview(it) }
        }
    }

    fun preview(file: Change) {
        if (!ready) return
        val value = repo ?: return
        detail = null
        run(onError = { problem = it.projectMessage() }) {
            val reviewed = api().preview(value, file)
            val patch = withContext(Dispatchers.Default) { ReviewPatch(reviewed.text) }
            anchor.check()
            detail = PatchView(reviewed, patch)
        }
    }

    fun apply(value: PatchView) {
        confirming = false
        if (!ready || !older || detail !== value || !value.reviewed.editable) return
        run(onError = {
            uncertain = true
            problem = it.projectMessage()
        }) {
            val service = api()
            service.apply(value.reviewed)
            host.notice = if (value.file.staged) R.string.review_unstaged_done else R.string.review_staged_done
            detail = null
            repo = null
            val updated = service.list()
            anchor.check()
            repo = updated
        }
    }

    fun back(fleet: Fleet) {
        when {
            notesVisible -> { notesVisible = false; problem = null }
            detail != null -> if (!busy) {
                detail = null
                problem = null
                if (uncertain) refresh()
            }
            source != null && start == null -> if (!busy) refresh(null)
            else -> fleet.back()
        }
    }

    fun matches(file: Change): List<ReviewComment> {
        val current = ReviewSource(file.path, file.staged, source?.key)
        return notes.filter { it.source == current }
    }

    fun edit(value: ReviewComment) {
        editing = value.text
        comment = value
        problem = null
    }

    fun saveNote() {
        val value = comment ?: return
        try {
            terminal.review.save(projectFolder, value.copy(text = editing))
            comment = null
            problem = null
        } catch (_: LinkException) {
            problem = R.string.review_notes_full
        }
    }

    fun remove(note: ReviewComment) = terminal.review.remove(projectFolder, note)
    fun undo() = terminal.review.restore(projectFolder)

    fun excerpt(value: PatchView, title: String, range: IntRange, addNote: Boolean) {
        if (detail !== value) return
        try {
            val quote = value.patch.excerpt(title, range)
            if (addNote) edit(ReviewComment(value.source, value.patch.fingerprint, range, quote))
            else compose(quote)
        } catch (_: LinkException) {
            problem = R.string.review_too_long
        }
    }

    /** Transfer leaves the draft unsent. The origin, terminal, folder and
     * Keeper must all still match before consuming any collected notes. */
    fun compose(quote: String? = null) {
        if (!anchor.target.selected || !connected || terminal.raw) {
            problem = R.string.project_folder_changed
            return
        }
        try {
            val draft = terminal.agent
            if (!draft.editable) throw LinkException(Failure.Conflict)
            val updated = if (quote == null) terminal.review.transfer(projectFolder, draft.text)
                else appendReview(draft.text, quote)
            draft.change(updated)
            draft.task = false
            problem = null
            notesVisible = false
            composing = true
        } catch (error: LinkException) {
            problem = if (error.failure == Failure.Overflow) R.string.review_draft_full else error.failure.message()
        }
    }
}
