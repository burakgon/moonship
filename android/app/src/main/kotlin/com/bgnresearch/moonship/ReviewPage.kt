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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class PatchView(val reviewed: ReviewedChange, val patch: ReviewPatch) {
    val file get() = reviewed.file
    val repo get() = reviewed.repo
    val source get() = ReviewSource(file.path, file.staged, repo.revision?.key)
}

/** One turn of a chat, to see what it changed (0.29): the trees its checkpoints kept, which turn it is, and its files' line. */
internal data class ChatTurn(val began: String, val ended: String, val number: Int, val files: String)

/** What changed in one file ([focus]), in a commit of the branch, or in one turn of a chat; without any of these the notes that were written on
 * such lines. [chosen] is the folder the person named, over SSH alone. */
internal class ReviewPage(
    val terminal: Session, val focus: String? = null, private val commit: ChangesBook.Commits.Row? = null, private val turn: ChatTurn? = null,
    private val chosen: String? = null,
) : TaskPanel() {
    val host = terminal.host
    override val subject get() = when {
        focus != null -> listOf("diff", terminal, focus)
        commit != null -> listOf("commit", terminal, commit.key)
        turn != null -> listOf("turn", terminal, turn.number)
        else -> listOf("notes", terminal)
    }

    /** The commit or the turn by its name; empty for a file as it is now. */
    val name get() = commit?.subject ?: turn?.let { host.app.getString(R.string.review_turn, it.number) }.orEmpty()
    val about get() = turn?.files

    /** What there is to say where nothing changed. */
    val same get() = when {
        focus != null -> R.string.changes_file_same
        turn != null -> R.string.changes_turn_empty
        else -> R.string.changes_commit_empty
    }

    /** Nothing but the notes was asked for. */
    val bare get() = focus == null && commit == null && turn == null
    private val projectFolder = terminal.facts.folder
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

    /** A computer that takes no step of Changes here stages a file from its diff, after a question. */
    var confirming by mutableStateOf(false)
    val older get() = commit == null && turn == null && host.ships.takesNone(terminal)
    var uncertain by mutableStateOf(false)
        private set
    val status get() = when {
        !host.interactive -> R.string.project_offline
        terminal.facts.folder != projectFolder && !terminal.raw -> R.string.project_folder_changed
        !anchor.valid -> R.string.review_unavailable
        else -> problem
    }

    /** A file that is staged in part has two diffs: what is staged of it, and what is not. */
    val halves: List<Change> get() = focus?.let { path -> repo?.of(path) }.orEmpty()

    private var client: GitReview? = null

    init { refresh() }

    private fun api(): GitReview {
        anchor.check()
        if (!terminal.raw && terminal.facts.folder != projectFolder) throw ProjectException(ProjectIssue.FolderChanged)
        return client ?: anchor.review(chosen ?: projectFolder.ifEmpty { "." }).also { client = it }
    }

    /** A commit or a turn is named to the computer by the connection it is asked over, so it is made anew with that. */
    private fun revision(git: GitReview): ReviewRevision? {
        val made = when {
            commit != null -> git.commit(commit.key, commit.subject)
            turn != null -> git.turn(turn.began, turn.ended, name, turn.files)
            else -> return null
        }
        return made ?: throw ProjectException(ProjectIssue.Old)
    }

    /** The changes of the file at [path]: as the repository names it, or as a chat does, from its folder or whole. */
    private fun Repository.of(path: String): List<Change> {
        val whole = if (path.startsWith('/')) path else projectFolder.trimEnd('/') + "/" + path
        return listOf(path, whole.removePrefix(root.trimEnd('/') + "/")).firstNotNullOfOrNull { way -> changes.filter { it.path == way }.ifEmpty { null } }.orEmpty()
    }

    /** Reads what changed. What is in sight stays until it is there anew. */
    fun refresh() {
        if (busy) return
        if (!anchor.valid) {
            anchor = ProjectAnchor(terminal)
            client = null
        }
        if (bare) return
        uncertain = false
        val seen = detail?.file
        run(onError = { problem = it.projectMessage() }) {
            val git = api()
            val revision = revision(git)
            val list = git.list(revision)
            anchor.check()
            val files = if (focus != null) list.of(focus) else seen?.let { list.of(it.path) }.orEmpty()
            val file = files.firstOrNull { it.staged == seen?.staged } ?: files.firstOrNull { !it.staged } ?: files.firstOrNull()
            val view = file?.let { read(list, it) }
            source = revision
            repo = list
            detail = view
        }
    }

    private suspend fun read(list: Repository, file: Change): PatchView {
        val reviewed = api().preview(list, file)
        val patch = withContext(Dispatchers.Default) { ReviewPatch(reviewed.text) }
        anchor.check()
        return PatchView(reviewed, patch)
    }

    fun preview(file: Change) {
        if (!ready) return
        val list = repo ?: return
        run(onError = { problem = it.projectMessage() }) { detail = read(list, file) }
    }

    fun apply(fleet: Fleet, value: PatchView) {
        confirming = false
        if (!ready || !older || detail !== value || !value.reviewed.editable) return
        run(onError = {
            uncertain = true
            problem = it.projectMessage()
        }) {
            api().apply(value.reviewed)
            host.notice = if (value.file.staged) R.string.review_unstaged_done else R.string.review_staged_done
            // Changes shows it, and what comes next.
            fleet.close(this)
        }
    }

    /** Something is open inside the page, which Back closes first. */
    val inside get() = notesVisible || detail != null && focus == null

    fun back(fleet: Fleet) {
        when {
            notesVisible -> {
                notesVisible = false
                problem = null
            }
            detail != null && focus == null -> if (!busy) {
                detail = null
                problem = null
            }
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
