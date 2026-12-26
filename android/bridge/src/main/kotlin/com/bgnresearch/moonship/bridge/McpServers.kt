package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

// The MCP servers that the computers give to their agents: the list of each, as it tells that, and how a server comes from one computer to others. What of a server may be a
// key is in no value of this file, so that nothing can keep it or say it: it goes from one computer to the others inside [McpBook.put] alone.

/** A server of a computer's list. */
data class McpEntry(
    val name: String,
    /** It is asked at an address; else a command starts it. */
    val address: Boolean = false,
    /** The host of that address, or the program and its package. */
    val shown: String = "",
    val state: State = State.Untried,
    /** Why it failed, in the computer's words. */
    val why: String = "",
    /** So many tools it has. */
    val tools: Int = 0,
) {
    /** How it answered when it was tried last. */
    enum class State { Untried, Works, SignIn, Failed }

    fun isCalled(name: String) = this.name.equals(name, ignoreCase = true)
    /** It is the same as [other], by all that is told of both. */
    fun isAs(other: McpEntry) = address == other.address && shown == other.shown
}

/** The servers of a computer, as it told them last. */
data class McpList(
    val servers: List<McpEntry> = emptyList(),
    /** The agents there that can be given them. */
    val agents: List<String> = emptyList(),
    /** Why the list does not read there: nothing of it can be changed then. */
    val problem: String = "",
    /** What is still to be known of a server that is out of the list: that an agent keeps it. */
    val note: String = "",
) {
    fun server(name: String) = servers.firstOrNull { it.isCalled(name) }

    companion object {
        /** None where it does not read. */
        fun of(text: String): McpList? {
            val told = told(text) ?: return null
            val servers = (told.opt("servers") as? JSONArray ?: return null).objects().mapNotNull(::entry).distinctBy { it.name.lowercase() }
            return McpList(servers, (told.opt("agents") as? JSONArray)?.objects().orEmpty().map { it.word("id") }.filter(String::isNotEmpty), told.line("problem"), told.line("note"))
        }

        private fun entry(told: JSONObject): McpEntry? {
            val name = told.word("name").ifEmpty { return null }
            return McpEntry(name, told.opt("kind") == "address", told.line("shown", 256), when (told.opt("state")) {
                "works" -> McpEntry.State.Works
                "signin" -> McpEntry.State.SignIn
                "failed" -> McpEntry.State.Failed
                // One that a later version tells is not known here, as one that was never tried.
                else -> McpEntry.State.Untried
            }, told.line("why"), (told.opt("tools") as? JSONArray)?.length() ?: 0)
        }

        private fun JSONArray.objects() = (0 until length()).mapNotNull { opt(it) as? JSONObject }
    }
}

/** What a person is told of a server before it goes to other computers: names and places, and never a value. */
data class McpAlong(
    val name: String,
    /** It goes as it was then, or not at all. */
    val revision: Long,
    val address: Boolean = false,
    /** What may be a key, by its name; nothing for one that stands in the command or in the address without a name. */
    val keys: List<String> = emptyList(),
    /** The name of each says that it is one. */
    val sure: Boolean = true,
    /** The program that is given by its place, and the name it starts by on another computer. */
    val program: String = "",
    val starts: String = "",
    /** The places of its own computer that it names. */
    val places: List<String> = emptyList(),
    /** Addresses that are each computer's own, as `localhost:3000`, and those that lead to the one it is on. */
    val own: List<String> = emptyList(),
    val leads: List<String> = emptyList(),
) {
    /** There is something that a person has to answer first. */
    val asks get() = keys.isNotEmpty() || program.isNotEmpty() || places.isNotEmpty() || own.isNotEmpty() || leads.isNotEmpty()

    companion object {
        /** None where any of it does not read: nothing goes along that nobody was told of. */
        internal fun of(text: String): McpAlong? {
            val told = told(text)?.takeIf { it.opt("version") == 1 } ?: return null
            fun names(key: String): List<String>? {
                val all = told.opt(key) as? JSONArray ?: return null
                return List(all.length()) { oneLine(all.opt(it) as? String ?: return null, 256) }
            }
            val program = told.line("program")
            val starts = told.line("starts")
            if (told.has("program") && (program.isEmpty() || starts.isEmpty())) return null
            return McpAlong(told.word("name").ifEmpty { return null }, told.many("revision") ?: return null, told.opt("address") == true, names("keys") ?: return null, told.opt("sure") == true,
                program, starts, names("places") ?: return null, names("own") ?: return null, names("leads") ?: return null)
        }
    }
}

/** A computer that a server is put on, and what is heard of that. */
interface McpTaker {
    val book: McpBook
    /** What its list is from now on. */
    fun has(list: McpList)
    /** The server is there, and is tried. */
    fun tries()
    /** It went no further, and why. */
    fun fails(error: Exception)
}

/** The list of a computer, as it is asked for it and told to change it (tag 62, `mcp`): all of it is the answer to everything but [carry] and [put]. Only for a computer that
 * says it has one. */
class McpBook(private val send: suspend (Request) -> Reply) {
    suspend fun list() = ask("list")
    suspend fun remove(name: String) = ask("remove", name)

    /** What there is to tell of the server called [name] before it goes to other computers. */
    suspend fun carry(name: String): McpAlong = McpAlong.of(text("carry", name)) ?: throw LinkException(Failure.Invalid)

    /** Puts the server of this computer that [along] tells of on others, side by side, with its keys or without them: switched off for the agents that it is switched off for
     * here, and tried there. It throws where this computer does not give it; how it goes on another one is that [McpTaker]'s to hear.
     *
     * What this computer tells for it is passed on as it is and may hold a key. It lives here, in the variables of this errand, and nowhere else. */
    suspend fun put(along: McpAlong, keys: Boolean, on: List<McpTaker>) {
        val told = told(text("carry", along.name, "${along.revision}", if (keys) "keys" else "none"))
        val add = told?.opt("add") as? String ?: throw LinkException(Failure.Invalid)
        val off = (told.opt("off") as? JSONArray)?.let { all -> (0 until all.length()).mapNotNull { all.opt(it) as? String } }.orEmpty()
        coroutineScope { for (one in on) launch { one.take(along.name, add, off) } }
    }

    private suspend fun McpTaker.take(name: String, add: String, off: List<String>) = try {
        val list = book.ask("add", add).also(::has)
        for (agent in off) if (agent in list.agents) has(book.ask("use", name, agent, "off"))
        tries()
        has(book.ask("try", name))
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        fails(error)
    }

    private suspend fun ask(vararg words: String): McpList = McpList.of(text(*words)) ?: throw LinkException(Failure.Invalid)
    private suspend fun text(vararg words: String): String = (send(Request.mcp(*words)) as? Reply.Text)?.text ?: throw LinkException(Failure.Invalid)

    companion object {
        /** What a Moonship of before 0.47 answers to [carry]. */
        private const val UNKNOWN = "This Moonship does not know that of MCP servers."

        /** The first of [sources] that gives its server called [name] to others, and what there is to tell of that; none where each of them is too old for it, which [older]
         * hears one by one. */
        suspend fun <T> first(name: String, sources: List<T>, book: (T) -> McpBook, older: (T) -> Unit): Pair<T, McpAlong>? {
            for (one in sources) try {
                return one to book(one).carry(name)
            } catch (error: LinkException) {
                if (error.failure != Failure.Remote || error.detail != UNKNOWN) throw error
                older(one)
            }
            return null
        }
    }
}

/** A computer, and what is known here of its servers. */
data class McpPlace(
    val id: String,
    /** Its Moonship keeps a list of them; null until it said whether. */
    val able: Boolean? = true,
    /** It is connected. */
    val here: Boolean = true,
    /** As it told it last; null before that. */
    val list: McpList? = null,
    /** It was asked for the list last and did not tell it. */
    val failed: Boolean = false,
    /** It gives none of its servers to others: its Moonship is from before 0.47. */
    val older: Boolean = false,
) {
    /** What its list says holds, and it can be changed. */
    val reads get() = here && able == true && !failed && list?.problem?.isEmpty() == true

    /** Its server called [name], where that is known to be there now. */
    fun server(name: String) = if (reads) list?.server(name) else null
}

/** The servers of all these computers, each name once whatever its letters' size, in the order of the alphabet. */
fun List<McpPlace>.serverNames(): List<String> =
    flatMap { place -> if (place.reads) place.list?.servers.orEmpty().map { it.name } else emptyList() }.distinctBy { it.lowercase() }.sortedBy { it.lowercase() }

/** The computers that the server called [name] can be taken from, the one to be asked first at the head: where it works, else in the order they stand in. */
fun List<McpPlace>.sourcesOf(name: String): List<McpPlace> =
    filter { it.server(name) != null }.sortedBy { (if (it.older) 2 else 0) + if (it.server(name)?.state == McpEntry.State.Works) 0 else 1 }

/** Those that have no server called [name] and could be given one. */
fun List<McpPlace>.lacking(name: String): List<McpPlace> = filter { it.reads && it.server(name) == null }
