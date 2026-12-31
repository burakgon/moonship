package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

data class WorkspaceInfo(
    val id: String,
    val project: String,
    val root: String,
    val name: String,
    val folder: String,
    val branch: String,
    val terminals: List<Int>,
    val git: Boolean = branch.isNotEmpty() || root != folder,
    val shared: Boolean = false,
    val deletable: Boolean = false,
    /** On the row of a project's own folder (0.27): what the project was last started with. */
    val lastStart: LastStart? = null,
    /** The colour its project chose (0.29): one of [COLORS] by its place, none where it is automatic or unknown here. */
    val color: Int? = null,
    /** The letters or the emoji its project chose for its tile (0.29), up to two; "" for its name's letters. */
    val mark: String = "",
    /** Its project stands before the others in every list of its computer. */
    val pinned: Boolean = false,
    /** Its project was taken out of the lists, with all that is in it. */
    val archived: Boolean = false,
    /** Its place in the order in which the computer's workspaces were added, which it keeps wherever the list has it; none until something there was moved: they
     * are listed in that order then. */
    val added: Int? = null,
    /** Its Git repositories, where the computer tells them: there are more than one, or its folder has no Git of its own and holds some. The one that
     * agents start in comes first. A project of one repository has none here: the row alone stands for it. */
    val repositories: List<ProjectRepository> = emptyList(),
    /** A person gave it its name (0.50, and of work without a project before); else the name was made of the first words written there. */
    val named: Boolean = false,
    /** It is work without a project: a folder as it is, in no list of what the computer keeps as a project. */
    val temp: Boolean = false,
    /** Of such work: its folder is one of those that never become a project, as the home folder and Downloads. */
    val general: Boolean = false,
    /** Of such work: it has a conversation, and comes back after a restart of the computer. */
    val saved: Boolean = false,
    /** Its folder is not there now. */
    val missing: Boolean = false,
    /** On the row of a project's own folder (0.50): the repository it was cloned from, as `server/owner/name`, "" for none, */
    val origin: String = "",
    /** and the others it knows. */
    val remotes: List<String> = emptyList(),
    /** Its project's folder is not there any more. */
    val gone: Boolean = false,
    /** Folders that agents made in conversations of no project ([temp]): each could be a project. */
    val made: List<MadeThere> = emptyList(),
    /** Conversations that came here from none, as long as that can be taken back. */
    val moved: List<MovedThere> = emptyList(),
    /** Several agents were given one task at once, each in a workspace of its own: all of those have this one word, until a person chose among them (0.53). */
    val abreast: String? = null,
) {
    /** Work here has something to do with Git: its folder is a repository, or holds some. */
    val hasGit get() = git || repositories.isNotEmpty()

    /** The branch it is on: its own, and in a folder without Git the one that all of its repositories are on, but for those whose folder is gone. Empty once they
     * are on others. */
    val on: String get() = if (git) branch else repositories.filterNot { it.missing }.map { it.branch }.distinct().singleOrNull() ?: branch

    /** The same by its name for a person: of a piece of work in several repositories that are no more on one, that of the first. */
    val branchOn: String get() = on.ifEmpty { if (folder != root) repositories.firstNotNullOfOrNull { it.branch.ifEmpty { null } }.orEmpty() else "" }

    /** Every branch that something of it is on, to find it by. */
    val branches: List<String> get() = if (repositories.isEmpty()) listOf(branch) else repositories.map { it.branch }

    /** One of its [repositories] as a workspace of its own, for what is done in that one alone: with its id, its folder and its branch, and with the
     * Terminals of the row, whose agents work in all of them. That of the row's own folder is the row itself. */
    fun alone(repository: ProjectRepository): WorkspaceInfo = if (repository.id == id) this else copy(
        id = repository.id, root = repository.source, folder = repository.folder, branch = repository.branch, git = true, lastStart = null,
        repositories = emptyList(),
    )

    companion object {
        /** The project settings' colours, in the window's order (`projects::settings::COLORS`). */
        val COLORS = listOf("blue", "orange", "purple", "teal", "red", "green", "pink", "yellow")

        /** A mark as the window takes one: up to two characters as a person sees them, no control character. */
        fun markOf(text: String): String {
            if (text.isEmpty() || text.length > 64 || text.any { it.isISOControl() }) return ""
            val breaks = java.text.BreakIterator.getCharacterInstance().apply { setText(text) }
            var count = 0
            while (breaks.next() != java.text.BreakIterator.DONE) count++
            return if (count <= 2) text else ""
        }
    }
}

/** What a project, or the whole computer, was last started with (0.27): the profile, "" for a Terminal only, and for a new
 * workspace the place. Each none where the computer does not say it. */
data class LastStart(
    val profile: String? = null,
    /** On a project's row where its last new workspace was made; of the whole computer, where new work goes in a project that says none. */
    val place: Place? = null,
    /** The profile new work always opens on, "" for a Terminal only: on a project's row the one it was given, of the whole computer the one
     * that holds for all others. A computer that tells this one has settled it; one of before tells none. */
    val always: String? = null,
    /** On a project's row: where its new work always goes. */
    val alwaysPlace: Place? = null,
) {
    enum class Place {
        /** A workspace on a branch of its own. */
        Branch,
        /** In the project's folder. */
        Folder;

        internal companion object {
            fun of(word: Any?) = when (word) {
                "branch" -> Branch
                "folder" -> Folder
                else -> null
            }
        }
    }

    companion object {
        /** A word it does not know is left unread, never the list. */
        fun of(item: Any?): LastStart? {
            val json = item as? JSONObject ?: return null
            fun profile(name: String) = (json.opt(name) as? String)?.takeIf { it.isEmpty() || it.safeLabel(256) && it.none(Char::isWhitespace) }
            return LastStart(profile("profile"), Place.of(json.opt("place")), profile("always"), Place.of(json.opt("alwaysPlace")))
        }
    }
}

class ProjectListing(
    val workspaces: List<WorkspaceInfo>,
    val agents: List<String> = emptyList(),
    val sharedWorkspaces: Boolean = false,
    val workspaceTasks: Boolean = false,
    val taskAgents: List<String> = emptyList(),
    /** The agents this computer can talk with in a chat (0.18 on); none where the field is missing. */
    val chatAgents: List<String> = emptyList(),
    /** It tells of the conversations its agents keep, and resumes them (0.23 on). */
    val conversations: Boolean = false,
    /** The agents as they are set up there (0.25), in its order; none from a computer of before profiles, where agents
     * start as they always did. */
    val profiles: List<AgentProfile>? = null,
    /** The profile last started on the computer at all (0.27); none from a computer that does not note starts. */
    val lastStart: LastStart? = null,
    /** It keeps what is said of a project as a whole, its actions and settings, and takes one out of its list as a whole too. */
    val actions: Boolean = false,
    /** It keeps which projects a person pinned or archived, and tells every device of it at once. */
    val shelves: Boolean = false,
    /** It gives each workspace with a folder of its own ports of its own, and tells what has them. */
    val ports: Boolean = false,
    /** A project can have several Git repositories there, and new work a branch in each. */
    val holdsRepositories: Boolean = false,
    /** Another number than in its last answer says that something changed there about this phone, or about what it reaches through that computer ([NetworkAnswer]).
     * None from a Moonship that cannot be asked yet. */
    val network: Long? = null,
    /** What it does of itself about newer versions; none where its Moonship does nothing of itself. */
    val byItself: ByItself? = null,
    /** How what Moonship gives to its agents stands in them; none where it does not tell. */
    val setup: AgentSetup? = null,
    /** It keeps a list of MCP servers for its agents, and tells and changes it ([McpBook]). */
    val servers: Boolean = false,
    /** Work without a project, one for each folder with something open or kept there. None of it is among the [workspaces]. */
    val temps: List<WorkspaceInfo> = emptyList(),
    /** The projects on their way there. */
    val coming: List<Coming> = emptyList(),
    /** It tells of [temps]: what is in none of its lists is one it has yet to tell. */
    val tellsTemps: Boolean = false,
    /** New work can make, clone or add its project there, and go on without one (0.50). */
    val begins: Boolean = false,
    /** A conversation without a project can become one there. */
    val turns: Boolean = false,
    /** It takes a key beside the first message of new work (0.54). */
    val startKeys: Boolean = false,
) {
    /** The same list with other rows or profiles, or with what the computer answered about itself: all else it told stays. */
    fun with(workspaces: List<WorkspaceInfo> = this.workspaces, profiles: List<AgentProfile>? = this.profiles, byItself: ByItself? = this.byItself,
        setup: AgentSetup? = this.setup, temps: List<WorkspaceInfo> = this.temps) = ProjectListing(
        workspaces, agents, sharedWorkspaces, workspaceTasks, taskAgents, chatAgents, conversations, profiles, lastStart, actions, shelves,
        ports, holdsRepositories, network, byItself, setup, servers, temps, coming, tellsTemps, begins, turns, startKeys)

    val projects = workspaces.groupBy { it.root }
    private val membership = buildMap {
        for (workspace in workspaces) for (id in workspace.terminals) verify(put(id, workspace) == null)
        for (work in temps) for (id in work.terminals) putIfAbsent(id, work.copy(id = ""))
    }

    /** Those that work on the same task as [workspace], in the order they were begun, itself among them; none where it does so alone. */
    fun abreast(workspace: WorkspaceInfo): List<WorkspaceInfo> =
        workspace.abreast?.let { key -> workspaces.filter { it.abreast == key } }?.takeIf { it.size > 1 }.orEmpty()

    /** The workspace a Terminal is open in; or where that is in no project its folder, which has no id among the [workspaces]. */
    fun workspace(terminal: Int): WorkspaceInfo? = membership[terminal]

    /** The tabs that stand in one strip with [terminal], in the [order] of the computer's: all that is open in its project, on a branch or not, as they are rows
     * beside each other in the list. A folder of no project has a strip of its own. None where nothing here holds the Terminal. */
    fun strip(terminal: Int, order: List<Int>): List<Int>? = open(terminal, order) { true }

    /** Those of them in the same folder, whatever each was begun as (0.55). */
    fun folder(terminal: Int, order: List<Int>): List<Int>? = open(terminal, order) { it.folder == workspace(terminal)?.folder }

    private fun open(terminal: Int, order: List<Int>, there: (WorkspaceInfo) -> Boolean): List<Int>? {
        val here = workspace(terminal) ?: return null
        if (here.id.isEmpty() || here.temp) return here.terminals
        val all = projects[here.root].orEmpty().filter { it.id.isNotEmpty() && !it.temp && there(it) }.flatMapTo(HashSet()) { it.terminals }
        return order.filter { it in all }
    }

    /** What asks for [words] in a new tab of [workspace]. Its row names it: new work in a project's own folder shares that folder with the
     * project, and by the folder alone the tab opened in the first row that has it. A computer of before that knows a workspace by its folder,
     * and one of before profiles looks for an agent outside its PATH only where it is asked by folder. */
    fun opening(words: List<String>, workspace: WorkspaceInfo): Request =
        if (workspace.id.isEmpty() || !sharedWorkspaces || profiles == null) Request.open(words, workspace.folder)
        else Request.workspaceProgram(workspace.id, words, workspace.folder)
}

/** One request per Bridge stream. The host owns project identity and membership.
 * A shell's current working directory is never used to infer a move. */
class ProjectDirectory(private val send: suspend (Request) -> Reply) {
    companion object {
        fun validPath(path: String) = (path.startsWith('/') || path == "~" || path.startsWith("~/")) &&
            path.safeLabel(4096)
    }

    /** Older Cores end an unknown request's substream. No operation is retried. */
    suspend fun list(): ProjectListing? = try {
        call("list") { listing() }
    } catch (error: LinkException) {
        // A newer Bridge can still be attached to a pre-Projects Keeper.
        val oldKeeper = error.failure == Failure.Remote && (
            error.detail == "malformed request" ||
                error.detail == "Check the connection and update Moonship on this computer to use Projects."
            )
        if (error.failure == Failure.Ended || error.failure == Failure.Unsupported || oldKeeper) null else throw error
    }

    suspend fun add(path: String): ProjectListing {
        verify(validPath(path))
        return call("add", path) { listing() }
    }

    suspend fun open(workspace: String): Int = call("open", workspace) { terminal() }

    suspend fun forget(workspace: String): ProjectListing = call("forget", workspace) { listing() }

    suspend fun create(workspace: String, name: String) = call("create", workspace, name) { terminal() }

    /** The branches a new workspace can start from (`bases ID`). In a project with several repositories they are those of the first that gets one, or of the
     * repository that [workspace] names. */
    suspend fun bases(workspace: String): BaseList = call("bases", workspace) {
        val rows = getJSONArray("bases")
        verify(rows.length() <= 256, Failure.Overflow)
        val keys = mutableSetOf<String>()
        BaseList(List(rows.length()) { i -> rows.getJSONObject(i).base().also { verify(keys.add(it.key)) } },
            (opt("changed") as? Number)?.toInt()?.takeIf { it >= 0 }, RepositoryBase.list(this), beside("loose"), beside("large"))
    }

    /** The files of a workspace's folder, or of one repository of its project by that one's id, for a name after "@": as they are there now, or as they are on the
     * branch of a [key] that [bases] told. A computer of before refuses it as unknown ([unknownThere]). Only read. */
    suspend fun files(id: String, key: String? = null): List<String> {
        val told = reply(*listOfNotNull("files", id, key).toTypedArray())
        return withContext(Dispatchers.Default) { told.split('\n').filter { it.isNotEmpty() } }
    }

    /** One write, never repeated: `create` with a branch of its own, or `share`
     * in the project's folder (`road-0170/start/CONTRACT.md`). */
    suspend fun start(
        workspace: String, name: String, base: String?, latest: Boolean, agent: String?, task: String?,
        /** What is said with the agent (0.25): `--model M --effort E`. */
        choice: List<String> = emptyList(),
        /** With a branch in each of several repositories: each says for itself where that starts, and [base] nothing. */
        several: BranchInEach? = null,
    ): Started {
        verify(name.isEmpty() && task != null || name.safeLabel(512) && '\n' !in name)
        verify(task == null || agent != null && task.isNotBlank() && '\u0000' !in task &&
            task.encodeToByteArray().size <= TASK_LIMIT)
        val args = buildList {
            if (several != null) addAll(listOf("create", workspace, name) + several.words)
            else if (base != null) addAll(listOf("create", workspace, name, if (latest) "--latest" else "--base", base))
            else addAll(listOf("share", workspace, name))
            if (agent != null) addAll(listOf("--agent", agent) + choice)
            if (task != null) addAll(listOf("--task", task))
        }
        return call(*args.toTypedArray()) {
            Started(terminal(), optString("name", "").take(512), optString("warning", "").take(1024))
        }
    }

    /** One more [repository] of its project, by its id there, for the work of [workspace]: a branch of the same name in a folder beside its others. One write,
     * never repeated. */
    suspend fun join(workspace: String, repository: String): Joined = call("join", workspace, repository) {
        Joined(text("name").take(512), text("folder").also { verify(it.wholeFolder()) }, optString("warning", "").take(1024))
    }

    suspend fun rename(workspace: String, name: String): ProjectListing {
        verify(name.safeLabel(512) && name == name.trim())
        return call("rename", workspace, name) { listing() }
    }

    suspend fun deletion(workspace: String): Deletion = call("delete", workspace) {
        verify(text("workspace") == workspace)
        val fate = text("folder")
        verify(fate in setOf("kept", "deleted", "shared", "missing"))
        val lost = getJSONArray("lost")
        verify(lost.length() <= 100)
        Deletion(workspace, receipt(), fate, getJSONArray("terminals").length(), count("uncommitted"),
            text("branch"), count("commits"), List(lost.length()) { lost.getString(it) }, count("more"), RepositoryLoss.list(this), beside("loose"))
    }

    suspend fun delete(preview: Deletion): Kept = call("delete", preview.workspace, preview.key) {
        verify(get("deleted") == true)
        Kept(text("stash"), text("branch"), RepositoryKept.list(this))
    }

    /** What goes as the project in the folder [root] is taken out of Moonship; nothing changes by it. An older computer takes one out only while
     * nothing is open in it, and tells nothing of it before: what goes is told from its [listing] then. */
    suspend fun removal(root: String, listing: ProjectListing): Removal = try {
        call("remove", root, "--look") {
            Removal(root, receipt(), words("workspaces"), numbers("terminals"), words("settings"), if (has("variables")) count("variables") else 0)
        }
    } catch (error: LinkException) {
        if (error.failure != Failure.Remote || error.detail != Removal.UNKNOWN) throw error
        val rows = listing.projects[root].orEmpty()
        Removal(root, null, rows.map { it.id }, rows.flatMap { it.terminals }, emptyList(), 0)
    }

    /** Takes it out: the tabs of [removal] close, its rows leave the list and what was set for it is forgotten. Its folders stay as they are. Where
     * something changed there since, nothing is done ([Removal.CHANGED]). */
    suspend fun remove(removal: Removal) {
        verify(!removal.waits)
        call(*listOfNotNull("remove", removal.root, removal.key).toTypedArray()) { count("removed") }
    }

    /** Puts the project in the folder [root] before the others in every list of the computer, or takes that back. */
    suspend fun pin(root: String, on: Boolean) = holds(root, "pinned", on)

    /** Takes a project out of those lists with all that is in it, or brings it back. Nothing of it closes. */
    suspend fun archive(root: String, on: Boolean) = holds(root, "archived", on)

    /** Both are settings of the project. */
    private suspend fun holds(root: String, what: String, on: Boolean) { answer("settings", root, what, if (on) "on" else "off") }

    /** The conversations the computer's agents keep, newest first. Only read. */
    suspend fun conversations(): List<Conversation> = call("conversations") { conversations() }

    /** Those in which [words] were said, by the person or the agent, from the [from]th conversation on: the computer reads for a few seconds at most and says
     * how far it came. One of before that refuses it as unknown ([unknownThere]). Only read. */
    suspend fun said(words: String, from: Int = 0): SaidAnswer {
        val further = if (from > 0) arrayOf("--from", from.toString()) else emptyArray()
        return call("conversations", "--with", words, *further) { saidAnswer() }
    }

    /** Goes on with [conversation] in its own folder, as a chat or in a Terminal, or answers the Terminal that has it.
     * One write, never repeated: after a lost answer the list tells whether it went on. Whose it is goes along, for a copy of it in another account has the same id;
     * a computer from before 0.61 does not know those words, begins nothing by them and is asked without: it takes the one it finds first. */
    suspend fun resume(conversation: Conversation, chat: Boolean): Resumed {
        verify(!chat || conversation.chat)
        val args = listOfNotNull("resume", conversation.agent, conversation.id, "chat".takeIf { chat })
        suspend fun ask(vararg whose: String) = call(*args.toTypedArray(), *whose) { Resumed(terminal(), enabled("open")) }
        val whose = conversation.profile ?: return ask()
        return try {
            ask("through", whose)
        } catch (refused: LinkException) {
            if (refused.unknownThere) ask() else throw refused
        }
    }

    /** The ports of [workspace] that programs of its Terminals have, by the Terminal: of several the first. What runs outside Moonship is left out, and one
     * without ports of its own has none. Only read. */
    suspend fun servers(workspace: String): Map<Int, Int> = call("ports", workspace) {
        optJSONArray("inUse").objects().mapNotNull { taken ->
            val port = (taken.opt("port") as? Int)?.takeIf { it in 1..65535 } ?: return@mapNotNull null
            (taken.opt("terminal") as? Int)?.takeIf { it > 0 }?.let { it to port }
        }.groupBy({ it.first }, { it.second }).mapValues { it.value.min() }
    }

    /** A command of 0.29's whose answer the app reads member by member (actions, pull requests): the answer of version 1
     * whole, or the computer's words as a [LinkException] of [Failure.Remote]. */
    suspend fun answer(vararg args: String): JSONObject = call(*args) { this }

    internal suspend fun <T> call(vararg args: String, parse: JSONObject.() -> T): T = read(*args) {
        verify(number("version") == 1L, Failure.Unsupported)
        parse()
    }

    /** [call] for an answer that counts no version. */
    internal suspend fun <T> read(vararg args: String, parse: JSONObject.() -> T): T {
        val told = reply(*args)
        return withContext(Dispatchers.Default) {
            validated {
                val source = boundedJson(told.encodeToByteArray(), 8 * MIB) as? JSONObject
                    ?: throw LinkException(Failure.Invalid)
                source.parse()
            }
        }
    }

    private suspend fun reply(vararg args: String): String {
        val request = validated { Request.projects(args) }
        return (send(request) as? Reply.Text ?: throw LinkException(Failure.Invalid)).text
    }
}

internal fun String.wholeFolder() = startsWith('/') && safeLabel(4096)

private fun JSONObject.terminal(): Int =
    number("terminal").also { verify(it in 1..Int.MAX_VALUE.toLong()) }.toInt()

/** Where workspaces share a folder the outer list has each folder once, for the apps of before. The whole one is inside. */
private fun JSONObject.listing(): ProjectListing {
    if (!has(WHOLE)) return rows()
    val whole = opt(WHOLE) as? JSONObject ?: throw LinkException(Failure.Invalid)
    verify(!whole.has(WHOLE))
    verify(whole.number("version") == 1L, Failure.Unsupported)
    return whole.rows()
}

private const val WHOLE = "workspaceCatalog"

private fun JSONObject.rows(): ProjectListing {
    val ids = mutableSetOf<String>()
    val entries = getJSONArray("workspaces")
    verify(entries.length() <= 1024, Failure.Overflow)
    val workspaces = List(entries.length()) { entries.getJSONObject(it).row().also { row -> verify(ids.add(row.id)) } }
    // What of the work without a project does not read is left out by itself: the list of projects stands.
    val temps = (opt("temps") as? JSONArray).let { all -> List(minOf(all?.length() ?: 0, 1024)) { runCatching { all!!.getJSONObject(it).row(temp = true) }.getOrNull() } }
        .filterNotNull().filter { ids.add(it.id) }
    val tasks = enabled("workspaceTasks")
    return ProjectListing(workspaces, programs("agents"), enabled("sharedWorkspaces"), tasks,
        if (tasks) programs("taskAgents") else emptyList(), if (has("chatAgents")) programs("chatAgents") else emptyList(),
        enabled("conversations"), if (has("profiles")) AgentProfile.list(optJSONArray("profiles")) else null,
        LastStart.of(opt("lastStart")), enabled("actions"),
        // It told that by the order it kept until 0.49; since then every one does.
        opt("projectOrder") == true || opt("begin") is Int, enabled("ports"),
        opt("projectRepositories") == true, when (val told = opt("network")) { is Int -> told.toLong(); is Long -> told; else -> null }?.takeIf { it >= 0 },
        ByItself.of(optJSONObject("byItself")), AgentSetup.of(optJSONObject("agentSetup")), opt("mcpServers") == true,
        temps, Coming.list(opt("coming")), opt("tempProjects") == true || opt("temps") is JSONArray, opt("begin") is Int, opt("turns") is Int, opt("startKeys") == true)
}

/** A workspace, or work without a project ([temp]), whose name is that of its folder where nobody gave it one. */
private fun JSONObject.row(temp: Boolean = false): WorkspaceInfo {
    val id = text("id")
    verify(id.safeLabel())
    val terminals = getJSONArray("terminals")
    val root = text("root").also { verify(it.wholeFolder()) }
    val folder = text("folder").also { verify(it.wholeFolder()) }
    val branch = text("branch")
    return WorkspaceInfo(
        id, text("project"), root, text("name"), folder, branch,
        List(terminals.length()) {
            val terminal = terminals.get(it) as? Int ?: throw LinkException(Failure.Invalid)
            terminal.also { verify(it > 0) }
        },
        if (has("git")) get("git") as? Boolean ?: throw LinkException(Failure.Invalid)
        else branch.isNotEmpty() || root != folder,
        enabled("shared"), enabled("deletable"), LastStart.of(opt("lastStart")),
        (opt("color") as? String)?.let { WorkspaceInfo.COLORS.indexOf(it) }?.takeIf { it >= 0 },
        WorkspaceInfo.markOf(opt("mark") as? String ?: ""),
        opt("pinned") == true, opt("archived") == true, opt("added") as? Int,
        ProjectRepository.list(opt("repositories")), opt("named") == true, temp, temp && opt("general") == true, temp && opt("saved") == true,
        opt("missing") == true, origin("origin"), optJSONArray("remotes").origins(), opt("gone") == true,
        MadeThere.list(opt("made")), MovedThere.list(opt("moved")),
        (opt("abreast") as? String)?.takeIf { it.isNotEmpty() && it.length <= 128 },
    )
}

private fun JSONObject.programs(field: String): List<String> {
    val values = getJSONArray(field)
    verify(values.length() <= 1024, Failure.Overflow)
    return List(values.length()) { i ->
        val value = values.get(i) as? String ?: throw LinkException(Failure.Invalid)
        value.also { verify(agentName.matches(it)) }
    }.distinct()
}

private fun JSONObject.words(field: String): List<String> = getJSONArray(field).let { all ->
    List(all.length()) { all.get(it) as? String ?: throw LinkException(Failure.Invalid) }
}

/** Names of what lies beside the repositories of a folder: none where the computer tells of none. */
private fun JSONObject.beside(field: String): List<String> = if (has(field)) words(field).also { verify(it.size <= 1024, Failure.Overflow) } else emptyList()

/** A branch new work can start from. */
internal fun JSONObject.base(): BranchBase {
    val key = text("key")
    verify(key.length == 64 && key.hexId())
    return BranchBase(key, text("name").take(512), text("detail").take(96), text("short").take(12))
}

private fun JSONObject.numbers(field: String): List<Int> = getJSONArray(field).let { all ->
    List(all.length()) { (all.get(it) as? Int ?: throw LinkException(Failure.Invalid)).also { one -> verify(one > 0) } }
}

private fun JSONObject.enabled(field: String): Boolean =
    has(field) && (get(field) as? Boolean ?: throw LinkException(Failure.Invalid))

internal fun JSONObject.receipt() = text("key").also { verify(it.length == 64 && it.hexId()) }
internal fun JSONObject.count(field: String) =
    number(field).also { verify(it in 0..Int.MAX_VALUE.toLong()) }.toInt()

const val TASK_LIMIT = 16_384

class BranchBase(val key: String, val name: String, val detail: String, val short: String) {
    val remote get() = detail == "Remote branch"
    /** The project's default branch: marked so by the computer where another one is checked out in the project's folder. */
    val main get() = detail == "Default branch"
}

class BaseList(val bases: List<BranchBase>,
    /** How many files of the folder are not committed, of several repositories in all of them; null where the computer does not tell. */
    val changed: Int? = null,
    /** Those of a project with several, in its order: each says for itself where a new branch starts, and [bases] are those of the first that gets one. */
    val repositories: List<RepositoryBase> = emptyList(),
    /** What lies beside them in a folder without Git: what goes along into the folder of new work, */
    val loose: List<String> = emptyList(),
    /** and what is too large for that. */
    val large: List<String> = emptyList())

class Started(val terminal: Int, val name: String, val warning: String)

class Deletion internal constructor(
    val workspace: String, internal val key: String, val folder: String, val terminals: Int, val uncommitted: Int,
    val branch: String, val commits: Int, val lost: List<String>, val more: Int,
    /** What goes of each repository, where the work has several: the numbers above are those of all of them together. */
    val repositories: List<RepositoryLoss> = emptyList(),
    /** What was made or changed beside them, which Git knows nothing of. */
    val loose: List<String> = emptyList(),
)
class Kept(val stash: String, val branch: String, val repositories: List<RepositoryKept> = emptyList())

/** A repository that joined a piece of work, by its name and its folder there. */
class Joined(val name: String, val folder: String, val warning: String)

/** What taking the project in the folder [root] out of Moonship closes and lets go. */
class Removal(
    val root: String,
    /** Does exactly what was told. None from an older computer. */
    internal val key: String?,
    /** The rows that leave the list, the project's own first. */
    val rows: List<String>,
    /** The tabs that close, helpers too. */
    val tabs: List<Int>,
    /** What a person set for it there, by the pages of its settings, and how many variables are among it. */
    val settings: List<String>, val variables: Int,
) {
    /** An older computer does not tell what was set for the project, but forgets it all the same. */
    val older get() = key == null
    /** It cannot go before its tabs are closed. */
    val waits get() = older && tabs.isNotEmpty()

    companion object {
        /** Refused, as something there changed since it was looked at. */
        const val CHANGED = "This project changed. Look again at what would go."
        const val UNKNOWN = "Unknown Projects command."
    }
}
