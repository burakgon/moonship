package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.ComingNow
import com.bgnresearch.moonship.bridge.FoundFolder
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.LeftBehind
import com.bgnresearch.moonship.bridge.Looked
import com.bgnresearch.moonship.bridge.OwnRepositories
import com.bgnresearch.moonship.bridge.OwnRepository
import com.bgnresearch.moonship.bridge.Places
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.SecretFile
import com.bgnresearch.moonship.bridge.TurnLook
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.nio.file.Files
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue

/** A computer that is made up, with its projects and what else is there. */
internal class MadeUp(val id: String, val name: String, val home: String) {
    val rows = ArrayList<WorkspaceInfo>()
    val folders = ArrayList<FoundFolder>()
    val coming = ArrayList<Coming>()
    val wrote = HashMap<String, Long>()
    /** When its person last wrote anywhere on it; 0: it does not tell. */
    var written = 0L
    /** All that was written for a clone, by its id, the first words first. */
    val said = HashMap<String, MutableList<String>>()
    val orders = HashMap<String, BeginOrder>()
    var front: WorkspaceInfo? = null
    var reached = true
    var trying = false
    var begins = true
    var git = true
    /** The line that puts Git there, where one is known. */
    var install = ""
    var github: String? = "ada"
    var repositories: OwnRepositories? = null
    var profiles = listOf(AgentProfile("claude", "claude", "Claude Code"), AgentProfile("codex", "codex", "Codex"))
    val usual = "$home/Developer"

    fun project(name: String, origin: String = "", git: Boolean = true, at: String = "$usual/$name", branch: String = "main") =
        WorkspaceInfo(at.removePrefix("/").replace('/', '-'), name, at, name, at, if (git) branch else "", emptyList(), git, origin = origin).also {
            rows.add(it)
            wrote[at] = 0
            folders.removeAll { one -> one.folder == at }
        }

    fun row(name: String) = rows.first { it.project == name }

    fun there() = StartThere(id, name, ProjectListing(rows.toList(), listOf("claude", "codex"), true, true, listOf("claude", "codex"), listOf("claude"), false, profiles,
        LastStart("claude", LastStart.Place.Folder, always = "claude"), coming = coming.toList(), begins = begins, turns = begins), reached = reached, front = front, trying = trying,
        places = if (begins && reached) Places(home, usual, last = emptyList(), general = listOf(usual, "$home/Downloads", "$home/Desktop"), git = git, gitInstall = install, github = github, folders = folders.toList()) else null,
        repositories = repositories, wrote = { wrote[it] ?: 0 }, written = written)
}

/** The page of new work, walked as a person would: what is typed, chosen and pressed goes in, and what is made, cloned and begun is what those computers do. */
internal class Walk(one: Boolean = false) : StartAnswers {
    val studio = MadeUp("studio", "Studio", "/Users/ada").apply {
        for ((at, name) in listOf("orbit", "atlas", "ferry").withIndex()) project(name, "github.com/ada/$name").also { wrote[it.root] = 900L - at * 100 }
        project("notes", git = false).also { wrote[it.root] = 500 }
        folders += FoundFolder("$usual/kiln", "github.com/ada/kiln", agents = listOf("claude"), last = 90)
        folders += FoundFolder("$usual/heart", "github.com/ada/heart", agents = listOf("claude"), last = 80)
        folders += FoundFolder("$usual/clips", git = false)
        front = rows[0]
    }
    val bench = MadeUp("bench", "workbench", "/home/ada").apply {
        project("lantern", "github.com/ada/lantern").also { wrote[it.root] = 950 }
        project("arena", "github.com/ada/arena").also { wrote[it.root] = 300 }
        project("harbor", "github.com/ada/harbor").also { wrote[it.root] = 260 }
    }
    val laptop = MadeUp("laptop", "laptop", "/Users/ada").apply {
        project("harbor-hq", "github.com/ada/harbor-hq").also { wrote[it.root] = 250 }
        project("harbor-docs", "github.com/ada/harbor-docs").also { wrote[it.root] = 240 }
    }
    val mini = MadeUp("mini", "mini", "/Users/ada")
    val computers = if (one) mutableListOf(studio) else mutableListOf(studio, bench, laptop, mini)
    private val own = OwnRepositories("ada", listOf("orbit", "atlas", "lantern", "arena", "kite", "kite-docs", "glider").map { OwnRepository("ada/$it", closed = it == "glider") })

    private val folder = Files.createTempDirectory("new-work").toFile().apply { deleteOnExit() }
    val shelf = object : StartShelf {
        override var rows: String? = null
        override var kinds: String? = null
        override suspend fun settle() {}
    }
    var drafts = StartDrafts(shelf, folder, CoroutineScope(Dispatchers.Unconfined))
    lateinit var page: StartPage
    /** What was begun last, with its agent at work there. */
    var began: StartOrder? = null
    /** What stands at a repository's address, where that is not simply open. */
    val stands = HashMap<String, Looked>()
    val behind = hashMapOf("/Users/ada/Developer/orbit" to LeftBehind(2, 5, listOf(SecretFile(".env", 212))), "/home/ada/Developer/lantern" to LeftBehind(0, 0, listOf(SecretFile(".env", 80))))
    private var made = 0
    private var loose: Pair<MadeUp, String>? = null
    private val told = StartTells(NewTabTest.english, Locale.ENGLISH)

    init {
        for (one in computers) one.repositories = own
        new()
    }

    override fun looked(computer: String, place: RepositoryPlace) = stands["$computer:${place.origin}"] ?: stands[place.origin]
    override fun left(computer: String, root: String) = behind[root]?.takeIf { computers.first { it.id == computer }.reached }
    override fun coming(computer: String, id: String) = ComingNow(Coming.State.Cloning, 43, "")

    private fun on(id: String?) = computers.first { it.id == id }
    private fun world() = StartWorld(computers.map { it.there() }, this)
    val view get() = page.view
    val draft get() = page.draft

    /** "+", on the page or anywhere else. */
    fun new() {
        val front = loose
        page = StartPage(drafts, drafts.next(world(), front?.first?.id ?: computers.firstOrNull { it.front != null }?.id ?: computers[0].id, front?.second), ::world).apply { call() }
        branches()
    }

    /** The app is ended by the system, and opened again. */
    fun again() {
        drafts.keep()
        drafts = StartDrafts(shelf, folder, CoroutineScope(Dispatchers.Unconfined))
        new()
    }

    /** The page is left with what is on it, for a row of the list: the project of that one, with the words that wait there. */
    fun row(name: String, on: MadeUp = studio) {
        drafts.left(draft)
        val row = on.row(name)
        val next = drafts.waiting(on.id, row.root) ?: drafts.begin()
        next.choose(row, on.id)
        page = StartPage(drafts, next, ::world)
        branches()
    }

    /** "+" on the row of No Project of a computer. */
    fun loose(on: MadeUp = studio) {
        drafts.left(draft)
        val next = drafts.loose(on.id) ?: drafts.begin().apply { choose(StartAim.Loose(), on.id) }
        page = StartPage(drafts, next, ::world)
    }

    /** The page on which a conversation of a computer goes on in a project, which tells of it what [look] says; [pressed] is a folder it made that led here. Whether that is one still. */
    fun turn(look: TurnLook, on: MadeUp = studio, pressed: String? = null): Boolean {
        val passing = StartDrafts(object : StartShelf {
            override var rows: String? = null
            override var kinds: String? = null
            override suspend fun settle() {}
        }, Files.createTempDirectory("turn").toFile().apply { deleteOnExit() }, CoroutineScope(Dispatchers.Unconfined))
        page = StartPage(passing, passing.begin(), ::world)
        draft.choose(StartAim.New(), on.id)
        return page.turns(look, pressed).also { branches() }
    }
    /** What the button asks for a conversation; null where it leads to what is missing. */
    val turns get() = view.turns()

    fun words(text: String) = draft.write(text)
    fun name(text: String) = draft.name.edit { replace(0, length, text) }
    val words get() = draft.words
    val name get() = draft.name.text.toString()

    // What stands on it.

    /** What it is for, on which computer and where. */
    fun stands(what: String, on: String, where: String) = assertEquals(Triple(what, on, where), Triple(view.name, view.there?.name, where()))
    fun where(): String = view.where?.let { at -> (at.over?.let { abbreviate(it) + " / " } ?: "") + if (view.room == StartRoom.Home) at.rest else abbreviate(at.rest) } ?: ""
    fun says(): String? = view.says.sentence?.let(told::say)
    fun acts() = view.says.acts.map(told::say)
    fun says(sentence: String?, vararg acts: String) = assertEquals(sentence to acts.toList(), says() to acts())
    /** The button does what it says: with "…" before its name where it only leads to what is missing. */
    fun button(): String = view.step?.let { "… " + told(it.words) } ?: told(view.verb.words)
    fun button(name: String) = assertEquals(name, button())
    private fun told(id: Int) = NewTabTest.english(id, emptyArray())
    /** Where the keys went last: to the words, to the name, or nowhere since [mark]. */
    val keys: String get() {
        val now = page.calls to page.nameCalls
        return when {
            now.second != at.second && now.first == at.first -> "name"
            now.first != at.first && now.second == at.second -> "words"
            now == at -> "stay"
            else -> "both"
        }.also { at = now }
    }
    private var at = 0 to 0
    fun mark() { at = page.calls to page.nameCalls }

    /** The places it can go, each with what it means for the files there; the one that is chosen has a sign before it. */
    fun halves(): List<String> = view.halves(StartWords(NewTabTest.english, Locale.ENGLISH)).map { half ->
        (if (half.chosen && !half.alone) "✓ " else "") + half.title + ": " + when (val says = half.says) { is StartHalf.Says.Plain -> says.words; is StartHalf.Says.Busy -> says.words; is StartHalf.Says.Branch -> "a branch from ${says.from}"; is StartHalf.Says.Each -> says.from.first() }
    }

    /** A computer is taken off this phone. */
    fun forget(one: MadeUp) { computers.remove(one) }

    // What is done on it.

    /** A word beside the sentence. */
    fun act(name: String) {
        val act = view.says.acts.firstOrNull { told.say(it) == name } ?: throw AssertionError("no “$name” beside “${says()}”")
        if (act == StartAct.Stop) return stop()
        page.act(act)
        branches()
    }

    /** The button, or Return in the words: what is to be opened for it, or null. */
    fun press(): StartStep? {
        val view = view
        view.step?.let { step -> return page.step(step).also { branches() } }
        assertTrue("the button does nothing: ${says()}", view.ready)
        val order = view.order("Pixel") ?: throw AssertionError("nothing is asked for")
        page.quiet()
        carry(order)
        return null
    }

    /** What the list shows for what is typed in it. */
    fun list(find: String = "", within: StartIn = StartIn.All) = StartList(view, find, within)
    /** The first row for what is typed is chosen, or that of a [name]. */
    fun choose(find: String, within: StartIn = StartIn.All, name: String? = null) {
        val list = list(find, within)
        val row = list.rows.firstOrNull { name == null || it.name == name } ?: throw AssertionError("nothing found for “$find”")
        page.pick(row.thing!!)
        branches()
    }

    /** A row of the list is chosen, whatever was typed in it. */
    fun pick(thing: StartThing) {
        page.pick(thing)
        branches()
    }

    /** The computer is chosen in the page's menu: [clone] where its repository is meant and not the folder that is there. */
    fun computer(on: MadeUp, clone: Boolean = false) {
        val rows = view.computers().filter { it.id == on.id }
        page.computer(rows.firstOrNull { !clone || it.thing == null } ?: throw AssertionError("not among the computers"))
        branches()
    }

    /** What the menu says of a computer. */
    fun means(on: MadeUp) = view.computers().filter { it.id == on.id }.map { it.means }

    fun kind(kind: StartKind) {
        page.kind(kind)
        branches()
    }

    /** The branches of the project the page is on, as its computer reads them. */
    private fun branches() {
        val now = page.now
        val source = now.source?.takeIf { it.git } ?: return
        page.branches = StartBranches(now.there!!.id, source.id, source.root, listOf(BranchBase("0".repeat(64), "main", "Default branch", "d277d5201")))
    }

    // What the computers do.

    private fun carry(order: StartOrder) {
        val on = on(order.computer)
        val begin = order.begin
        if (begin == null) return begins(order, on)
        fun note(note: StartNote, row: WorkspaceInfo) = if (begin.start == null) page.made(on.id, row, note).also { branches() } else begins(order, on, row)
        when (begin.kind) {
            BeginOrder.Kind.New -> {
                assertNull("nothing is in the way", on.rows.firstOrNull { it.root == begin.folder })
                note(if (on.git) StartNote.Made else StartNote.MadePlain, on.project(begin.title, git = on.git, at = begin.folder))
            }
            BeginOrder.Kind.Add -> on.folders.first { it.folder == begin.folder }.let { found -> note(StartNote.Added, on.project(found.name, found.origin, found.git, found.folder)) }
            BeginOrder.Kind.Clone -> clone(order, begin, on)
        }
    }

    private fun clone(order: StartOrder, begin: BeginOrder, on: MadeUp) {
        on.rows.firstOrNull { it.root == begin.folder }?.let { return begins(order, on, it) }
        val place = RepositoryPlace.pasted(begin.address)!!
        val before = on.coming.firstOrNull { it.folder == begin.folder && it.state != Coming.State.Failed }
        val id = before?.id ?: "c${++made}"
        val coming = Coming(id, "$id$made", begin.folder, begin.folder.leaf, place.origin, if (begin.start == null) null else ++made, Coming.State.Cloning, words = begin.start != null)
        on.coming.remove(before)
        on.coming.add(coming)
        on.orders[id] = begin
        on.said[id] = listOfNotNull(begin.start?.words?.ifEmpty { null }).toMutableList()
        if (begin.start == null) page.cloning(begin.folder) else begins(order, on)
        page.follow()
    }

    private fun begins(order: StartOrder, on: MadeUp, row: WorkspaceInfo? = order.source.takeIf { order.begin == null && order.loose == null }) {
        began = order
        if (order.begin?.kind == BeginOrder.Kind.New) drafts.kept.used(StartKind.New)
        if (order.loose != null) drafts.kept.used(StartKind.None)
        loose = order.loose?.let { on to it }
        for (one in computers) one.front = null
        on.front = row ?: on.rows.firstOrNull()
        val draft = draft
        drafts.end(draft)
    }

    /** The clone stands in its folder now. */
    fun arrives(on: MadeUp = studio) {
        val coming = on.coming.removeAt(0)
        on.project(coming.title, coming.address, at = coming.folder)
        drafts.listed(on.id, on.there().listing)
        page.follow()
        branches()
    }

    /** The clone does not come, or was stopped: its page comes back. */
    fun fails(on: MadeUp = studio, why: String = "", detail: String = "") {
        val coming = on.coming.removeAt(0).copy(state = Coming.State.Failed, why = why, detail = detail)
        val back = drafts.back(page, coming, ComingNow(Coming.State.Failed, null, "", why, detail, on.orders[coming.id], on.said[coming.id].orEmpty()), world(), on.id)!!
        if (back.page == null) {
            page.show(back)
            branches()
        }
    }

    private fun stop() {
        on(draft.computer).coming.clear()
        page.stopped()
    }
}
