package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

// The profiles of a computer's browser, as the computer tells them (ADR-0088): which there are, which agents may use the pages of each, and in which one a new page opens. The
// computer's file is the one word on them. What a page of a profile keeps on this phone, as sign-ins, is this phone's own.

/** Which agents may use the pages of a profile, by their accounts as the computer names those: `claude`, `claude@work`. */
data class BrowserAgents(
    /** Every one may but [keys], those that come later too; else [keys] alone. */
    val later: Boolean = true,
    val keys: List<String> = emptyList(),
) {
    fun has(key: String) = (key in keys) != later

    /** The same with one let in or kept out. */
    fun with(key: String, on: Boolean) = copy(keys = keys.filter { it != key } + if (on != later) listOf(key) else emptyList())

    /** The same with those that come later let in or kept out: the ones [known] now stay as they are. */
    fun with(later: Boolean, known: List<String>) = BrowserAgents(later, known.filter { has(it) != later })
}

data class BrowserProfile(
    val id: String,
    val name: String,
    /** The number of its colour in [BrowserProfiles.COLOURS]; none for the two that are always there. */
    val colour: Int? = null,
    val agents: BrowserAgents = BrowserAgents(),
    /** The person's own browser there that its sign-ins were brought from. */
    val from: String = "",
) {
    /** A person made it, and can call it otherwise or remove it. */
    val own get() = id != BrowserProfiles.STANDARD && id != BrowserProfiles.SECRET
}

/** A computer's list of them. */
data class BrowserProfiles(
    val profiles: List<BrowserProfile>,
    /** Where a new page opens that no project's profile takes. */
    val newPages: String = STANDARD,
    /** A project's profile, by the project's folder. */
    val projects: Map<String, String> = emptyMap(),
    /** Where the pages of an agent open, by its account, whatever the project says. */
    val opens: Map<String, String> = emptyMap(),
    /** The one that was just made, in the answer to that. */
    val made: String = "",
    /** Those that a person removed there; none from a Moonship that does not say. */
    val removed: Set<String>? = null,
) {
    operator fun get(id: String) = profiles.firstOrNull { it.id == id }

    /** Whether what its pages kept goes: one can be missing because its line in the computer's file does not read, and nobody removed it. */
    fun gone(id: String) = this[id] == null && removed?.contains(id) != false

    /** The person's own between the two that are always there. */
    val ordered get() = listOfNotNull(this[STANDARD]) + profiles.filter { it.own } + listOfNotNull(this[SECRET])
    /** There is room for one more. */
    val room get() = profiles.count { it.own } < MOST

    /** Where a new page of a project opens; [project] is none for work in none. */
    fun opening(project: String?): String = (projects[project] ?: newPages).takeIf { this[it] != null } ?: STANDARD

    companion object {
        /** The one that every browser has, and the one that keeps nothing. */
        const val STANDARD = "default"
        const val SECRET = "private"
        /** How many there may be of a person's own, and how long a name is. */
        const val MOST = 24
        const val LONGEST = 48
        /** The colours that one is marked with, by their numbers there. */
        val COLOURS = listOf(0x4f7dff, 0x2fb36b, 0xf08a24, 0x9b5cf6, 0xe84f9b, 0x1fa8b5, 0xd6a91c, 0xe0443e)

        /** Out of its answer to whoever asked for the list or changed it; none where that does not read. */
        fun of(text: String): BrowserProfiles? {
            val told = told(text) ?: return null
            val all = (told.opt("profiles") as? JSONArray ?: return null).let { rows -> (0 until rows.length()).mapNotNull { profile(rows.opt(it) as? JSONObject) } }.distinctBy { it.id }
            if (all.none { it.id == STANDARD }) return null
            val removed = (told.opt("removed") as? JSONArray)?.let { ids -> (0 until ids.length()).mapNotNull { ids.opt(it) as? String }.toSet() }
            return BrowserProfiles(all, told.word("default").ifEmpty { STANDARD }, told.pairs("projects"), told.pairs("opens"), told.word("made"), removed)
        }

        private fun profile(told: JSONObject?): BrowserProfile? {
            val id = told?.word("id").orEmpty().ifEmpty { return null }
            val name = told!!.line("name", LONGEST).ifEmpty { return null }
            val whose = told.opt("agents") as? JSONObject
            val keys = (whose?.opt("keys") as? JSONArray)?.let { all -> (0 until all.length()).mapNotNull { all.opt(it) as? String } }.orEmpty()
            // What a later Moonship says of the agents is read as the least it can mean.
            return BrowserProfile(id, name, told.many("colour")?.let { (it % COLOURS.size).toInt() }, BrowserAgents(whose == null || whose.opt("how") == "but", keys), told.line("from", 256))
        }

        private fun JSONObject.pairs(key: String): Map<String, String> {
            val all = opt(key) as? JSONObject ?: return emptyMap()
            return buildMap { for (one in all.keys()) (all.opt(one) as? String)?.let { put(one, it) } }
        }
    }
}

/** The list of a computer, as it is asked for it and told to change it (tag 62, `browser`): the list as it is then is the answer to all of it. */
class BrowserBook(private val send: suspend (Request) -> Reply) {
    /** What it answered, word by word, and what that says. */
    class Told(val text: String, val list: BrowserProfiles)

    suspend fun list() = ask("list")
    suspend fun add(name: String) = ask("add", name)
    suspend fun rename(id: String, name: String) = ask("rename", id, name)
    suspend fun colour(id: String, colour: Int) = ask("colour", id, "$colour")
    suspend fun remove(id: String) = ask("remove", id)
    suspend fun agents(id: String, agents: BrowserAgents) = ask("agents", id, if (agents.later) "but" else "only", *agents.keys.toTypedArray())
    /** The pages of the agent with account [key] open in it, or no longer in one of their own. */
    suspend fun opens(key: String, id: String?) = ask("opens", key, id.orEmpty())
    suspend fun project(root: String, id: String?) = ask("project", root, id.orEmpty())
    suspend fun newPages(id: String) = ask("new-pages", id)

    private suspend fun ask(vararg words: String): Told {
        val text = (send(Request.browserProfiles(*words)) as? Reply.Text)?.text ?: throw LinkException(Failure.Invalid)
        return Told(text, BrowserProfiles.of(text) ?: throw LinkException(Failure.Invalid))
    }
}
