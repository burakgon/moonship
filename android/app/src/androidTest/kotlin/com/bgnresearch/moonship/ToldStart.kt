package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Wrote
import com.bgnresearch.moonship.bridge.WroteTimes
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject

/** Computers that are made up, with what new work can begin in on them. On a wire of its own each does there what is asked of it: it makes, clones and adds projects, starts in them, and
 * tells what it has then. They are made and told on the main thread. */
internal class ToldStart(private val activity: ComponentActivity) {
    val fleet = ViewModelProvider(activity)[Fleet::class.java]

    /** One more computer, the first of them the one this phone is connected with. */
    fun site(name: String, home: String = "/home/ada", tells: ToldSite.() -> Unit = {}): ToldSite {
        val first = fleet.saved.firstOrNull()
        val profile = Profile(name, if (first == null) Endpoint("192.0.2.1", "guest") else Profile.NOWHERE, automatic = false,
            through = if (first == null) emptyList() else listOf(Via(first.id, name)))
        return ToldSite(activity, Computer(activity.application as MoonshipApp, profile) { null }, home).apply(tells).also {
            it.answers(true)
            fleet.saved.add(it.host)
        }
    }

    /** All of them go, with what stands open to them and what was written for them. */
    fun over() {
        fleet.reset()
        for (host in fleet.saved) {
            host.bridge?.close()
            fleet.finds.forget(host.id)
        }
        val starts = fleet.app.starts
        fleet.starts.toList().forEach { fleet.giveUp(it) }
        generateSequence { starts.waiting() ?: starts.lost().firstOrNull()?.draft }.forEach(starts::end)
        StartKind.entries.forEach(starts.kept::used)
        fleet.saved.clear()
    }
}

/** One of them. What it has is changed by the test and by what is asked of it, each on its own thread. */
internal class ToldSite(private val activity: ComponentActivity, val host: Computer, val home: String) {
    class Row(val name: String, val root: String, val origin: String = "", val git: Boolean = true, val folder: String = root, val work: String = name, val branch: String = if (git) "main" else "",
        val gone: Boolean = false, @Volatile var tabs: List<Int> = emptyList(), val temp: Boolean = false, val id: String = (if (temp) "t" else "w") + folder.replace('/', '-') + if (folder == root) "" else "-$work") {
        /** When the person last wrote in it, in seconds since 1970. */
        @Volatile var wrote = 0L
        /** What the conversations in it made that could be a project; and those that came here from none, each with where it was and what stayed there. */
        val made = CopyOnWriteArrayList<Pair<Int, String>>()
        val moved = CopyOnWriteArrayList<Moved>()
    }
    class Clone(val key: String, val id: String, val order: JSONObject, @Volatile var terminal: Int?, @Volatile var state: String = "cloning", @Volatile var why: String = "", @Volatile var detail: String = "")

    class Moved(val terminal: Int, val from: Row, val loose: List<String>, val anew: Boolean)

    val rows = CopyOnWriteArrayList<Row>()
    val clones = CopyOnWriteArrayList<Clone>()
    /** The folders that are no project yet. */
    val folders = CopyOnWriteArrayList<JSONObject>()
    val usual = "$home/Developer"
    @Volatile var usualThere = true
    @Volatile var git = true
    @Volatile var install = "sudo apt install git"
    @Volatile var github: String? = "ada"
    @Volatile var own = listOf("orbit", "atlas", "lantern", "kite", "kite-docs", "glider")
    /** It has the version that makes, brings and adds projects. */
    @Volatile var begins = true
    /** The agents that can be talked with in a chat there. */
    @Volatile var chats = listOf("claude", "codex")
    /** What stands at an address, by its server, owner and name: where nothing is said of one it is open. */
    val looks = ConcurrentHashMap<String, JSONObject>()
    /** What another computer would not get of a project, by its folder. */
    val left = ConcurrentHashMap<String, JSONObject>()
    /** How far a clone is, and what it waits for. */
    @Volatile var percent = 43
    @Volatile var waits = ""
    /** What it was asked, each in its words; and what it refuses with which, by the first of its words. */
    val heard: MutableList<String> = Collections.synchronizedList(ArrayList())
    val refuses = ConcurrentHashMap<String, String>()
    /** The orders it had, by their keys, and what it answered. */
    val orders = ConcurrentHashMap<String, String>()
    @Volatile private var terminal = 0
    private var named = 0

    fun project(name: String, origin: String = "github.com/ada/$name", git: Boolean = true, at: String = "$usual/$name", gone: Boolean = false, hours: Int = 1, vararg tabs: String): Row =
        Row(name, at, if (git) origin else "", git, gone = gone).also {
            it.wrote = now() - hours * 3_600
            rows.add(it)
            it.tabs = tabs.map(::tab)
        }

    /** Work of the project in a folder of its own. */
    fun work(name: String, of: Row, vararg tabs: String) = Row(of.name, of.root, of.origin, true, "$home/ws/${of.name}/$name", name, "ms/$name").also {
        it.wrote = of.wrote
        rows.add(it)
        it.tabs = tabs.map(::tab)
    }

    fun folder(name: String, origin: String = "github.com/ada/$name", git: Boolean = true, days: Int = 3, at: String = "$usual/$name") {
        folders += JSONObject().put("folder", at).put("git", git).put("agents", JSONArray(listOf("claude"))).put("last", now() - days * 86_400).putOpt("origin", origin.takeIf { git && it.isNotEmpty() })
    }

    /** A Terminal of an agent that is called so, or of a shell alone where [program] is none, there from now on. */
    fun tab(title: String, program: String = "claude", folder: String = home): Int {
        val id = ++terminal
        val agent = program.isNotEmpty()
        activity.runOnUiThread {
            host.facts[id] = Facts(id, title, program = program, app = program, status = if (agent) "idle" else "", conversation = agent, folder = folder)
            host.sessions.getOrPut(id) { Session(host, id) }
            tells()
        }
        return id
    }

    /** A conversation without a project, in the home folder or another [folder]; [made] are the folders of its own by their names, and [loose] the files it left where it is. */
    fun talk(title: String, folder: String = home, program: String = "claude", made: List<String> = emptyList(), loose: List<String> = emptyList()): Int {
        val row = rows.firstOrNull { it.temp && it.folder == folder } ?: Row(folder.leaf, folder, git = false, temp = true).also(rows::add)
        val id = tab(title, program, folder)
        row.tabs += id
        row.wrote = now()
        row.made += made.map { id to if (it.startsWith('/')) it else "$usual/$it" }
        looks(id) {
            put("kind", if (program.isEmpty()) "shell" else "talk").put("now", folder).put("agent", if (program == "agy") "Antigravity" else "Claude Code").put("goes", if (program == "agy") "summary" else "whole").put("loose", JSONArray(loose))
            put("own", JSONArray(row.made.filter { it.first == id }.reversed().map { (_, at) -> JSONObject().put("folder", at).put("how", "made").put("git", true).put("goes", getString("goes")) }
                .ifEmpty { listOf(JSONObject().put("folder", folder).put("how", "works").put("goes", "stays")).takeIf { program.isEmpty() }.orEmpty() }))
        }
        activity.runOnUiThread { tells() }
        return id
    }

    /** What it tells of a conversation that is to go into a project, by its Terminal. */
    private val turns = ConcurrentHashMap<Int, JSONObject>()
    fun looks(terminal: Int, change: JSONObject.() -> Unit) { turns[terminal] = JSONObject((turns[terminal] ?: ok().put("can", true).put("kind", "talk")).toString()).apply(change) }
    /** A folder that is none of its own making is asked about in the conversation; until then all is as it was. */
    @Volatile var trusts = true
    private var turned: (() -> Unit)? = null
    fun trusted(yes: Boolean) {
        if (yes) turned?.invoke()
        turned = null
        soon()
    }

    /** It is there, on a wire of its own, or does not answer. */
    fun answers(on: Boolean) {
        host.now("background", false)
        if (on) {
            val bridge = ToldWire { request, words -> if (request == ToldWire.PROJECTS) answer(words) else throw ToldWire.No("Unknown request.") }.bridge()
            bridge.start()
            host.now("link", Connected(host.profile.name, bridge = bridge, fileAccess = true))
            host.now("connectionId", host.connectionId + 1)
        } else {
            host.bridge?.close()
            host.now("link", null)
        }
        host.now("phase", if (on) Phase.Online else Phase.Stopped)
        tells()
    }

    /** Tells what it has by now. */
    fun tells() {
        val all = rows.toList()
        host.now("sidebar", Sidebar(host.sessions.keys.sorted().map { Pane.Terminal(it) }, list = ListMarks(all.flatMap { row -> row.tabs.map { it to row.id } }.toMap(),
            wrote = WroteTimes(all.associate { it.id to Wrote(it.wrote, it.wrote) }, emptyMap(), all.filter { !it.temp }.groupBy { it.root }.mapValues { (_, those) -> those.maxOf { it.wrote }.let { Wrote(it, it) } }))))
        if (host.interactive) host.projects.take(runBlocking { ProjectDirectory { Reply.Text(listing().toString()) }.list()!! })
    }

    // On the wire.

    private fun now() = System.currentTimeMillis() / 1000
    private fun ok() = JSONObject().put("version", 1)

    /** The line goes away as it answers what begins with this word: it is done, and nobody hears of it. */
    @Volatile var loses: String? = null

    private fun answer(words: List<String>): String {
        val answer = done(words)
        if (words.first() != loses) return answer
        loses = null
        activity.runOnUiThread { answers(false) }
        throw LinkException(Failure.Offline)
    }

    @Synchronized private fun done(words: List<String>): String {
        heard += words.joinToString(" ")
        refuses[words.first()]?.let { throw ToldWire.No(it) }
        if (!begins && words.first() in LATER) throw ToldWire.No("Unknown Projects command.")
        return when (words.first()) {
            "list" -> listing()
            "bases" -> ok().put("bases", JSONArray().put(JSONObject().put("key", "0".repeat(64)).put("name", "main").put("detail", "Default branch").put("short", "d277d5201"))
                .put(JSONObject().put("key", "1".repeat(64)).put("name", "wind-tunnel").put("detail", "Branch").put("short", "7e59c202c"))).put("changed", 2)
            "settings" -> ok().put("branch", "{user}/{name}").put("user", "ada")
            "places" -> places()
            "repositories" -> own.filter { words.getOrNull(1) != "--find" || words[2].lowercase() in it }.let { found ->
                ok().put("login", github.orEmpty()).put("repositories", JSONArray(found.map { JSONObject().put("name", "ada/$it").put("private", it == "glider") }))
            }
            "look" -> looked(words[1])
            "check" -> checked(words[1])
            "left" -> left[words[1]] ?: ok().put("commits", 0).put("changed", 0)
            "add" -> { rows.add(Row(words[1].leaf, words[1], git = false)); listing() }
            "share", "create" -> started(rows.first { it.id == words[1] }, words)
            "temp" -> loose(words)
            "begin" -> return orders.getOrPut(words[1]) { begin(words[1], JSONObject(words[2])).toString() }
            "coming" -> clones.first { it.id == words[1] }.let { one ->
                ok().put("state", one.state).put("percent", percent).put("waits", waits).put("why", one.why).put("detail", one.detail).put("order", one.order)
                    .put("said", JSONArray(listOfNotNull(one.order.optJSONObject("start")?.optString("words")?.ifEmpty { null })))
            }
            "coming-stop" -> ok().also { clones.filter { it.id == words[1] }.forEach { it.terminal?.let(::closes) }; clones.removeAll { it.id == words[1] }; soon() }
            "coming-done" -> ok().also { clones.removeAll { it.id == words[1] }; soon() }
            "turn-look" -> looks(words[1].toInt())
            "turn" -> return orders.getOrPut(words[2]) { turn(words[1].toInt(), JSONObject(words[3])).toString() }
            "turn-undo" -> ok().also { undone(words[1].toInt()) }
            else -> throw ToldWire.No("Unknown Projects command.")
        }.toString()
    }

    /** The app hears of it as it would from a computer that is there: by itself, a moment later. */
    private fun soon() = activity.runOnUiThread { tells() }

    private fun looks(terminal: Int): JSONObject {
        val at = rows.firstOrNull { terminal in it.tabs && it.temp } ?: throw ToldWire.No("It is in a project already.")
        val told = JSONObject((turns[terminal] ?: ok().put("can", true).put("kind", "talk").put("agent", "Claude Code").put("now", at.folder)).toString())
        // One of its folders is a project by now, or work in one.
        val own = told.optJSONArray("own")?.optJSONObject(0)?.getString("folder")
        rows.firstOrNull { !it.temp && it.folder == own }?.let { its -> told.put("project", JSONObject().put("id", rows.first { it.root == its.root && it.folder == it.root }.id).put("name", its.name).put("work", its.id)) }
        return told
    }

    private fun turn(terminal: Int, to: JSONObject): JSONObject {
        val from = rows.firstOrNull { terminal in it.tabs && it.temp } ?: throw ToldWire.No("It is in a project already.")
        val folder = to.optString("folder")
        val own = to.getString("to") == "own"
        val project = rows.firstOrNull { it.id == to.optString("work").ifEmpty { to.optString("id") } }
        if (to.getString("to") == "new" && rows.any { it.folder == folder }) throw ToldWire.No("${folder.leaf} is there already. Choose another name.")
        val row = when (to.getString("to")) {
            "own", "new" -> Row(to.optString("title").ifEmpty { folder.leaf }, folder)
            "branch" -> Row(project!!.name, project.root, folder = "$home/ws/${project.name}/tide", work = "tide", branch = "ada/tide")
            else -> project!!
        }
        val goes = {
            from.tabs -= terminal
            row.tabs += terminal
            row.wrote = now()
            row.moved += Moved(terminal, from, turns[terminal]?.optJSONArray("loose")?.let { all -> (0 until all.length()).map(all::getString) }.orEmpty(), anew = row !in rows)
            if (row !in rows) rows.add(row)
            if (from.tabs.isEmpty()) rows.remove(from)
        }
        if (own && !trusts) turned = goes else goes()
        soon()
        return ok().put("state", if (own && !trusts) "trust" else "there").put("terminal", terminal).put("id", row.id).put("with", JSONArray())
    }

    private fun undone(terminal: Int) {
        val (row, moved) = rows.firstNotNullOfOrNull { row -> row.moved.firstOrNull { it.terminal == terminal }?.let { row to it } } ?: throw ToldWire.No("It has gone on there since, so it cannot be taken back.")
        row.tabs -= terminal
        row.moved.remove(moved)
        if (moved.anew) rows.remove(row)
        if (moved.from !in rows) rows.add(moved.from)
        moved.from.tabs += terminal
        soon()
    }

    private fun row(row: Row) = JSONObject().put("id", row.id).put("project", row.name).put("root", row.root).put("name", row.work).put("folder", row.folder).put("branch", row.branch)
        .put("terminals", JSONArray(row.tabs)).put("git", row.git).putOpt("origin", row.origin.takeIf { it.isNotEmpty() && row.folder == row.root }).putOpt("gone", true.takeIf { row.gone })
        // For files of all kinds, and so no project.
        .putOpt("general", true.takeIf { row.temp && (row.folder == home || row.folder in listOf("Desktop", "Documents", "Downloads", "Developer").map { "$home/$it" }) })
        .putOpt("made", row.made.filter { it.first in row.tabs }.takeIf { it.isNotEmpty() }?.let { all -> JSONArray(all.map { (id, at) -> JSONObject().put("terminal", id).put("folder", at).put("name", at.leaf) }) })
        .putOpt("moved", row.moved.toList().takeIf { it.isNotEmpty() }?.let { all -> JSONArray(all.map { JSONObject().put("terminal", it.terminal).put("folder", row.folder).put("from", it.from.folder).put("left", it.loose.joinToString()).put("loose", JSONArray(it.loose)) }) })

    private fun listing(): JSONObject {
        val agents = JSONArray(listOf("claude", "codex"))
        fun profile(id: String, title: String) = JSONObject().put("id", id).put("agent", id).put("title", title)
        val json = ok().put("workspaces", JSONArray(rows.filter { !it.temp }.map(::row))).put("agents", agents).put("sharedWorkspaces", true).put("workspaceTasks", true).put("taskAgents", agents)
            .put("chatAgents", JSONArray(chats)).put("profiles", JSONArray(listOf(profile("claude", "Claude Code"), profile("codex", "Codex")))).put("actions", true)
            .put("lastStart", JSONObject().put("profile", "claude").put("place", "folder").put("always", "claude"))
        if (begins) json.put("begin", 1).put("turns", 1).put("tempProjects", true).put("temps", JSONArray(rows.filter { it.temp }.map { row(it).put("temp", true) }))
            .put("coming", JSONArray(clones.map { JSONObject().put("id", it.id).put("key", it.key).put("folder", it.order.getString("folder")).put("title", it.order.getString("folder").leaf)
                .put("address", RepositoryPlace.pasted(it.order.getString("address"))!!.origin).putOpt("terminal", it.terminal).put("state", it.state).put("why", it.why).put("words", it.order.has("start")) }))
        return json
    }

    private fun places() = ok().put("home", home).put("usual", usual).put("usualThere", usualThere).put("last", JSONArray(listOf("$home/work"))).put("general", JSONArray(listOf(usual, "$home/Downloads", "$home/Desktop")))
        .put("git", git).put("gitInstall", if (git) "" else install).putOpt("github", github).put("folders", JSONArray(folders.filter { one -> rows.none { it.root == one.getString("folder") } }))

    private fun looked(address: String): JSONObject {
        val place = RepositoryPlace.pasted(address)!!
        if (!git) return ok().put("state", "nogit")
        return looks[place.origin]?.let { JSONObject(it.toString()).put("version", 1) } ?: ok().put("state", "open").put("origin", place.origin).put("default", "main")
    }

    private fun checked(folder: String): JSONObject {
        val project = rows.firstOrNull { it.folder.equals(folder, true) }
        val taken = if (project != null) "project" else if (folders.any { it.getString("folder").equals(folder, true) }) "folder" else "no"
        return ok().put("folder", folder).put("taken", taken).putOpt("project", project?.id).put("writes", !folder.startsWith("/srv")).put("makes", JSONArray(if (usualThere || !folder.startsWith(usual)) emptyList() else listOf(usual)))
    }

    private fun started(row: Row, words: List<String>): JSONObject {
        val name = words[2].ifEmpty { words.last().take(40) }
        val id = tab(name)
        if (words.first() == "create") rows.add(Row(row.name, row.root, folder = "$home/ws/${row.name}/$name", work = name, branch = "ada/$name", tabs = listOf(id)).also { it.wrote = now() }) else row.tabs += id
        soon()
        return ok().put("terminal", id)
    }

    private fun loose(words: List<String>): JSONObject {
        val row = rows.firstOrNull { it.temp && it.folder == words[1] } ?: Row(words[1].leaf, words[1], git = false, temp = true).also(rows::add)
        val id = tab(words.getOrNull(words.indexOf("--task") + 1)?.takeIf { "--task" in words }?.take(40) ?: "Terminal")
        row.tabs += id
        row.wrote = now()
        soon()
        return ok().put("terminal", id).put("id", row.id)
    }

    private fun begin(key: String, order: JSONObject): JSONObject {
        val folder = order.getString("folder")
        val start = order.optJSONObject("start")
        val there = rows.firstOrNull { it.root == folder && it.folder == folder }
        fun started() = start?.let { tab(it.optString("words").take(40).ifEmpty { it.optString("name") }) }
        if (order.getString("kind") == "clone" && there == null) {
            val before = clones.firstOrNull { it.order.getString("folder") == folder }
            if (before != null) clones.remove(before)
            val clone = Clone(key, before?.id ?: "c-${++named}", order, started())
            clones.add(clone)
            soon()
            return ok().put("state", "coming").put("id", clone.id).put("folder", folder).putOpt("terminal", clone.terminal)
        }
        val row = there ?: Row(order.optString("title").ifEmpty { folder.leaf }, folder, folders.firstOrNull { it.getString("folder") == folder }?.optString("origin").orEmpty(), git).also {
            it.wrote = now()
            rows.add(it)
        }
        val id = started()
        if (id != null) row.tabs += id
        soon()
        return ok().put("state", "there").put("id", row.id).put("folder", folder).putOpt("terminal", id).put("git", git).put("commit", git)
    }

    /** A Terminal ends there. */
    private fun closes(id: Int) {
        for (row in rows) row.tabs -= id
        activity.runOnUiThread {
            host.sessions.remove(id)
            host.facts.remove(id)
            if (host.selected == id) host.now("selected", null)
        }
    }

    /** The clone that waits longest is there, or did not come and why. */
    @Synchronized fun arrives(why: String? = null, detail: String = "") {
        val clone = clones.first()
        if (why != null) {
            clone.terminal?.let(::closes)
            clone.terminal = null
            clone.why = why
            clone.detail = detail
            clone.state = "failed"
        } else {
            clones.remove(clone)
            rows.add(Row(clone.order.getString("folder").leaf, clone.order.getString("folder"), RepositoryPlace.pasted(clone.order.getString("address"))!!.origin, tabs = listOfNotNull(clone.terminal)).also { it.wrote = now() })
        }
        soon()
    }

    private companion object {
        /** What only a computer of now knows. */
        val LATER = setOf("places", "repositories", "look", "check", "left", "begin", "coming", "coming-stop", "coming-done", "temp", "turn-look", "turn", "turn-undo")
    }
}
