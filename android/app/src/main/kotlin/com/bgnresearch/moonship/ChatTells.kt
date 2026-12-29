package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.bridge.finishSignIn
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** One thing the agent tells when it is asked. It is asked anew each time somebody looks, and what it told before stands until it has answered,
 * for that may take its time. */
@Stable
internal class Told(private val scope: CoroutineScope, private val ask: suspend () -> JSONObject) {
    /** What it told last; none before its first answer. */
    var last by mutableStateOf<JSONObject?>(null)
        private set
    var reads by mutableStateOf(false)
        private set
    /** No answer came the last time, and [why] where the chat said so. */
    var failed by mutableStateOf(false)
        private set
    var why by mutableStateOf<String?>(null)
        private set
    private var asking: Job? = null

    fun read() {
        if (reads) return
        stands(reads = true)
        asking = scope.launch {
            try {
                last = ask()
                stands()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refused: ChatRefusal) {
                stands(failed = true, why = refused.words)
            } catch (_: Exception) {
                stands(failed = true)
            }
        }
    }

    /** [answer] says how it stands now, after something was changed. What is still being read was asked before that. */
    fun take(answer: JSONObject) {
        asking?.cancel()
        last = answer
        stands()
    }

    /** Nothing of it is known any more, nor what is still being read. */
    fun forget() {
        asking?.cancel()
        last = null
        stands()
    }

    private fun stands(reads: Boolean = false, failed: Boolean = false, why: String? = null) {
        this.reads = reads
        this.failed = failed
        this.why = why
    }
}

/** What the agent of a chat can tell of itself and of the conversation, and what can be asked of its MCP servers. Each only where the chat's `can`
 * has its word. */
@Stable
internal class ChatTells(private val line: ChatLine, private val scope: CoroutineScope) {
    /** Its version, its account, where it works and under what name it keeps the conversation. */
    val agent = Told(scope) { line.look("status") }
    /** What fills the conversation. */
    val context = Told(scope) { line.look("context") }
    /** The MCP servers it works with. */
    val servers = Told(scope) { line.look("mcp") }
    /** The types of sub-agents it may hand work to. */
    val types = Told(scope) { line.look("agents") }
    /** A new one of them is being made. */
    var making by mutableStateOf(false)
        private set
    /** The last that was made, by its name; or why none was. */
    var made by mutableStateOf<String?>(null)
        private set
    var unmade by mutableStateOf<String?>(null)
        private set
    private var makes: Job? = null
    /** The servers of which something was asked that is not done yet. */
    var asked by mutableStateOf(emptySet<String>())
        private set
    /** Why the last thing asked of a server was not done, by its name. */
    val refused = mutableStateMapOf<String, String>()
    private val acts = HashMap<String, Job>()

    /** Turns [server] "on" or "off", or reaches it anew ("reconnect"). The answer says how all of them stand after that. */
    fun server(server: String, act: String) = asks(server) {
        val answer = line.mcp(server, act)
        if (answer.has("servers")) servers.take(answer) else servers.read()
    }

    private fun asks(server: String, request: suspend () -> Unit) {
        if (server in asked) return
        asked = asked + server
        refused.remove(server)
        acts[server] = scope.launch {
            try {
                request()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refusal: ChatRefusal) {
                refused[server] = refusal.words
            } catch (_: Exception) {
            } finally {
                if (isActive) asked = asked - server
            }
        }
    }

    /** The sign-in to one of them that was begun here. */
    var signing by mutableStateOf<ChatSignIn?>(null)

    /** Has the agent begin the sign-in to [server]: its answer names the page of the service. */
    fun signsIn(server: String) = asks(server) {
        val answer = line.mcp(server, "signin")
        val sign = ChatSignIn.of(answer, server)
        if (sign != null) signing = sign else if (answer.has("servers")) servers.take(answer) else servers.read()
    }

    /** The [address] that the browser ended on. */
    fun finishes(sign: ChatSignIn, address: String) = asks(sign.server) {
        val answer = line.finishSignIn(sign.server, address)
        if (answer.has("servers")) servers.take(answer) else servers.read()
        if (signing === sign) signing = null
    }

    /** Makes a new type of sub-agent in the project: a file that says nothing of it yet. [silent] is what is said where no answer came. */
    fun make(silent: String) {
        if (making) return
        making = true
        made = null
        unmade = null
        makes = scope.launch {
            try {
                val answer = line.control("new-agent")
                if (answer.has("agents")) types.take(answer) else types.read()
                made = answer.optJSONObject("made")?.text("name", 200)?.ifBlank { null }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refusal: ChatRefusal) {
                unmade = refusal.words
            } catch (_: Exception) {
                unmade = silent
            } finally {
                if (isActive) making = false
            }
        }
    }

    /** Another conversation goes on in the Terminal: its agent, what fills it, its servers and its folder are others. */
    fun forget() {
        acts.values.forEach(Job::cancel)
        acts.clear()
        asked = emptySet()
        refused.clear()
        signing = null
        agent.forget()
        context.forget()
        servers.forget()
        makes?.cancel()
        making = false
        made = null
        unmade = null
        types.forget()
    }
}

/** What a chat that [can] do these tells of the conversation's room when it is asked: what fills it, */
internal fun tellsKinds(can: Collection<String>) = "context" in can
/** or, like every one of these, at least how full it is. Either word may come and go while the conversation goes on. */
internal fun tellsRoom(can: Collection<String>) = tellsKinds(can) || "room" in can

/** It has MCP servers to show, whether its agent tells how each stands or not. */
internal fun tellsServers(can: Collection<String>) = "mcp" in can || "servers" in can

/** How much a conversation holds and can hold, as its chat says now, else as the agent [told] when it was asked; none while neither is known. */
internal fun roomOf(chat: ChatState?, told: JSONObject?): Pair<Long, Long>? {
    val of = chat?.of?.takeIf { it > 0 }
    if (of != null) return (chat.used ?: 0) to of
    return told?.whole("of")?.takeIf { it > 0 }?.let { told.whole("used") to it }
}

/** Which part [tokens] are of what a conversation can hold ([of]). */
internal fun shareOf(tokens: Long, of: Long): Double = (tokens.toDouble() / of).coerceIn(0.0, 1.0)

/** How much of what a conversation can hold is taken, and by what. */
internal class ContextTold(val used: Long, val of: Long,
    /** At so many tokens the agent sums it up by itself. */
    val compacts: Long?, val kinds: List<Kind>,
    /** The files with instructions in it, as they are shown, and what they take. */
    val files: List<Pair<String, Long>>) {
    /** [later]: it comes in once it is used, and takes no room now. */
    class Kind(val name: String, val tokens: Long, val later: Boolean)

    /** What takes room now, in the order it is told: these are the parts of the bar. */
    val taking get() = kinds.filterNot { it.later }
    val free get() = (of - used).coerceAtLeast(0)
    fun share(tokens: Long): Double = shareOf(tokens, of)

    companion object {
        /** None while the agent has not said how much the conversation holds, or where it says nothing of what fills it. */
        fun of(told: JSONObject): ContextTold? {
            val of = told.whole("of")
            if (of <= 0 || told.optJSONArray("kinds") == null) return null
            val used = told.whole("used")
            val kinds = told.optJSONArray("kinds").objects(40).map { Kind(it.text("name", 200).trim(), it.whole("tokens"), it.optBoolean("later")) }
                .filter { it.tokens > 0 && it.name.isNotEmpty() && !it.name.equals("free space", ignoreCase = true) }.toMutableList()
            // What the kinds leave of what is used are the conversation's own messages, where they are not told.
            val rest = used - kinds.filterNot { it.later }.sumOf { it.tokens }
            if (kinds.none { it.name.equals(MESSAGES, ignoreCase = true) } && rest >= of * .005)
                kinds.add(kinds.indexOfFirst { it.later }.takeIf { it >= 0 } ?: kinds.size, Kind(MESSAGES, rest, later = false))
            val files = told.optJSONArray("files").objects(60).mapNotNull { file ->
                file.text("shown").ifBlank { file.text("path") }.takeIf { it.isNotBlank() }?.let { it to file.whole("tokens") }
            }
            return ContextTold(used, of, told.whole("compacts").takeIf { it > 0 }, kinds, files)
        }

        /** As Claude Code names them. */
        private const val MESSAGES = "Messages"
    }
}

/** An MCP server of a chat's agent. [state]: how it stands; none where nothing tells that. [listed]: it is of the person's list on that computer.
 * [whenever]: since or until when the chat has it, where that is not now. [why]: it failed, or the chat is not given it. [can]: what may be asked of it. */
internal class McpServer(val name: String, val state: State?, val where: String, val listed: Boolean, val whenever: When?, val why: String, val can: Set<String>,
    /** Its tools by name, each with what it is for. */
    val tools: List<Pair<String, String>>) {
    enum class State { On, Off, SignIn, Starting, Ready, Failed }
    enum class When { FromMessage, FromStart, FromChat, UntilMessage, UntilStart, UntilChat }

    companion object {
        /** Those of one of the answer's rows. [stands]: the agent tells how its servers stand. */
        fun all(told: JSONObject, rows: String = "servers", stands: Boolean = true): List<McpServer> = told.optJSONArray(rows).objects(100).mapNotNull { server ->
            val name = server.text("name", 200).ifBlank { null } ?: return@mapNotNull null
            val listed = server.optBoolean("list")
            McpServer(name, when (server.text("state")) {
                "on" -> State.On
                "off" -> State.Off
                "signin" -> State.SignIn
                "starting" -> State.Starting
                "ready" -> State.Ready
                "" -> if (stands && !listed) State.Failed else null
                else -> State.Failed
            }, server.text("where", 40), listed, whenever(server.text("from", 20), server.text("until", 20)), server.text("why", 2_000).flowing(),
                server.optJSONArray("can").names(),
                server.optJSONArray("tools").objects(200).map { it.text("name", 200) to it.text("about", 1_000).flowing() }.filter { it.first.isNotBlank() })
        }.distinctBy { it.name }

        private fun whenever(from: String, until: String) = when {
            from == "start" -> When.FromStart
            from == "chat" -> When.FromChat
            from.isNotEmpty() -> When.FromMessage
            until == "start" -> When.UntilStart
            until == "chat" -> When.UntilChat
            until.isNotEmpty() -> When.UntilMessage
            else -> null
        }

        /** Without the lines it was written in: a row has its own. */
        private fun String.flowing() = trim().replace(Regex("\\s+"), " ")
        private fun JSONArray?.names(): Set<String> = if (this == null) emptySet() else (0 until length()).mapNotNullTo(HashSet()) { opt(it) as? String }
    }
}

/** The MCP servers a chat's computer tells of: those the agent [has], and those of the person's list there that the chat has not yet ([soon]).
 * [tells]: of an agent that tells a chat no state, the word its Terminal shows it by, empty where nothing does. [listed]: the computer has a list for
 * every agent. [commands]: the agent takes no server at an address. [none]: why it is given nothing of the list. [problem]: why the list does not read. */
internal class McpTold(val has: List<McpServer>, val soon: List<McpServer>, val tells: String?, val listed: Boolean, val commands: Boolean, val none: String,
    val problem: String) {
    val all get() = has + soon

    companion object {
        fun of(told: JSONObject): McpTold {
            val tells = if (told.has("tells")) told.text("tells", 40) else null
            val has = McpServer.all(told, stands = tells == null)
            val names = has.mapTo(HashSet()) { it.name }
            return McpTold(has, McpServer.all(told, "soon").filter { it.name !in names }, tells, tells != null || told.has("soon"), told.optBoolean("commands"),
                told.text("none", 1_000).trim(), told.text("problem", 1_000).trim())
        }
    }
}

/** How many files the conversation changed, by its steps: each once, however often it was changed. */
internal fun filesChanged(items: List<ChatItem>): Int = items.filter { it.kind == "step" && it.state == "done" && it.json.text("verb") == "edit" }
    // A change of several files at once says so in words, and those are no path.
    .mapNotNullTo(HashSet()) { step -> step.json.text("what").lineSequence().first().trim().takeIf { it.isNotEmpty() && (' ' !in it || '/' in it) } }.size
