package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WroteTimes
import com.bgnresearch.moonship.bridge.Wrote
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
        generateSequence { fleet.app.starts.waiting() }.forEach(fleet.app.starts::end)
        fleet.saved.clear()
    }
}

/** One of them. What it has is changed by the test and by what is asked of it, each on its own thread. */
internal class ToldSite(private val activity: ComponentActivity, val host: Computer, val home: String) {
    class Row(val name: String, val root: String, val origin: String = "", val git: Boolean = true, val folder: String = root, val work: String = name, val branch: String = if (git) "main" else "",
        val gone: Boolean = false, @Volatile var tabs: List<Int> = emptyList(), val temp: Boolean = false, val id: String = (if (temp) "t" else "w") + folder.replace('/', '-') + if (folder == root) "" else "-$work") {
        /** When the person last wrote in it, in seconds since 1970. */
        @Volatile var wrote = 0L
    }
    class Clone(val key: String, val id: String, val order: JSONObject, @Volatile var terminal: Int?, @Volatile var state: String = "cloning", @Volatile var why: String = "", @Volatile var detail: String = "")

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

    /** A Terminal of an agent that is called so, there from now on. */
    fun tab(title: String, program: String = "claude"): Int {
        val id = ++terminal
        activity.runOnUiThread {
            host.facts[id] = Facts(id, title, program = program, app = program, status = "idle", conversation = true, folder = home)
            host.sessions.getOrPut(id) { Session(host, id) }
            tells()
        }
        return id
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

    @Synchronized private fun answer(words: List<String>): String {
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
            "coming-stop" -> ok().also { clones.removeAll { it.id == words[1] }; soon() }
            "coming-done" -> ok().also { clones.removeAll { it.id == words[1] }; soon() }
            else -> throw ToldWire.No("Unknown Projects command.")
        }.toString()
    }

    /** The app hears of it as it would from a computer that is there: by itself, a moment later. */
    private fun soon() = activity.runOnUiThread { tells() }

    private fun row(row: Row) = JSONObject().put("id", row.id).put("project", row.name).put("root", row.root).put("name", row.work).put("folder", row.folder).put("branch", row.branch)
        .put("terminals", JSONArray(row.tabs)).put("git", row.git).putOpt("origin", row.origin.takeIf { it.isNotEmpty() && row.folder == row.root }).putOpt("gone", true.takeIf { row.gone })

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

    private fun places() = ok().put("home", home).put("usual", usual).put("usualThere", usualThere).put("last", JSONArray(listOf("$home/work"))).put("general", JSONArray(listOf(home, "$home/Downloads", "$home/Desktop")))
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

    /** The clone that waits longest is there, or did not come and why. */
    @Synchronized fun arrives(why: String? = null, detail: String = "") {
        val clone = clones.first()
        if (why != null) {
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
        val LATER = setOf("places", "repositories", "look", "check", "left", "begin", "coming", "coming-stop", "coming-done", "temp")
    }
}
