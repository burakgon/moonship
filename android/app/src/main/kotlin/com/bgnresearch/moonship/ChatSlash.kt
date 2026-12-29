package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.ChatState
import org.json.JSONObject

/** Moonship's own commands in a chat's field (0.29, talk/slash.rs and talk/panels): typed after "/", listed before the
 * agent's own, each only where the chat can do it. A panel's opens About where it says that; the rest are asked of the chat. What
 * the window has and the phone not (/drafts, /resume, /memory, /permissions, /review, /stop) is not listed: typed,
 * it goes to the agent as words, as any command it does not know. */
internal class Slash(
    val name: String,
    @param:StringRes val about: Int,
    /** What may follow it; none: chosen in the list it runs at once. */
    @param:StringRes val hint: Int? = null,
    /** The agents that have it, as the chat's hello names them; none for every agent. */
    val agents: Set<String> = emptySet(),
    val offered: (ChatState) -> Boolean,
    val run: Run,
    /** Whether the agent's own command of this name goes before it: that one says more. */
    val yields: (ChatState) -> Boolean = { false },
) {
    enum class Run { Clear, Compact, Plan, Model, Fork, Side, Status, Usage, Context, Agents, Mcp, Todos, Changes }

    fun here(agent: String, state: ChatState, agentCommands: List<JSONObject>) = (agents.isEmpty() || agent in agents) && offered(state) &&
        !(yields(state) && agentCommands.any { nameOf(it) == name })

    companion object {
        /** The choice of the mode option that plans first, where the agent has one. */
        fun planChoice(state: ChatState) = state.option("mode")?.choices?.firstOrNull { it.plan || it.id == "plan" }

        val ALL = listOf(
            Slash("/clear", R.string.slash_clear, offered = { "clear" in it.can }, run = Run.Clear),
            Slash("/compact", R.string.slash_compact, offered = { "compact" in it.can }, run = Run.Compact),
            Slash("/plan", R.string.slash_plan, R.string.slash_plan_hint, offered = { it.option("mode")?.locked == false && planChoice(it) != null }, run = Run.Plan),
            Slash("/model", R.string.slash_model, offered = { it.option("model")?.locked == false }, run = Run.Model),
            Slash("/fork", R.string.slash_fork, offered = { "fork" in it.can }, run = Run.Fork),
            Slash("/btw", R.string.slash_side, R.string.slash_side_hint, offered = { "side" in it.can }, run = Run.Side),
            Slash("/side", R.string.slash_side, R.string.slash_side_hint, offered = { "side" in it.can }, run = Run.Side),
            Slash("/status", R.string.slash_status, offered = { "status" in it.can }, run = Run.Status),
            Slash("/context", R.string.slash_context, offered = { tellsRoom(it.can) }, run = Run.Context, yields = { !tellsKinds(it.can) }),
            Slash("/agents", R.string.slash_agents, offered = { "agents" in it.can }, run = Run.Agents),
            Slash("/mcp", R.string.slash_mcp, offered = { tellsServers(it.can) }, run = Run.Mcp),
            Slash("/todos", R.string.slash_todos, agents = setOf("claude", "codex"), offered = { true }, run = Run.Todos),
            Slash("/cost", R.string.about_slash_cost, offered = { "status" in it.can }, run = Run.Context),
            Slash("/usage", R.string.about_slash_usage, offered = { "status" in it.can }, run = Run.Usage),
            Slash("/diff", R.string.slash_diff, offered = { true }, run = Run.Changes),
        )

        /** The agent's own the phone leaves out this round: the window has them as panels of its own. */
        val ELSEWHERE = setOf("/memory", "/permissions", "/review")

        /** What the window has and the phone not yet, listed dimmed with "On your computer" (0.31). */
        val ON_COMPUTER = listOf("/drafts", "/memory", "/permissions", "/review")

        /** The line of one of [ON_COMPUTER] in what [offered] gives: the list draws it dimmed and pressing it does nothing. */
        const val COMPUTER_ONLY = "\u0000computer"

        /** The command of Moonship's that [text] runs, with the words after it. */
        fun typed(text: String, agent: String, state: ChatState?, agentCommands: List<JSONObject> = emptyList()): Pair<Slash, String>? {
            state ?: return null
            val name = named(text) ?: return null
            val slash = ALL.firstOrNull { it.name == name && it.here(agent, state, agentCommands) } ?: return null
            return slash to text.trim().substring(name.length).trim()
        }

        /** Why [text], one of the panels by its name alone, is nothing to say to an agent that has none of it: its commands are known, and none is called so. */
        @StringRes
        fun none(text: String, agent: String, state: ChatState?, agentCommands: List<JSONObject>?): Int? {
            if (state == null || agentCommands == null || agents(text, agentCommands) || typed(text, agent, state, agentCommands) != null) return null
            return when (text.trim()) {
                "/context" -> R.string.slash_no_context
                "/agents" -> R.string.slash_no_agents
                else -> null
            }
        }

        /** Whether [text] is one of the agent's own commands, with what may follow it: one that it lists. Until it has told which it has, whatever
         * begins as one is. */
        fun agents(text: String, agentCommands: List<JSONObject>?): Boolean {
            if (agentCommands == null) return text.trimStart().startsWith("/")
            val name = named(text) ?: return false
            return agentCommands.any { nameOf(it) == name }
        }

        /** The word after "/" that [text] begins with. */
        private fun named(text: String): String? = text.trimStart().takeWhile { !it.isWhitespace() }.takeIf { it.length > 1 && it.startsWith("/") }
        fun nameOf(command: JSONObject) = command.optString("name").let { if (it.startsWith("/")) it else "/$it" }

        /** Every command there is by its name, with whether the agent is told of it within a message too: one that it was given by a file is read wherever it stands, by its name. */
        fun known(agentCommands: List<JSONObject>, agent: String, state: ChatState?): Map<String, Boolean> {
            val ours = ALL.filter { state != null && it.here(agent, state, agentCommands) }.associate { it.name to false }
            return ours + agentCommands.map { nameOf(it) to given(it) }.filter { (name, _) -> name.length > 1 && name !in ours && name !in ELSEWHERE }
        }

        /** Those of Moonship's that are done within a message, their word taken out of it: none that ends or clears something. */
        private val WITHIN = setOf("/model", "/plan")

        /** What the list offers for a "/" within a message, by the first letters of a name or of a part of it: what the agent was given by files, written there by its name, and what is done at once and
         * leaves the message as it is. */
        fun within(agentCommands: List<JSONObject>, agent: String, state: ChatState?, typed: String, words: (Int) -> String): List<Triple<String, String, Slash?>> {
            val sought = typed.trimStart('/').fileFold()
            val given = agentCommands.filter(::given).map { Triple(nameOf(it), aboutOf(it), null as Slash?) }.filter { it.first.length > 1 }.distinctBy { it.first }
            val done = ALL.filter { it.name in WITHIN && state != null && it.here(agent, state, agentCommands) }.map { Triple(it.name, words(it.about), it) }
            return near(given + done, sought) { it.first }
        }

        /** Those of [all] whose name or a part of it begins as what is [sought], the names before the parts. */
        private fun <T> near(all: List<T>, sought: String, name: (T) -> String): List<T> {
            val bare = all.map { it to name(it).trimStart('/', ':').fileFold() }
            val (first, rest) = bare.partition { it.second.startsWith(sought) }
            return (first + rest.filter { (_, name) -> PARTS.findAll(name).any { name.startsWith(sought, it.range.last + 1) } }).map { it.first }
        }

        /** What the list offers for a ":" and the letters behind it: what the agent was given by files, by its name, what it does, and where it lies. What it says goes into the message. */
        fun skills(agentCommands: List<JSONObject>, typed: String): List<Triple<String, String, String>> =
            near(agentCommands.filter { given(it) && nameOf(it) !in ELSEWHERE }.mapNotNull { command ->
                val path = (command.opt("path") as? String)?.ifEmpty { null } ?: return@mapNotNull null
                Triple(":" + command.optString("name").trimStart('/', '$'), aboutOf(command), path).takeIf { it.first.length > 1 }
            }.distinctBy { it.first }, typed.trimStart(':').fileFold()) { it.first }
        private val PARTS = Regex("[-_:.]")

        /** What it does, in few words where its agent has such. */
        fun aboutOf(command: JSONObject): String = command.optString("short").ifBlank { command.optString("about") }

        /** Whether a file of the project, of the person or of a plugin gave the agent this command: a computer of before 0.51 does not tell. */
        fun given(command: JSONObject) = command.optString("from").let { it == "project" || it == "you" || it.startsWith("plugin") }

        /** What the list offers for what was written after "/": Moonship's that the chat has, then the agent's own, those that
         * begin so first, then those that have it inside (their line too, for three letters or more); one name once. Each:
         * its name, its line, and the Moonship command where it is one. */
        fun offered(agentCommands: List<JSONObject>, agent: String, state: ChatState?, typed: String, words: (Int) -> String): List<Triple<String, String, Slash?>> {
            val sought = typed.trimStart('/').fileFold()
            val ours = ALL.filter { state != null && it.here(agent, state, agentCommands) }.distinctBy { it.name }.map { Triple(it.name, words(it.about), it) }
            val theirs = agentCommands.mapNotNull { command ->
                val name = nameOf(command)
                if (name.length < 2 || name in ELSEWHERE || ours.any { it.first == name }) null
                else Triple(name, aboutOf(command), null as Slash?)
            }.distinctBy { it.first }
            val dimmed = ON_COMPUTER.filter { name -> ours.none { it.first == name } && theirs.none { it.first == name } }
                .map { Triple(it, COMPUTER_ONLY, null as Slash?) }
            val all = ours + theirs + dimmed
            fun bare(name: String) = name.trimStart('/').fileFold()
            val first = all.filter { bare(it.first).startsWith(sought) }
            val inside = if (sought.isEmpty()) emptyList() else all.filter { (name, about, _) ->
                !bare(name).startsWith(sought) && (bare(name).contains(sought) || sought.length >= 3 && about.fileFold().contains(sought))
            }
            return first + inside
        }
    }
}
