package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.PushPreview
import com.bgnresearch.moonship.bridge.RepositoryLook
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.bridge.Shipping
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.yield

/** The row that an [id] is of: its own, or that of one of its repositories. */
internal fun List<WorkspaceInfo>.holding(id: String): WorkspaceInfo? =
    firstOrNull { it.id == id } ?: firstOrNull { row -> row.repositories.any { it.id == id } }

/** Whether what is told of this [id], a workspace's or that of a repository in it, is of one that was [muted]. */
internal fun List<WorkspaceInfo>.isMuted(id: String, muted: Set<String>) =
    id.isNotEmpty() && muted.isNotEmpty() && (holding(id)?.id ?: id) in muted

/** The repository with this [id] as a workspace of its own; the workspace itself where it names none of that id. */
internal fun WorkspaceInfo.part(id: String): WorkspaceInfo = repositories.firstOrNull { it.id == id }?.let(::alone) ?: this

/** It has more than one Git repository: its pages say which of them they are about. */
internal val WorkspaceInfo.hasSeveral get() = repositories.size > 1

/** What a page calls the repository with this [id] by, where the workspace has several. */
internal fun WorkspaceInfo.called(id: String): String? =
    if (hasSeveral) repositories.firstOrNull { it.id == id }?.let { visibleText(it.name) } else null

/** The same as a button says it. */
internal fun WorkspaceInfo.short(id: String): String? = if (hasSeveral) repositories.firstOrNull { it.id == id }?.let(repositories::short) else null

/** What a pull request of the repository with this [id] is called: "#8", and where the workspace has several "server #8". [whole] for what is read aloud: a
 * long name is not cut there. */
internal fun WorkspaceInfo.called(number: Long, id: String, whole: Boolean = false): String =
    listOfNotNull(if (whole) called(id) else short(id), "#$number").joinToString(" ")

/** What stands over the words why its page is not there: what it is called, and its own title as far as that is known. */
internal fun WorkspaceInfo.called(note: PullNote): String = listOf(called(note.number, note.of), visibleText(note.title)).filter { it.isNotEmpty() }.joinToString(" ")

/** The same with the name of its work behind it, for a row that has the project under it. In the project's own folder that is no title of a request of one of
 * its repositories: in "server #8 web" web would be read as that, or as another one of them. */
internal fun WorkspaceInfo.headed(number: Long, id: String, whole: Boolean = false): String =
    listOfNotNull(called(number, id, whole), name.takeUnless { short(id) != null && displayName == project }).joinToString(" ")

/** What a button and a row call [one] of them. */
internal fun List<ProjectRepository>.short(one: ProjectRepository): String = RepositoryWords.short(one.name, map { it.name })

/** This one where it is another than the workspace's own, in whose folder its agents begin. */
internal fun ProjectRepository.beside(desk: ChangesDesk): ProjectRepository? = takeIf { desk.row(id)?.id != id }

/** Every id that something is done with in a row: its own, and those of its repositories. */
internal val WorkspaceInfo.ids: Set<String> get() = setOf(id) + repositories.map { it.id }

/** The Git repositories of a row that has several, as its Changes shows them together: what waits in each, which stand open, and the chosen one,
 * which the button at the foot is for. It outlives the page and the connection, as each one's own [ChangesBook] does. With one repository none of
 * it is there. [row] is the row's id, and [words] what is written on it as a whole. */
@Stable
internal class Repositories(private val desk: ChangesDesk, val row: String, private val words: WorkWords) {
    /** How one stands in the list. */
    private data class Stand(
        /** Its files are in sight, as long as nobody says otherwise. */
        val opens: Boolean = false,
        /** What a person did with it last. */
        val byHand: Boolean? = null,
        /** It had changes when they were looked at last. */
        val had: Boolean = false,
    )

    // What waits in them.

    /** What each heading says: of one that is read whole what was read, of the others the computer's last look at all of them. */
    val looks: Map<String, RepositoryLook> get() = seen
    private val seen = mutableStateMapOf<String, RepositoryLook>()

    /** That last look by itself. */
    private var told = emptyMap<String, RepositoryLook>()

    /** Those that could not be read whole, or held no repository then, though that look says nothing of it: all are looked at once more for each. */
    private val unsure = HashSet<String>()

    /** Those whose folder that look found gone, or there again, where the list of projects says otherwise: that is read anew once for each. */
    private val doubted = HashMap<String, Boolean>()

    /** When each was read whole last, by the count of all such reads. */
    private val reads = HashMap<String, Int>()
    private var count = 0
    private var looking: Job? = null
    private var again = false

    /** The page shows them: all that stands open was read, or a moment has passed. It comes at once, and nothing in it moves for what comes late. */
    var shown by mutableStateOf(false)
        private set
    private var looked = false
    private var late = false

    /** They as they were listed last. */
    private var known by mutableStateOf(desk.row(row)?.repositories.orEmpty())

    // What a person made of them.

    /** The one the button is for: the project's own until they were looked at. */
    var chosen by mutableStateOf(known.firstOrNull()?.id ?: row)
        private set

    /** It was chosen by what waits in them, or by a person: from then on it is theirs, and goes on by itself only after a commit that leaves
     * nothing in it. */
    private var settled = false
    private val stands = mutableStateMapOf<String, Stand>()

    /** Those without changes stand each in a row of its own. */
    var quietOpen by mutableStateOf(false)
        private set

    /** The button takes a press: the name on it is not a new one. */
    var takesPress by mutableStateOf(true)
        private set
    private var naming: Job? = null

    /** The one to be chosen as soon as it is read. */
    private var next: String? = null

    /** The heading that is to come into sight, as the choice went on to it. */
    class Bring(val id: String)
    var bring by mutableStateOf<Bring?>(null)
        private set

    // What is done with several.

    /** A step that goes through several of them, one after another; [at] is the one it is at. */
    data class Round(val push: Boolean, val at: String? = null) {
        val said get() = Say.of(if (push) R.string.changes_pushing else R.string.changes_committing)
    }
    var round by mutableStateOf<Round?>(null)
        private set

    /** What was done last where the choice went on by itself, or in several at once. The next step or choice puts it away. */
    var said by mutableStateOf<Say?>(null)
        private set

    /** That was done while no page showed them: its person is told as they come back. */
    private var tells = false

    /** The page that shows them. */
    private var page: Any? = null

    /** Those one message is written for, in a field at the foot. */
    private var writing by mutableStateOf<List<String>?>(null)

    /** Counts up each time that field is to take the keyboard. */
    var asksKeyboard by mutableIntStateOf(0)
        private set

    /** The message to several of them, until they were committed. */
    val message get() = words.together
    private val api = Shipping(desk::request)

    // Which there are.

    /** They as the computer lists them: the project's own first. A row that is not in its list stays as it was known. */
    val all: List<ProjectRepository> get() = desk.row(row)?.repositories ?: known
    fun name(id: String): String = all.firstOrNull { it.id == id }?.name.orEmpty()

    /** What is done with the changes of one of them. */
    fun book(id: String): ChangesBook = desk.book(id)

    /** Something can be done in it: its folder is there, and holds a repository. */
    fun isThere(one: ProjectRepository): Boolean = !one.missing && looks[one.id]?.there != false

    private fun isChanged(one: ProjectRepository) = looks[one.id]?.changed == true

    /** The list's order: those with changes, then those without, each as the project has them. A choice changes nothing in it, nor does a push. */
    data class Order(
        /** Those with changes, each with its files under its name. */
        val changed: List<ProjectRepository>,
        /** The others, each a row. Where many of them stand together, those that have something else to say come before these. */
        val quiet: List<ProjectRepository>,
        /** How many more stand together in the last row. */
        val folded: Int,
    )

    val order: Order
        get() {
            val (changed, others) = all.partition(::isChanged)
            val (plain, telling) = others.partition { one ->
                !one.missing && looks[one.id]?.let { it.ahead == 0 && it.pull == null && it.problem.isEmpty() } == true
            }
            val folded = plain.count { it.id != chosen }
            if (folded <= QUIET) return Order(changed, others, 0)
            return if (quietOpen) Order(changed, telling + plain, 0) else Order(changed, telling + plain.filter { it.id == chosen }, folded)
        }

    /** Nothing changed in any of them. It is said over their names, once for all. */
    val calm: Boolean get() = looks.isNotEmpty() && all.none(::isChanged)

    /** What is [said] under the button of the chosen one: with nothing changed anywhere only what is more than that, "web: Everything is pushed." */
    fun rest(said: String): Say? {
        if (!calm || !said.startsWith(NOTHING)) return Say.theirs(said)
        return said.removePrefix(NOTHING).trim().ifEmpty { null }?.let { RepositoryWords.of(name(chosen), Say.theirs(it)) }
    }

    /** Its files are in sight. */
    fun isOpen(id: String): Boolean {
        if (looks[id]?.changed != true) return false
        val stand = stands[id]
        return stand?.byHand ?: (stand?.opens == true || id == chosen)
    }

    /** The next with something to commit after this one, going round. */
    private fun after(id: String): ProjectRepository? {
        val all = all
        val at = all.indexOfFirst { it.id == id }
        return if (at < 0) null else (all.drop(at + 1) + all.take(at)).firstOrNull { isThere(it) && (looks[it.id]?.files ?: 0) > 0 }
    }

    // Reading.

    /** The [page] was opened. */
    fun arrive(page: Any) {
        if (!tells) said = null
        seen(page)
        next = null
        quietOpen = false
        // A message nobody wrote in is no longer asked for.
        if (round == null && !message.written) writing = null
        unfold(afresh = true)
        look()
        if (shown) return
        desk.scope.launch {
            delay(1_000)
            late = true
            show()
        }
    }

    /** The [page] is in front again, and what was said is still there. */
    fun back(page: Any) {
        seen(page)
        look()
    }

    private fun seen(by: Any) {
        page = by
        tells = false
    }

    /** The [page] is out of sight. What goes on here ends without it. */
    fun leave(page: Any) {
        if (this.page === page) this.page = null
    }

    /** Looks at all of them once; no server is asked. Asked for while a look is on its way, one more follows it. */
    fun look() {
        if (!desk.ready) return
        if (looking != null) {
            again = true
            return
        }
        looking = desk.scope.launch {
            // The page, the session under it and its list may all ask at the same moment.
            yield()
            try {
                do {
                    again = false
                    val begun = count
                    val answer = try {
                        api.looks(row)
                    } catch (error: LinkException) {
                        // The connection went: what was seen stays, and the next one looks again.
                        if (error.failure != Failure.Remote) break
                        null
                    }
                    if (answer != null) take(answer, begun)
                    looked = true
                    settle()
                } while (again)
            } finally {
                looking = null
            }
            // Asked for over the next connection while this one ended.
            if (again) look() else show()
        }
    }

    /** Returns once all were looked at. */
    suspend fun looked() {
        look()
        while (true) (looking ?: return).join()
    }

    /** Reads all of them anew, as a person asks for it. */
    suspend fun refresh() {
        for (one in all) if (isWhole(one.id)) read(one, again = true)
        looked()
        desk.book(chosen).settled()
    }

    private fun whole(id: String, look: RepositoryLook?) = desk.ship(id)?.takeIf { it.git }?.let { RepositoryLook.of(it, look) }

    /** It is read whole and stays so: the chosen one, those whose files stand open, and those one message is written for. */
    private fun isWhole(id: String): Boolean = id == chosen || isOpen(id) || writing?.contains(id) == true

    private fun take(answer: Map<String, RepositoryLook>, begun: Int) {
        val before = told
        told = answer
        for (one in all) {
            var look = answer[one.id] ?: continue
            // No server was asked. Until the computer hears something new of its pull request, what was seen of that is newer, as of one that was
            // opened just now.
            seen[one.id]?.let { if (before[one.id]?.pull == look.pull && it.branch == look.branch) look = look.copy(pull = it.pull) }
            // What stands open says what its files say.
            val read = (reads[one.id] ?: 0) > begun || isWhole(one.id)
            seen[one.id] = (if (read && look.problem.isEmpty()) whole(one.id, look) else null) ?: look
        }
        for (one in all) if (answer[one.id]?.problem == RepositoryWords.GONE) desk.lose(one.id)
        unfold(afresh = false)
        // Where the computer counts otherwise now, they are read again, and the heading follows them.
        for (one in all) {
            if (!isWhole(one.id)) continue
            val look = answer[one.id] ?: continue
            val ship = desk.ship(one.id) ?: continue
            if (ship.git != look.there || whole(one.id, look)?.counts(look) == false) read(one, github = false, again = true)
        }
        var behind = false
        for (one in all) {
            val gone = (answer[one.id] ?: continue).problem == RepositoryWords.GONE
            if (gone == one.missing) doubted -= one.id else if (doubted.put(one.id, gone) != gone) behind = true
        }
        if (behind) desk.list()
    }

    /** One was read whole. */
    fun read(id: String, ship: ShipStatus) {
        if (all.none { it.id == id }) return
        reads[id] = ++count
        if (ship.git) {
            unsure -= id
            seen[id] = RepositoryLook.of(ship, told[id] ?: seen[id])
        } else doubt(id)
        unfold(afresh = false)
        if (next == id) turn(id)
        show()
    }

    /** It could not be read: nothing waits for it. */
    fun missed(id: String) {
        doubt(id)
        if (next == id) turn(id)
        show()
    }

    /** Whether there is still a repository only the look at all of them says. */
    private fun doubt(id: String) {
        if (desk.ready && told[id]?.there != false && unsure.add(id)) look()
    }

    /** The computer told its list: the project may have others by now. */
    fun listed() {
        val now = desk.row(row)?.repositories.orEmpty()
        val before = known.map { it.id }
        if (now.size < 2) return
        known = now
        val ids = now.map { it.id }
        if (ids == before) return
        if (chosen !in ids) choose()
        look()
    }

    private fun settle() {
        if (!settled && looks.isNotEmpty()) choose()
        for (one in all) if (isWhole(one.id) && (desk.ship(one.id) == null || desk.failure(one.id) != null)) read(one)
        show()
    }

    /** Chooses the first with changes, else the project's own. */
    private fun choose() {
        val there = all.filter(::isThere)
        val first = there.firstOrNull(::isChanged) ?: there.firstOrNull() ?: all.firstOrNull() ?: return
        settled = looks.isNotEmpty()
        if (first.id == chosen) return
        chosen = first.id
        if (shown) rename()
        read(first)
    }

    /** Reads one whole, and of the chosen one what GitHub says. [again]: something was done there, so a look begun before is old. */
    private fun read(one: ProjectRepository, github: Boolean = true, again: Boolean = false) = desk.look(one.id, github && one.id == chosen, again)

    private fun show() {
        if (shown || !looked && (!late || desk.ready)) return
        shown = late || all.all { one -> !isWhole(one.id) || desk.ship(one.id) != null || desk.failure(one.id) != null }
    }

    /** Those that got changes stand open, unless they are many; one that has none any more folds, whatever a person did with it. */
    private fun unfold(afresh: Boolean) {
        val many = all.count(::isChanged) > FEW
        for (one in all) {
            val stand = stands[one.id] ?: Stand()
            stands[one.id] = when {
                !isChanged(one) -> Stand()
                afresh || !stand.had -> stand.copy(opens = !many, had = true)
                else -> stand
            }
        }
    }

    // Choosing.

    /** A press on a name: chooses it and opens it; on the chosen one it folds and opens. One that was not read yet is chosen as soon as it is, or
     * after a moment. */
    fun press(id: String) {
        val one = all.firstOrNull { it.id == id } ?: return
        if (!isThere(one)) return
        val stand = stands[id] ?: Stand()
        if (id == chosen) {
            next = null
            stands[id] = stand.copy(byHand = !isOpen(id))
            return
        }
        stands[id] = stand.copy(byHand = true)
        writing = null
        if (desk.ship(id) != null || !desk.ready) return turn(id)
        next = id
        read(one)
        desk.scope.launch {
            delay(300)
            if (next == id) turn(id)
        }
    }

    /** The button is for this one from now on. What was typed for another waits with that one. */
    fun turn(id: String) {
        next = null
        said = null
        if (id == chosen) return
        val one = all.firstOrNull { it.id == id } ?: return
        // The one before stays as it stands.
        stands[chosen] = (stands[chosen] ?: Stand()).copy(opens = isOpen(chosen))
        chosen = id
        settled = true
        rename()
        read(one)
    }

    /** Another name is on the button: a finger on its way there meant the one before. */
    private fun rename() {
        takesPress = false
        naming?.cancel()
        naming = desk.scope.launch {
            delay(NAMED)
            takesPress = true
        }
    }

    /** A press on what the button said is taken: it was made for this one, and its name had stood there long enough to be read. */
    fun takes(id: String): Boolean = takesPress && round == null && id == chosen

    /** Those that stood together in one row stand each in its own. */
    fun showQuiet() {
        quietOpen = true
    }

    /** A commit went in this one, and where it was asked for ([pushed]) what follows it. Where that left nothing there, the next one that has
     * something to commit is chosen; nowhere else does the choice move by itself. One that went while its person was in another is told of there. */
    fun committed(id: String, pushed: Boolean) {
        if (round != null) return
        val words = RepositoryWords.done(pushed, listOf(name(id)))
        if (id != chosen) {
            if (book(chosen).step == null) tell(words)
            return
        }
        if (looks[id]?.changed == false) go(after(id) ?: return, words)
    }

    private fun go(on: ProjectRepository, saying: Say?) {
        goTo(on.id)
        tell(saying)
    }

    /** One is chosen by itself: it comes into sight. */
    private fun goTo(id: String) {
        turn(id)
        bring = Bring(id)
    }

    private fun tell(words: Say?) {
        said = words
        tells = page == null
    }

    /** A step is taken: what was said of the last one is over. */
    fun forgetSaid() {
        said = null
    }

    // Several at once.

    /** What a step for several takes: those it goes through, by their ids and by their names as a button says them. */
    data class Together(val push: Boolean, val ids: List<String>, val names: List<String>, val files: Int)

    /** The one it stopped at, and how it ended there. */
    private class Stop(val id: String, val ended: ChangesBook.Ended)

    /** It is read whole, and says what the computer saw last: what goes in is what its marks show. */
    private fun isRead(id: String): Boolean = looks[id]?.let { whole(id, it)?.counts(it) } == true

    /** How many files a commit of this one takes: those its marks show. */
    private fun takes(id: String, look: RepositoryLook): Int = when {
        isRead(id) -> desk.book(id).choice.taken.size
        look.staged > 0 -> look.staged
        else -> maxOf(0, look.files - look.conflicts)
    }

    /** The step for all that have something to it; none where that is one or no one. [of]: for those of them alone, and be it one. */
    fun together(push: Boolean, of: List<String>? = null): Together? {
        if (round != null) return null
        val parts = all.mapNotNull { one ->
            val look = looks[one.id]
            if (look == null || of != null && one.id !in of || !isThere(one) || look.paused.isNotEmpty() || look.conflicts > 0) return@mapNotNull null
            val files = if (push) 0 else takes(one.id, look)
            if (if (push) look.ahead > 0 && look.behind == 0 else files > 0) one to files else null
        }
        if (parts.size < if (of == null) 2 else 1) return null
        return Together(push, parts.map { it.first.id }, parts.map { all.short(it.first) }, parts.sumOf { it.second })
    }

    /** What one message is written for: those it was begun for that still have something to commit. None joins them by itself. */
    val field: Together? get() = writing?.let { together(push = false, of = it) }

    /** They are all read whole, but those that cannot be. */
    fun isRead(step: Together): Boolean = step.ids.all { isRead(it) || desk.failure(it) != null }

    /** A step for several can begin. */
    val ready: Boolean get() = round == null && desk.ready && desk.book(chosen).step == null

    /** Opens the field for the message of such a step. An amend that is open in one of them, or in sight, comes first: a commit would take the place of
     * what it is for. That one is chosen then, and says so. */
    fun write(step: Together) {
        if (!ready || !takesPress) return
        val amends = (listOf(chosen) + step.ids).firstOrNull { desk.book(it).field == ChangesBook.Writing.Amend }
        if (amends != null) {
            goTo(amends)
            said = RepositoryWords.of(name(amends), Say.of(R.string.repository_amend_first))
            return
        }
        said = null
        message.choose()
        writing = step.ids
        asksKeyboard++
        for (one in all) if (one.id in step.ids) {
            if (desk.failure(one.id) != null) desk.retry(one.id) else if (!isRead(one.id)) read(one, again = desk.ship(one.id) != null)
        }
    }

    /** Puts the field away; what was written in it stays for the next time. */
    fun stopWriting() {
        writing = null
    }

    /** Commits all of them, one after another, with the message in the field; left empty, each gets one of its own. It stops at the first that
     * refuses or cannot be read, which is chosen then: the field stays, with its words, for those that are left. */
    fun commit() {
        val step = field ?: return
        if (!ready || !takesPress || !isRead(step)) return
        val common = message.text.trim()
        val parts = step.ids.map { id -> desk.book(id).let { Triple(id, it, it.choice) } }
        goes(push = false) {
            val went = mutableListOf<String>()
            var stop: Stop? = null
            for ((id, book, choice) in parts) {
                round = Round(push = false, at = id)
                val ended = book.commit(choice, common)
                if (ended == ChangesBook.Ended.Done) went += name(id) else if (ended != ChangesBook.Ended.Nothing) {
                    stop = Stop(id, ended)
                    break
                }
            }
            round = null
            writing = stop?.let { at -> step.ids.dropWhile { it != at.id } }
            if (stop == null) message.sent(common)
            end(step, went, stop)
            val next = if (stop == null && looks[chosen]?.changed == false) after(chosen) else null
            if (next != null) go(next, said)
        }
    }

    /** Pushes each that has commits its remote lacks, one after another. Asks before, once, where hooks run on the computer as they go. */
    fun push(step: Together) {
        if (!ready || !takesPress) return
        goes(push = true) {
            val plans = mutableListOf<Plan>()
            var stop: Stop? = null
            for (id in step.ids) {
                val book = desk.book(id)
                try {
                    plans += Plan(id, book, book.planPush())
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    stop = Stop(id, ChangesBook.Ended.Refused(desk.words(error)))
                    break
                }
            }
            val refused = stop
            if (plans.none { it.preview.hooks }) return@goes push(step, plans, refused)
            desk.book(chosen).question = ChangesQuestion(RepositoryWords.asksToPush(plans.map { name(it.id) }),
                listOfNotNull(Say.of(R.string.repository_hooks, desk.computer), Say.of(R.string.changes_push_signed).takeIf { plans.any { it.preview.signed } }),
                Say.of(R.string.changes_push_yes)) { if (round == null) goes(push = true) { push(step, plans, refused) } }
        }
    }

    private class Plan(val id: String, val book: ChangesBook, val preview: PushPreview)

    private suspend fun push(step: Together, plans: List<Plan>, refused: Stop?) {
        val went = mutableListOf<String>()
        var stop: Stop? = null
        for (plan in plans) {
            round = Round(push = true, at = plan.id)
            val ended = plan.book.push(plan.preview)
            if (ended == ChangesBook.Ended.Done) went += name(plan.id) else if (ended != ChangesBook.Ended.Nothing) {
                stop = Stop(plan.id, ended)
                break
            }
        }
        round = null
        end(step, went, stop ?: refused)
    }

    /** One such step at a time: nothing else begins until it is over. */
    private fun goes(push: Boolean, work: suspend () -> Unit) {
        said = null
        round = Round(push)
        desk.scope.launch {
            try {
                work()
            } finally {
                round = null
            }
        }
    }

    /** Says how far it got: where it went, and where it did not. The one it stopped at is chosen. */
    private fun end(step: Together, went: List<String>, stop: Stop?) {
        if (stop != null) {
            goTo(stop.id)
            // Why it could not be read may be over by the next press.
            if (desk.failure(stop.id) != null) desk.retry(stop.id)
        }
        val first = if (went.isEmpty()) null else RepositoryWords.done(step.push, went)
        val last = stop?.let { at -> RepositoryWords.stopped(step.push, step.ids.dropWhile { it != at.id }.map(::name), at.ended) }
        tell(if (first != null && last != null) Say.all(first, " ", last) else first ?: last)
    }

    /** What such a step does in this one now, as its heading says it. */
    fun doing(id: String): Say? = round?.takeIf { it.at == id }?.said

    /** What was thrown away in the others, with the way back: it is told whichever is chosen. */
    val undos: List<Pair<String, ChangesBook>>
        get() = all.filter { it.id != chosen }.mapNotNull { one -> desk.book(one.id).takeIf { it.stash != null && it.step == null }?.let { one.name to it } }

    // The row as a whole.

    /** The one that asks or tells something over the page. What stands there stays until it is answered or put away, whatever another one asks and whichever is
     * chosen by then: a person may be writing in it. After it comes what the chosen one has to ask, then the others. */
    val asking: ChangesBook?
        get() {
            val ids = all.map { it.id }
            front = (listOfNotNull(front, chosen).filter { it in ids } + ids).firstOrNull { desk.book(it).asks }
            return front?.let(desk::book)
        }
    private var front: String? = null

    /** One of them has a pull request: the page keeps a row for it. */
    val haveRequest: Boolean get() = all.any { looks[it.id]?.pull != null }

    /** A pull request of one of them; [called] by the name of its repository: "server #8". */
    data class Request(val id: String, val number: Long, val called: String)

    /** The open ones of the others that go with one from [branch]: those from a branch of the same name. */
    fun requests(beside: String, branch: String): List<Request> = all.mapNotNull { one ->
        val look = looks[one.id]
        val pull = look?.pull
        if (one.id == beside || look?.branch != branch || pull == null || pull.state != "open" && pull.state != "draft") null
        else Request(one.id, pull.number.toLong(), all.short(one) + " #${pull.number}")
    }

    /** How many files are changed in all of them, as their headings say it. */
    val files: Int get() = all.sumOf { looks[it.id]?.files ?: 0 }

    companion object {
        /** More with changes than this, and only the chosen one stands open at first. */
        const val FEW = 4

        /** More without changes than this stand together in one row. */
        const val QUIET = 3

        /** How the computer begins to say that there is nothing to do in one. */
        const val NOTHING = "Nothing to commit."

        /** How long the button takes no press once another name is on it. */
        const val NAMED = 500L

        /** How often all of them are looked at while an agent works there. */
        const val EVERY = 30_000L
    }
}

/** How the pages name one repository of several, and more of them together. */
internal object RepositoryWords {
    /** The computer's words for one whose folder is gone. */
    const val GONE = "Its folder is not there."

    /** How many letters of a name a button has room for. */
    private const val MOST = 18

    /** How many of them stand there of what sets a name apart from one that would read the same, and how many there are at least behind the cut. */
    private const val APART = 3

    /** A name as a button says it, beside the [names] of its project: a long one is cut in its middle or, where another of them would read the same, behind
     * what sets the two apart, "customer-not…rvice" and "customer-pay…rvice". */
    fun short(name: String, names: List<String> = emptyList()): String {
        fun letters(of: String) = visibleText(of).codePoints().toArray()
        val own = letters(name)
        if (own.size <= MOST) return String(own, 0, own.size)
        val others = names.map(::letters).filterNot { it.contentEquals(own) }
        var head = MOST / 2
        while (true) {
            val tail = maxOf(MOST - 1 - head, APART)
            fun cut(of: IntArray) = if (of.size <= head + 1 + tail) String(of, 0, of.size) else String(of, 0, head) + "…" + String(of, of.size - tail, tail)
            val shown = cut(own)
            val same = others.filter { cut(it) == shown }
            if (same.isEmpty()) return shown
            head = maxOf(head + 1, same.maxOf { other -> own.indices.takeWhile { other.getOrNull(it) == own[it] }.size } + APART)
        }
    }

    /** [words] with what they are for: "Commit 3 Files in web…", "Discard 3 files in web?". What ends them stays at their end. */
    fun step(say: (Int, Array<Any>) -> String, words: String, name: String): String {
        val end = words.takeLast(1).takeIf { it == "…" || it == "?" }.orEmpty()
        return say(R.string.repository_step, arrayOf(words.removeSuffix(end), name)) + end
    }

    /** Those a step goes through, by their [names] as they are to stand there: "web and server", and from three on how many they are. [title]: on a button,
     * whose words begin in capitals. */
    fun together(names: List<String>, title: Boolean = false): Say = if (names.size < 3) listed(names) else
        Say.some(if (title) R.plurals.repository_count_title else R.plurals.repository_count, names.size)

    private val ALLOW = Say.of(R.string.repository_waits)

    /** What one waits for, and whether that holds a commit up. */
    data class Waiting(val words: Say, val held: Boolean, val conflict: Boolean = false) {
        /** Red for a conflict, as the files in it are, and amber for what else holds a commit up. */
        fun tint(ink: Ink): Color = if (conflict) ink.danger else if (held) ink.warning else ink.muted
    }

    /** A conflict before all else, then an operation Git paused, its own programs, and last what is to be pushed. */
    fun waiting(look: RepositoryLook): Waiting? = when {
        look.conflicts > 0 -> Waiting(Say.some(R.plurals.repository_conflicts, look.conflicts), true, conflict = true)
        look.paused.isNotEmpty() -> Waiting(Say.of(when (look.paused) {
            "rebase" -> R.string.changes_rebasing_bare
            "cherry-pick" -> R.string.changes_picking_bare
            "revert" -> R.string.changes_reverting_bare
            else -> R.string.changes_merging_bare
        }), true)
        look.waits && look.files > 0 -> Waiting(ALLOW, true)
        look.ahead > 0 -> Waiting(Say.some(R.plurals.repository_to_push, look.ahead), false)
        else -> null
    }

    /** Every name in a sentence: "web, server and docs". */
    fun listed(names: List<String>): Say = if (names.size < 2) Say.name(names.firstOrNull().orEmpty()) else
        Say.of(R.string.task_and, names.dropLast(1).joinToString(", ") { visibleText(it) }, visibleText(names.last()))

    /** The step of the menu for several: "Commit 4 Files in web and server…", "Push web and server". */
    fun title(step: Repositories.Together): Say {
        val names = together(step.names, title = true)
        if (!step.push) return Say.some(R.plurals.changes_commit, step.files).within(names)
        // "Push web and server", but "Push in 3 Repositories".
        return if (step.names.size > 2) Say.of(R.string.changes_push_yes).within(names) else Say.of(R.string.repository_push, names)
    }

    fun asksToPush(names: List<String>): Say = Say.of(R.string.repository_push_ask, together(names))

    /** Where a turn changed files, for the button under an answer: "6 files in web and server"; one [file] by its name, "render.rs in web". Not [named], how many
     * repositories there are. */
    fun files(change: ChatTurnChange, named: Boolean = true, file: String? = null): Say {
        val name = file?.trimEnd('/')?.substringAfterLast('/')?.ifEmpty { null }
        val files = if (name != null) Say.name(name) else Say.some(R.plurals.chat_files, change.files)
        val names = change.within
        return when {
            names.isEmpty() || names.size == 1 && !named -> files
            named && names.size < 3 -> files.within(together(names))
            else -> Say.of(R.string.repository_files, change.files, names.size)
        }
    }

    /** What a step did in some: "Committed in web and server." */
    fun done(pushed: Boolean, names: List<String>): Say = Say.of(if (pushed) R.string.repository_pushed else R.string.repository_committed, together(names))

    /** What a step for several says of those that are [left], from the one on that it stopped at: "server was not committed: Merging.", "server and docs were
     * not committed: Merging in server." A reason that is a sentence of its own stands behind them all, with that one's name. */
    fun stopped(push: Boolean, left: List<String>, ended: ChangesBook.Ended): Say {
        val first = left.first()
        val alone = left.size == 1
        return when (ended) {
            is ChangesBook.Ended.Waits -> Say.of(if (alone) R.string.repository_uncommitted_why else R.string.repository_uncommitted_all_why, listed(left),
                Say.all(holds(ended.waits, first.takeUnless { alone }), "."))
            is ChangesBook.Ended.Refused -> if (!alone) Say.all(not(push, left), " ", of(first, ended.why)) else
                Say.of(if (push) R.string.repository_unpushed_why else R.string.repository_uncommitted_why, listed(left), ended.why)
            // It is said of the others alone that it did not go there.
            is ChangesBook.Ended.Unknown -> of(first, ended.why).let { if (alone) it else Say.all(it, " ", not(push, left.drop(1))) }
            else -> not(push, left)
        }
    }

    private fun not(push: Boolean, names: List<String>): Say = Say.of(when {
        push -> if (names.size > 1) R.string.repository_unpushed_all else R.string.repository_unpushed
        else -> if (names.size > 1) R.string.repository_uncommitted_all else R.string.repository_uncommitted
    }, listed(names))

    /** What holds one up, in a sentence about it, or by its [name] in one about more. */
    private fun holds(waits: Waiting, name: String?): Say = when {
        waits.words != ALLOW -> waits.words.within(name?.let(::visibleText))
        name == null -> Say.of(R.string.repository_waits_it)
        else -> Say.of(R.string.repository_waits_named, visibleText(name))
    }

    /** What a search says of those whose files it could not list: "The files of server and docs were not searched." */
    fun notSearched(names: List<String>): Say = Say.of(if (names.size > 1) R.string.repository_missed_all else R.string.repository_missed, listed(names))

    /** What is said of one: "server: Its folder is not there." */
    fun of(name: String, words: Say): Say = Say.of(R.string.repository_says, visibleText(name), words)

    /** What a row says of the setup of one of several, with a long name cut so that what runs there stays in sight: its computer names it whole. */
    fun ofSetup(line: String, names: () -> List<String>): String {
        for (head in listOf("Setting up ", "Setup of ")) {
            val rest = line.removePrefix(head).takeIf { it != line } ?: continue
            val name = names().filter { rest.startsWith(it) && rest.getOrNull(it.length) in listOf(':', ' ', null) }.maxByOrNull { it.length } ?: return line
            return head + short(name, names()) + rest.substring(name.length)
        }
        return line
    }

    /** Words for an agent, which may have begun in another of them. */
    fun about(one: ProjectRepository, words: String): String = "$words\n\nThis is about the repository ${one.name}, in ${one.folder}."

    /** The line over what is about this one, in words that go on with another. */
    fun over(one: ProjectRepository): String = "The repository ${one.name}, in ${one.folder}:"
}

/** So many repositories are named in a sentence; of more it is said how many they are. */
internal const val MOST_NAMED = 3

/** Names in a sentence: "web, server and docs". */
internal fun Words.listed(all: List<String>): String =
    if (all.size < 2) all.joinToString() else this(R.string.task_and, arrayOf(all.dropLast(1).joinToString(", "), all.last()))

/** In which repositories something is, by their [names]: "in web and server". */
internal fun Words.within(names: List<String>): String =
    if (names.size > MOST_NAMED) this(R.plurals.place_within_count, arrayOf(names.size))
    else this(if (names.size == 1) R.string.place_within else R.string.place_within_names, arrayOf(listed(names)))
