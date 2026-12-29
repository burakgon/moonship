package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.TASK_LIMIT
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONArray
import org.json.JSONObject

/** One start of new work, as its computer is asked for it. */
internal class StartOrder(
    val source: WorkspaceInfo,
    /** What was written and chosen for it, whole: nothing in it is left to the computer's defaults. */
    val ask: StartAsk,
    /** Who starts: a profile's id where the computer has profiles, else the program; "" for a Terminal only. */
    val agent: String,
    /** The agent as a chat, where the computer can. */
    val chat: Boolean,
    val place: StartPlace,
    /** The computer takes a first message for an agent. */
    val tasks: Boolean,
    val profile: AgentProfile? = null,
    /** What the start says of the model and effort. */
    val choice: List<String> = emptyList(),
    /** Who starts in the place of the one chosen, whose plan is used up. */
    val standIn: StandIn? = null,
    /** The app was closed over it: its words go no further by themselves. */
    val apart: Boolean = false,
    /** What is made, brought or added first, where the list does not have it. What starts then is said with [first]. */
    val begin: BeginOrder? = null,
    /** The folder it goes in without a project. */
    val loose: String? = null,
    /** The keys that its words name (0.54): the computer has them just before it. Nothing keeps them, so that a start of the app before this one has none. */
    val keys: StartKeys? = null,
) {
    /** The computer it is for, by its id. */
    val computer get() = ask.computer.orEmpty()
    val words get() = ask.words
    /** The words as an agent is started with them. */
    val told: String get() = (keys?.handed(words) ?: words).replace("\u0000", "").trim()
    val files get() = ask.files
    /** The words are the first message of an agent; else they name the work. */
    val asks get() = tasks && agent.isNotEmpty()
    val task get() = asks && !ask.empty
    /** Nothing is written, and its folder is there already: a Terminal or an agent in a tab of it, and no work of its own, which would have no name. */
    val tab get() = ask.empty && (place == StartPlace.Folder || place == StartPlace.Row)
    /** What the computer is told to start: `chat:claude` for a chat, "" for a Terminal only. */
    val program: String get() = profile?.let { AgentStarts.program(it, chat) }
        ?: if (chat && agent.isNotEmpty()) AgentProgram.named(agent)?.chat ?: "chat:$agent" else agent
    /** A chat gets files with its first message, once it is there, as its field sends them; and so words too long to be started with. */
    val byLine get() = begin == null && task && program.startsWith("chat:") && (apart || files.isNotEmpty() || long(words))
    /** What starts as an order says it that makes its project first. Its files come from the device [by] after it, each under a name of its own; for a Terminal alone the words
     * are what it is called. */
    fun first(by: String): BeginOrder.First {
        fun said(option: String) = choice.indexOf(option).takeIf { it >= 0 }?.let { choice.getOrNull(it + 1) }
        val model = said("--model")
        return BeginOrder.First(program, if (asks) told else "", model.orEmpty(), said("--effort").orEmpty(), plain = model == "",
            name = if (asks || words.isBlank()) "" else WorkName.of(words), files = ask.there, awaits = names.map { BeginOrder.Awaited(it, by) })
    }
    /** What its files are called on their way: no two alike. */
    val names: List<String> get() {
        val taken = HashSet<String>()
        return files.map { file ->
            val (name, end) = file.name.substringBeforeLast('.') to file.name.substringAfterLast('.', "").let { if (it.isEmpty() || it == file.name) "" else ".$it" }
            generateSequence(1) { it + 1 }.map { if (it == 1) file.name else "$name $it$end" }.first { taken.add(it.lowercase()) }
        }
    }
    /** What it is called before the computer says so: the same rule names it there. */
    val name get() = WorkName.before(words)

    companion object {
        /** Whether these words are more than an agent is started with. */
        fun long(words: CharSequence) = words.length > TASK_LIMIT || words.length * 3 > TASK_LIMIT && words.toString().encodeToByteArray().size > TASK_LIMIT
    }
}

/** New work on its way: it stands in the list until that has what it started, and where it did not start, until the person sends it anew or takes it away. */
@Stable
internal class Starting(val draft: StartDraft, val order: StartOrder,
    /** The workspaces the computer had when it was sent, by their ids. */
    val before: Set<String> = emptySet(), private val clock: () -> Long = System::currentTimeMillis) {
    val id: String get() = draft.id
    /** When it was sent. */
    val began = clock()
    /** What it is called in the list: after its words as they were sent, or as they were left since. */
    var name by mutableStateOf(order.name)
        private set
    /** The Terminal it opened, until the list has its workspace. */
    var made by mutableStateOf<Int?>(null)
    /** What stopped it. */
    var failure by mutableStateOf<String?>(null)
    /** No answer came to it: it may have started all the same. */
    var unsure by mutableStateOf(false)
    /** The name the computer was last asked for, by which it is known again in the list: no other start in the project is sent with it. Null until the computer is
     * asked. */
    var called: String? = null
    /** When that was. */
    var asked = began
    /** It was found in the list, where no answer to it came. */
    var found = false
    /** What its computer knows an order by that makes its project first: asked with it once more, it tells what became of that one and does nothing twice. */
    var key: String? = null
    /** That order was taken: only its files are still to come. */
    var taken = false
    /** Its words are still on their way: a chat's with files go once it is there. */
    var sending by mutableStateOf(false)
    /** Whoever began it wrote on more work: it is told as it is there. */
    var stays = false
    /** The window of the app that follows it. */
    var watched: Any? = null

    /** What the computer does not list by then did not start. */
    val late get() = clock() - asked > LONGEST
    /** It may still come up in the list under its name. */
    val waits get() = made == null && (failure == null || unsure && !late)

    /** Files alone go under a name that anyone gives: nothing in the list is taken for them. */
    val named get() = order.files.isEmpty() || order.words.isNotBlank()

    /** The computer is asked for it under [name]. */
    fun asks(name: String) {
        called = name
        asked = clock()
    }

    fun renamed() { name = WorkName.before(draft.words) }

    /** What it started, as the computer lists it: a workspace of the project that is new since, called just as was asked. */
    fun listed(listing: ProjectListing): WorkspaceInfo? {
        val name = called?.takeIf { named }?.lowercase() ?: return null
        return listing.workspaces.firstOrNull { it.root == order.source.root && it.id.isNotEmpty() && it.id !in before && it.name.lowercase() == name }
    }

    /** Whether the list has a row for what it started, so that its own goes: a branch has one from the moment it is there, and any other work once a Terminal of it is [known]. */
    fun stands(listing: ProjectListing, known: (Int) -> Boolean): Boolean {
        val made = made
        val item = (if (made != null) listing.workspace(made) else listed(listing)) ?: return false
        return item.apart || if (made != null) known(made) else item.terminals.any(known)
    }

    /** What the computer's list tells of one no answer came to. */
    sealed interface Fate {
        data class Came(val terminal: Int) : Fate
        data object Never : Fate
        data object Open : Fate
    }

    fun fate(listing: ProjectListing): Fate {
        // Without a project it is the one Terminal that is new in that folder.
        order.loose?.let { folder ->
            val new = listing.temps.filter { it.folder == folder }.flatMap { it.terminals }.filter { it.toString() !in before }
            return if (new.size == 1) Fate.Came(new[0]) else if (new.isEmpty() && late) Fate.Never else Fate.Open
        }
        val item = listed(listing)
        val terminal = item?.terminals?.firstOrNull()
        return when {
            terminal != null -> Fate.Came(terminal)
            item == null && named && late -> Fate.Never
            else -> Fate.Open
        }
    }

    fun json(): JSONObject = JSONObject().put("ask", order.ask.json()).put("agent", order.agent).put("chat", order.chat).put("tasks", order.tasks)
        .put("place", order.place.kept).put("apart", order.byLine).putOpt("called", called).put("asked", asked).put("before", JSONArray(before))
        .putOpt("failure", failure.takeUnless { unsure }).putOpt("begin", order.begin?.json()).putOpt("loose", order.loose).putOpt("key", key).putOpt("taken", taken.takeIf { it })

    companion object {
        /** As long as a computer is at one start at most, a fetch and a large checkout with it. */
        const val LONGEST = 240_000L

        /** One of before the app was closed. It may have started all the same, unless the computer was not asked for it yet: then its words were never sent, and are
         * words like any others. */
        fun of(json: JSONObject, draft: StartDraft): Starting? {
            val called = json.opt("called") as? String
            val failure = json.opt("failure") as? String
            val key = json.opt("key") as? String
            if (called == null && key == null && failure == null) return null
            val ask = json.optJSONObject("ask")?.let(StartAsk::of) ?: return null
            val begin = json.optJSONObject("begin")?.let(BeginOrder::of)
            val loose = json.opt("loose") as? String
            val source = ask.source ?: (begin?.folder ?: loose)?.let { WorkspaceInfo("", begin?.title.orEmpty(), it, "", it, "", emptyList(), begin != null) } ?: return null
            val before = json.optJSONArray("before")?.let { all -> (0 until all.length()).mapNotNullTo(HashSet()) { all.opt(it) as? String } }.orEmpty()
            val order = StartOrder(source, ask, json.optString("agent"), json.optBoolean("chat"), StartPlace.of(json.opt("place") as? String) ?: StartPlace.Folder,
                json.optBoolean("tasks", true), apart = json.optBoolean("apart"), begin = begin, loose = loose)
            return Starting(draft, order, before).apply {
                this.called = called
                this.key = key
                taken = json.optBoolean("taken")
                asked = json.optLong("asked", began)
                unsure = failure == null
                this.failure = failure
                renamed()
            }
        }
    }
}
