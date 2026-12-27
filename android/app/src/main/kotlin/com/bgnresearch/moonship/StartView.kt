package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.Checked
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.ComingNow
import com.bgnresearch.moonship.bridge.FolderName
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.LeftBehind
import com.bgnresearch.moonship.bridge.Looked
import com.bgnresearch.moonship.bridge.OwnRepository
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.TurnLook
import com.bgnresearch.moonship.bridge.TurnTo
import com.bgnresearch.moonship.bridge.WorkspaceInfo

/* What the page of new work shows at one moment, of all that was chosen on it and all that the computers told: what it is for and where that is, the one sentence, and what the
 * button does. It knows no screen and asks nobody. */

/** What computers answered as the page asked them: null, or nothing, as long as they did not. */
internal interface StartAnswers {
    /** What stands at a repository's address, asked by the computer that would clone it. */
    fun looked(computer: String, place: RepositoryPlace): Looked? = null
    fun checked(computer: String, folder: String): Checked? = null
    /** What another computer would not get of a project. */
    fun left(computer: String, root: String): LeftBehind? = null
    /** What GitHub itself found for the words typed where a repository is looked for. */
    fun found(computer: String, words: String): List<OwnRepository> = emptyList()
    /** How far a clone is. */
    fun coming(computer: String, id: String): ComingNow? = null
    /** That one was asked to stop. */
    fun stops(computer: String, id: String): Boolean = false

    companion object { val None = object : StartAnswers {} }
}

/** A folder that has a repository, on one computer. */
internal data class StartCopy(val thing: StartThing, val folder: String,
    /** Whose repository it is where it knows the one that is asked for only as where it was forked from. */
    val fork: String = "")

/** What is in the way of a folder that is to be made; [thing]: what can be gone to instead. */
internal class StartTaken(val thing: StartThing?)

/** The computers of this phone with all that they have to begin in. */
internal class StartWorld(val sites: List<StartThere>, val answers: StartAnswers = StartAnswers.None) {
    val many get() = sites.size > 1

    fun site(id: String?): StartThere? = sites.firstOrNull { it.id == id }

    /** The computer that [draft] is for: where that one is on this phone no more, or none was named, another one, for the page always shows where the work goes. */
    fun of(draft: StartDraft): StartThere? = site(draft.computer) ?: sites.firstOrNull { it.reached } ?: sites.firstOrNull()

    /** What a computer is called where several could be meant: with one alone nobody asks which. */
    fun named(id: String?): String? = site(id)?.name?.takeIf { many }

    fun usual(computer: String?): String? = site(computer)?.places?.usual

    fun project(computer: String?, root: String): WorkspaceInfo? = site(computer)?.listing?.primary(root)

    /** The computer the person last wrote on, of those that can be reached: a phone is none of them itself. Null where none tells. */
    val written: String? get() = sites.filter { it.reached || it.trying }.maxByOrNull { it.written }?.takeIf { it.written > 0 }?.id

    /** The project new work begins in where none is named, with its computer: the one in front on [computer], else of the first that has one. */
    fun first(computer: String?): Pair<String?, WorkspaceInfo?> =
        (listOfNotNull(site(computer)) + sites).firstNotNullOfOrNull { site -> site.first()?.let { site.id to it } } ?: (computer to null)

    /** The project whose own folder this is. */
    fun projectAt(computer: String?, folder: String): WorkspaceInfo? = site(computer)?.listing?.workspaces?.firstOrNull { it.id.isNotEmpty() && it.folder == it.root && it.folder == folder }

    /** Where a repository is on a [computer]: by its address with the server and the owner in it, never by its name. Where no folder is of that very one it is those that were
     * forked from it. */
    fun copies(place: RepositoryPlace, computer: String): List<StartCopy> {
        val site = site(computer) ?: return emptyList()
        val projects = site.listing.primaries().filter { it.folder == it.root && !it.gone && !it.missing }
        fun all(of: (origin: String, remotes: List<String>) -> Boolean, fork: Boolean = false): List<StartCopy> =
            projects.filter { of(it.origin, it.remotes) }.map { StartCopy(StartThing.Project(computer, it.root), it.root, if (fork) shown(it.origin) else "") } +
                site.places?.folders.orEmpty().filter { one -> of(one.origin, one.remotes) && projects.none { it.root == one.folder } }
                    .map { StartCopy(StartThing.Folder(computer, it.folder, it.git, it.origin), it.folder, if (fork) shown(it.origin) else "") }
        return all({ origin, _ -> RepositoryPlace.same(origin, place.origin) }).ifEmpty { all({ _, remotes -> remotes.any { RepositoryPlace.same(it, place.origin) } }, fork = true) }
    }

    /** The very repository, on a [computer]. */
    fun has(place: RepositoryPlace, computer: String): StartThing? = copies(place, computer).firstOrNull { it.fork.isEmpty() }?.thing

    private fun shown(origin: String) = RepositoryPlace.of(origin)?.shown ?: origin

    /** The clone of a repository that is on its way to a [computer]; into [folder], where another copy than the first is meant. */
    fun coming(place: RepositoryPlace, computer: String, folder: String?): Coming? =
        site(computer)?.listing?.coming?.firstOrNull { it.state != Coming.State.Failed && of(it, place) && (folder == null || it.folder == folder) }

    private fun of(coming: Coming, place: RepositoryPlace) = RepositoryPlace.same((RepositoryPlace.pasted(coming.address) ?: RepositoryPlace.of(coming.address))?.origin.orEmpty(), place.origin)

    /** What stands at a [folder] of a [computer]: as that said of the very folder, else as its lists have it, whether its letters are capital or small. */
    fun taken(computer: String?, folder: String): StartTaken? {
        val site = site(computer) ?: return null
        val checked = answers.checked(site.id, folder)
        if (checked != null) return when (checked.taken) {
            Checked.Taken.No -> null
            Checked.Taken.Project -> StartTaken((site.listing.workspaces.firstOrNull { it.id == checked.project }?.root ?: site.listing.primary(folder)?.root)?.let { StartThing.Project(site.id, it) })
            Checked.Taken.Folder -> StartTaken(folder(site, folder) ?: StartThing.Folder(site.id, folder))
            Checked.Taken.File -> StartTaken(null)
        }
        site.listing.workspaces.firstOrNull { it.folder == it.root && it.folder.equals(folder, true) }?.let { return StartTaken(StartThing.Project(site.id, it.root)) }
        site.listing.coming.firstOrNull { it.state != Coming.State.Failed && it.folder.equals(folder, true) }?.let { return StartTaken(thing(site.id, it)) }
        return folder(site, folder)?.let(::StartTaken)
    }

    private fun folder(site: StartThere, folder: String): StartThing.Folder? =
        site.places?.folders?.firstOrNull { it.folder.equals(folder, true) }?.let { StartThing.Folder(site.id, it.folder, it.git, it.origin) }

    /** A project or a folder of a [name] on a [computer], whoever's it is: that is all a new project asks about. */
    fun called(name: String, computer: String): StartThing? {
        val site = site(computer) ?: return null
        fun String.its() = equals(name, true) || FolderName.of(this).equals(name, true)
        return site.listing.primaries().firstOrNull { it.folder == it.root && (it.project.its() || it.root.substringAfterLast('/').equals(name, true)) }?.let { StartThing.Project(computer, it.root) }
            ?: site.places?.folders?.firstOrNull { it.name.equals(name, true) }?.let { StartThing.Folder(computer, it.folder, it.git, it.origin) }
    }

    /** The repository of what a computer has, "" where it has none. */
    fun origin(thing: StartThing): String = when (thing) {
        is StartThing.Project -> project(thing.computer, thing.root)?.origin.orEmpty()
        is StartThing.Folder -> thing.origin
        is StartThing.Repository -> thing.aim.place.origin
    }

    companion object {
        /** A clone on its way as what it is chosen by. */
        fun thing(computer: String, coming: Coming): StartThing? = (RepositoryPlace.pasted(coming.address) ?: RepositoryPlace.of(coming.address))?.let { place ->
            StartThing.Repository(StartAim.Repository(place, put = StartPut(coming.folder.over, coming.folder.leaf)), computer)
        }
    }
}

/** The folder over a path, and what it is called in that one. */
internal val String.over get() = substringBeforeLast('/', "").ifEmpty { "/" }
internal val String.leaf get() = substringAfterLast('/')
internal fun inFolder(over: String, leaf: String) = if (over == "/") "/$leaf" else "$over/$leaf"

/** Whether a name is none, as it is an address: `://` or `git@` is never in a name. */
internal fun isAddress(text: String) = "://" in text || "git@" in text || RepositoryPlace.pasted(text) != null

/** The sign beside what is chosen: that of a project of the list, letters in a dashed edge for what is not there yet, else what kind of thing it is. */
internal sealed interface StartTile {
    data class Project(val row: WorkspaceInfo) : StartTile
    /** A folder that is there, by its name: a project takes the same letters and colour. */
    data class Folder(val name: String) : StartTile
    data class Soon(val name: String) : StartTile
    data object Computer : StartTile
    data object Nothing : StartTile
    data object New : StartTile
}

/** The folder the work goes in as its line shows it: [over] can be chosen for what is made there, and [rest] is what it is called in that one, "" while it has no name; without it
 * [rest] is the whole path. */
internal data class StartWhere(val over: String?, val rest: String)

/** The two places work can go where it is no project of the list, or the only one there is; and for a conversation that becomes a project a folder of its own, or a new one. */
internal enum class StartRoom { Folder, Branch, Home, Other, Own, Fresh }

internal class StartView(val draft: StartDraft, val world: StartWorld, /** Who does it on the computer chosen, and where in a project of its list. */ val now: StartNow,
    /** What the page did last with what it is on. */ private val note: StartNote? = null,
    /** The conversation that goes on in it, where the page is for one. */ val turn: StartTurn? = null) {
    val there get() = now.there
    /** Its computer is on this phone no more: what was chosen there is nowhere else. */
    private val strange = draft.computer != null && now.there != null && draft.computer != now.there.id
    val aim = draft.aim?.let { aim -> if (strange && (aim is StartAim.New || aim is StartAim.Repository)) aim.elsewhere() else aim }
    val kind get() = draft.kind
    private val on get() = there?.id.orEmpty()
    private val typed = draft.name.text.toString()
    /** The folder of the conversation itself that becomes the project, as it is. */
    val own: TurnLook.Own? = turn?.own?.takeIf { aim is StartAim.New }
    /** Neither that one nor a new one is chosen. A name that is written is for a new one. */
    val neither: Boolean = turn?.neither == true && aim is StartAim.New && typed.isBlank()

    /** What stands at the repository's address, once its computer has told. */
    val looked: Looked? = (aim as? StartAim.Repository)?.let { world.answers.looked(on, it.place) }

    /** Where what is not there yet goes: the folder over it, and what it is called there; without that while nothing is typed. */
    val put: Pair<String, String?>? = when (val aim = aim) {
        is StartAim.New -> (aim.put.parent ?: world.usual(on))?.takeIf { own == null && !neither }?.let { it to if (isAddress(typed)) null else aim.put.leaf ?: FolderName.of(typed) }
        is StartAim.Repository -> place(aim)
        else -> null
    }

    /** The folder the work goes in: of a repository and of a new project the one that is made for it. */
    val folder: String? = when (val aim = aim) {
        is StartAim.New, is StartAim.Repository -> own?.folder ?: put?.let { (over, leaf) -> leaf?.let { inFolder(over, it) } }
        is StartAim.Folder -> aim.folder
        is StartAim.Loose -> aim.folder ?: there?.places?.home
        is StartAim.Lost -> null
        null -> now.source?.root
    }

    /** What its line shows of that. None beside a sentence that is about an address: no name was typed yet. */
    val where: StartWhere? get() = if (says.address) null else put?.takeIf { coming == null }?.let { (over, leaf) -> StartWhere(over, leaf.orEmpty()) } ?: folder?.let { StartWhere(null, it) }

    /** The repository is on its way there. */
    val coming: Coming? = (aim as? StartAim.Repository)?.let { world.coming(it.place, on, folder.takeIf { _ -> it.put.own }) }
    private val far: ComingNow? = coming?.let { world.answers.coming(on, it.id) }

    /** What it is called. */
    val name: String = when (val aim = aim) {
        null -> now.source?.project.orEmpty()
        is StartAim.New -> own?.name ?: typed
        is StartAim.Folder -> aim.name
        is StartAim.Repository -> aim.place.name
        is StartAim.Lost -> aim.name
        is StartAim.Loose -> there?.name.orEmpty()
    }

    val tile: StartTile = when (aim) {
        null -> now.source?.let(StartTile::Project) ?: StartTile.Nothing
        is StartAim.New -> if (own != null) StartTile.Folder(name) else if (typed.isBlank() || isAddress(typed)) StartTile.New else StartTile.Soon(typed.trim())
        is StartAim.Folder -> StartTile.Folder(name)
        is StartAim.Repository, is StartAim.Lost -> StartTile.Soon(name)
        is StartAim.Loose -> StartTile.Computer
    }

    val says: StartSays = say()

    /** Something is written, or it goes in a Terminal, which needs no words: then the agent starts too. */
    private val starts: Boolean get() = !draft.empty || now.agent.isEmpty() || (if (now.lacks) draft.chat == false else !now.chat)

    val verb: StartVerb get() = if (turn != null) (if (aim == null) StartVerb.Move else StartVerb.Turn) else when (aim) {
        is StartAim.New -> if (starts) StartVerb.CreateAndStart else StartVerb.Create
        // What is on its way already is only waited for.
        is StartAim.Repository -> if (coming != null) StartVerb.Start else if (starts) StartVerb.CloneAndStart else StartVerb.Clone
        is StartAim.Folder -> if (starts) StartVerb.AddAndStart else StartVerb.Add
        else -> StartVerb.Start
    }

    /** What the button leads to while something is missing: null where it does what it says. */
    val step: StartStep? get() = says.step ?: StartStep.Agent.takeIf { now.lacks && verb.starts }

    /** The button waits for what its computer has to tell first. */
    val waits: Boolean get() = there?.let { there ->
        there.reached && says.step == null && (!now.known || draft.reading.isNotEmpty() ||
            there.listing.begins && there.places == null && (aim is StartAim.New && own == null || aim is StartAim.Repository || aim is StartAim.Loose))
    } == true

    /** A press on it does what it says. A chat in what is there already begins with words. */
    val ready: Boolean get() = step == null && !waits && there?.opening != true && !now.holds && turn?.look?.can != false && (verb != StartVerb.Start || !(now.chat && now.asks && draft.empty))

    /** Nothing is offered to choose where it goes in there. */
    val whole: Boolean get() = when (val aim = aim) {
        null -> now.source == null || now.away
        is StartAim.New -> turn?.beside == null
        is StartAim.Lost -> true
        is StartAim.Repository -> looked?.closed == true || looked?.state == Looked.State.NoGit || coming?.terminal != null
        else -> false
    }

    /** The one of those places that is chosen: a new branch where one is, and where the project's work goes on one by itself. */
    val room: StartRoom get() = when (val aim = aim) {
        null -> if (now.place == StartPlace.Folder || now.place == StartPlace.Row) StartRoom.Folder else StartRoom.Branch
        is StartAim.Loose -> if (aim.folder == null) StartRoom.Home else StartRoom.Other
        is StartAim.New -> if (own != null) StartRoom.Own else StartRoom.Fresh
        else -> if (StartRoom.Branch !in rooms || draft.place == null || draft.place == StartPlace.Folder) StartRoom.Folder else StartRoom.Branch
    }
    /** Both of the places there are to choose from, for what is no project of the list; none where there is one alone. */
    val rooms: List<StartRoom> get() = when (val aim = aim) {
        is StartAim.Loose -> listOf(StartRoom.Home, StartRoom.Other)
        // A conversation goes on in the folder itself.
        is StartAim.Folder -> if (aim.git && turn == null) listOf(StartRoom.Folder, StartRoom.Branch) else emptyList()
        is StartAim.Repository -> if (whole || hollow) emptyList() else listOf(StartRoom.Folder, StartRoom.Branch)
        else -> emptyList()
    }
    /** The repository has no commit yet, and so nothing a branch could start from. */
    val hollow: Boolean get() = looked?.state == Looked.State.Empty
    /** The branch or the pull request that the address leads to: what its computer found of it, once that looked, and never the words behind it. */
    val leads: StartAbout? get() = (aim as? StartAim.Repository)?.let { StartAbout.of(it.place) }?.found(looked)

    /** The places it can go, as their card shows them: both where there are two to choose from, else the only one with why there is no other. None while that is not to be chosen, as
     * where it is made anew or its project is not there. */
    fun halves(say: StartWords): List<StartHalf> {
        if (whole) return emptyList()
        val chosen = room
        fun half(kind: StartHalf.Kind, title: String, says: List<String>, room: StartRoom, more: Boolean = false) =
            StartHalf(kind, title, StartHalf.Says.Plain(says), chosen == room, alone = false, more = more && chosen == room)
        fun half(kind: StartHalf.Kind, title: String, says: String, room: StartRoom, more: Boolean = false) = half(kind, title, listOf(says), room, more)
        fun alone(says: String) = listOf(StartHalf(StartHalf.Kind.Folder, say.folder, StartHalf.Says.Plain(says)))
        return when (val aim = aim) {
            // A conversation has no words that a branch could be named after, and which one that starts from is the project's.
            null -> now.halves(say).let { all -> if (turn == null) all else all.map { half ->
                half.copy(more = false, says = when (val told = half.says) {
                    is StartHalf.Says.Branch -> StartHalf.Says.Plain(say.unnamed(told.from))
                    is StartHalf.Says.Each -> StartHalf.Says.Plain(say.unnamedEach(told.from))
                    else -> told
                })
            } }
            is StartAim.Loose -> {
                val other = aim.folder
                listOf(half(StartHalf.Kind.Home, say.home, say.homeAbout, StartRoom.Home),
                    half(StartHalf.Kind.Other, other?.let { visibleText(it.leaf) } ?: say.another, other?.let { visibleText(abbreviate(it)) } ?: say.anotherAbout(there?.places?.usual?.let(::abbreviate)), StartRoom.Other, more = true))
            }
            is StartAim.Folder -> if (turn != null) emptyList() else if (!aim.git) alone(say.plain) else {
                val busy = say.busy(there?.atWork(aim.folder).orEmpty())
                listOf(half(StartHalf.Kind.Folder, say.folder, say.folder(null, null), StartRoom.Folder).let { if (busy == null) it else it.copy(says = StartHalf.Says.Busy(busy)) },
                    half(StartHalf.Kind.Branch, say.branch, if (chosen == StartRoom.Branch) listOf(say.unnamed(null)) else say.branchWays(null), StartRoom.Branch))
            }
            is StartAim.Repository -> if (hollow) alone(say.hollow) else {
                val leads = leads
                val branch = (leads?.branch?.ifEmpty { null } ?: looked?.main?.ifEmpty { null })?.let(::visibleText)
                listOf(half(StartHalf.Kind.Folder, say.folder, say.cloned(visibleText(aim.place.shown).takeIf { aim.from != null }, branch), StartRoom.Folder),
                    half(StartHalf.Kind.Branch, say.branch, say.fresh(leads?.pull?.let(say::pull) ?: branch, chosen == StartRoom.Branch), StartRoom.Branch))
            }
            is StartAim.New -> turn?.beside?.let { one ->
                val how = if (one.works) say.worksNow else say.madeHere
                val more = turn.look.own.size - 1
                listOf(half(StartHalf.Kind.Own, visibleText(one.name), if (more == 0) how else say.more(how, more), StartRoom.Own),
                    half(StartHalf.Kind.Fresh, say.newFolder, say.newAbout(there?.places?.git != false), StartRoom.Fresh)).map { if (neither) it.copy(chosen = false) else it }
            }.orEmpty()
            is StartAim.Lost -> emptyList()
        }
    }

    /** What the button asks of the computer, and [by] which device; null while something is missing. Of a project of the list it is what a start always was, but for a branch
     * or a pull request that its computer has to fetch first. */
    fun order(by: String): StartOrder? {
        if (step != null || turn != null) return null
        val place = if (room == StartRoom.Branch) LastStart.Place.Branch else LastStart.Place.Folder
        val order = when (val aim = aim) {
            null -> fetched() ?: return now.order()
            is StartAim.Loose -> return folder?.let { now.order(null, it, it.leaf) }
            is StartAim.New -> BeginOrder(BeginOrder.Kind.New, folder ?: return null, title = typed.trim().ifEmpty { folder.leaf }, place = LastStart.Place.Folder)
            is StartAim.Folder -> BeginOrder(BeginOrder.Kind.Add, aim.folder, place = place)
            is StartAim.Repository -> BeginOrder(BeginOrder.Kind.Clone, coming?.folder ?: folder ?: return null, address = aim.address, branch = leads?.branch.orEmpty(),
                pull = leads?.pull, place = place, from = aim.from?.let { from ->
                    world.site(from.computer)?.let { BeginOrder.From(it.name, from.root, world.answers.left(it.id, from.root)?.secrets.orEmpty()) }
                })
            is StartAim.Lost -> return null
        }
        val start = now.order(order, null, name.trim().ifEmpty { order.folder.leaf }) ?: return null
        // A clone that goes on already gets its start; without one there is nothing to ask for.
        val first = if (verb.starts) start.first(by) else if (coming != null) return null else null
        return now.order(order.copy(start = first), null, start.source.project)
    }

    // A conversation goes on in it.

    /** What becomes of that conversation in what is chosen: its agent is only touched where that is another folder than its own. */
    val goes: TurnLook.Goes get() {
        val look = turn?.look ?: return TurnLook.Goes.Stays
        val folder = when (aim) {
            null -> (now.row ?: now.home)?.takeIf { room == StartRoom.Folder }?.folder
            is StartAim.New -> own?.folder
            else -> folder
        }
        return folder?.let(look::goes) ?: look.goes
    }

    /** What the button asks for it; null while something is missing. */
    fun turns(): TurnTo? {
        if (turn == null || step != null) return null
        return when (val aim = aim) {
            is StartAim.New -> own?.let { TurnTo.Own(it.folder) } ?: folder?.let { TurnTo.New(it, typed.trim()) }
            is StartAim.Folder -> TurnTo.Own(aim.folder)
            null -> {
                val project = now.source?.let { there?.listing?.primary(it.root) ?: it } ?: return null
                if (room == StartRoom.Branch) TurnTo.Branch(project.id) else TurnTo.Project(project.id, now.row?.id.orEmpty())
            }
            else -> null
        }
    }

    /** The project has no such branch yet, or it is a pull request's: its computer brings that, and nothing else, into the folder it has. */
    private fun fetched(): BeginOrder? {
        val source = now.source ?: return null
        val about = now.about ?: return null
        val origin = world.project(on, source.root)?.origin?.ifEmpty { null } ?: return null
        if (about.pull == null && now.branches?.bases?.named(about.branch) != null) return null
        return BeginOrder(BeginOrder.Kind.Clone, source.root, address = "https://$origin.git", branch = about.branch.takeIf { about.pull == null }.orEmpty(), pull = about.pull, place = LastStart.Place.Branch)
    }

    private fun place(aim: StartAim.Repository): Pair<String, String?>? {
        val put = aim.put
        if (put.parent == null) looked?.folder?.takeIf { it.isNotEmpty() }?.let { return it.over to (put.leaf ?: it.leaf) }
        val leaf = put.leaf ?: aim.place.name
        put.parent?.let { return it to leaf }
        val usual = world.usual(on) ?: return null
        // Another one of its name goes into a folder of its owner.
        val other = world.has(aim.place, on) == null && world.taken(on, inFolder(usual, leaf))?.let { taken -> taken.thing?.let { RepositoryPlace.same(world.origin(it), aim.place.origin) } != true } == true
        return (if (other) inFolder(usual, aim.place.owner) else usual) to leaf
    }

    /** It is known how the computer gets Git: else that is the person's to do. */
    private val installs get() = there?.places?.gitInstall?.isNotEmpty() == true

    /** The address its repository was typed by: that stands in the list again, to be mended there. */
    val address: String get() = (aim as? StartAim.Repository)?.typed.orEmpty()
    /** What Git or a server said behind the sentence. */
    val detail: String get() = (aim as? StartAim.Repository)?.let { aim -> if (aim.failed.isNotEmpty()) aim.detail else looked?.takeIf { it.closed }?.why }.orEmpty()

    // In this order: what stops the start, what one has already, what is so of it.
    private fun say(): StartSays {
        val there = there ?: return StartSays(step = StartStep.Choose)
        val chosen = aim != null || now.source != null
        if (strange && aim is StartAim.Folder) return StartSays(StartSentence.Left(name, null), step = StartStep.Choose)
        if (strange) (aim as? StartAim.Loose)?.folder?.let { return StartSays(StartSentence.LeftFolder(it.leaf), step = StartStep.ChangeFolder) }
        if (there.trying) return StartSays(StartSentence.Connecting, step = StartStep.Connecting)
        if (chosen && !there.reached) return StartSays(StartSentence.Off, step = StartStep.Connect, bad = true)
        if (turn != null) return turn(turn, there)
        if (there.older && needs) return StartSays(StartSentence.Older(there.name), step = StartStep.Update)
        return when (val aim = aim) {
            null -> project(there)
            is StartAim.Folder -> StartSays(StartSentence.NotAdded)
            is StartAim.Lost -> {
                val from = world.site(aim.from.computer)
                // Where the computer it is on is on this phone no more, that one can do nothing for it, and has no name to be said by.
                if (from == null || from.reached) StartSays(StartSentence.Nowhere, if (from != null && aim.git) listOf(StartAct.Publish) else emptyList(), StartStep.FindFolder)
                else StartSays(StartSentence.NowhereAndOff(from.name, aim.name), step = StartStep.FindFolder)
            }
            is StartAim.Repository -> repository(aim, there)
            is StartAim.New -> new(there)
            is StartAim.Loose -> aim.folder?.let { world.projectAt(there.id, it) }?.let {
                StartSays(StartSentence.IsProject(it.project), step = StartStep.SwitchTo, to = StartThing.Project(there.id, it.root))
            } ?: StartSays(StartSentence.Loose)
        }
    }

    /** What there is to say of where a conversation goes on; and where its agent begins anew there, what is in the way of that or ends with it. */
    private fun turn(turn: StartTurn, there: StartThere): StartSays {
        val look = turn.look
        if (there.known && !there.listing.turns) return StartSays(StartSentence.Older(there.name), step = StartStep.Update)
        if (!look.can) return StartSays(StartSentence.NotNow(look.waits))
        val says = when (aim) {
            is StartAim.New -> if (neither) StartSays(step = StartStep.Half) else own?.let { StartSays(if (it.works) StartSentence.WorksThere else StartSentence.MadeThere) } ?: new(there)
            is StartAim.Folder -> StartSays(StartSentence.NotAddedAsItIs)
            else -> if (now.source == null) StartSays(step = StartStep.Choose) else project(there).let { if (it.step == null) StartSays(StartSentence.GoesThere) else it }
        }
        if (says.step != null || goes == TurnLook.Goes.Stays) return says
        if (look.prompt.isNotBlank()) return StartSays(StartSentence.Unsent, step = StartStep.Terminal)
        return if (look.ends.isEmpty() || says.sentence == null) says else says.copy(sentence = StartSentence.Ends(says.sentence, look.ends))
    }

    /** Only a computer of now can do it: in a project of its list one of before starts as it always did, and a Terminal opens in any folder. */
    private val needs get() = when (aim) {
        null, is StartAim.Folder -> false
        is StartAim.New, is StartAim.Repository, is StartAim.Lost -> true
        is StartAim.Loose -> now.agent.isNotEmpty()
    }

    private fun project(there: StartThere): StartSays {
        val source = now.source ?: return StartSays(
            StartSentence.NothingFound(there.name).takeIf { now.known && world.sites.none { it.listing.workspaces.isNotEmpty() || it.places == null && it.listing.begins || it.places?.worked?.isNotEmpty() == true } },
            step = StartStep.Choose)
        if (now.gone) return StartSays(StartSentence.Left(source.project, there.name.takeIf { draft.computer == there.id }), step = StartStep.Choose)
        if (now.away) return StartSays(StartSentence.Gone, step = StartStep.Find, bad = true)
        return StartSays(note?.let(StartSentence::Did))
    }

    private fun repository(aim: StartAim.Repository, there: StartThere): StartSays {
        coming?.let { coming ->
            if (coming.terminal != null) return StartSays(StartSentence.StillCloning(aim.place.name), step = StartStep.GoTo)
            val state = far?.state ?: coming.state
            if (state == Coming.State.Stopping || world.answers.stops(there.id, coming.id)) return StartSays(StartSentence.Stopping)
            val waits = far?.waits.orEmpty()
            return StartSays(if (waits.isEmpty()) StartSentence.Cloning else StartSentence.Waiting(waits), listOf(StartAct.Stop), percent = far?.percent.takeIf { waits.isEmpty() })
        }
        if (aim.failed.isNotEmpty()) return StartSays(StartSentence.Failed(aim.failed), listOf(StartAct.Details).takeIf { aim.detail.isNotEmpty() }.orEmpty(), bad = true)
        val looked = looked
        if (looked?.state == Looked.State.NoGit || there.places?.git == false) return StartSays(StartSentence.NoGit(there.name), step = if (installs) StartStep.InstallGit else StartStep.TryAgain, bad = true)
        if (looked?.closed == true) return StartSays(StartSentence.Unreadable(there.name, aim.place.shown), listOf(StartAct.Details).takeIf { looked.why.isNotEmpty() }.orEmpty(),
            if (looked.sign == Looked.Sign.GitHub) StartStep.SignIn else StartStep.TryAgain, bad = true)
        if (!aim.put.own) world.has(aim.place, there.id)?.let { return StartSays(StartSentence.Has(world.named(there.id)), step = StartStep.SwitchTo, to = it) }
        if (folder?.let { world.taken(there.id, it) } != null) return StartSays(StartSentence.FolderTaken, step = StartStep.ChangeFolder)
        folder?.let { unwritable(there, it) }?.let { return it }
        if (hollow) return StartSays(StartSentence.Hollow(aim.place.shown))
        if (looked?.lacks == true && StartAbout.of(aim.place) != null) return StartSays(StartSentence.Lacks(looked.why))
        aim.from?.let { from ->
            // One that is on this phone no more has no name to say it by.
            val other = world.site(from.computer) ?: return@let
            if (!other.reached) return StartSays(StartSentence.Unpushed(other.name))
            world.answers.left(from.computer, from.root)?.takeIf { !it.nothing }?.let { return StartSays(StartSentence.Stays(it, other.name), listOf(StartAct.AlreadyThere)) }
        }
        return StartSays(StartSentence.From(aim.place.shown, leads?.branch?.ifEmpty { null }, leads?.pull))
    }

    private fun new(there: StartThere): StartSays {
        // A conversation stays on its computer, and nothing is brought for it.
        if (isAddress(typed)) return if (turn == null && RepositoryPlace.pasted(typed) != null) StartSays(StartSentence.Repository, step = StartStep.Clone, address = true)
            else StartSays(StartSentence.Address, step = StartStep.Name, address = true)
        val git = there.places?.git != false
        val checked = folder?.let { world.answers.checked(there.id, it) }
        val made = StartSentence.New(git, checked?.makes?.firstOrNull(), checked?.inside?.ifEmpty { null }, turn?.look?.loose.orEmpty(), turn?.look?.now.orEmpty())
        val install = if (git || !installs || turn != null) emptyList() else listOf(StartAct.InstallGit)
        val leaf = put?.second ?: FolderName.of(typed)
        if (leaf == null) return StartSays(if (typed.isBlank()) made else StartSentence.Unnamed, if (typed.isBlank()) install else emptyList(), StartStep.Name)
        val folder = folder ?: return StartSays(made, install)
        world.taken(there.id, folder)?.let { taken ->
            return StartSays(StartSentence.Taken(world.named(there.id)), listOfNotNull(taken.thing?.let(StartAct::SwitchTo)), StartStep.ChangeName)
        }
        unwritable(there, folder)?.let { return it }
        val name = FolderName.of(typed) ?: leaf
        if (turn == null) for (other in world.sites) if (other.id != there.id && other.reached) world.called(name, other.id)?.let { thing ->
            val clone = StartAct.CloneHere(thing, there.name).takeIf { world.origin(thing).isNotEmpty() }
            return StartSays(StartSentence.Elsewhere(other.name), listOfNotNull(StartAct.SwitchTo(thing), clone))
        }
        return StartSays(made, install)
    }

    /** Nobody but the computer's owner can write where it would go. */
    private fun unwritable(there: StartThere, folder: String): StartSays? =
        StartSays(StartSentence.Unwritable(folder.over), step = StartStep.ChangeFolder, bad = true).takeIf { world.answers.checked(there.id, folder)?.writes == false }
}
