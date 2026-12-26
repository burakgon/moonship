package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

// What can be brought up to date on a computer, its Moonship and its agents: what it tells of their versions, and the
// updates it keeps itself. The app's own updates are another thing, and nothing of them is here.

/** What a computer says it can do of this, beside its profiles. One of before names none of what it cannot, and is never
 * asked that. */
data class UpdateAbility(
    /** It tells the versions of its agents (0.26). */
    val versions: Boolean = false,
    /** It keeps the updates of its agents, and runs them one after another (0.42.2). */
    val agents: Boolean = false,
    /** It tells and updates its own Moonship, and that of the computers it leads to (0.47). */
    val moonship: Boolean = false,
) {
    companion object {
        /** Out of the answer to `profiles` (tag 62); none where that does not read. */
        fun answer(text: String): UpdateAbility? = told(text)?.let {
            UpdateAbility(it.opt("agentVersions") == true, it.opt("agentUpdates") == true, it.opt("moonshipUpdates") == true)
        }
    }
}

/** What a computer does of itself about newer versions, of its Moonship and of its agents, as it tells it with its list
 * (0.47). */
data class ByItself(val moonship: How, val agents: How) {
    enum class How(internal val word: String) {
        /** It brings them, once no agent is disturbed by that. */
        Install("install"),
        /** It looks for them, and tells. */
        Check("check"),
        Off("off"),
    }

    /** All that is newer comes there by itself. */
    val on get() = moonship == How.Install && agents == How.Install
    fun brings(moonship: Boolean) = (if (moonship) this.moonship else agents) == How.Install

    companion object {
        /** Both, as one switch sets them. */
        fun of(on: Boolean) = (if (on) How.Install else How.Check).let { ByItself(it, it) }

        /** None from a computer that does nothing of itself, or says it in words not known here. */
        internal fun of(told: JSONObject?): ByItself? {
            fun how(key: String) = How.entries.firstOrNull { it.word == told?.opt(key) }
            return ByItself(how("moonship") ?: return null, how("agents") ?: return null)
        }
    }
}

/** The version of a program on a computer, an agent's or Moonship's own, and the newest there is, as that computer read
 * them (`Request.versions`, tag 65). */
data class VersionReading(
    /** The program, by which two profiles that run one are known. */
    val program: String = "",
    val installed: String = "",
    val newest: String = "",
    val state: State = State.Unknown,
    /** What it came by, and is updated by: `npm`, `brew`, or `app` and `nix`, which nothing here can ask. */
    val method: String = "",
    /** What brings the newest: for the person, where the computer does not run it itself. */
    val command: String = "",
    /** The computer can bring the newest itself. */
    val runs: Boolean = false,
    /** The new version is laid beside the old one: nothing at work is waited for. */
    val beside: Boolean = false,
    /** What there is to say of it, as a rule why something could not be told. */
    val said: String = "",
) {
    enum class State { Current, Behind, Unknown, Missing }

    /** A newer one is out, and the computer brings it when it is asked. */
    val updatable get() = state == State.Behind && runs

    companion object {
        /** What Moonship itself is asked for by, in the place of a profile. */
        const val MOONSHIP = "moonship"

        /** None where it does not read. A state not known here is one that could not be told. */
        fun of(text: String): VersionReading? = told(text)?.let {
            VersionReading(it.word("program"), it.line("installed", 64), it.line("newest", 64), when (it.opt("state")) {
                "current" -> State.Current
                "behind" -> State.Behind
                "missing" -> State.Missing
                else -> State.Unknown
            }, it.line("method", 64), it.word("command"), it.opt("runs") == true, it.opt("beside") == true, it.line("said"))
        }
    }
}

/** An update that a computer keeps: from the moment it is asked for until what came of it is put away. */
data class UpdateEntry(
    /** Its number on the computer that keeps it. */
    val id: Long,
    val kind: Kind = Kind.Update,
    /** Every profile that runs the program, the one it is updated as first. */
    val profiles: List<String> = emptyList(),
    val title: String = profiles.firstOrNull().orEmpty(),
    /** The version there was, and the one it brings: once done, the one that is there. Empty where that is not known. */
    val from: String = "",
    val to: String = "",
    /** The other computer whose Moonship it is, as the one that keeps it calls that; empty for its own. */
    val on: String = "",
    val state: State = State.Runs,
    /** So many agents at work run the program, and are waited for. */
    val atWork: Int = 0,
    /** Nothing came from its program for so many minutes. */
    val minutes: Int = 0,
    /** What its program asks, where that could be read; why it failed, or what cut it off. */
    val says: String = "",
    /** Where it runs or ran, for as long as that Terminal is there. */
    val terminal: Int? = null,
    /** So many agents still run the version before. */
    val kept: Int = 0,
    /** A window that is open there goes on in the version before, and takes the new one on by itself once nothing unsaved
     * is open in it. */
    val windowWaits: Boolean = false,
    /** The computer began it by itself, and nobody waits for it (0.47). */
    val byItself: Boolean = false,
    /** When it was over, in seconds since 1970; 0 before that, and from a computer that does not say it. */
    val at: Long = 0,
) {
    /** It is done, and nobody waited for it: it says when that was until the next one comes, and nobody puts it away. */
    val stays get() = byItself && state == State.Done

    /** One that a later version names is an update for all this one knows. */
    enum class Kind { Update, Install, Moonship }

    /** In the order an update goes through them. */
    enum class State {
        /** For agents at work, or for those before it. */
        Waits, Queued,
        Runs, Asks, Quiet,
        Done, Failed, Cut;

        /** Nothing of it is still to come. */
        val over get() = this >= Done
        /** It did not begin yet. */
        val toBegin get() = this <= Queued
    }

    companion object {
        /** More than a computer has agents. */
        private const val MOST = 256

        /** All that a computer keeps, in the order they are run; what does not read is left out. */
        fun book(text: String): List<UpdateEntry> {
            val rows = if (text.isBlank()) null else try { boundedJson(text.encodeToByteArray(), MIB) as? JSONArray } catch (_: Exception) { null }
            return if (rows == null) emptyList() else (0 until minOf(rows.length(), MOST)).mapNotNull { (rows.opt(it) as? JSONObject)?.let(::of) }.distinctBy { it.id }
        }

        private fun of(told: JSONObject): UpdateEntry? {
            val id = told.many("id") ?: return null
            val state = told.opt("state") as? String ?: return null
            fun count(key: String) = (told.many(key) ?: 0).coerceAtMost(1_000_000).toInt()
            val profile = told.line("profile", 256)
            val also = (told.opt("profiles") as? JSONArray)?.let { all ->
                (0 until minOf(all.length(), MOST)).mapNotNull { (all.opt(it) as? String)?.takeIf { name -> name.safeLabel(256) } }
            }.orEmpty()
            return UpdateEntry(id, when (told.opt("kind")) {
                "install" -> Kind.Install
                "moonship" -> Kind.Moonship
                else -> Kind.Update
            }, also.ifEmpty { listOf(profile).filter(String::isNotEmpty) }, told.line("title").ifEmpty { profile }, told.line("from", 64), told.line("to", 64),
                (told.opt("on") as? String).orEmpty(), when (state) {
                    "waits" -> State.Waits
                    "queued" -> State.Queued
                    "asks" -> State.Asks
                    "quiet" -> State.Quiet
                    "done" -> State.Done
                    "failed" -> State.Failed
                    "cut" -> State.Cut
                    // One that a later version tells goes on, for all this one knows.
                    else -> State.Runs
                }, count("at_work"), count("minutes"), told.line("says"), told.many("terminal")?.takeIf { it in 1..Int.MAX_VALUE }?.toInt(), count("kept"),
                told.opt("window") == "waits", told.opt("by_itself") == true, told.many("at") ?: 0)
        }
    }
}

/** What a computer is asked to bring up to date: a word of `start`. */
data class UpdateOrder(
    val kind: UpdateEntry.Kind,
    /** Every profile that runs the program, the one it is updated as first. */
    val profiles: List<String>,
    val title: String,
    val from: String = "",
    val to: String = "",
    val beside: Boolean = false,
    /** The other computer whose Moonship it is, as the one that is asked calls that; empty for its own. */
    val on: String = "",
) {
    /** As the computer reads it. */
    val word: String get() = JSONObject().put("kind", when (kind) {
        UpdateEntry.Kind.Update -> "update"
        UpdateEntry.Kind.Install -> "install"
        UpdateEntry.Kind.Moonship -> "moonship"
    }).put("profile", profiles.firstOrNull().orEmpty()).put("title", title).apply {
        if (profiles.size > 1) put("profiles", JSONArray(profiles))
        for ((key, value) in listOf("from" to from, "to" to to, "on" to on)) if (value.isNotEmpty()) put(key, value)
        if (beside) put("beside", true)
    }.toString()

    companion object {
        /** Moonship: of the computer that is asked, or of another one of its own, which it calls [on]. */
        fun moonship(from: String, to: String, title: String = "Moonship", on: String = "") =
            UpdateOrder(UpdateEntry.Kind.Moonship, listOf(VersionReading.MOONSHIP), title, from, to, on = on)
    }
}

/** One thing that is kept up to date on a computer: its Moonship, or a program of an agent with every profile that runs it. */
data class UpdateThing(
    /** Those that run the program, in the computer's order; none for Moonship. */
    val profiles: List<AgentProfile>,
    val reading: VersionReading,
    /** Its update, where one is under way or what came of it is told yet. */
    val entry: UpdateEntry? = null,
    /** What an update says it is of, where no profile here has it: a computer that this phone has not, or an agent that is not in the list. */
    val named: String = "",
) {
    val isMoonship get() = profiles.isEmpty() && (entry == null || entry.kind == UpdateEntry.Kind.Moonship)
    /** One of these on its computer. */
    val id get() = if (named.isNotEmpty()) "entry/${entry?.id}" else profiles.firstOrNull()?.id ?: VersionReading.MOONSHIP

    /** By its agent where several profiles run it, as the computer calls it. */
    val title get() = named.ifEmpty { if (profiles.size > 1) profiles.first().program.label else profiles.firstOrNull()?.title ?: "Moonship" }

    /** A newer version is out that is not there yet. What a computer keeps of an update that did not go through is old news once the version is there. */
    val behind get() = underWay || reading.state == VersionReading.State.Behind && (entry?.state != UpdateEntry.State.Done || entry.stays && entry.to != reading.newest)
    val underWay get() = entry != null && !entry.state.over
    /** What came of its update is still to be told. */
    val told get() = entry?.takeIf { it.state.over && !it.stays && (it.state == UpdateEntry.State.Done || reading.state != VersionReading.State.Current) }
    /** What brought the version that is there by itself, until a newer one is out. */
    val came get() = entry?.takeIf { it.stays && !behind && (it.to.isEmpty() || it.to == reading.installed) }
    /** It has something to tell, or a newer version is out: all else is quiet. */
    val stands get() = behind || told != null
    /** The computer brings it once it is asked, and was not yet, or in vain. */
    val startable get() = reading.updatable && behind && !underWay

    /** A person has to see to it, on a computer that does so much by itself ([itself]): its update asks something or did not go through, or it is behind and does not come
     * by itself. One that began by itself waits for nobody as long as it goes on. */
    fun needs(itself: ByItself?): Boolean = when {
        entry != null && underWay -> !entry.byItself && (entry.state == UpdateEntry.State.Asks || entry.state == UpdateEntry.State.Quiet && entry.minutes > 0)
        told != null -> told?.state != UpdateEntry.State.Done
        else -> behind && !(reading.runs && itself?.brings(isMoonship) == true)
    }

    /** What asks for its update. */
    val order get() = if (isMoonship) UpdateOrder.moonship(reading.installed, reading.newest)
        else UpdateOrder(UpdateEntry.Kind.Update, profiles.map { it.id }, title, reading.installed, reading.newest, reading.beside)

    companion object {
        /** The agents of a computer, each program once, in the order it has its profiles. Left out is what is not installed there, and what it told nothing of.
         * An update that is under way has its place also before that, and where its agent is in the list no more. */
        fun agents(profiles: List<AgentProfile>, readings: Map<String, VersionReading>, book: List<UpdateEntry>): List<UpdateThing> {
            val programs = LinkedHashMap<String, Pair<VersionReading, MutableList<AgentProfile>>>()
            for (profile in profiles) {
                val reading = readings[profile.id]?.takeIf { it.state != VersionReading.State.Missing } ?: continue
                programs.getOrPut(reading.program.ifEmpty { "\u0000" + profile.id }) { reading to mutableListOf() }.second += profile
            }
            val updates = book.filter { it.kind == UpdateEntry.Kind.Update }
            val met = HashSet<Long>()
            val things = programs.values.map { (reading, runs) ->
                val ids = runs.map { it.id }
                val entry = updates.lastOrNull { entry -> entry.profiles.any(ids::contains) }
                updates.filter { entry -> entry.profiles.any(ids::contains) }.mapTo(met) { it.id }
                UpdateThing(runs, reading, entry)
            }
            return things + updates.filter { it.id !in met && !it.state.over }.map { entry ->
                val runs = profiles.filter { it.id in entry.profiles }
                UpdateThing(runs, VersionReading(installed = entry.from, newest = entry.to), entry, if (runs.isEmpty()) entry.title else "")
            }
        }

        /** As a page has them: first what is behind or has something to tell, and in each part Moonship before the agents. */
        fun inOrder(things: List<UpdateThing>) = things.sortedBy { (if (it.stands) 0 else 2) + if (it.isMoonship) 0 else 1 }
    }
}

/** The updates that a computer keeps, as it is asked for them (tag 131): the whole book is the answer to everything but
 * [show]. Only for a computer that says it keeps them ([UpdateAbility.agents]). */
class UpdateBook(private val send: suspend (Request) -> Reply) {
    suspend fun list() = ask("list")
    suspend fun start(orders: List<UpdateOrder>) = ask("start", *orders.map { it.word }.toTypedArray())
    /** It waits for the agents at work no longer. */
    suspend fun now(id: Long) = ask("now", "$id")
    /** It is taken back, for as long as it did not begin. */
    suspend fun out(id: Long) = ask("out", "$id")
    suspend fun again(id: Long) = ask("again", "$id")
    /** What came of it is known. */
    suspend fun away(id: Long) = ask("away", "$id")
    /** Its Terminal is a tab from now on. */
    suspend fun show(id: Long): Int = (send(Request.updates("show", "$id")) as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)

    /** From now on newer versions of its Moonship and of its agents come by themselves, or are only told: what the computer does of itself then (0.47). */
    suspend fun byItself(on: Boolean): ByItself {
        val how = (if (on) ByItself.How.Install else ByItself.How.Check).word
        text("by-itself", "moonship", how)
        return ByItself.of(told(text("by-itself", "agents", how))) ?: throw LinkException(Failure.Invalid)
    }

    private suspend fun ask(vararg words: String): List<UpdateEntry> = UpdateEntry.book(text(*words))
    private suspend fun text(vararg words: String): String = (send(Request.updates(*words)) as? Reply.Text)?.text ?: throw LinkException(Failure.Invalid)
}

internal fun told(text: String): JSONObject? = try { boundedJson(text.encodeToByteArray(), 4 * MIB) as? JSONObject } catch (_: Exception) { null }

/** What is no words but has to stay as it is: a path, a command. None where something in it could not be seen. */
internal fun JSONObject.word(key: String) = (opt(key) as? String)?.takeIf { it.safeLabel(4096) }.orEmpty()

/** Words as they may be shown, on one line. */
internal fun JSONObject.line(key: String, most: Int = 600) = (opt(key) as? String)?.let { oneLine(it, most) }.orEmpty()

/** A whole number of at least 0, or none. */
internal fun JSONObject.many(key: String): Long? = opt(key).let { if (it is Int || it is Long) (it as Number).toLong().takeIf { n -> n >= 0 } else null }
