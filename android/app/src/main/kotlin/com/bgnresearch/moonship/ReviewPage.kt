package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GitReview
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Project
import com.bgnresearch.moonship.bridge.ProjectException
import com.bgnresearch.moonship.bridge.ProjectIssue
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.Repository
import com.bgnresearch.moonship.bridge.ReviewRevision
import com.bgnresearch.moonship.bridge.ReviewedChange
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** What is seen of a changed file: its lines as they were [reviewed], or where it is one that has none, the [picture] as it was and as it is. */
internal class PatchView private constructor(val repo: Repository, val file: Change, val reviewed: ReviewedChange?, val patch: ReviewPatch, val picture: ChangedPicture?) {
    constructor(reviewed: ReviewedChange, patch: ReviewPatch) : this(reviewed.repo, reviewed.file, reviewed, patch, null)
    constructor(repo: Repository, file: Change, picture: ChangedPicture) : this(repo, file, null, ReviewPatch(""), picture)
    val editable get() = reviewed?.editable == true
}

/** One turn of a chat, to see what it changed (0.29): the trees its checkpoints kept, which turn it is, and its files' line. */
internal data class ChatTurn(val began: String, val ended: String, val number: Int, val files: String)

/** What changed in one file ([focus]), in a commit of the branch, or in one turn of a chat; without any of these the notes that were written on
 * such lines. [chosen] is the folder the person named, over SSH alone, and [repository] the one it is about, where the workspace has several: that
 * one is asked for by its id, wherever the Terminal is. */
internal class ReviewPage(
    val terminal: Session, val focus: String? = null, private val commit: ChangesBook.Commits.Row? = null, private val turn: ChatTurn? = null,
    private val chosen: String? = null, val repository: ProjectRepository? = null,
) : TaskPanel() {
    val host = terminal.host
    override val subject get() = when {
        focus != null -> listOf("diff", terminal, focus, repository?.id)
        commit != null -> listOf("commit", terminal, commit.key, repository?.id)
        turn != null -> listOf("turn", terminal, turn.number, repository?.id)
        else -> listOf("notes", terminal)
    }

    /** The name of that repository, where the workspace has several. */
    val within get() = repository?.let { host.ships.row(it.id)?.called(it.id) }

    private val beside = repository?.beside(host.ships)

    /** What it lies in, whose notes stand together. */
    val workspace get() = host.projects.listing.workspace(terminal.id)

    /** The name of the repository that a [note] is on, where the workspace has several. */
    fun within(note: ReviewComment) = workspace?.let { it.called(note.source.beside ?: it.id) }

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
    private val reached get() = if (repository != null) anchor.target.valid else anchor.valid
    val connected get() = reached && (terminal.raw || repository != null || anchor.folder == projectFolder)
    val ready get() = connected && !busy
    val notes get() = terminal.review.notes(projectFolder).there(workspace)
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

    /** A computer that takes no step of Changes here stages a file from its diff, after a question. */
    var confirming by mutableStateOf(false)
    val older get() = commit == null && turn == null && repository == null && host.ships.takesNone(terminal)
    var uncertain by mutableStateOf(false)
        private set
    val status get() = when {
        !host.interactive -> R.string.project_offline
        terminal.facts.folder != projectFolder && !terminal.raw && repository == null -> R.string.project_folder_changed
        !reached -> R.string.review_unavailable
        else -> problem
    }

    /** A file that is staged in part has two diffs: what is staged of it, and what is not. A picture is seen once. */
    val halves: List<Change> get() = if (detail?.picture != null) emptyList() else focus?.let { path -> repo?.of(path) }.orEmpty()

    private var client: GitReview? = null

    init { refresh() }

    /** The computer is reached as it was, and what the Terminal's folder says is still said of that folder. */
    private fun check() {
        if (repository != null) return anchor.target.check()
        anchor.check()
        if (!terminal.raw && terminal.facts.folder != projectFolder) throw ProjectException(ProjectIssue.FolderChanged)
    }

    private fun api(): GitReview {
        check()
        return client ?: (if (repository == null) anchor.review(chosen ?: projectFolder.ifEmpty { "." }) else Project(repository.id, repository.folder) { command ->
            check()
            host.request(command)
        }.review).also { client = it }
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
        val whole = if (path.startsWith('/')) path else (repository?.folder ?: projectFolder).trimEnd('/') + "/" + path
        return listOf(path, whole.removePrefix(root.trimEnd('/') + "/")).firstNotNullOfOrNull { way -> changes.filter { it.path == way }.ifEmpty { null } }.orEmpty()
    }

    /** Reads what changed. What is in sight stays until it is there anew. */
    fun refresh() {
        if (busy) return
        if (!reached) {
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
            check()
            val files = if (focus != null) list.of(focus) else seen?.let { list.of(it.path) }.orEmpty()
            val file = files.firstOrNull { it.staged == seen?.staged } ?: files.firstOrNull { !it.staged } ?: files.firstOrNull()
            val view = file?.let { read(list, it) }
            source = revision
            repo = list
            detail = view
        }
    }

    private suspend fun read(list: Repository, file: Change): PatchView {
        val git = api()
        val reviewed = try { git.preview(list, file) } catch (error: ProjectException) {
            if (error.reason != ProjectIssue.Unsupported || !git.hasPictures) throw error
            val picture = ChangedPicture.of(list, file.path) ?: throw error
            check()
            return PatchView(list, file, picture)
        }
        val patch = withContext(Dispatchers.Default) { ReviewPatch(reviewed.text) }
        check()
        return PatchView(reviewed, patch)
    }

    /** A side of the picture that [view] shows; none where that side has no file. */
    suspend fun picture(view: PatchView, after: Boolean): ByteArray? {
        val git = api()
        // It is told by the list that it was read from: over another connection the page is read anew.
        return git.picture(view.repo, (view.picture ?: return null).row(after), after).also { check() }
    }

    fun preview(file: Change) {
        if (!ready) return
        val list = repo ?: return
        run(onError = { problem = it.projectMessage() }) { detail = read(list, file) }
    }

    fun apply(fleet: Fleet, value: PatchView) {
        confirming = false
        val reviewed = value.reviewed?.takeIf { it.editable }
        if (!ready || !older || detail !== value || reviewed == null) return
        run(onError = {
            uncertain = true
            problem = it.projectMessage()
        }) {
            api().apply(reviewed)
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
            detail != null && focus == null -> if (!busy) leave()
            else -> fleet.back()
        }
    }

    /** From the changes of a file to the list of them. */
    fun leave() {
        detail = null
        problem = null
    }

    fun matches(file: Change): List<ReviewComment> {
        val current = ReviewSource(file.path, file.staged, source?.key, beside?.id)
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
            terminal.review.save(projectFolder, value.copy(text = editing), workspace)
            comment = null
            problem = null
        } catch (_: LinkException) {
            problem = R.string.review_notes_full
        }
    }

    fun remove(note: ReviewComment) = terminal.review.remove(projectFolder, note)
    fun undo() = terminal.review.restore(projectFolder)

    fun excerpt(fleet: Fleet, value: PatchView, title: String, range: IntRange, addNote: Boolean) {
        if (detail !== value) return
        try {
            val quote = value.patch.excerpt(title, range)
            val source = ReviewSource(value.file.path, value.file.staged, value.repo.revision?.key, beside?.id)
            val place = visibleText(value.file.path) + value.patch.place(range) + version(value.repo.revision)
            if (addNote) edit(ReviewComment(source, value.patch.fingerprint, range, quote, place = place))
            else hand(fleet, repository?.let { RepositoryWords.about(it, quote) } ?: quote)
        } catch (_: LinkException) {
            problem = R.string.review_too_long
        }
    }

    /** What else than the files as they are now the lines are from. */
    private fun version(of: ReviewRevision?): String = when {
        of == null -> ""
        turn != null -> ", in turn ${turn.number} of the chat"
        of.branch -> ", in ${visibleText(of.name)}"
        else -> ", in the commit “${visibleText(of.name)}”"
    }

    /** The notes together, or the lines that are asked about, go to the workspace's agent like other words: into its field, to be read there and sent.
     * The notes stay here until an agent has them. */
    fun hand(fleet: Fleet, quote: String? = null) {
        val place = workspace
        if (!connected || terminal.raw || place == null) {
            problem = R.string.project_folder_changed
            return
        }
        problem = null
        if (quote != null) return handToAgent(fleet, host, place, quote)
        val handed = ReviewBook.message(notes, place)
        handToAgent(fleet, host, place, handed.words) { terminal.review.handed(projectFolder, handed.notes) }
    }
}
