package com.bgnresearch.moonship

import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageMenu
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.toEnd
import kotlinx.coroutines.launch

/** What the workspace of a Terminal changed and what comes next for it: the branch, its pull request, the files with a mark for what the next
 * commit takes of each, and the branch's commits. One main action at the foot follows where the branch stands; everything else is in "…". What
 * is done, asked and written lives in the workspace's [book], which goes on without the page. Where the workspace has [several] repositories their
 * files stand each under its name, and all else is of the chosen one, whose name is on the main action. */
internal class ChangesPage(val session: Session) : TaskPanel() {
    val host = session.host
    override val subject get() = listOf("changes", session)
    private var rows by mutableStateOf(host.ships.repositories(session))
    private var alone by mutableStateOf(host.ships.changes(session))
    private var opened = false
    private var arrived: Repositories? = null

    /** The workspace's repositories, where it has more than one. */
    val several: Repositories? get() = rows?.takeIf { it.all.size > 1 }

    /** What is done with the workspace's changes; of several repositories with those of the chosen one. */
    val book: ChangesBook get() = several?.let { it.book(it.chosen) } ?: alone

    /** Reads what is there, and as the page is opened also what GitHub says, unless [ask] is false. The computer may have named the Terminal's
     * workspace only since then, so which it is is looked up first. */
    fun look(ask: Boolean) {
        rows = host.ships.repositories(session)
        alone = host.ships.changes(session)
        val several = several
        val now = book
        // Where the row names its repositories the computer tells each one's by its id.
        if (now.repository != null) now.reading = null else if (now.reading?.session !== session) now.reading = FolderReading(session)
        if (!opened) now.open()
        if (several !== arrived) several?.arrive(this) else several?.back(this)
        arrived = several
        now.refresh(github = ask && !opened)
        opened = true
    }

    /** What changed in one of them, on a page of its own: a file of it, or a commit of its branch. */
    fun review(of: ChangesBook, file: String? = null, commit: ChangesBook.Commits.Row? = null) =
        ReviewPage(if (of.repository == null) reader else session, file, commit, chosen = if (session.raw && commit == null) of.reading?.folder else null,
            repository = of.repository)

    /** The Terminal that files and commits are read through: this one, or another of the workspace where this one is in a folder elsewhere by now. */
    val reader: Session
        get() {
            val item = book.item ?: return session
            fun reads(one: Session) = one.facts.folder == item.folder || one.facts.folder.startsWith(item.folder + "/")
            if (reads(session)) return session
            return item.terminals.firstNotNullOfOrNull { id -> host.sessions[id]?.takeIf { !it.closing && !it.ended && reads(it) } } ?: session
        }

    /** Opens a file of [book] as it is in its folder now, on a page of its own; none on a computer that opens no files. */
    fun opens(fleet: Fleet, book: ChangesBook): ((String) -> Unit)? = if (session.raw) null else { path ->
        val repository = book.repository
        if (repository != null) fleet.open(ProjectFilesPage(session, ExactFile(repository.folder, null, path, 1), repository = repository.beyond(session))) else {
            val through = reader
            fleet.open(ProjectFilesPage(through, ExactFile(through.facts.folder, null, path, 1, book.item?.folder ?: through.facts.folder)))
        }
    }

    /** Where the computer takes no step of Changes, what is staged is committed the way it always was. */
    val commitsStaged get() = book.ship == null && host.ships.takesNone(session) && book.reading?.commits == true

    fun commitStaged(fleet: Fleet) {
        val reading = book.reading ?: return
        run {
            // One look at the index is what is approved there, and none may come between.
            reading.settled()
            if (commitsStaged && reading.anchor.selected && !session.ended && !fleet.locked) fleet.open(CommitPage(this, reading))
        }
    }

    /** A press is taken for the one whose name it was made on: of several repositories the chosen one, once its name has stood there a moment. */
    private fun takes(book: ChangesBook) = several?.takes(book.id) != false

    fun take(fleet: Fleet, step: MainStep, book: ChangesBook, out: (String) -> Unit) {
        // The workspace goes as a whole, whichever is chosen.
        if (step != MainStep.Delete && !takes(book)) return
        when (step) {
            MainStep.Commit -> book.write()
            MainStep.Push -> book.push()
            MainStep.Open -> book.propose()
            MainStep.View -> pull(fleet, out)
            MainStep.Delete -> delete(fleet)
            MainStep.Pull -> book.take(Onward.Pull)
            MainStep.Update -> book.take(Onward.Update)
            MainStep.Replace -> book.take(Onward.Replace)
            MainStep.GoOn -> book.take(Onward.GoOn)
            MainStep.Hand -> {
                val item = book.item ?: return
                val ship = book.ship ?: return
                ship.paused?.let { handToAgent(fleet, host, item, book.about(Conflict.words(it, ship.branch))) }
            }
        }
    }

    fun take(fleet: Fleet, step: SideStep, book: ChangesBook) {
        if (step != SideStep.Delete && !takes(book)) return
        when (step) {
            SideStep.Push -> book.push()
            SideStep.Open -> book.propose()
            SideStep.CommitPush -> book.write(ChangesBook.After.Push)
            SideStep.CommitPushOpen -> book.write(ChangesBook.After.Open)
            SideStep.StageAll -> book.pressAll(true)
            SideStep.UnstageAll -> book.pressAll(false)
            SideStep.Amend -> book.writeAmend()
            SideStep.Delete -> delete(fleet)
            else -> step.onward?.let { book.take(it) }
        }
    }

    /** The branch's pull request, on a page of the app where the computer reads pull requests, else on GitHub's own. */
    fun pull(fleet: Fleet, out: (String) -> Unit) {
        val pull = book.ship?.pr ?: return
        val row = host.ships.row(book.id)
        if (row != null && host.board.able) fleet.open(PullPage(host, row, pull.number.toLong(), book.id)) else out(pull.url)
    }

    private fun delete(fleet: Fleet) {
        host.ships.row(book.id)?.let { fleet.open(DeleteWorkspace(host, it)) }
    }
}

/** Changes as a page of its own, or [aside] in the column at the end of the work, where the branch stands still over the rest with the "…" beside it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ChangesScreen(fleet: Fleet, page: ChangesPage, aside: Boolean = false) {
    val host = page.host
    val several = page.several
    val book = page.book
    val home = host.projects.listing.workspace(page.session.id)
    val signals = (home?.terminals ?: listOf(page.session.id)).mapNotNull(host.sessions::get).map { it.signal }
    // The agents' turns change the files; a computer that is reached anew tells them again, and names the workspace only then.
    // The session beside the column watches already, and asks GitHub from time to time.
    LaunchedEffect(page, host.connectionId, host.interactive, home?.id, home?.hasSeveral, signals) { if (host.interactive) page.look(ask = !aside) }
    DisposableEffect(page, several) { onDispose { several?.leave(page) } }
    if (!aside) ShipWatch(host, host.ships.row(book.id))

    val context = LocalContext.current
    val connect = connecting(fleet)
    val ship = book.ship
    val reading = book.reading
    val bare = if (ship != null) !ship.git else reading?.bare == true
    val nothing = bare || book.files.isEmpty() && book.commits.none && (ship == null || ship.files == 0 && ship.pr == null && ship.paused == null)
    val place = if (several != null) PlaceState.of(host.interactive, host.connecting, able = true, read = several.shown, failed = false, empty = false) else
        PlaceState.of(host.interactive, host.connecting, able = true, read = ship != null || reading?.repo != null || bare, failed = book.failure != null, empty = nothing)
    val away = lasting(!host.interactive, host)
    val foot = (place == PlaceState.Full || place == PlaceState.Empty) && page.hasFoot(away)
    var choosing by rememberSaveable { mutableStateOf(false) }

    Column(Modifier.fillMaxSize().testTag("changes")) {
        val name = if (bare) "" else branchName(book)
        val branch: @Composable () -> Unit = {
            // Only the project's own folder changes its branch: a workspace with a folder of its own keeps the one it was made for.
            val switches = ship?.step != null && ship.git && ship.paused == null && book.item?.let { it.folder == it.root } == true
            BranchRow(name, ship, ready = book.ready && book.step == null, switch = if (switches) ({ fleet.open(BranchesPage(page, book.repository?.id)) }) else null, book.name)
        }
        val shown = several?.shown != false
        if (aside) Row(Modifier.fillMaxWidth().padding(end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { if (name.isNotEmpty() && shown) branch() }
            ChangesMenu(fleet, page) { choosing = true }
        } else PageHead(t(R.string.changes), back = { fleet.back() }) { ChangesMenu(fleet, page) { choosing = true } }

        // What stands over the files, or alone where there are none.
        val failure = book.failure?.takeIf { several != null && ship == null && !several.isOpen(book.id) }
        val over = if (!shown) emptyList() else buildList {
            if (!aside && name.isNotEmpty()) add(Part("branch", branch))
            val pull = ship?.pr
            val missed = ship?.let(ChangesSteps::missed)
            if (pull != null) add(Part("pull") { RequestRow(pull, out = book.item == null || !host.board.able) { page.pull(fleet, context::openOut) } })
            else if (missed != null) add(Part("missed") { MissedRow(missed) })
            // The rows under it stay where they are as another is chosen.
            else if (several?.haveRequest == true && !bare) add(Part("missed") { MissedRow(t(R.string.repository_no_pull)) })
            if (ship != null && ChangesSteps.waits(ship)) add(Part("programs") { ProgramsRow(ship.programs?.hooks == true) })
            // Where its files would stand under its name, it is said there.
            if (failure != null) add(Part("failure") { MissedRow(said(failure), G.TriangleExclamationPoint) })
        }
        val list = rememberLazyListState()
        val bring = several?.bring
        LaunchedEffect(bring) {
            val at = bring?.let { several.placeOf(it.id) } ?: return@LaunchedEffect
            val seen = list.layoutInfo
            val there = seen.visibleItemsInfo.firstOrNull { it.key == "repository/" + bring.id }
            if (there == null || there.offset < seen.viewportStartOffset || there.offset + there.size > seen.viewportEndOffset - seen.afterContentPadding)
                list.animateScrollToItem(over.size + at)
        }
        var pulled by remember { mutableStateOf(false) }
        val scope = rememberCoroutineScope()
        val clock = minutes()
        PullToRefreshBox(pulled, {
            scope.launch {
                pulled = true
                try {
                    if (several != null) several.refresh() else {
                        book.refresh(github = true)
                        book.settled()
                    }
                } finally {
                    pulled = false
                }
            }
        }, Modifier.weight(1f).fillMaxWidth()) {
            if (place == PlaceState.Full) LazyColumn(Modifier.fillMaxSize().then(if (foot) Modifier else Modifier.toEnd()).testTag("changes-list"), list,
                contentPadding = PaddingValues(bottom = if (foot) FOOT_FADE else LocalEnd.current + 8.dp)) {
                for (part in over) item(part.key) { part.content() }
                if (several != null) repositories(several, { page.opens(fleet, it) }) { of, file -> fleet.open(page.review(of, file.path)) } else {
                    ship?.paused?.let { conflicts(book, it, ship.branch, page.opens(fleet, book)) }
                    changedFiles(book) { fleet.open(page.review(book, it.path)) }
                }
                commits(book, clock) { fleet.open(page.review(book, commit = it)) }
            // Nothing here scrolls, and it can be pulled all the same to be read anew.
            } else Column(Modifier.fillMaxSize().scrollable(rememberScrollableState { 0f }, Orientation.Vertical)) {
                for (part in over) part.content()
                PlaceState(place, visibleText(host.profile.name), Modifier.weight(1f), "changes-place", { connect(host) }, { book.refresh(github = true) },
                    failed = book.failure?.let { said(it) }.orEmpty(), empty = when {
                        !bare -> PlaceWords(t(R.string.changes_nothing), icon = G.CircleCheck)
                        page.session.raw -> PlaceWords(t(R.string.changes_not_git), action = t(R.string.changes_folder), icon = G.GitBranch) { choosing = true }
                        else -> PlaceWords(t(R.string.changes_not_git), ship?.about?.takeIf { it.isNotEmpty() }?.let { saidSentences(visibleText(it)) }, icon = G.GitBranch)
                    })
            }
        }
        if (foot) ChangesFoot(book, several, aside, if (away) ({ ConnectionLine(fleet, host) }) else null, if (!page.commitsStaged) null else ({
            MainAction(t(R.string.changes_commit_staged), tag = "review-commit", busy = page.busy, enabled = book.ready) { page.commitStaged(fleet) }
        })) { step, of -> page.take(fleet, step, of, context::openOut) }
    }
    // One comes after another: each has a sheet of its own, that comes up for it.
    (several?.asking ?: book).let { key(it) { ChangesAsking(fleet, page, it) } }
    if (choosing && reading != null) NameAlert(t(R.string.review_folder), reading.folder, t(R.string.review_folder), { reading.choose(it, book) }, { choosing = false },
        "changes-folder", confirm = t(R.string.open))
}

/** A row over the files, and what it is known by. */
private class Part(val key: String, val content: @Composable () -> Unit)

/** The other steps of Changes, in its "…": as they were when it was opened, for nothing in an open menu changes under the finger. Of several
 * repositories those of the chosen one stand under its name, and after them the steps that go through all that have something to them. */
@Composable
private fun ChangesMenu(fleet: Fleet, page: ChangesPage, choose: () -> Unit) {
    val session = page.session
    val book = page.book
    val several = page.several
    val ship = book.ship
    val offers = Offers(book, ship, if (ship?.git != true || book.item == null) emptyList() else ChangesSteps.others(ship, book.choice, book.item?.deletable == true),
        // Git takes no step until the repository's own programs are allowed.
        free = ship != null && book.ready && book.step == null && several?.round == null && !ChangesSteps.waits(ship),
        together = if (several == null) emptyList() else listOfNotNull(several.together(push = false), several.together(push = true)), ready = several?.ready == true,
        notes = session.review.notes(session.facts.folder).there(page.host.projects.listing.workspace(session.id)).size)
    if (offers.steps.isEmpty() && offers.together.isEmpty() && offers.notes == 0 && !session.raw) return
    val resources = LocalResources.current
    var held by remember { mutableStateOf(offers) }
    PageMenu("changes-more", opening = { held = offers }) {
        group {
            if (held.notes > 0) item(t(R.string.changes_notes, held.notes), G.MessageSquareText, "review-notes") { fleet.open(ReviewPage(session)) }
            if (session.raw) item(t(R.string.changes_folder), G.Folder, "changes-folder", onClick = choose)
        }
        held.ship?.let { seen ->
            held.steps.forEachIndexed { at, steps ->
                group(held.book.name.takeIf { at == 0 }) {
                    for (step in steps) item(ChangesSteps.title(step, seen).words(resources), step.icon, step.tag, enabled = held.free || step == SideStep.Delete, danger = step.danger) {
                        page.take(fleet, step, held.book)
                    }
                }
            }
        }
        group(apart = true) {
            for (step in held.together) item(RepositoryWords.title(step).words(resources), if (step.push) G.ArrowUp else G.GitCommitHorizontal,
                if (step.push) "push-together" else "commit-together", enabled = held.ready) { page.several?.let { if (step.push) it.push(step) else it.write(step) } }
        }
    }
}

/** What the "…" of Changes has to offer: the steps of one [book], and those for several. */
private class Offers(val book: ChangesBook, val ship: ShipStatus?, val steps: List<List<SideStep>>, val free: Boolean, val together: List<Repositories.Together>,
    val ready: Boolean, val notes: Int)

/** What Changes asks and tells over itself: a question before a step, what was refused and why, and the pull request's form. Of several repositories
 * the one it is about is named. */
@Composable
private fun ChangesAsking(fleet: Fleet, page: ChangesPage, book: ChangesBook) {
    book.question?.let { question ->
        AskBeside(said(question.title), listOf(Answer(said(question.button), "git-confirm", question.danger, run = question.yes)), { book.question = null }, "git",
            question.lines.map { said(it) })
    }
    if (book.refused) Told(said(Say.of(R.string.changes_refused).within(book.name)), listOf(t(R.string.changes_refused_line)), "changes-refused", { book.refused = false },
        Answer(t(R.string.changes_output_show), "changes-output") { fleet.open(HookPage(page, book.repository?.id)) })
    book.issue?.let { lines ->
        val name = book.name
        val words = lines.mapIndexed { at, line -> said(if (at == 0 && name != null) RepositoryWords.of(name, line) else line) }
        Told(t(R.string.changes_failed), words, "changes-issue", { book.issue = null })
    }
    val proposal = book.proposal
    if (book.proposing && proposal != null) PullSheet(book, proposal)
}

/** Tells what did not go, in a dialog that waits to be read. [more] is where to read on. */
@Composable
private fun Told(title: String, lines: List<String>, tag: String, dismiss: () -> Unit, more: Answer? = null) {
    val done: @Composable () -> Unit = { DialogAnswer(t(R.string.ok), "$tag-ok", onClick = dismiss) }
    AlertDialog(dismiss, title = { NameText(title, style = Type.title) }, text = {
        Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) { for (line in lines) NameText(line, color = ink.muted) }
    }, confirmButton = {
        if (more == null) done() else DialogAnswer(more.words, more.tag) {
            dismiss()
            more.run()
        }
    }, dismissButton = if (more == null) null else done, modifier = Modifier.tagged(tag))
}
