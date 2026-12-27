package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.OwnRepository
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.WorkspaceInfo

/* The one list behind the name on the page of new work, and what it means to begin on another computer: as values, by what is typed. */

/** What the list is asked for: all that work can begin in, a repository to clone, or the computer that has the folder which is to be opened. */
internal enum class StartIn { All, Clone, Which }

internal enum class StartGroup { Folders, Hub, Address, There, Which }

/** What a row says at its end. */
internal sealed interface StartSide {
    data object Cloning : StartSide
    data object Off : StartSide
    data object Archived : StartSide
    /** Which folder it is in, where a computer has two of one name; and the server of an address. */
    data class Plain(val words: String) : StartSide
    data object Public : StartSide
    data object Private : StartSide
    /** Other computers that have it. */
    data class Also(val computer: String, val more: Int) : StartSide
}

internal data class StartItem(
    val key: String,
    val name: String,
    /** Null for a computer. */
    val thing: StartThing?,
    val tile: StartTile? = null,
    /** The owner of a repository, said before its name. */
    val owner: String = "",
    val group: StartGroup? = null,
    /** Which computer it is on, where that is another than the page is for, or another has one of its name. */
    val computer: String? = null,
    val side: StartSide? = null,
    val chosen: Boolean = false,
    val enabled: Boolean = true,
)

/** What stands under the list. */
internal enum class StartWay { New, Named, SignIn, All, Open, Clone }

/** The list by what is typed in it: [find]. [turns]: for a conversation, which stays on its computer; only that one's are listed then. */
internal class StartList(private val view: StartView, private val find: String, private val within: StartIn = StartIn.All, private val turns: Boolean = false) {
    private val world = view.world
    private val on = view.there?.id.orEmpty()
    /** The computer the page is for, by its name. */
    val there: String = view.there?.name.orEmpty()
    val many get() = world.many
    /** What is looked for. */
    val text = find.trim()
    private val search = ClientSearch(find)
    private val typed = find.isNotBlank()
    /** The computer that asks GitHub: the one the page is for where somebody is signed in there, else another one of the same person. */
    val hub: String? = (listOfNotNull(view.there) + world.sites).firstOrNull { it.reached && !it.places?.github.isNullOrEmpty() }?.id
    private val sites = if (turns) listOfNotNull(view.there) else world.sites

    /** An address that was typed or pasted: then the list has nothing else. */
    val address: RepositoryPlace? = if (turns || within == StartIn.Which) null else RepositoryPlace.sought(find)

    private fun fits(vararg words: String) = search.score(words.joinToString(" ")) != null
    private val shown: List<Pair<StartThere, WorkspaceInfo>> = sites.flatMap { site -> site.listing.primaries().filter { it.folder == it.root || site.listing.workspaces.none { row -> row.folder == it.root } }.map { site to it } }

    /** The computer beside a name, where that is not the one the page is for, or not alone in having one of that name. */
    private fun beside(site: StartThere, name: String) = site.name.takeIf {
        world.many && !turns && (site.id != on || shown.any { (other, row) -> other.id != site.id && row.project.equals(name, true) } ||
            sites.any { other -> other.id != site.id && other.places?.folders?.any { it.name.equals(name, true) } == true })
    }

    val rows: List<StartItem> = when {
        within == StartIn.Which -> world.sites.filter { fits(it.name) }.map { StartItem("on:" + it.id, it.name, null, group = StartGroup.Which, side = StartSide.Off.takeIf { _ -> !it.reached }, enabled = it.reached) }
        address != null -> listOf(StartItem("address", address.name, StartThing.Repository(StartAim.Repository(address, text)), owner = address.owner + "/", group = StartGroup.Address, side = StartSide.Plain(address.server)))
        else -> (if (within == StartIn.Clone) emptyList() else projects() + folders()) + if (turns) emptyList() else repositories()
    }

    /** One's projects of all computers, by when one last wrote there. */
    private fun projects(): List<StartItem> {
        val all = shown.filter { (site, row) -> (if (row.archived) typed else true) && fits(row.project, site.name) }.map { (site, row) ->
            val twin = shown.any { (other, one) -> other.id == site.id && one.root != row.root && one.project.equals(row.project, true) }
            val side = when {
                !site.reached -> StartSide.Off
                row.archived -> StartSide.Archived
                twin -> StartSide.Plain(abbreviate(row.root.over))
                else -> null
            }
            site.wrote(row.root) to StartItem("in:${site.id}:${row.root}", row.project, StartThing.Project(site.id, row.root), StartTile.Project(row), computer = beside(site, row.project), side = side,
                chosen = view.aim == null && view.now.source?.root == row.root && site.id == on, group = StartGroup.There.takeIf { turns })
        }
        val coming = if (turns) emptyList() else sites.flatMap { site ->
            site.listing.coming.filter { it.state != Coming.State.Failed && fits(it.title, site.name) }.mapNotNull { one ->
                val thing = StartWorld.thing(site.id, one) ?: return@mapNotNull null
                (one.since ?: 0) to StartItem("coming:${site.id}:${one.id}", one.title, thing, StartTile.Soon(one.title), computer = beside(site, one.title), side = StartSide.Cloning,
                    chosen = view.coming?.id == one.id && site.id == on)
            }
        }
        return (all + coming).sortedByDescending { it.first }.map { it.second }
    }

    /** Folders of the computers that are no project yet: once something is typed, or where there is no project at all. */
    private fun folders(): List<StartItem> {
        if (!typed && (turns || shown.isNotEmpty())) return emptyList()
        return sites.filter { it.reached }.flatMap { site ->
            val all = site.places?.folders.orEmpty()
            all.filter { one -> fits(one.name, site.name) && site.listing.primary(one.folder) == null }.take(MOST).map { one ->
                StartItem("folder:${site.id}:${one.folder}", one.name, StartThing.Folder(site.id, one.folder, one.git, one.origin), group = StartGroup.Folders, computer = beside(site, one.name),
                    side = StartSide.Plain(abbreviate(one.folder.over)).takeIf { _ -> all.any { it.folder != one.folder && it.name.equals(one.name, true) } || shown.any { (other, row) -> other.id == site.id && row.project.equals(one.name, true) } },
                    chosen = (view.aim as? StartAim.Folder)?.folder == one.folder && site.id == on)
            }
        }
    }

    /** The person's own on GitHub that are not on the computer the page is for. What is typed is looked for in what was read before; only where a repository is asked for GitHub
     * looks for the words itself, and what it finds comes after. */
    private fun repositories(): List<StartItem> {
        if (!typed && within != StartIn.Clone) return emptyList()
        val own = (view.there?.repositories ?: world.sites.firstNotNullOfOrNull { it.repositories })?.repositories.orEmpty()
        val more = if (within == StartIn.Clone && typed && hub != null) world.answers.found(hub, text) else emptyList()
        fun row(one: OwnRepository): StartItem {
            val also = world.sites.filter { it.id != on && world.has(one.place, it.id) != null }
            return StartItem("repository:" + one.name.lowercase(), one.place.name, StartThing.Repository(StartAim.Repository(one.place)), owner = one.place.owner + "/", group = StartGroup.Hub,
                side = when {
                    also.isNotEmpty() -> StartSide.Also(also.first().name, also.size - 1)
                    one.closed -> StartSide.Private
                    else -> StartSide.Public
                })
        }
        return (own.filter { fits(it.name) }.take(MOST) + more).filter { world.has(it.place, on) == null && world.coming(it.place, on, null) == null }.map(::row).distinctBy { it.key }
    }

    /** Nobody is signed in to GitHub on any computer that could tell. */
    val signedOut: Boolean get() = world.sites.none { it.repositories != null } && view.there?.places.let { it != null && it.github.isNullOrEmpty() }

    /** Nothing fits what is typed. */
    val nothing get() = typed && rows.isEmpty()
    /** The computers that could not be asked. */
    val silent: List<String> get() = if (turns) emptyList() else world.sites.filter { !it.reached }.map { it.name }

    val ways: List<StartWay> get() = when {
        turns -> listOf(StartWay.Open)
        within == StartIn.Which -> listOf(StartWay.All)
        within == StartIn.Clone -> listOfNotNull(StartWay.Named.takeIf { nothing && !isAddress(find) }, StartWay.SignIn.takeIf { signedOut }, StartWay.All)
        else -> listOfNotNull(StartWay.New.takeIf { !typed && rows.isEmpty() }, StartWay.Named.takeIf { nothing && !isAddress(find) }, StartWay.Open, StartWay.Clone)
    }

    private companion object {
        /** So many of one kind at most: more letters bring what is not among them. */
        const val MOST = 60
    }
}

/** What stands in the list for the letters that are typed. What comes late, as from a computer that takes its time, joins below it: no row moves under a finger, and Return takes the one
 * that was first in sight. */
internal class StartStands {
    private var text: String? = null
    private var keys = emptyList<String>()

    fun rows(list: StartList): List<StartItem> {
        val found = list.rows.associateBy { it.key }
        val stood = if (text == list.text) keys.mapNotNull(found::get) else emptyList()
        val before = stood.mapTo(HashSet()) { it.key }
        return (stood + found.values.filter { it.key !in before }).also { rows ->
            text = list.text
            keys = rows.map { it.key }
        }
    }
}

/** What a person begins in on the first day, where there is no project yet: the folders in which their agents have worked, of the computer the page is for, else of the first that has some. */
internal fun StartView.worked(): Pair<StartThere, List<StartItem>>? = (listOfNotNull(there) + world.sites).filter { it.reached }.firstNotNullOfOrNull { site ->
    val all = site.places?.worked.orEmpty().filter { site.listing.primary(it.folder) == null }
    all.take(FIRST).map { one ->
        StartItem("folder:${site.id}:${one.folder}", one.name, StartThing.Folder(site.id, one.folder, one.git, one.origin), group = StartGroup.Folders,
            side = StartSide.Plain(abbreviate(one.folder.over)).takeIf { all.any { it.folder != one.folder && it.name.equals(one.name, true) } })
    }.ifEmpty { null }?.let { site to it }
}
/** So many of them are offered. */
private const val FIRST = 4

/** What it means to begin on a computer. */
internal sealed interface StartMeans {
    /** It is there, in this folder; [fork]: as a repository of its own that was forked from the one that is chosen. */
    data class There(val folder: String, val fork: String = "") : StartMeans
    /** New projects go there. */
    data class Usual(val folder: String) : StartMeans
    data object Clone : StartMeans
    data object NotThereClone : StartMeans
    data object NotThere : StartMeans
    data object Off : StartMeans
}

/** A computer in the menu of the page. */
internal class StartOn(val id: String, val name: String, val means: StartMeans?, val chosen: Boolean, val enabled: Boolean,
    /** What is gone to there; null: the page only changes its computer. */
    val thing: StartThing? = null)

/** Every computer with what choosing it means for what the page is on. */
internal fun StartView.computers(): List<StartOn> {
    val aim = aim
    val on = there?.id
    fun plain(site: StartThere, means: StartMeans?) = listOf(StartOn(site.id, site.name, if (site.reached) means else StartMeans.Off, site.id == on, site.reached))
    val source = now.source
    // The repository of what is chosen, "" where it is none.
    val origin = when (aim) {
        null -> source?.let { world.project(on, it.root)?.origin ?: it.origin } ?: return world.sites.flatMap { plain(it, null) }
        is StartAim.New -> return world.sites.flatMap { plain(it, it.places?.usual?.let(StartMeans::Usual)) }
        is StartAim.Loose -> return world.sites.flatMap { plain(it, null) }
        is StartAim.Folder -> aim.origin
        is StartAim.Repository -> aim.place.origin
        is StartAim.Lost -> ""
    }
    val place = RepositoryPlace.of(origin)
    return world.sites.flatMap { site ->
        val here = site.id == on
        if (!site.reached) return@flatMap listOf(StartOn(site.id, site.name, StartMeans.Off, here, false))
        // What is chosen is where it is.
        if (here && (aim == null || aim is StartAim.Folder)) return@flatMap listOf(StartOn(site.id, site.name, folder?.let { StartMeans.There(it) }, true, true, folder?.let { thing(site.id, it) }))
        if (aim is StartAim.Lost) return@flatMap listOf(if (site.id == aim.from.computer) StartOn(site.id, site.name, StartMeans.There(aim.from.root), false, true, StartThing.Project(site.id, aim.from.root))
            else StartOn(site.id, site.name, StartMeans.NotThere, here, true))
        val copies = place?.let { world.copies(it, site.id) }.orEmpty()
        val own = copies.map { StartOn(site.id, site.name, StartMeans.There(it.folder, it.fork), false, true, it.thing) }
        val clone = StartOn(site.id, site.name, if (here) StartMeans.Clone else if (place != null) StartMeans.NotThereClone else StartMeans.NotThere, here, true)
        // One's own fork is another repository: the one that is chosen can be cloned beside it.
        if (own.isEmpty() || here || copies.all { it.fork.isNotEmpty() }) own + clone else own
    }
}

/** The folders of its computer that work without a project is offered in, by the menu of the half for another one: the one with one's projects, Downloads, Desktop and Documents, those that
 * are there; and one that was chosen elsewhere. */
internal fun StartView.general(): List<String> {
    val all = there?.places?.let { it.general.filter { one -> one != it.home } }.orEmpty()
    return all + listOfNotNull((aim as? StartAim.Loose)?.folder).filter { it !in all }
}

private fun StartView.thing(computer: String, folder: String): StartThing = (aim as? StartAim.Folder)?.let { StartThing.Folder(computer, folder, it.git, it.origin) } ?: StartThing.Project(computer, folder)

/** The folders that a new one can go into, by the menu of its path: where new ones go there, where this one goes, and where the last ones went. */
internal fun StartView.places(): List<String> = listOfNotNull(there?.places?.usual, put?.first).plus(there?.places?.last.orEmpty()).distinct()
