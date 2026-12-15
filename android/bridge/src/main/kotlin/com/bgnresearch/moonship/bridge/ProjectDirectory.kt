package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

enum class WorkspaceStage(val key: String) { Todo("todo"), Doing("doing"), Review("review"), Done("done") }

data class WorkspaceInfo(
    val id: String,
    val project: String,
    val root: String,
    val name: String,
    val folder: String,
    val branch: String,
    val stage: WorkspaceStage,
    val terminals: List<Int>,
    val issue: String,
    val git: Boolean = branch.isNotEmpty() || root != folder,
)

class ProjectListing(
    val workspaces: List<WorkspaceInfo>,
    val bots: List<SavedBot> = emptyList(),
    val agents: List<String> = emptyList(),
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

    suspend fun open(workspace: String): Int = call("open", workspace) { terminal() }

    suspend fun move(workspace: String, stage: WorkspaceStage): ProjectListing =
        call("move", workspace, stage.key) { listing() }

    suspend fun forget(workspace: String): ProjectListing = call("forget", workspace) { listing() }

    suspend fun addBot(workspace: String, profile: BotProfile): ProjectListing {
        verify(profile.valid)
        return call("bot-add", workspace, profile.name, profile.agent, profile.instructions) { listing() }
    }

    suspend fun editBot(bot: SavedBot, profile: BotProfile): ProjectListing {
        verify(bot.editable && profile.valid)
        return call("bot-edit", bot.id, profile.name, profile.agent, profile.instructions, *bot.revisionArgument) { listing() }
    }

    suspend fun removeBot(bot: SavedBot): ProjectListing {
        verify(bot.editable)
        return call("bot-remove", bot.id, *bot.revisionArgument) { listing() }
    }

    suspend fun runBot(bot: SavedBot, message: String): Int {
        verify(bot.accepts(message))
        return call("bot-run", bot.id, message, *bot.revisionArgument) { terminal() }
    }

    suspend fun history(bot: String): List<BotMessage> = call("bot-history", bot) { history() }

    suspend fun stopBot(bot: SavedBot): ProjectListing {
        verify(bot.canStop)
        return call("bot-stop", bot.id, checkNotNull(bot.turn)) { listing() }
    }

    suspend fun schedule(bot: SavedBot, interval: BotSchedule): ProjectListing =
        call("bot-schedule", bot.id, interval.minutes.toString(), *bot.revisionArgument) { listing() }

    suspend fun github(workspace: String): GitHubTasks = call("github", workspace) { tasks() }

    suspend fun link(workspace: String, task: GitHubTask?): ProjectListing =
        call("link", workspace, task?.reference.orEmpty()) { listing() }

    suspend fun changeConfirmedIssue(workspace: String, task: GitHubTask) {
        verify(task.kind == GitHubTask.Kind.Issue)
        val state = when (task.state) {
            GitHubTask.State.Open -> "closed"
            GitHubTask.State.Closed -> "open"
            else -> throw LinkException(Failure.Invalid)
        }
        call("github-state", workspace, task.repository, "issue", task.number.toString(), state, "confirm") { Unit }
    }

    private suspend fun <T> call(vararg args: String, parse: JSONObject.() -> T): T {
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
    val entries = getJSONArray("workspaces")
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
                WorkspaceStage.entries.firstOrNull { it.key == text("stage") } ?: throw LinkException(Failure.Invalid),
                List(terminals.length()) {
                    val terminal = terminals.get(it) as? Int ?: throw LinkException(Failure.Invalid)
                    terminal.also { verify(it > 0) }
                },
                text("issue").also { verify(it.isEmpty() || it.isGitHubReference()) },
                if (has("git")) get("git") as? Boolean ?: throw LinkException(Failure.Invalid)
                else branch.isNotEmpty() || root != folder,
            )
        }
    }
    return ProjectListing(workspaces, bots(ids), availableAgents())
}
