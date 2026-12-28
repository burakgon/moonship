package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote
import com.bgnresearch.moonship.bridge.WroteTimes
import org.json.JSONArray
import org.json.JSONObject

/** What a computer told last for the list, as it is kept on this phone: what its projects, the work in them and the conversations there are called, which conversation each Terminal has, and
 * when the person last wrote in each. How any of it goes is not among it, nor what they put away. */
internal object StockKeeping {
    private const val VERSION = 1
    private const val MOST = 1024

    fun write(stock: Stock, now: Long): String {
        val marks = stock.sidebar.list
        fun away(row: ListRow) = marks?.put(row, now) != null
        fun Collection<WorkspaceInfo>.kept() = JSONArray(filterNot { away(ListRow(workspace = it.id)) }.map { ws -> workspace(ws, ws.terminals.filterNot { away(ListRow(terminal = it)) }) })
        return JSONObject().put("version", VERSION).put("keeper", stock.keeper).put("workspaces", stock.workspaces.kept()).put("temps", stock.temps.kept())
            .put("tabs", JSONArray(stock.sidebar.ordered.mapNotNull(stock.tabs::get).map { tab ->
                JSONObject().put("id", tab.id).put("name", tab.name).put("program", tab.facts.program).put("app", tab.facts.app).put("chat", tab.facts.conversation).put("agent", tab.isAgent)
                    .put("folder", tab.facts.folder).put("title", stock.titles[tab.id]).put("account", stock.accounts[tab.id]).put("parent", stock.sidebar.parents[tab.id])
                    .put("own", stock.sidebar.chats[tab.id]).put("talk", stock.sidebar.talks[tab.id])
            })).put("pins", JSONArray(stock.sidebar.pins.toList())).put("last", JSONObject(stock.last))
            .put("wrote", marks?.wrote?.let { told -> JSONObject().put("workspaces", times(told.workspaces)).put("terminals", times(told.terminals)).put("projects", times(told.projects)) })
            .put("touched", JSONObject(marks?.touched.orEmpty().mapKeys { it.key.word })).toString()
    }

    /** What is there of the computer [id]. */
    fun read(text: String, id: String): Stock? {
        val json = JSONObject(text)
        if (json.optInt("version") != VERSION) return null
        val tabs = json.optJSONArray("tabs").objects(MOST).map { tab ->
            Tab(Facts(tab.getInt("id"), program = tab.optString("program"), app = tab.optString("app"), conversation = tab.optBoolean("chat"), folder = tab.optString("folder"),
                status = if (tab.optBoolean("agent")) "idle" else ""), Signal.None, tab.optString("name"), "") to tab
        }
        val ids = tabs.map { it.first.id }
        val parents = tabs.mapNotNull { (tab, it) -> it.optInt("parent").takeIf(ids::contains)?.let { of -> tab.id to of } }.toMap()
        fun workspaces(name: String) = json.optJSONArray(name).objects(MOST).map { it.workspace(ids) }
        val wrote = json.optJSONObject("wrote")?.let { told ->
            WroteTimes(told.times("workspaces"), told.times("terminals").mapNotNull { (id, at) -> id.toIntOrNull()?.let { it to at } }.toMap(), told.times("projects"))
        }
        val touched = json.optJSONObject("touched").let { all -> all?.keys()?.asSequence().orEmpty().associate { word ->
            (word.toIntOrNull()?.let { ListRow(terminal = it) } ?: ListRow(workspace = word)) to all!!.getLong(word)
        } }
        val pins = json.optJSONArray("pins").let { all -> (0 until (all?.length() ?: 0)).mapTo(HashSet()) { all!!.getInt(it) } }
        val last = json.optJSONObject("last").let { all -> all?.keys()?.asSequence().orEmpty().associateWith { all!!.getInt(it) } }
        fun named(name: String) = tabs.mapNotNull { (tab, it) -> it.string(name)?.let { chat -> tab.id to chat } }.toMap()
        return Stock(workspaces("workspaces"), Sidebar(ids.filter { it !in parents }.map { Pane.Terminal(it) }, pins, parents = parents, chats = named("own"), talks = named("talk"),
            list = ListMarks(touched = touched, wrote = wrote)),
            tabs.associate { it.first.id to it.first }, id, temps = workspaces("temps"), last = last, titles = tabs.mapNotNull { (tab, it) -> it.string("title")?.let { tab.id to it } }.toMap(),
            accounts = tabs.mapNotNull { (tab, it) -> (it.opt("account") as? Int)?.takeIf(AgentProfile.COLOURS.indices::contains)?.let { hue -> tab.id to hue } }.toMap(), keeper = json.string("keeper"))
    }

    private fun workspace(ws: WorkspaceInfo, terminals: List<Int>) = JSONObject().put("id", ws.id).put("project", ws.project).put("root", ws.root).put("name", ws.name).put("folder", ws.folder)
        .put("branch", ws.on).put("git", ws.hasGit).put("terminals", JSONArray(terminals)).put("color", ws.color).put("mark", ws.mark).put("pinned", ws.pinned).put("archived", ws.archived)
        .put("added", ws.added).put("named", ws.named).put("temp", ws.temp).put("general", ws.general).put("saved", ws.saved).put("missing", ws.missing)

    private fun JSONObject.workspace(there: List<Int>) = WorkspaceInfo(getString("id"), getString("project"), getString("root"), getString("name"), getString("folder"), optString("branch"),
        optJSONArray("terminals").let { all -> (0 until (all?.length() ?: 0)).map { all!!.getInt(it) } }.filter(there::contains), git = optBoolean("git"), color = opt("color") as? Int,
        mark = optString("mark"), pinned = optBoolean("pinned"), archived = optBoolean("archived"), added = opt("added") as? Int, named = optBoolean("named"), temp = optBoolean("temp"),
        general = optBoolean("general"), saved = optBoolean("saved"), missing = optBoolean("missing"))

    private fun times(told: Map<*, Wrote>) = JSONObject(told.entries.associate { (key, at) -> key.toString() to JSONArray(listOf(at.wrote, at.looked)) })
    private fun JSONObject.times(name: String): Map<String, Wrote> = optJSONObject(name).let { all ->
        all?.keys()?.asSequence().orEmpty().associateWith { key -> all!!.getJSONArray(key).let { Wrote(it.getLong(0), it.getLong(1)) } }
    }

    private fun JSONObject.string(name: String) = (opt(name) as? String)?.takeIf { it.isNotEmpty() }
}
