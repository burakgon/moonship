package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.BaseList
import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.OwnRepositories
import com.bgnresearch.moonship.bridge.Places
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.RepositoryBase
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONObject

/** A computer as new work sees it, at one moment. */
internal class StartThere(
    val id: String,
    val name: String,
    /** Of one that is away: as it last told it. */
    val listing: ProjectListing = ProjectListing(emptyList()),
    /** It has told its projects. */
    val known: Boolean = true,
    /** It is reached and does what it is asked. */
    val reached: Boolean = true,
    /** The workspace in front there. */
    val front: WorkspaceInfo? = null,
    /** This phone starts agents as chats. */
    val chats: Boolean = true,
    /** The agent this phone started there last: for a computer that tells no default. */
    val last: String? = null,
    val reading: (AgentProfile) -> PlanReading? = { null },
    val standIn: (AgentProfile) -> StandIn? = { null },
    val models: Map<String, List<AgentModel>> = emptyMap(),
    val atWork: (String) -> List<Worker> = { emptyList() },
    val open: (WorkspaceInfo) -> List<Plain> = { emptyList() },
    /** A tab is being opened there. */
    val opening: Boolean = false,
    /** It is being reached now. */
    val trying: Boolean = false,
    /** Where work can go there; null while that is not known, and on a computer that does not tell it. */
    val places: Places? = null,
    /** The repositories the person has on GitHub, as that computer tells them. */
    val repositories: OwnRepositories? = null,
    /** When the person last wrote in the project of a folder, in seconds by this phone's clock: 0 where that is not known. */
    val wrote: (String) -> Long = { 0 },
    /** When they last wrote anywhere on it, also in no project. */
    val written: Long = 0,
) {
    /** It is reached, and does not know starts that make, clone or add their project first. */
    val older get() = reached && known && !listing.begins
    /** The agents of a computer of before profiles. */
    val installed: List<String> get() = (if (listing.workspaceTasks) listing.taskAgents else listing.agents).filter { AgentProgram.named(it) != null }
    val agents get() = listing.profiles?.isNotEmpty() ?: installed.isNotEmpty()
    fun canChat(program: AgentProgram?) = program != null && program.chatName in listing.chatAgents

    /** New work can be started in any project; on a computer of before 0.16 only in one that is in Git. */
    fun canStart(item: WorkspaceInfo) = item.git || listing.sharedWorkspaces

    /** The project new work begins with where none is named: the one in front, else the one the person last wrote in; one that was put away last of all. */
    fun first(): WorkspaceInfo? = (listOfNotNull(front?.let { listing.primary(it.root) }) + listing.primaries().sortedWith(compareBy({ it.archived }, { -wrote(it.root) })))
        .firstOrNull { !known || canStart(it) }
}

/** The row a project goes by: that of its own folder, else its first. */
internal fun ProjectListing.primary(root: String): WorkspaceInfo? =
    workspaces.filter { it.root == root && it.id.isNotEmpty() }.let { rows -> rows.firstOrNull { it.folder == root } ?: rows.firstOrNull() }

internal fun ProjectListing.primaries(): List<WorkspaceInfo> = workspaces.map { it.root }.distinct().mapNotNull(::primary)

/** A workspace as the computer lists it now: the same one, else its project's own. */
internal fun ProjectListing.now(item: WorkspaceInfo): WorkspaceInfo? = same(item) ?: primary(item.root)

/** A project's branches as its page read them: none where it has no commit yet. */
internal data class StartBranches(
    val computer: String,
    /** The workspace they were read of. */
    val source: String,
    val root: String,
    val bases: List<BranchBase>,
    /** How many files in its own folder are not committed; null until the computer has told. */
    val changed: Int? = null,
    /** How it names a new branch; null until the computer has told. */
    val naming: BranchNaming? = null,
    /** The repositories of a project that has several, as a new branch would start in each: [bases] are those of the first that gets one. */
    val repositories: List<RepositoryBase> = emptyList(),
    /** What lies beside them in a folder without Git: what goes along into the folder of new work, and what is too large for that. */
    val loose: List<String> = emptyList(),
    val large: List<String> = emptyList(),
) {
    /** As they were read of [source] on a [computer]. */
    constructor(computer: String, source: WorkspaceInfo, read: BaseList, changed: Int? = read.changed, naming: BranchNaming? = null) :
        this(computer, source.id, source.root, read.bases, changed, naming, read.repositories, read.loose, read.large)
}

/** The accounts whose agent's commands go without a project's variables in its Terminal, as the project's computer told: none where the project has no variables, or
 * its computer says nothing of them. */
internal data class StartWithheld(val computer: String, val root: String, val from: Set<String>) {
    companion object {
        /** Of the settings that a [computer] told of the project at [root]. */
        fun of(computer: String, root: String, settings: JSONObject): StartWithheld {
            val told = settings.optJSONArray("withheldFrom")
            return StartWithheld(computer, root, (0 until (told?.length() ?: 0)).mapNotNullTo(HashSet()) { told?.opt(it) as? String })
        }
    }
}

/** What new work would start now: what was chosen for it in [draft], and where nothing was, what the project and its computer start with. */
internal class StartNow(
    /** The computer it starts on, reached or not; null where there is none. */
    val there: StartThere?,
    private val draft: StartDraft,
    read: StartBranches? = null,
    private val told: StartWithheld? = null,
    /** It is for a conversation that goes on there: nothing is chosen for that but by the person, and it goes in the project's own folder unless they say otherwise. */
    private val turns: Boolean = false,
) {
    /** The project it starts in, as its computer lists it now. The one it last told of stands while it cannot be asked. */
    val source: WorkspaceInfo?
    /** The project something is written for is no longer on the computer, or that computer was taken away. */
    val gone: Boolean
    /** What the project starts with where nothing is chosen, as the page shows it. */
    val last: StartFound
    /** Who does it: a profile's id where the computer has profiles, else the program; "" for a Terminal only. */
    val agent: String
    val profile: AgentProfile?
    /** Who was chosen is not on this computer: nobody starts in their place. */
    val lacks: Boolean

    init {
        val listing = there?.listing
        val its = draft.computer == null || draft.computer == there?.id
        val chosen = draft.source.takeIf { its || !draft.empty }
        val listed = chosen?.takeIf { its && there != null }?.let { if (there?.known == true) listing?.now(it) else it }
        // Never another one in its place while there are words for it.
        gone = chosen != null && listed == null && !draft.empty
        source = if (draft.aim != null) null else listed ?: if (gone) chosen else there?.takeIf { !turns }?.first()
        last = draft.found?.takeIf { !draft.empty && it.computer == there?.id && it.root == source?.root } ?: there?.let { of(it, source) } ?: StartFound("", null)
        if (there == null || listing == null || !there.known) {
            agent = draft.agent.orEmpty()
            profile = null
            lacks = false
        } else {
            val profiles = listing.profiles
            val all = profiles?.map { it.id } ?: there.installed
            val offered = profiles?.filter { !it.hidden && there.reading(it)?.problem != PlanReading.Problem.SignedOut }?.map { it.id } ?: there.installed
            // An account is one computer's: elsewhere its agent stands for it.
            val chosen = draft.agent?.let { id -> id.takeIf { it.isEmpty() || it in all } ?: (offered + all).firstOrNull { it.substringBefore('@') == id.substringBefore('@') } }
            lacks = draft.agent != null && chosen == null && all.isNotEmpty()
            agent = chosen ?: draft.agent?.takeIf { lacks } ?: last.agents.firstOrNull { it.isEmpty() || it in all } ?: offered.firstOrNull() ?: all.firstOrNull().orEmpty()
            profile = profiles?.firstOrNull { it.id == agent }
        }
    }

    val known get() = there?.known == true
    private val listing get() = there?.listing
    /** The computer takes a first message for an agent. */
    val tasks get() = listing?.workspaceTasks == true
    /** The words are the first message of an agent; else they name the work. */
    val asks get() = tasks && agent.isNotEmpty()
    /** The project's own folder is not there any more. */
    val away get() = source?.let { from -> (listing?.primary(from.root) ?: from).let { it.gone || it.missing && it.folder == it.root } } == true

    // Who.

    val program: AgentProgram? get() = profile?.program ?: AgentProgram.named(agent)
    val title get() = profile?.title ?: program?.label ?: agent
    val canChat get() = there?.canChat(program) == true
    val chat get() = canChat && (draft.chat ?: last.chat)
    private fun hasModels(profile: AgentProfile) = there?.models?.get(profile.agent)?.isNotEmpty() ?: true
    val own: ModelPick get() = profile?.let { AgentStarts.own(it, hasModels(it)) } ?: ModelPick()
    private val picked get() = draft.model?.takeIf { draft.agent == agent }
    /** The model and effort the agent starts with here: the profile's own, until one is chosen for it. */
    val choice: ModelPick get() = picked ?: own
    /** The same as a person reads it; null where neither is named. */
    val model: String? get() {
        if (profile == null) return null
        val name = choice.id.ifEmpty { null }?.let { id -> there?.models?.get(profile.agent)?.firstOrNull { it.id == id }?.title ?: id }
        return listOfNotNull(name, choice.effort.ifEmpty { null }?.let(::effortName)).joinToString(" · ").ifEmpty { null }
    }
    /** Who starts in its place, as its plan is used up. */
    val standIn: StandIn? get() = profile?.let { there?.standIn(it) }
    /** The commands of its agent go without the project's variables as it starts here, and would have them in a chat. A Codex told an effort runs them by itself, and
     * has them. */
    val withheld: Boolean get() = canChat && !chat && choice.effort.isEmpty() && profile != null &&
        told != null && told.computer == there?.id && told.root == source?.root && profile.id in told.from

    // Where.

    /** The branches of the project, once they were read. */
    val branches: StartBranches? = read?.takeIf { it.computer == there?.id && it.source == source?.id }
    /** The project's repositories, where it has several, each with where a new branch would start in it now. */
    val several: StartSeveral? = source?.let { row -> branches?.let { StartSeveral.of(it, row, listing?.primary(row.root), draft.ticks, draft.place) } }
    /** The project has branches to start from: it is in Git, or its repositories are, with a commit. */
    val git get() = source?.hasGit == true && branches?.bases?.isEmpty() != true && several?.stuck != true
    /** The branch new work starts from where none is chosen. The computer marks it where another one is checked out in the project's folder; else it is that
     * one, the first it lists. */
    val defaultBase: BranchBase? get() = branches?.bases?.mainOne()
    /** It goes by its own name, wherever its newest commit is. */
    private val defaultBranch get() = defaultBase?.name?.removePrefix("origin/")
    /** The row of the project's own folder: the one new work is opened from can be a branch's, which has a folder of its own. Null where the list has the
     * project by its branches alone. */
    val home: WorkspaceInfo? get() = source?.let { from -> if (from.folder == from.root) from else listing?.primary(from.root)?.takeIf { it.folder == it.root } }
    /** The computer lets several workspaces use the project's own folder: one of before 0.16 keeps one to a folder. */
    val sharesFolder get() = listing?.sharedWorkspaces == true
    /** The Terminals open in the project's own folder that have no row in the list. */
    val open: List<Plain> get() = home?.let { there?.open(it) }.orEmpty()
    /** What the address of the project was about, as long as the new branch goes on from that. */
    val about: StartAbout? get() = draft.about?.takeIf { source != null && draft.place == StartPlace.Main }?.let { about -> branches?.bases?.let(about::among) ?: about }
    /** The work whose folder is chosen, as long as the computer has it. */
    val row: WorkspaceInfo? get() = source?.takeIf { draft.place == StartPlace.Row && draft.row?.id == it.id }
    /** As chosen here, else where the project's work goes by itself; on a computer that never said, a new branch from the default one. */
    val place: StartPlace get() {
        if (row != null) return StartPlace.Row
        if (!git) return StartPlace.Folder
        about?.let { about -> if (about.pull == null) branches?.bases?.named(about.branch)?.let { return StartPlace.From(it.name) } }
        val place = draft.place?.takeIf { it != StartPlace.Row } ?: if (turns) StartPlace.Folder else last.place ?: StartPlace.Main
        return if (place == StartPlace.Folder && !sharesFolder) StartPlace.Main else place
    }
    /** What "@" names files of, that in which its agent starts first: of the folders the work goes in, as they are, or of the branch it starts from in each. Null as long as that
     * is not known. */
    val files: List<StartFiles>? get() {
        val source = source ?: return null
        val place = place
        if (place == StartPlace.Row || place == StartPlace.Folder) {
            val folder = row ?: home ?: source
            return listOf(StartFiles(folder.id)) + folder.repositories.filter { it.id != folder.id && !it.missing }.map { StartFiles(it.id, it.at) }
        }
        several?.let { return it.files(source.id) }
        val base = (if (place is StartPlace.From) branches?.bases?.named(place.name) else defaultBase) ?: return null
        // In a folder without Git what lies beside its one repository goes along.
        val only = source.repositories.singleOrNull()?.takeIf { !source.git } ?: return listOf(StartFiles(source.id, key = base.key))
        return listOf(StartFiles(source.id), StartFiles(only.id, branches?.repositories?.singleOrNull()?.at?.ifEmpty { null } ?: only.at, base.key))
    }
    /** Who is at work in the project's own folders, and in which of its repositories where nobody is in the one that agents start in. */
    private val workers: Pair<List<Worker>, List<String>> get() {
        val there = there ?: return emptyList<Worker>() to emptyList()
        val root = source?.root ?: return emptyList<Worker>() to emptyList()
        val own = there.atWork(root)
        val all = home?.repositories.orEmpty()
        val others = all.filter { it.source != root }.map { all.short(it) to there.atWork(it.source) }.filter { it.second.isNotEmpty() }
        return own + others.flatMap { it.second } to if (own.isEmpty()) others.map { it.first } else emptyList()
    }
    /** Someone is at work in the project's own folders. */
    val busy get() = workers.first.isNotEmpty()

    /** What is checked out in the project's own folder: as told with the branches, for the list may still say what it was before. */
    private val head: Head? get() {
        val home = home ?: return null
        val first = branches?.takeIf { it.source == home.id }?.bases?.firstOrNull()
            ?: return home.on.ifEmpty { null }?.let(Head::Branch)
        return first.head
    }

    /** The same in each of several repositories that is there, by its name. */
    private val heads: List<Pair<Head?, String>> get() {
        val home = home ?: return emptyList()
        val read = several?.takeIf { branches?.source == home.id }
        return home.repositories.filterNot { it.missing }.map { one ->
            (read?.ones?.firstOrNull { it.id == one.id }?.here?.head ?: one.branch.ifEmpty { null }?.let(Head::Branch)) to home.repositories.short(one)
        }
    }

    /** Where the work can go: the project's own folder and a new branch, both always in sight. Where there is nothing to choose there is one, which says why;
     * and so is the folder of a work that is there already. */
    fun halves(say: StartWords): List<StartHalf> {
        val there = there ?: return emptyList()
        val source = source ?: return emptyList()
        row?.let { row ->
            val says = say.busy(there.atWork(row.folder))?.let(StartHalf.Says::Busy) ?: StartHalf.Says.Plain(say.work(visibleText(row.on)))
            return listOf(StartHalf(StartHalf.Kind.Work, visibleText(row.name), says))
        }
        val busy = workers.let { (who, within) -> say.busy(who, within) }
        if (!git) {
            val words = say.alone(abbreviate(source.root), source.hasGit, busy, several?.let { it.lacks.orEmpty() })
            return listOf(StartHalf(StartHalf.Kind.Folder, say.folder, if (busy == null) StartHalf.Says.Plain(words) else StartHalf.Says.Busy(words)))
        }
        val chosen = place != StartPlace.Folder
        val base = (place as? StartPlace.From)?.name ?: about?.let { it.pull?.let(say::pull) ?: it.branch } ?: defaultBranch
        val starts = several?.let { say.starts(it.taking) }
        val branch = StartHalf(StartHalf.Kind.Branch, say.branch, when {
            starts != null -> if (chosen) StartHalf.Says.Each(starts, several.taking.map { it.from }.distinct().singleOrNull()) else StartHalf.Says.Plain(say.branches(starts))
            chosen -> StartHalf.Says.Branch(base)
            else -> StartHalf.Says.Plain(say.branchWays(base))
        }, chosen, alone = !sharesFolder, more = chosen && (several != null || (branches?.bases?.size ?: 0) > 1))
        if (!sharesFolder) return listOf(branch)
        val heads = heads
        val folder = if (heads.size > 1) say.folders(heads, branches?.changed) else say.folderWays(head, branches?.changed)
        return listOf(StartHalf(StartHalf.Kind.Folder, say.folder, busy?.let(StartHalf.Says::Busy) ?: StartHalf.Says.Plain(folder), chosen = !chosen, alone = false), branch)
    }

    /** What the branch for [words] will be called: by the first name that is free there, as a start tries them. Null before a word is written, and while the
     * computer has not told how it names one. */
    fun branch(words: String): String? {
        val naming = branches?.naming?.takeIf { words.isNotBlank() } ?: return null
        val listed = listing?.workspaces.orEmpty().filter { it.root == source?.root }.mapTo(HashSet()) { it.name.lowercase() }
        val taken = branches.bases.filter { !it.remote }.mapTo(HashSet()) { it.name.lowercase() }
        val names = WorkName.tries(words, listed).mapNotNull(naming::name)
        return names.firstOrNull { it.lowercase() !in taken } ?: names.firstOrNull()
    }

    // Whether it can start.

    /** Why it cannot go as it is written: its project is gone, no agent is there to take the files, or it is more than one is started with. */
    fun stays(say: Words): String? {
        if (there == null || !known) return null
        if (gone && source != null) return if (draft.computer == there.id) say(R.string.new_work_project_gone, arrayOf(visibleText(source.project), there.name))
            else say(R.string.new_work_computer_gone, arrayOf(visibleText(source.project)))
        if (draft.files.isNotEmpty()) {
            if (agent.isEmpty()) return say(R.string.new_work_files_agent, emptyArray())
            if (older) return say(R.string.new_work_files_older, arrayOf(there.name))
        }
        if (draft.long && asks && !chat) return say(if (canChat) R.string.new_work_long_chat else R.string.new_work_long, emptyArray())
        return stuck?.let { name -> if (takesKeys) say(R.string.new_work_key_again, arrayOf(name)) else say(R.string.new_work_keys_older, arrayOf(there.name, name)) }
    }
    /** Its computer takes a key beside the first message. */
    val takesKeys get() = asks && listing?.startKeys == true
    /** The key in its words that cannot go along: this phone has it no more, or that computer takes none. */
    private val stuck: String? get() = if (!asks || known.not()) null else KeyPlace.names(draft.words).firstOrNull { !takesKeys && draft.keys.has(it) || takesKeys && !draft.keys.has(it) }
    /** Its files are what it cannot take there, for want of a newer Moonship. */
    private val older get() = !gone && (draft.files.isNotEmpty() && agent.isNotEmpty() && !tasks || stuck != null && !takesKeys)
    /** What is written cannot go as it is. */
    val holds get() = gone || draft.files.isNotEmpty() && (agent.isEmpty() || !tasks) || draft.long && asks && !chat || stuck != null

    /** It can be sent. A chat begins with words; a Terminal needs none. */
    val ready get() = there != null && there.reached && source != null && known && !holds && draft.reading.isEmpty() && !there.opening && !(chat && asks && draft.empty)

    /** The start as the computer is asked for it. */
    fun order(): StartOrder? {
        val there = there ?: return null
        val source = source ?: return null
        // Of several repositories each says for itself where its branch starts.
        val several = several?.takeIf { place != StartPlace.Folder && place != StartPlace.Row }
        val place = if (several == null) place else StartPlace.Main
        // The next work is made in the same ones as this; of what goes on from a work only where they were chosen here.
        val named = draft.ticks?.on != null || source.folder == source.root
        return order(there, if (place == StartPlace.Folder) home ?: source else source, place) {
            it.copy(source = source, place = place.takeIf { git || row != null }, ticks = several?.asked(named) ?: draft.ticks)
        }
    }

    /** The same for what is no project of the list: [begin] makes, brings or adds its folder first, and without that the work goes in the folder [loose] as it is. */
    fun order(begin: BeginOrder?, loose: String?, name: String): StartOrder? {
        val there = there ?: return null
        val folder = begin?.folder ?: loose ?: return null
        val item = WorkspaceInfo("", name, folder, name, folder, "", emptyList(), begin != null)
        return order(there, item, if (begin?.place == LastStart.Place.Branch) StartPlace.Main else StartPlace.Folder, begin, loose) { it }
    }

    private fun order(there: StartThere, item: WorkspaceInfo, place: StartPlace, begin: BeginOrder? = null, loose: String? = null, with: (StartAsk) -> StartAsk): StartOrder {
        val ask = draft.ask.copy(computer = there.id, agent = agent, model = picked, chat = if (canChat) chat else draft.chat)
        val standIn = standIn
        val starts = standIn?.profile ?: profile
        // Through the profile: the model and effort only where they were changed here, as the options of "+" say them, and only for an agent they are of.
        val choice = starts?.let { AgentStarts.choice(it, picked?.takeIf { _ -> it.program == program } ?: AgentStarts.own(it, hasModels(it)), hasModels(it)) }
        return StartOrder(item, with(ask), starts?.id ?: agent, chat && there.canChat(starts?.program ?: program), place, tasks, starts, choice.orEmpty(), standIn, begin = begin, loose = loose,
            keys = if (asks) StartKeys.of(ask.words, draft.keys) else null)
    }

    // What is said of the account.

    /** What its plan leaves, where that is to be known before a start: in words, and in short where there is no room for them. */
    fun left(say: Words, now: Long): Pair<String, String?>? {
        val reading = profile?.let { there?.reading(it) } ?: return null
        if (reading.problem == PlanReading.Problem.SignedOut) return say(R.string.not_signed_in, emptyArray()) to null
        if (PlanStanding.usedUp(reading, now) != null) return say(R.string.new_work_used_up, emptyArray()) to null
        val window = reading.shown?.takeIf { !it.usedUp && PlanWords.ink(it) == PlanInk.Waiting } ?: return null
        return say(R.string.new_work_left, arrayOf(window.left)) to say(R.string.new_work_left_short, arrayOf(window.left))
    }

    /** "Claude Code’s plan is used up until 14:30", and who starts in its place. */
    fun spent(say: Words, clock: PlanClock): String? {
        val profile = profile ?: return null
        val until = there?.reading(profile)?.let { PlanStanding.usedUp(it, clock.now) } ?: return null
        val other = standIn?.profile
        val name = other?.let(profile::beside) ?: profile.title
        val whose = other?.beside(profile)
        if (until == 0L) return if (whose == null) say(R.string.new_work_spent, arrayOf(name)) else say(R.string.new_work_spent_instead, arrayOf(name, whose))
        val time = ResetWords.at(until, clock.now * 1000, clock.zone, clock.locale, ending = false)
        return if (whose == null) say(R.string.new_work_spent_until, arrayOf(name, time)) else say(R.string.new_work_spent_until_instead, arrayOf(name, time, whose))
    }

    /** The account is not signed in there. In a Terminal the agent asks for that itself. */
    fun out(say: Words): String? = profile?.takeIf { chat }?.let { profile ->
        there?.reading(profile)?.takeIf { it.problem == PlanReading.Problem.SignedOut }?.let { PlanProblem.sentence(it, profile.program, say) }
    }

    /** What is said over the field, the first of all that could be: nothing where nothing is in the way. [away]: the computer cannot be reached. [sent]: what is written
     * went off. [slow]: the computer lets the page wait for its projects, or could not tell them, and why ([unread]). [names]: those after "@" that are no files where it goes. */
    fun claim(say: Words, clock: PlanClock, away: Boolean, sent: Boolean, slow: Boolean, unread: String?, names: List<String> = emptyList()): StartClaim? = when {
        away -> StartClaim.Net
        sent -> StartClaim.Sent
        !known -> unread?.let(StartClaim::Unread) ?: StartClaim.Waits.takeIf { slow }
        else -> draft.problem?.let(StartClaim::Failed) ?: (stays(say) ?: missed(say) ?: out(say))?.let { StartClaim.Stays(it, older) }
            ?: names.takeIf(List<String>::isNotEmpty)?.let { StartClaim.Stays(say(R.string.start_names_gone, arrayOf(it.joinToString { name -> "@" + visibleText(name) }))) } ?: spent(say, clock)?.let(StartClaim::Spent)
            ?: StartClaim.Withheld.takeIf { withheld }
    }

    /** Files that were chosen for the words and are not on this device any more. */
    private fun missed(say: Words): String? = when (draft.missing.size) {
        0 -> null
        1 -> say(R.string.new_work_file_gone, arrayOf(visibleText(draft.missing[0])))
        else -> say(R.plurals.new_work_files_gone, arrayOf(draft.missing.size))
    }

    companion object {
        /** What a project starts with where nothing is chosen. */
        private fun of(there: StartThere, source: WorkspaceInfo?): StartFound {
            val last = LastStarted.of(there.listing, source?.root)
            val place = when (last.place) {
                LastStart.Place.Folder -> StartPlace.Folder
                LastStart.Place.Branch -> StartPlace.Main
                null -> null
            }
            // One that tells no default goes by what this phone started last.
            val here = there.last.takeIf { there.listing.lastStart?.always == null }
            return StartFound(there.id, source?.root, listOfNotNull(last.profile, here), there.chats, place)
        }
    }
}

/** What the one line over the field says. */
internal sealed interface StartClaim {
    /** The computer cannot be reached: what is written waits here. */
    data object Net : StartClaim
    /** It went off, and nobody has told yet that it is there. */
    data object Sent : StartClaim
    /** The computer has not told its projects yet. */
    data object Waits : StartClaim
    /** It could not tell them. */
    data class Unread(val why: String) : StartClaim
    /** The last try did not start. */
    data class Failed(val why: String) : StartClaim
    /** Something is for the person to do before it can go, or to know of. [update]: that is to bring the computer's Moonship up to date. */
    data class Stays(val why: String, val update: Boolean = false) : StartClaim
    /** The agent's plan is used up. */
    data class Spent(val why: String) : StartClaim
    /** The agent's commands go without the project's variables. */
    data object Withheld : StartClaim
}

/** What is checked out where this is the first of all there is to start from. */
internal val BranchBase.head get() = if (name == HEAD) Head.Commit(short) else Head.Branch(name)

/** The one marked as the project's default branch, else the first, which is checked out in its folder. */
internal fun List<BranchBase>.mainOne(): BranchBase? = firstOrNull { it.main } ?: firstOrNull()

/** The branch of [name], that of the computer before one of a remote. */
internal fun List<BranchBase>.named(name: String): BranchBase? = firstOrNull { it.name == name && !it.remote } ?: firstOrNull { it.name == name }
