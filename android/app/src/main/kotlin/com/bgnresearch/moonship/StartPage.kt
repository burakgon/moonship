package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.FolderName
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.TurnLook
import com.bgnresearch.moonship.bridge.WorkspaceInfo

/** The page of new work as a person moves about on it: from one of the three ways to begin to another, from one project, computer or folder to the next. The words, who does it
 * and in which form go along wherever it goes; each of the three keeps what was chosen in it; and what was written for something else waits there. */
@Stable
internal open class StartPage(val drafts: StartDrafts, draft: StartDraft, private val sites: () -> StartWorld) {
    var draft by mutableStateOf(draft)
        private set
    /** What went from here, until the page goes over into its session. */
    var sent by mutableStateOf(draft.start?.takeIf { it.failure == null })
    /** What the page did last with the project it is on. */
    var note by mutableStateOf<StartNote?>(null)
        private set
    /** The computer whose "+" led here, or one of its rows'. */
    var opened: String? = null
    /** The computer of the project is to be reached: the page opened over one that is away, or it was chosen in the list. */
    var reaches by mutableStateOf(false)
    /** The branches of the project, as they were read last. */
    var branches by mutableStateOf<StartBranches?>(null)

    /** Counts how often the words were to take the keyboard, and the name of a new project. */
    var calls by mutableIntStateOf(0)
        private set
    var nameCalls by mutableIntStateOf(0)
        private set
    /** Counts how often the sentence was to be looked at. */
    var hints by mutableIntStateOf(0)
        private set
    fun call() { calls++ }
    fun callName() { nameCalls++ }

    init {
        @Suppress("LeakingThis")
        draft.page = this
    }

    /** The conversation without a project that the page is for, once its computer told how it stands. */
    var turn by mutableStateOf<StartTurn?>(null)
        private set

    val world get() = sites()
    val now: StartNow get() = now(world)
    val view: StartView get() = view(world)
    /** Whose commands go without the project's variables, as the computer told last. */
    var withheld by mutableStateOf<StartWithheld?>(null)
    fun now(world: StartWorld) = StartNow(world.of(draft), draft, branches, withheld, turns = turn != null)
    fun view(world: StartWorld) = StartView(draft, world, now(world), note, turn)

    /** Shows [next] from now on. What stood here waits for the next time, or goes where nothing was written. */
    fun show(next: StartDraft) {
        if (next === draft) return
        val before = draft
        draft = next
        next.page = this
        sent = next.start?.takeIf { it.failure == null }
        note = null
        drafts.left(before)
    }

    /** What is sent next leaves the page where it is, empty and for the same place, agent and model. */
    var remains = false
    /** [start] went from here: where the page is to stay, more work can be written on it at once. */
    fun went(start: Starting) {
        if (!remains) return
        remains = false
        val before = start.draft
        val next = drafts.begin()
        next.follows(before)
        val aim = before.aim
        if (aim is StartAim.Loose) next.choose(aim, before.computer) else if (aim == null) next.choose(if (before.place == StartPlace.Row) before.row ?: before.source else before.source, before.computer.orEmpty())
        next.place = before.place
        start.stays = true
        show(next)
        call()
    }

    /** From now on the page is for something else: a project of the list, or for [aim]. Where nothing is written on it, the words that wait there come. */
    private fun go(on: String?, item: WorkspaceInfo? = null, aim: StartAim? = null) {
        val before = draft
        val key = StartKey.of(on, item?.root, aim)
        // What went stays with its start: the page goes on with something else.
        val went = before.start?.let { it.failure == null } == true
        note = null
        if (!went) drafts.kept.take(before)
        if (went || before.empty && before.key != key) (drafts.waiting(key) ?: if (went) drafts.begin() else null)?.let { next ->
            next.follows(before)
            show(next)
        }
        // Who was shown is who does it, wherever the words go.
        if (!draft.empty && draft.agent == null) now.let { shown -> if (shown.known) draft.stay(shown.agent, shown.chat.takeIf { shown.canChat }) }
        if (aim != null) draft.choose(aim, on) else draft.choose(item, on.orEmpty())
        if (aim is StartAim.New) {
            if (drafts.kept.name.isNotEmpty() || draft.name.text.isEmpty()) draft.name.setTextAndPlaceCursorAtEnd(drafts.kept.name)
        } else draft.name.clearText()
    }

    /** Where a new project begins, and work in none, as long as no computer was chosen for it. A conversation stays on its own. */
    private val begins: String? get() = if (turn != null) null else opened ?: world.written

    /** One of the three ways to begin is chosen. The one that is shown only takes the keyboard. */
    fun kind(next: StartKind) {
        if (next == draft.kind) return land()
        val kept = drafts.kept
        val from = draft.computer
        when (next) {
            StartKind.Project -> {
                val was = kept.project
                // Nothing was chosen there yet: it is the one in front. Of a conversation nobody but the person knows to which it belongs.
                if (was == null) (if (turn != null) from to null else world.first(from)).let { (on, item) -> go(on, item) } else {
                    go(was.computer, was.source, was.aim)
                    if (draft.place == null) was.place?.let { draft.place = it }
                    draft.about = was.about
                }
            }
            StartKind.New -> go(kept.newOn ?: begins ?: from, aim = StartAim.New(if (kept.newOn == null) StartPut() else kept.put))
            StartKind.None -> go(kept.looseOn ?: begins ?: from, aim = StartAim.Loose(kept.loose.takeIf { kept.looseOn != null }))
        }
        land()
    }

    /** What a row of the list leads to, or a word beside the sentence. */
    fun pick(thing: StartThing) {
        when (thing) {
            is StartThing.Project -> world.project(thing.computer, thing.root)?.let { row ->
                used(row.project, row.root.leaf)
                go(thing.computer, row)
                if (world.site(thing.computer)?.let { !it.reached && !it.trying } == true) reaches = true
            }
            is StartThing.Folder -> {
                used(thing.folder.leaf)
                go(thing.computer, aim = StartAim.Folder(thing.folder, thing.git, thing.origin))
            }
            is StartThing.Repository -> repository(thing.aim, thing.computer)
        }
        land()
    }

    /** The name that was typed for a new project is that of what was gone to instead: it is needed no more. */
    private fun used(vararg names: String) {
        val typed = (draft.aim as? StartAim.New)?.let { FolderName.of(draft.name.text.toString()) } ?: return
        if (names.none { it.equals(typed, true) || FolderName.of(it).equals(typed, true) }) return
        draft.name.clearText()
        drafts.kept.used(StartKind.New)
    }

    private fun repository(aim: StartAim.Repository, on: String? = null) =
        // With words the page keeps its computer; else it is the one that the words which wait for it were written for.
        go(on ?: (if (draft.empty) drafts.waiting(StartKey.of(aim.place))?.computer else null) ?: draft.computer, aim = aim)

    /** An address was typed where a name goes: its repository is cloned. */
    fun cloneIt() {
        val typed = draft.name.text.toString().trim()
        val place = RepositoryPlace.pasted(typed) ?: return
        draft.name.clearText()
        drafts.kept.used(StartKind.New)
        repository(StartAim.Repository(place, typed))
        land()
    }

    /** The repository is there already: the page goes to it, and to what the address was about, as a new branch from that one; not where the project's folder stands on it. */
    private fun switch(to: StartThing) {
        val about = view.leads
        pick(to)
        if (about == null || about.isOn(now.source?.branch.orEmpty())) return
        draft.about = about
        draft.place = StartPlace.Main
    }

    /** What another computer has comes to the one that is chosen, from its address. */
    private fun cloneHere(from: StartThing) {
        val place = RepositoryPlace.of(world.origin(from)) ?: return
        val on = draft.computer
        used(place.name, (from as? StartThing.Project)?.root?.leaf ?: (from as? StartThing.Folder)?.folder?.leaf ?: place.name)
        go(on, aim = StartAim.Repository(place, from = from.source()))
    }

    private fun StartThing.source() = when (this) {
        is StartThing.Project -> StartFrom(computer, root)
        is StartThing.Folder -> StartFrom(computer, folder)
        is StartThing.Repository -> null
    }

    /** Another computer is chosen for what the page is on. */
    fun computer(one: StartOn) {
        val aim = draft.aim
        val before = draft.computer
        if (one.thing != null) { if (one.id != before || aim is StartAim.Repository || aim is StartAim.Lost) return pick(one.thing) }
        else if (one.id != before) when (aim) {
            null -> now.source?.let { source ->
                val row = world.project(before, source.root) ?: source
                val place = RepositoryPlace.of(row.origin)
                go(one.id, aim = if (place == null) StartAim.Lost(row.project, StartFrom(before.orEmpty(), row.root), row.hasGit) else StartAim.Repository(place, from = StartFrom(before.orEmpty(), row.root)))
            } ?: draft.move(one.id)
            is StartAim.Folder -> {
                val place = RepositoryPlace.of(aim.origin)
                val from = StartFrom(before.orEmpty(), aim.folder)
                go(one.id, aim = if (place == null) StartAim.Lost(aim.name, from, aim.git) else StartAim.Repository(place, from = from))
            }
            // It goes in the usual place there; where it comes from stays.
            is StartAim.Repository, is StartAim.Lost -> go(one.id, aim = aim.elsewhere())
            is StartAim.New -> {
                draft.choose(aim.elsewhere(), one.id)
                drafts.kept.touched(draft)
            }
            is StartAim.Loose -> {
                go(one.id, aim = aim.elsewhere())
                drafts.kept.touched(draft)
            }
        }
        land()
    }

    /** The folder that is made goes into another one. */
    fun put(over: String) = put { it.copy(parent = over, own = true) }

    private fun put(change: (StartPut) -> StartPut) {
        when (val aim = draft.aim) {
            is StartAim.New -> draft.choose(StartAim.New(change(aim.put)), draft.computer)
            is StartAim.Repository -> draft.choose(aim.copy(put = change(aim.put), failed = "", detail = ""), draft.computer)
            else -> return
        }
        land()
    }

    /** The whole path as it was typed: where it goes, and what the folder is called there; with a stroke at its end only where. False where it is none. */
    fun path(text: String): Boolean {
        val whole = StartFolders.typed(text, now.there?.places?.home) ?: return false
        if (text.trim().endsWith('/')) {
            put(whole)
            return true
        }
        if (whole.length < 2) return false
        val leaf = whole.leaf
        if (draft.aim is StartAim.New && draft.name.text.isBlank()) draft.name.setTextAndPlaceCursorAtEnd(leaf)
        val spelled = when (val aim = draft.aim) {
            is StartAim.New -> FolderName.of(draft.name.text.toString())
            is StartAim.Repository -> aim.place.name
            else -> return false
        }
        put { StartPut(whole.over, leaf.takeIf { it != spelled }, own = true) }
        return true
    }

    /** One of the two places is chosen. False for another folder: which one is still to be asked. */
    fun room(one: StartRoom): Boolean {
        when (one) {
            StartRoom.Other -> return false
            StartRoom.Home -> loose(null)
            StartRoom.Folder, StartRoom.Branch -> draft.choose(folder = one == StartRoom.Folder)
            StartRoom.Own -> own(turn?.beside?.folder)
            StartRoom.Fresh -> own(null)
        }
        return true
    }

    // A conversation goes on in it.

    /** The conversation's computer told how it stands: what the page begins with is what it says. [pressed] is the folder that the way here named. False where that one is not there any
     * more, and then the page begins as if none was named. */
    fun turns(look: TurnLook, pressed: String? = null): Boolean {
        val before = turn
        if (before != null) {
            // Told once more: what was chosen stays as long as it is there. Nothing else takes its place by itself, as the button is under the finger.
            fun still(one: TurnLook.Own?) = look.own.firstOrNull { it.folder == one?.folder }
            val own = still(before.own)
            val lost = own == null && (before.own != null || before.neither && look.now.isEmpty())
            turn = StartTurn(look, own, lost && look.own.isNotEmpty(), still(before.beside) ?: look.own.firstOrNull())
            if (own != null && its(own, look) != null) own(own.folder)
            return true
        }
        val named = pressed?.let { folder -> look.own.firstOrNull { it.folder == folder } }
        val first = named ?: look.own.firstOrNull()
        val neither = named == null && first != null && look.now.isEmpty()
        turn = StartTurn(look, null, neither, first)
        when {
            neither -> land()
            first != null -> own(first.folder)
            else -> its(null, look)?.let { (project, work) -> into(project, work) } ?: land()
        }
        return pressed == null || named != null
    }

    /** One of the folders the conversation has of its own is chosen for its project, or with null a new one. One that is a project of the list by now is that project. */
    fun own(folder: String?) {
        val turn = turn ?: return
        val one = turn.look.own.firstOrNull { it.folder == folder }
        val its = one?.let { its(it, turn.look) }
        this.turn = StartTurn(turn.look, one.takeIf { its == null }, false, one ?: turn.beside)
        if (its != null) return into(its.first, its.second)
        if (draft.aim !is StartAim.New) kind(StartKind.New) else land()
    }

    /** The project that one of its folders is of already, and the work there that has it: as the computer told it of the first, else as its list has them. */
    private fun its(own: TurnLook.Own?, look: TurnLook): Pair<WorkspaceInfo, String>? {
        val listing = world.site(draft.computer)?.listing ?: return null
        look.project?.takeIf { own == null || own.folder == look.own.first().folder }?.let { of -> listing.workspaces.firstOrNull { it.id == of.id }?.let { return it to of.work } }
        val row = own?.let { one -> listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.folder == one.folder } } ?: return null
        return if (row.folder == row.root) row to "" else (listing.primary(row.root) ?: row) to row.id
    }

    /** It goes on in a project of the list, or in the folder that a [work] of that one has. */
    private fun into(project: WorkspaceInfo, work: String = "") {
        val row = world.site(draft.computer)?.listing?.workspaces?.firstOrNull { work.isNotEmpty() && it.id == work && it.id != project.id }
        go(draft.computer, row ?: project)
        if (row != null) draft.place = StartPlace.Row
        land()
    }

    /** Work without a project goes in another folder of a computer: null for the home folder. */
    fun loose(folder: String?, on: String? = draft.computer) {
        go(on, aim = StartAim.Loose(folder?.takeIf { it != world.site(on)?.places?.home }))
        drafts.kept.touched(draft)
        land()
    }

    /** A folder of a [computer] was chosen in its list of folders: a project of the list where it is one. [git]: a repository was seen in it. */
    fun folder(computer: String, folder: String, git: Boolean = false) = pick(standing(computer, folder, git))

    /** The repository of the page is there already, in this [folder] of its own. */
    fun there(computer: String, folder: String, git: Boolean = false) = switch(standing(computer, folder, git))

    private fun standing(computer: String, folder: String, git: Boolean): StartThing {
        val project = world.projectAt(computer, folder)
        val known = world.site(computer)?.places?.folders?.firstOrNull { it.folder == folder }
        return if (project != null) StartThing.Project(computer, project.root) else StartThing.Folder(computer, folder, known?.git ?: git, known?.origin.orEmpty())
    }

    /** A new project of a [name] that was looked for and not found. */
    fun named(name: String) {
        drafts.kept.named(name.trim(), draft.computer)
        go(draft.computer, aim = StartAim.New())
        land()
    }

    /** Who does it. */
    fun agent(id: String) {
        draft.choose(id, now.agent)
        land()
    }

    /** What a word beside the sentence does, where that is the page's own. */
    fun act(act: StartAct) {
        when (act) {
            is StartAct.SwitchTo -> switch(act.there)
            is StartAct.CloneHere -> {
                cloneHere(act.from)
                land()
            }
            else -> {}
        }
    }

    /** The button, while something is missing: null where the page has done it, else what is to be opened for it. */
    fun step(step: StartStep): StartStep? {
        when (step) {
            StartStep.SwitchTo -> view.says.to?.let(::switch)
            StartStep.Clone -> cloneIt()
            StartStep.Name, StartStep.ChangeName -> {
                callName()
                hint()
            }
            StartStep.Connecting -> {}
            else -> return step
        }
        return null
    }

    /** The sentence says why nothing happened. */
    fun hint() { hints++ }

    /** The phone's keyboard is up. Where it is not, what is chosen does not bring it up over the page. */
    protected open val keys get() = true
    private val nameless get() = draft.aim is StartAim.New && turn?.let { it.own == null && !it.neither } != false && draft.name.text.toString().let { isAddress(it) || FolderName.of(it) == null }

    /** The keys go where the next letters belong. A new project without a name has to be called something, whether or not they were up. */
    fun land() { if (keys || nameless) wake() }

    fun wake() { if (nameless) callName() else call() }

    /** Return in the name of a new project goes on to the words. Where the name will not do it stays, and the sentence says why; and an address is cloned. */
    fun nameDone() {
        when (view.says.step) {
            null -> call()
            StartStep.Clone -> cloneIt()
            else -> hint()
        }
    }

    // What became of a press on the button.

    /** The clone that the page was seen waiting for. */
    private var awaited: Coming? = null

    /** The computers told something new. Where the clone that the page waits for has come, the page goes over to its project; and where it did not come, that is told by what is
     * returned, for what was written for it to be brought back. */
    fun follow(): Coming? {
        val aim = draft.aim as? StartAim.Repository
        val on = draft.computer
        if (aim == null || on == null) return null.also { awaited = null }
        view.coming?.let {
            awaited = it
            return null
        }
        val awaited = awaited ?: return null
        val site = world.site(on)?.takeIf { it.reached } ?: return null
        world.projectAt(on, awaited.folder)?.let {
            this.awaited = null
            made(on, it, StartNote.Cloned)
            return null
        }
        return site.listing.coming.firstOrNull { it.id == awaited.id && it.state == Coming.State.Failed }?.also { this.awaited = null }
    }

    /** The clone goes on, into this [folder]: that one is what the page waits for, whatever is there meanwhile. */
    fun cloning(folder: String) {
        val aim = draft.aim as? StartAim.Repository ?: return
        draft.choose(aim.copy(put = StartPut(folder.over, folder.leaf), failed = "", detail = ""), draft.computer)
        note = null
    }

    /** A person stopped it: that it did not come is no news. */
    fun stopped() { awaited = null }

    /** What was missing is there: the page stands on it, with [note]. */
    fun made(on: String, item: WorkspaceInfo, note: StartNote) {
        if (draft.aim is StartAim.New) drafts.kept.used(StartKind.New)
        draft.came(item, on, view.leads)
        this.note = note
    }

    /** Something starts, and what the page did before is no longer what there is to say. */
    fun quiet() { note = null }
}
