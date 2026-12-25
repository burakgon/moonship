package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.Branches
import com.bgnresearch.moonship.bridge.CommitChoice
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GitPreview
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.OwnCommit
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.PullForm
import com.bgnresearch.moonship.bridge.PushPreview
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.RepositoryLook
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.bridge.Shipping
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What the changes of one workspace need of the computer they are on. */
internal interface ChangesDesk {
    val scope: CoroutineScope
    /** It is reached, and takes a step now. */
    val ready: Boolean
    /** Its name, as the person knows it. */
    val computer: String
    suspend fun request(command: Request): Reply
    /** The row a workspace's id is of, as the computer lists it now: the workspace itself, or the one that has the repository of that id. */
    fun row(workspace: String): WorkspaceInfo?
    /** The workspace itself; one repository of several as one of its own. */
    fun item(workspace: String): WorkspaceInfo? = row(workspace)?.part(workspace)
    /** What is done with the changes of a workspace, or of one repository of several. */
    fun book(workspace: String): ChangesBook
    /** The repositories of the row a workspace's id is of, where it has several and a page showed them. */
    fun several(workspace: String): Repositories?
    fun ship(workspace: String): ShipStatus?
    /** Why the last look at it did not go; none once one went. */
    fun failure(workspace: String): Say?
    /** GitHub is being asked what it knows of the branch. */
    fun asksGitHub(workspace: String): Boolean
    /** Reads anew which projects there are, and what each has. */
    fun list()
    /** Looks at the workspace, and with [github] at what GitHub says. [again]: something was done to it, so a look begun before is old. */
    fun look(workspace: String, github: Boolean, again: Boolean)
    /** Looks once more at one whose last look did not go. That is forgotten: a step that needs to know waits for the new answer. */
    fun retry(workspace: String)
    /** Returns once the newest look at the computer itself is there. */
    suspend fun looked(workspace: String)
    /** The folder of a repository is gone: nothing that was read of it is true of it any more. */
    fun lose(workspace: String)
    /** An agent works in the workspace's folder. */
    fun works(workspace: WorkspaceInfo): Boolean
    /** Why something did not go, in words to show. */
    fun words(error: Exception): Say

    /** Something was written in [words], or went from them: this phone keeps them as they are now. */
    fun keep(words: WorkWords)
}

/** What is asked before a step is taken, and the step a yes takes. */
internal class ChangesQuestion(val title: Say, val lines: List<Say>, val button: Say, val danger: Boolean = false, val yes: () -> Unit)

/** The last commit to amend, as the computer told it: its message, and the remote branch that has it already. */
internal data class AmendDraft(val message: String, val on: String)

/** A pull request before it is opened. What was typed stays in it while the form is away, and goes on with the branch as it is by then:
 * what nobody changed of [words], written over an earlier look at the branch, is proposed anew. */
@Stable
internal class PullDraft(val form: PullForm, words: RequestWords? = null) {
    val title = TextFieldState(words?.title ?: form.title)
    val text = TextFieldState(words?.text ?: form.body)
    var draft by mutableStateOf(words?.draft ?: form.draft)

    /** Its form has been on the screen: the title took the keyboard then. */
    var shown = false

    /** What of it is not as the computer proposed it; none where all is. */
    val words: RequestWords?
        get() = RequestWords(title.text.toString().takeIf { it != form.title }, text.text.toString().takeIf { it != form.body }, draft.takeIf { it != form.draft })
            .takeIf { it != RequestWords() }
}

/** A commit that a hook of the repository refused: what the hook printed, and what was to be committed, for the agent that is to fix it. */
internal data class HookRefusal(
    val output: String,
    /** The message of the commit it refused; none where Git made its own. */
    val message: String = "",
    val files: List<String> = emptyList(),
    /** The last commit was to be amended. */
    val amends: Boolean = false,
) {
    /** The message handed to the workspace's agent, in the window's words. */
    fun words(branch: String): String = buildString {
        append("A hook of this repository refused the commit on ").append(branch).append(". This is what it said:\n\n```\n").append(end(output.trimEnd())).append("\n```\n\n")
        append("Fix what it asks for, without turning the hook off")
        val message = message.trim()
        if (message.isEmpty()) {
            append(", then commit again.\n")
            return@buildString
        }
        append(if (amends) ", then amend the last commit again with this message:" else ", then make the commit again with this message:")
        append("\n\n").append(message).append('\n')
        if (files.isEmpty()) return@buildString
        append("\nIt is to hold these files:\n")
        for (path in files.take(Conflict.LISTED)) append("- ").append(path).append('\n')
        if (files.size > Conflict.LISTED) append("- and ${files.size - Conflict.LISTED} more\n")
    }

    companion object {
        /** The computer says it with these words, and keeps what the hook said. */
        fun said(words: String) = words.startsWith("A hook of this repository refused the commit.")

        /** The end of a long output says what went wrong. */
        private fun end(said: String): String {
            val bytes = said.encodeToByteArray()
            if (bytes.size <= HANDED) return said
            var from = bytes.size - HANDED
            while (from < bytes.size && bytes[from].toInt() and 0xC0 == 0x80) from++
            return "…\n" + bytes.decodeToString(from)
        }
        private const val HANDED = 12 * 1024
    }
}

/** What is being done with one workspace's changes: the step at work, what it said, what is asked, the files the next commit takes and its
 * message. The pages only show it. Leaving them, folding the device or losing the connection changes nothing here, so a step at work is
 * not started twice and typed words stay. */
@Stable
internal class ChangesBook(private val desk: ChangesDesk, id: String, words: WorkWords) {
    /** What the computer does now, as the main action [said] it meanwhile. */
    enum class Step(@param:StringRes val said: Int? = null) {
        /** Something is read before the main action goes on: it keeps its words. */
        Preparing,

        /** Files in conflict are being settled, which their own rows show. */
        Settling,
        Committing(R.string.changes_committing), Amending(R.string.changes_amending), Pushing(R.string.changes_pushing), Opening(R.string.changes_opening),
        Pulling(R.string.changes_pulling), Updating(R.string.changes_updating), Rebasing(R.string.changes_rebasing), Continuing(R.string.changes_continuing),
        Aborting(R.string.changes_aborting), Discarding(R.string.changes_discarding), BringingBack(R.string.changes_bringing_back),
        Switching(R.string.changes_switching), Fetching(R.string.changes_fetching),
    }

    /** The message field stands at the foot, for a commit or to amend one. */
    enum class Writing { Commit, Amend }

    /** What follows a commit by itself. */
    enum class After { Nothing, Push, Open }

    /** How a step ended: taken, refused because the workspace or its remote changed since the preview, or refused. */
    private enum class Ending { Done, Moved, Refused }

    /** How this one's part of a step for several repositories ended. */
    sealed interface Ended {
        data object Done : Ended

        /** There was nothing to do in it. */
        data object Nothing : Ended

        /** Git waits there by now, or its programs do for an Allow. */
        data class Waits(val waits: RepositoryWords.Waiting) : Ended
        data class Refused(val why: Say) : Ended

        /** Its answer never came: nobody knows whether it went. */
        data class Unknown(val why: Say) : Ended
    }

    /** The workspace's id on its computer; empty for a folder that the computer names no workspace of. */
    var id by mutableStateOf(id)
        private set

    /** What is written here and not sent yet, kept on this phone. */
    var words by mutableStateOf(words)
        private set
    val message get() = words.message
    val amended get() = words.amended

    /** Git's own list of the changes, where the computer does not count them itself; the page brings it. */
    var reading by mutableStateOf<FolderReading?>(null)

    // What is done.

    var step by mutableStateOf<Step?>(null)
        private set

    /** The step at work, to wait for its end. */
    private var working: Job? = null

    /** A commit went, and nobody was told yet: with what follows it by itself the whole of it is over. */
    private var committed = false

    /** The step is this one's part of one for several repositories, which tells what [kept] it. */
    private var partly = false
    private var kept: Say? = null

    /** What the step is for went out to the computer. [unknown]: and its answer never came. */
    private var asked = false
    private var unknown = false

    /** The message of the commit that is being made. */
    private var making = ""

    /** The step has been at work for some seconds: Git may merge, rebase or run hooks there for minutes. */
    var slow by mutableStateOf(false)
        private set

    /** What the last step said, until the next. */
    var result by mutableStateOf<Say?>(null)
        private set

    /** What a discard kept in Git's stash, for Undo beside what it said. */
    var stash by mutableStateOf<String?>(null)
        private set

    /** The files in conflict that are being settled, and how, in the order they were pressed. */
    var settling by mutableStateOf<List<Pair<String, String>>>(emptyList())
        private set

    /** Why something did not go, for the person to read. */
    var issue by mutableStateOf<List<Say>?>(null)

    /** What a hook said that refused the last step, and whether that is being told. It stays to be read until a commit is made. */
    var refusal by mutableStateOf<HookRefusal?>(null)
        private set
    var refused by mutableStateOf(false)
    var question by mutableStateOf<ChangesQuestion?>(null)

    /** The pull request being written, and whether its form is open. */
    var proposal by mutableStateOf<PullDraft?>(null)
        private set
    var proposing by mutableStateOf(false)

    // The next commit.

    var writing by mutableStateOf<Writing?>(null)
        private set

    /** Counts up each time the message field is to take the keyboard. */
    var asksKeyboard by mutableIntStateOf(0)
        private set
    var amending by mutableStateOf<AmendDraft?>(null)
        private set
    var after by mutableStateOf(After.Nothing)
        private set

    /** The commit that is amended: the last one as the field was opened. */
    private var amendOf: String? = null

    /** The commit runs the repository's hooks, or is signed there. */
    var hooks by mutableStateOf(false)
        private set
    var signed by mutableStateOf(false)
        private set

    /** Files put in or taken out here that the computer has not told yet. */
    private var wanted by mutableStateOf<Map<String, Boolean>>(emptyMap())

    /** Every file was taken out: none is put in by itself. */
    private var none by mutableStateOf(false)

    /** The computer stages files; on one with an older Moonship, what is ticked is only named when it is committed. */
    private var stages by mutableStateOf(true)
    private var staging: Job? = null
    private var stagings = 0

    /** What begins once the step at work is over. */
    private var next: (() -> Unit)? = null

    /** Whatever page they are written on, this phone has the words. */
    private val keeps = listOf(
        desk.scope.launch { snapshotFlow { this@ChangesBook.words to this@ChangesBook.words.json()?.toString() }.collect { desk.keep(it.first) } },
        desk.scope.launch { snapshotFlow { proposal?.let { it.form.branch to it.words } }.collect { if (it != null) write(it.first, it.second) } },
    )

    /** Nothing more is written here: another book has the workspace from now on, or it is gone. */
    fun close() = keeps.forEach { it.cancel() }

    private fun write(branch: String, request: RequestWords?) {
        if (request == null) words.requests.remove(branch) else words.requests[branch] = request
    }

    /** The computer has named the workspace that its folder stood for. */
    fun moves(id: String, words: WorkWords) {
        this.id = id
        this.words = words
    }

    // What is there.

    val item: WorkspaceInfo? get() = desk.item(id)

    /** The others of its row with it, where there are several. */
    private val several: Repositories? get() = desk.several(id)

    /** The repository itself, where its row names them: the computer reads it by its id, wherever the Terminal in front is. */
    val repository: ProjectRepository? get() = desk.row(id)?.repositories?.firstOrNull { it.id == id }

    /** Its name, where its row has several repositories: then all that is said of it and asked says that name. */
    val name: String? get() = desk.row(id)?.called(id)

    /** The same as a button says it. */
    val short: String? get() = desk.row(id)?.short(id)

    /** Something is asked or told over the page, and waits for a person. */
    val asks: Boolean get() = question != null || issue != null || refused || proposing

    /** Words for an agent, which may have begun in another of them, or above the only one. */
    fun about(words: String): String = repository?.let { RepositoryWords.about(it, words) } ?: words
    val ship: ShipStatus? get() = desk.ship(id)
    val ready: Boolean get() = desk.ready
    val asksGitHub: Boolean get() = desk.asksGitHub(id)
    private val api = Shipping(desk::request)

    /** Why there is nothing to show yet. */
    val failure: Say? get() = if (ship == null) reading?.failure ?: desk.failure(id) else null

    /** The files as the computer counts them, where it does; else from Git's own list. */
    val files: List<ChangedFile> by derivedStateOf { ship?.changes?.map { ChangedFile.of(it) } ?: reading?.files.orEmpty() }
    val choice: Choice by derivedStateOf { Choice.of(files, wanted, none, writing == Writing.Amend) }

    /** The marks can be pressed. An amend takes what is staged, which an older Moonship there changes only at the computer. */
    val marks: Boolean get() = ready && (step == null || step == Step.Preparing) && (stages || writing != Writing.Amend)

    /** What the main action says while a step is at work; none where it keeps its words. */
    val doing: Say? get() = step?.said?.let { if (step == Step.Fetching) Say.of(it, ship?.remote.orEmpty()) else Say.of(it) }

    // The files of the next commit.

    /** Puts a file into the next commit whole, or takes it out. */
    fun press(file: ChangedFile) {
        if (!marks || file.unmerged) return
        val choice = choice
        val tick = choice.files.firstOrNull { it.first.path == file.path }?.second ?: return
        when {
            tick != Tick.On -> {
                none = false
                wanted = wanted + (file.path to true)
                stage({ api.stage(it, listOf(file.path), true) })
            }
            choice.all -> {
                // Every file went in by itself: the others stay in by name.
                val others = choice.taken.map { it.path }.filter { it != file.path }
                wanted = wanted + others.associateWith { true } + (file.path to false)
                none = others.isEmpty()
                if (others.isEmpty()) return
                if (fits(others)) stage({ api.stage(it, others, true) })
                else stage({ api.stageAll(it, true) }, { api.stage(it, listOf(file.path), false) })
            }
            else -> {
                wanted = wanted + (file.path to false)
                none = files.all { Choice.stands(it, wanted) == Tick.Off }
                stage({ api.stage(it, listOf(file.path), false) })
            }
        }
    }

    /** Puts every file in, or takes every one out. */
    fun pressAll(on: Boolean) {
        if (!ready || step != null) return
        val choice = choice
        none = !on
        if (!on && choice.all) return
        wanted = wanted + choice.files.map { it.first }.filter { !it.unmerged }.associate { it.path to on }
        stage({ api.stageAll(it, on) })
    }

    /** Tells the computer what was put in or taken out, one after another. */
    private fun stage(vararg steps: suspend (String) -> Unit) {
        val item = item
        if (!stages || item == null) return
        stagings++
        val before = staging
        staging = desk.scope.launch {
            before?.join()
            try {
                for (step in steps) step(item.id)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                // An older Moonship there stages nothing: the commit names the files.
                stages = !error.unknown
                if (stages) none = false
                if (stages || writing == Writing.Amend) {
                    wanted = emptyMap()
                    issue = listOf(desk.words(error))
                }
            }
            stagings--
            if (stagings > 0 || !stages) return@launch
            desk.look(item.id, github = false, again = true)
            desk.looked(item.id)
            // Pressed meanwhile: the next look tells it.
            if (stagings == 0) wanted = emptyMap()
        }
    }

    // The commit.

    /** Opens the message field with the message the computer proposes, or with the words left in it. */
    fun write(after: After = After.Nothing) {
        run(Step.Preparing) { item ->
            staging?.join()
            val preview = api.commitPreview(item.id)
            if (!message.written) message.propose(preview.message)
            hooks = preview.hooks
            signed = preview.signed
            this.after = after
            begin(Writing.Commit)
        }
    }

    /** The field takes the main action's place, and the keyboard. That of one message to several is put away for it, but not by one that comes late, when
     * another is chosen: somebody writes in it. */
    fun begin(what: Writing) {
        if (several?.let { it.chosen != id && it.field != null } == true) return
        several?.stopWriting()
        (if (what == Writing.Commit) message else amended).choose()
        writing = what
        asksKeyboard++
    }

    /** The field at the page's foot: none while Git waits, and none for a commit once there is no file left to commit. */
    val field: Writing? get() = writing?.takeIf { ship?.paused == null && (it == Writing.Amend && ship?.git != false || files.isNotEmpty()) }

    /** Opens the field with the last commit's message. */
    fun writeAmend() {
        run(Step.Preparing) { item ->
            staging?.join()
            look(item)
            amendOf = ship?.head
            val last = api.amendPreview(item.id)
            // Words left for another commit are not this one's.
            if (!amended.written || amended.proposed != last.message) amended.propose(last.message)
            amending = AmendDraft(last.message, last.on)
            begin(Writing.Amend)
        }
    }

    /** The workspace as it is now, once the computer has told it. */
    private suspend fun look(item: WorkspaceInfo) {
        desk.look(item.id, github = false, again = true)
        desk.looked(item.id)
    }

    /** Puts an amend away once another commit is the last: neither the words in its field nor what is staged are that one's. */
    private fun endsAmend(): Boolean {
        val ship = ship
        if (writing != Writing.Amend || ship == null || ship.head == amendOf) return false
        writing = null
        amending = null
        // Of one whose folder is gone its name says so.
        if (result == null && ship.git) result = Say.of(R.string.changes_amend_closed)
        return true
    }

    /** Puts the field away; what was written in it stays for the next time, and what was said over it goes with it. */
    fun stopWriting() {
        writing = null
        several?.forgetSaid()
    }

    /** Commits the files that are ticked, as they are ticked. */
    fun commit() {
        val choice = choice
        val text = message.text
        val then = after
        if (choice.taken.isEmpty() || text.isBlank()) return
        run(Step.Committing) { item ->
            if (!commit(item, choice) { text }) return@run
            message.sent(text)
            if (then == After.Nothing) return@run
            // With its pull request the person stays here.
            if (then == After.Open) committed = false
            next = { push(then == After.Open) }
        }
    }

    /** Its part of a commit in several repositories: the files as they were ticked ([choice]), with the [common] message that is in sight. Where that
     * was left empty it gets one of its own: what was written for it alone, else what the computer proposes. Its own field keeps its words until they
     * went. One that could not be read, or where Git waits by now, is not passed over. */
    suspend fun commit(choice: Choice, common: String): Ended {
        ended()
        desk.failure(id)?.let { return Ended.Refused(it) }
        val ship = ship ?: return Ended.Refused(desk.words(LinkException(Failure.Offline)))
        RepositoryWords.waiting(RepositoryLook.of(ship))?.takeIf { it.held }?.let { return Ended.Waits(it) }
        if (choice.taken.isEmpty()) return Ended.Nothing
        return part(Step.Committing) { item ->
            val own = message.text.takeIf { message.written && (common.isEmpty() || it.trim() == common) }
            if (commit(item, choice) { preview -> common.ifEmpty { own ?: preview.message } } && own != null) message.sent(own)
        }
    }

    /** What the computer has staged by now is compared first: a file staged there meanwhile is not taken unseen. Whether it went. */
    private suspend fun commit(item: WorkspaceInfo, choice: Choice, words: (CommitChoice) -> String): Boolean {
        staging?.join()
        try {
            var preview = api.commitPreview(item.id)
            val text = words(preview)
            making = text
            var names = choice.names(preview.staged, preview.unstaged)
            // More names than one request holds: they are staged first, all of them, and the commit names none.
            if (names is CommitNames.Files && !fits(names.paths, text) && choice.whole) {
                api.stageAll(item.id, true)
                preview = api.commitPreview(item.id)
                names = choice.names(preview.staged, preview.unstaged)
            }
            if (names == CommitNames.Moved) {
                val moved = Say.of(R.string.changes_staged_moved)
                if (partly) kept = moved else result = moved
                return false
            }
            asked = true
            result = Say.theirs(api.commit(preview, text, (names as? CommitNames.Files)?.paths))
            writing = null
            none = false
            refusal = null
            committed = true
            return true
        } finally {
            refresh()
        }
    }

    /** Amends the last commit with the words in the field and with what is staged, as the marks show it. The computer is asked first what it
     * has by now: neither another commit nor a file staged there meanwhile is taken unseen. */
    fun amend() {
        val choice = choice
        val text = amended.text
        val draft = amending
        if (draft == null || text.isBlank()) return
        run(Step.Amending) { item ->
            staging?.join()
            val last = api.amendPreview(item.id)
            look(item)
            if (endsAmend()) return@run
            val now = AmendDraft(last.message, last.on)
            if (now != draft || stages && !choice.shows(last.staged)) {
                amending = now
                result = Say.of(R.string.changes_amend_moved)
                refresh()
                return@run
            }
            if (finish { result = Say.theirs(api.amend(last, text)) } != Ending.Done) return@run
            amended.sent(text)
            amending = null
            writing = null
            refusal = null
            committed = true
        }
    }

    /** Says why a step was refused. Where a hook did it, with what it said. */
    private suspend fun fail(error: Exception) {
        val said = error.theirs
        val item = item
        val output = if (item == null || !HookRefusal.said(said)) null else try {
            api.refused(item.id)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            null
        }
        kept = desk.words(error)
        unknown = asked && error.remoteWords() == null
        if (output == null) {
            // The step for several says it, with this one's name.
            if (partly) return
            // What there is to look at says first what it is about.
            val bare = step == Step.Pushing && said.startsWith("Check ")
            issue = listOfNotNull(Say.of(R.string.changes_push_stopped).takeIf { bare }, desk.words(error))
            return
        }
        refusal = when (step) {
            Step.Committing -> HookRefusal(output, making, choice.taken.map { it.path })
            Step.Amending -> HookRefusal(output, amended.text, amends = true)
            else -> HookRefusal(output)
        }
        refused = true
    }

    // Push and pull request.

    /** What is asked before a step in this one, with its name. The yes to it is a press on that name: it chooses this one, as a tick in it does. */
    private fun asked(title: Say, lines: List<Say>, button: Say, danger: Boolean = false, yes: () -> Unit) = ChangesQuestion(title.within(name), lines, button, danger) {
        several?.turn(id)
        yes()
    }

    /** Goes at once; asks first only where hooks run there. With [open] the pull request's form comes after it. */
    fun push(open: Boolean = false) {
        run(Step.Pushing) { item ->
            val preview = api.pushPreview(item.id)
            if (!preview.hooks) return@run send(preview, open)
            question = asked(Say.of(R.string.changes_push_ask, visibleText(Conflict.plain(preview.branch)), visibleText(preview.remote)),
                listOfNotNull(Say.of(R.string.changes_push_hooks, desk.computer, visibleText(preview.destination)), Say.of(R.string.changes_push_signed).takeIf { preview.signed }),
                Say.of(R.string.changes_push_yes)) { run(Step.Pushing) { send(preview, open) } }
        }
    }

    private suspend fun send(preview: PushPreview, open: Boolean) {
        try {
            asked = true
            result = Say.theirs(api.push(preview))
            if (open) next = { propose() }
        } finally {
            refresh(github = true)
        }
    }

    /** What its part of a push in several repositories would send, and where. */
    suspend fun planPush(): PushPreview {
        ended()
        return api.pushPreview(item?.id ?: throw LinkException(Failure.Conflict))
    }

    /** That part, as it was looked at. */
    suspend fun push(preview: PushPreview): Ended {
        ended()
        return part(Step.Pushing) { send(preview, open = false) }
    }

    /** Opens the pull request's form, with the words left in it. */
    fun propose() {
        run(Step.Preparing) { item ->
            val answer = api.pullForm(item.id)
            val form = answer.form
            if (form != null) return@run propose(form)
            result = answer.existing?.let { Say.of(R.string.changes_open_already, it.number.toString()) }
            refresh(github = true)
        }
    }

    /** The form for the branch as it is now. The words written for another branch wait until that one is in front again. */
    private fun propose(form: PullForm) {
        proposal = PullDraft(form, words.requests[form.branch])
        proposing = true
    }

    fun openPull() {
        val draft = proposal ?: return
        val sent = draft.words
        val title = draft.title.text.trim().toString()
        val text = draft.text.text.toString()
        // The form stays where it cannot begin.
        proposing = !run(Step.Opening) { item ->
            try {
                val (_, made) = api.openPull(draft.form, draft.draft, title, text)
                result = Say.of(R.string.changes_opened, made.number.toString())
                proposal = null
                if (words.requests[draft.form.branch] == sent) words.requests.remove(draft.form.branch)
            } finally {
                // A lost reply: look before anything else, and never send it twice.
                desk.look(item.id, github = true, again = true)
            }
        }
        // Another may be chosen since it was asked for: what comes of it is said in this one.
        if (!proposing) several?.turn(id)
    }

    // The steps beside the main one.

    /** Asks the computer for the step's preview, then takes it: at once for a pull, an update and a continue that runs no hooks; after a
     * question for what rewrites or throws away, and for a continue that runs hooks. [paths]: of a discard, these files alone. */
    fun take(onward: Onward, paths: List<String> = emptyList()) {
        run(working(onward)) { item ->
            if (onward == Onward.Fetch) {
                try {
                    result = Say.theirs(api.fetch(item.id)).takeUnless { it.theirs.isNullOrBlank() }
                } finally {
                    refresh(github = true)
                }
                return@run
            }
            if (onward == Onward.Restore) {
                ship?.kept?.let { bringBack(item, it) }
                return@run
            }
            val preview = api.preview(onward.verb, item.id)
            val asked = asking(onward, preview, paths)
            if (asked != null) question = asked else finish(preview)
        }
    }

    private fun working(onward: Onward) = when (onward) {
        Onward.Pull -> Step.Pulling
        Onward.Update -> Step.Updating
        Onward.Rebase -> Step.Rebasing
        Onward.Replace -> Step.Pushing
        Onward.GoOn -> Step.Continuing
        Onward.Abort -> Step.Aborting
        Onward.Discard -> Step.Discarding
        Onward.Restore -> Step.BringingBack
        Onward.Fetch -> Step.Fetching
    }

    /** What is asked before the step, by its preview; none where it goes at once. */
    private fun asking(onward: Onward, preview: GitPreview, paths: List<String>): ChangesQuestion? {
        val operation = preview.json.optString("operation", "merge")
        fun ask(title: Say, lines: List<Say>, button: Say, danger: Boolean = true, vararg more: String) = asked(title, lines, button, danger) {
            run(working(onward)) {
                val ending = if (onward == Onward.Discard) finish("discard") {
                    val kept = api.discard(preview, paths)
                    result = Say.theirs(kept.message)
                    stash = kept.stash
                } else finish(preview, *more)
                // What changed while it was asked is asked again, as it is now.
                if (ending == Ending.Moved) next = { take(onward, paths) }
            }
        }
        return when (onward) {
            Onward.Rebase -> Conflict.base(ship).let { base ->
                ask(Say.of(R.string.changes_rebase_ask, base), listOf(Say.of(R.string.changes_rebase_line, base)), Say.of(R.string.changes_rebase_yes), true, "rebase")
            }
            Onward.Replace -> {
                // How many commits of the remote it takes the place of, and only where the remote stood then.
                val lease = preview.json.optString("lease", "")
                if (!preview.json.optBoolean("replaces") || lease.isEmpty()) return null
                val remote = visibleText(listOf("remote", "target").map { preview.json.optString(it, "") }.filter { it.isNotEmpty() }.joinToString("/"))
                ask(Say.of(R.string.changes_replace_ask, remote), listOf(Say.some(R.plurals.changes_replace_line, preview.json.optInt("replacing").coerceAtLeast(0), remote)),
                    Say.of(R.string.changes_replace_yes), true, "replace", lease)
            }
            Onward.GoOn -> if (!preview.json.optBoolean("hooks")) null else
                ask(Conflict.goOnQuestion(operation), listOf(Say.of(R.string.changes_go_on_hooks, desk.computer)), Say.of(R.string.changes_go_on_yes), danger = false)
            Onward.Abort -> ask(Conflict.abortQuestion(operation), listOf(Say.of(R.string.changes_abort_line)), Conflict.abort(operation))
            Onward.Discard -> {
                val all = paths.ifEmpty { preview.json.optJSONArray("paths")?.let { rows -> List(rows.length()) { rows.optString(it) } }.orEmpty() }
                val deleted = files.filter { it.path in paths }.let { rows -> rows.isNotEmpty() && rows.all { it.code == 'D' } }
                val named = all.take(NAMED).map { Say.theirs(it) } + listOfNotNull(Say.theirs("…").takeIf { all.size > NAMED })
                ask(Say.some(if (deleted) R.plurals.changes_restore_ask else R.plurals.changes_discard_ask, all.size), named + if (deleted) Say.of(R.string.changes_restore_line) else Say.some(R.plurals.changes_discard_line, all.size),
                    Say.of(if (deleted) R.string.changes_restore_yes else R.string.changes_discard_yes))
            }
            else -> null
        }
    }

    /** Takes a step with the key of its [preview], and says what it did. */
    private suspend fun finish(preview: GitPreview, vararg more: String): Ending =
        finish(preview.verb) { result = Say.theirs(api.confirm(preview, *more)).takeUnless { it.theirs.isNullOrBlank() } }

    private suspend fun finish(verb: String = "", work: suspend () -> Unit): Ending = try {
        work()
        Ending.Done
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        if (MOVED.any { it in error.theirs }) {
            result = desk.words(error)
            Ending.Moved
        } else {
            fail(error)
            Ending.Refused
        }
    } finally {
        // Another commit is there or on the remote, or another branch in front.
        refresh(github = verb in REACHES)
    }

    /** Undo of a discard: its files come back from Git's stash. That is done in this one, and chooses it. */
    fun undoDiscard() {
        val kept = stash ?: return
        val said = result
        several?.turn(id)
        run(Step.BringingBack) { item ->
            if (bringBack(item, kept)) return@run
            // They are in the stash still, and Undo is asked again.
            result = said
            stash = kept
        }
    }

    private suspend fun bringBack(item: WorkspaceInfo, kept: String): Boolean =
        finish("restore") { result = Say.theirs(api.restore(item.id, kept)).takeUnless { it.theirs.isNullOrBlank() } } == Ending.Done

    /** An agent works in the folder: a switch would change its files under it. */
    val agentWorks: Boolean get() = item?.let(desk::works) == true

    /** The name of a new branch until it is made: it stands in the field again where it was not, until it is emptied there. */
    var newBranch = ""

    suspend fun branches(): Branches = api.branches(id)

    fun switch(branches: Branches, to: String, new: Boolean, keep: Boolean) {
        if (agentWorks) return
        newBranch = if (new) to else ""
        run(Step.Switching) {
            if (finish("switch") { result = Say.theirs(api.switch(branches, to, new, keep)) } == Ending.Done) newBranch = ""
        }
    }

    /** Settles a file in conflict with one side, or takes that back. Several pressed one after another are settled in that order. One that was
     * resolved by hand is asked about before it goes back: what was written in it is lost. */
    fun settle(path: String, how: String, sure: Boolean = false) {
        if (!ready || step != null && step != Step.Settling || settling.any { it.first == path }) return
        if (!sure && how == "undo" && ship?.paused?.conflicts?.contains(path) == true) {
            question = asked(Say.of(R.string.changes_undo_ask, visibleText(path.substringAfterLast('/'))),
                listOf(Say.of(R.string.changes_undo_line)), Say.of(R.string.changes_undo_yes), danger = true) { settle(path, how, sure = true) }
            return
        }
        settling = settling + (path to how)
        if (step == null) settleNext()
    }

    private fun settleNext() {
        val begun = run(Step.Settling) { item ->
            while (true) {
                val (path, how) = settling.firstOrNull() ?: break
                val done = try {
                    val preview = api.preview("resolve", item.id)
                    finish(preview, how, path) == Ending.Done
                } catch (error: LinkException) {
                    issue = listOf(desk.words(error))
                    false
                }
                if (!done) {
                    settling = emptyList()
                    return@run
                }
                desk.looked(item.id)
                settling = settling.drop(1)
                // Its row says how it was settled.
                result = null
            }
        }
        if (!begun) settling = emptyList()
    }

    /** Says something of the page's own where a step would say it. */
    fun say(words: Say) {
        result = words
    }

    // One at a time.

    /** Returns once no step is at work here. */
    private suspend fun ended() {
        while (step != null) working?.join() ?: return
    }

    /** Takes a step as this one's part of one for several. */
    private suspend fun part(next: Step, work: suspend (WorkspaceInfo) -> Unit): Ended {
        partly = true
        try {
            if (!run(next, work)) return Ended.Refused(desk.words(LinkException(Failure.Offline)))
            ended()
            return kept?.let { if (unknown) Ended.Unknown(it) else Ended.Refused(it) } ?: Ended.Done
        } finally {
            partly = false
        }
    }

    /** Takes one step at a time: nothing starts while another is at work. */
    private fun run(next: Step, work: suspend (WorkspaceInfo) -> Unit): Boolean {
        val item = item
        if (step != null || item == null || !desk.ready) return false
        if (!partly) several?.forgetSaid()
        step = next
        slow = false
        result = null
        stash = null
        kept = null
        asked = false
        unknown = false
        val clock = desk.scope.launch {
            delay(SLOW)
            slow = true
        }
        working = desk.scope.launch {
            try {
                work(item)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                fail(error)
            }
            // It is over once the page can show what came of it. What only asks or opens a field changed nothing: an answer is taken at once.
            if (next != Step.Preparing && question == null) desk.looked(id)
            clock.cancel()
            step = null
            slow = false
            told()
            val begins = this@ChangesBook.next
            this@ChangesBook.next = null
            // Pressed while the last of them was being shown.
            if (begins != null) begins() else if (settling.isNotEmpty()) settleNext()
            if (step == null && committed) {
                committed = false
                // What was not taken, or waits for an answer, keeps the person here; so does what was to follow and could not begin.
                if (!asks && begins == null) several?.committed(id, pushed = next == Step.Pushing)
            }
        }
        return true
    }

    // Reading.

    /** The page was opened: a message nobody wrote in is proposed anew. */
    fun open() {
        if (step != null) return
        stages = true
        if (writing == Writing.Commit && !message.written || writing == Writing.Amend && !amended.written) writing = null
    }

    /** The page of its pull request read that this is [state] by now, as merged. Where that is not known here GitHub is asked at once: by itself it seldom is. */
    fun saw(number: Long, state: String) {
        if (ship?.pr?.let { it.number.toLong() == number && it.state != state } == true) refresh(github = true)
    }

    /** Reads what is there, and with [github] what GitHub says of the branch. */
    fun refresh(github: Boolean = false) {
        desk.look(id, github, again = true)
        reading?.read(this)
    }

    /** Returns once what was asked last is read. */
    suspend fun settled() {
        desk.looked(id)
        reading?.settled()
    }

    /** The computer has told the workspace anew. */
    fun told() {
        val ship = ship ?: return
        if (ship.head != olderOf) {
            // Another tip: what was read past it no longer follows on.
            olderOf = ship.head
            older = emptyList()
            olderMore = true
        }
        if (step != null || endsAmend()) return
        // Committed by someone else: what was written waits for the next.
        if (writing == Writing.Commit && ship.paused == null && files.isEmpty()) writing = null
    }

    // The branch's commits.

    /** The branch's own commits, newest first, those its remote lacks apart. */
    data class Commits(val unpushed: List<Row> = emptyList(), val pushed: List<Row> = emptyList(), val more: Boolean = false) {
        /** [key] is the commit's own for a review of it; [time] in seconds since 1970, 0 where the computer does not say. */
        data class Row(val key: String, val subject: String, val time: Long)
        val none get() = unpushed.isEmpty() && pushed.isEmpty()
    }

    /** Those read past the first page with Show More, of one branch tip. */
    private var older by mutableStateOf<List<OwnCommit>>(emptyList())
    private var olderMore by mutableStateOf(true)
    private var olderOf = ""
    var readingOlder by mutableStateOf(false)
        private set

    /** The commits as the computer lists them: the branch's own, and whether there are more. The base has none: of its newest, those its
     * remote lacks, or with no remote all of them, since nothing else has them. */
    private fun listed(ship: ShipStatus): Pair<List<OwnCommit>, Boolean> {
        ship.commits?.takeIf { it.list.isNotEmpty() }?.let { return it.list to it.more }
        if (ship.remoteless && ship.since == null) return ship.recent to (ship.recent.size >= RECENT)
        // Of one that does not say which: as many as the remote lacks.
        return ship.recent.filterIndexed { at, commit -> !(commit.pushed ?: (at >= ship.ahead)) } to false
    }

    val commits: Commits by derivedStateOf {
        val ship = ship
        val (list, more) = ship?.let(::listed) ?: (emptyList<OwnCommit>() to false)
        if (ship == null || list.isEmpty()) {
            // A computer of before lists none.
            val rows = reading?.history.orEmpty()
            val ahead = ship?.ahead ?: 0
            return@derivedStateOf Commits(rows.take(ahead), rows.drop(ahead))
        }
        val rows = (list + older).distinctBy { it.key }.mapIndexed { at, commit ->
            (ship.remoteless || commit.pushed ?: (at >= ship.ahead)) to Commits.Row(commit.reviewKey, commit.subject, commit.time)
        }
        Commits(rows.filter { !it.first }.map { it.second }, rows.filter { it.first }.map { it.second }, more && olderMore)
    }

    /** The next of the branch's commits. */
    fun showMore() {
        val item = item
        val ship = ship
        if (readingOlder || !ready || item == null || ship == null) return
        val tip = ship.head
        readingOlder = true
        desk.scope.launch {
            try {
                val (rows, more) = api.log(item.id, listed(ship).first.size + older.size, OLDER, ship.since)
                // Of another tip by now: they no longer follow on.
                if (this@ChangesBook.ship?.head != tip) return@launch
                older = older + rows
                olderMore = more
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (this@ChangesBook.ship?.head != tip) return@launch
                // Another try can go well; an older Moonship there never tells them.
                olderMore = !error.unknown
                issue = listOf(desk.words(error))
            } finally {
                readingOlder = false
            }
        }
    }

    private companion object {
        const val SLOW = 4_000L
        const val NAMED = 6
        const val RECENT = 20
        const val OLDER = 30
        val MOVED = listOf("changed since the preview", "changed while you were asked")

        /** The steps after which GitHub may say something else. */
        val REACHES = setOf("pull", "push", "switch")

        /** One request holds so many bytes of names, beside a commit's message. */
        const val REQUEST = 30 * 1024
        fun fits(paths: List<String>, message: String = "") =
            paths.sumOf { it.encodeToByteArray().size + 4 } + message.encodeToByteArray().size <= REQUEST
    }
}

/** What a computer said as it refused; empty where it was not the computer that did. */
private val Exception.theirs get() = (this as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail.orEmpty()

/** The computer's Moonship is older than the step. */
private val Exception.unknown get() = theirs == "Unknown Projects command."
