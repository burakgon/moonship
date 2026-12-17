package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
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
    val additional: Boolean = false,
    val session: Boolean = false,
)

class ProjectListing(
    val workspaces: List<WorkspaceInfo>,
    val agents: List<String> = emptyList(),
    val sharedWorkspaces: Boolean = false,
    val workspaceTasks: Boolean = false,
    val taskAgents: List<String> = emptyList(),
    /** The agents this computer can talk with in a chat (0.18 on); none where the field is missing. */
    val chatAgents: List<String> = emptyList(),
    /** Supports atomic `projects session`, optional `--cwd`, and row `session` flags (0.23 on). */
    val sessions: Boolean = false,
) {
    val projects = workspaces.groupBy { it.root }
    private val membership = buildMap {
        for (workspace in workspaces) for (id in workspace.terminals) verify(put(id, workspace) == null)
    }
    fun workspace(terminal: Int): WorkspaceInfo? = membership[terminal]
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

    suspend fun open(workspace: String, cwd: String? = null): Int =
        if (cwd != null && validPath(cwd)) call("open", workspace, "--cwd", cwd) { terminal() }
        else call("open", workspace) { terminal() }

    /** Atomically opens a new numbered Session anchored to the host's home folder. */
    suspend fun session(cwd: String? = null): Int =
        if (cwd != null && validPath(cwd)) call("session", "--cwd", cwd) { terminal() }
        else call("session") { terminal() }

    suspend fun forget(workspace: String): ProjectListing = call("forget", workspace) { listing() }

    suspend fun create(workspace: String, name: String) = call("create", workspace, name) { terminal() }

    /** The branches a new workspace can start from (`bases ID`). */
    suspend fun bases(workspace: String): BaseList = call("bases", workspace) {
        val rows = getJSONArray("bases")
        verify(rows.length() <= 256, Failure.Overflow)
        val keys = mutableSetOf<String>()
        BaseList(List(rows.length()) { i ->
            with(rows.getJSONObject(i)) {
                val key = text("key")
                verify(key.length == 64 && key.hexId() && keys.add(key))
                BranchBase(key, text("name").take(512), text("detail").take(96), text("short").take(12))
            }
        }, if (has("agents")) programs("agents") else emptyList())
    }

    /** One write, never repeated: `create` with a branch of its own, or `share`
     * in the project's folder (`road-0170/start/CONTRACT.md`). */
    suspend fun start(
        workspace: String, name: String, base: String?, latest: Boolean, agent: String?, task: String?,
    ): Started {
        verify(name.isEmpty() && task != null || name.safeLabel(512) && '\n' !in name)
        verify(task == null || agent != null && task.isNotBlank() && '\u0000' !in task &&
            task.encodeToByteArray().size <= TASK_LIMIT)
        val args = buildList {
            if (base != null) addAll(listOf("create", workspace, name, if (latest) "--latest" else "--base", base))
            else addAll(listOf("share", workspace, name))
            if (agent != null) addAll(listOf("--agent", agent))
            if (task != null) addAll(listOf("--task", task))
        }
        return call(*args.toTypedArray()) {
            Started(terminal(), optString("name", "").take(512), optString("warning", "").take(1024))
        }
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
            text("branch"), count("commits"), List(lost.length()) { lost.getString(it) }, count("more"))
    }

    suspend fun delete(preview: Deletion): Kept = call("delete", preview.workspace, preview.key) {
        verify(get("deleted") == true)
        Kept(text("stash"), text("branch"))
    }

    internal suspend fun <T> call(vararg args: String, parse: JSONObject.() -> T): T {
        val request = validated { Request.projects(args) }
        val reply = send(request) as? Reply.Text ?: throw LinkException(Failure.Invalid)
        return withContext(Dispatchers.Default) {
            validated {
                val source = boundedJson(reply.text.encodeToByteArray(), 8 * MIB) as? JSONObject
                    ?: throw LinkException(Failure.Invalid)
                verify(source.number("version") == 1L, Failure.Unsupported)
                source.parse()
            }
        }
    }
}

private fun String.validFolder() = startsWith('/') && safeLabel(4096)

private fun JSONObject.terminal(): Int =
    number("terminal").also { verify(it in 1..Int.MAX_VALUE.toLong()) }.toInt()

private fun JSONObject.listing(): ProjectListing {
    // When workspaces share a folder over a Bridge, the outer object is the
    // folded legacy view; the full catalog with capabilities sits inside.
    val source = if (has("workspaceCatalog")) {
        val nested = get("workspaceCatalog") as? JSONObject ?: throw LinkException(Failure.Invalid)
        verify(!nested.has("workspaceCatalog"))
        verify(nested.number("version") == 1L, Failure.Unsupported)
        nested
    } else this
    val entries = source.getJSONArray("workspaces")
    verify(entries.length() <= 1024, Failure.Overflow)
    val ids = mutableSetOf<String>()
    val workspaces = List(entries.length()) { index ->
        with(entries.getJSONObject(index)) {
            val id = text("id")
            verify(id.safeLabel() && ids.add(id))
            val terminals = getJSONArray("terminals")
            val root = text("root").also { verify(it.validFolder()) }
            val folder = text("folder").also { verify(it.validFolder()) }
            val branch = text("branch")
            WorkspaceInfo(
                id, text("project"), root, text("name"), folder, branch,
                List(terminals.length()) {
                    val terminal = terminals.get(it) as? Int ?: throw LinkException(Failure.Invalid)
                    terminal.also { verify(it > 0) }
                },
                if (has("git")) get("git") as? Boolean ?: throw LinkException(Failure.Invalid)
                else branch.isNotEmpty() || root != folder,
                enabled("shared"), enabled("deletable"), enabled("additional"), enabled("session"),
            )
        }
    }
    val tasks = source.enabled("workspaceTasks")
    return ProjectListing(workspaces, source.programs("agents"), source.enabled("sharedWorkspaces"), tasks,
        if (tasks) source.programs("taskAgents") else emptyList(),
        if (source.has("chatAgents")) source.programs("chatAgents") else emptyList(),
        source.enabled("sessions"))
}

private fun JSONObject.programs(field: String): List<String> {
    val values = getJSONArray(field)
    verify(values.length() <= 1024, Failure.Overflow)
    return List(values.length()) { i ->
        val value = values.get(i) as? String ?: throw LinkException(Failure.Invalid)
        value.also { verify(agentName.matches(it)) }
    }.distinct()
}

private fun JSONObject.enabled(field: String): Boolean =
    has(field) && (get(field) as? Boolean ?: throw LinkException(Failure.Invalid))

internal fun JSONObject.receipt() = text("key").also { verify(it.length == 64 && it.hexId()) }
internal fun JSONObject.count(field: String) =
    number(field).also { verify(it in 0..Int.MAX_VALUE.toLong()) }.toInt()

const val TASK_LIMIT = 16_384

class BranchBase(val key: String, val name: String, val detail: String, val short: String) {
    val remote get() = detail == "Remote branch"
}

class BaseList(val bases: List<BranchBase>, val agents: List<String>) {
    /** The project's default branch: marked so by the computer, else the
     * usual names, the remote copy first. */
    val default: BranchBase? get() = bases.firstOrNull { it.detail == "Default branch" }
        ?: listOf("origin/main", "main", "origin/master", "master").firstNotNullOfOrNull { name -> bases.firstOrNull { it.name == name } }
        ?: bases.firstOrNull()
}

class Started(val terminal: Int, val name: String, val warning: String)

class Deletion internal constructor(
    val workspace: String, internal val key: String, val folder: String, val terminals: Int, val uncommitted: Int,
    val branch: String, val commits: Int, val lost: List<String>, val more: Int,
)
class Kept(val stash: String, val branch: String)
