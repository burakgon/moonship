package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote

/* The projects of the list: what each computer has of them ([Stock]), and what moves as one in the order that [Order] keeps ([Piece]). Their rows are in ListRows.kt. */

/** What one computer has for the list: as it tells it now, or as it told it last. */
internal class Stock(
    /** Its projects, and the work in them. */
    val workspaces: List<WorkspaceInfo>,
    val sidebar: Sidebar,
    val tabs: Map<Int, Tab>,
    /** The computer, by its id here, and what it is called. */
    val id: String = "",
    val name: String = "",
    /** It is the one this phone is connected with, and through it with the others. */
    val here: Boolean = true,
    /** It does not answer: how anything goes there is not known. */
    val lost: Boolean = false,
    /** What stands there without a project, by its folders, and what the drawer of that is called. */
    val temps: List<WorkspaceInfo> = emptyList(),
    val alone: String = "",
    /** It is reached over SSH alone and has no Moonship: no projects, and no agents that tell. */
    val bare: Boolean = false,
    /** The projects on their way there, with their times by this phone's clock. */
    val coming: List<Coming> = emptyList(),
    /** The Terminal in front, where that is one of its own. */
    val front: Int? = null,
    /** The tab used last in each workspace, by the workspace's id. */
    val last: Map<String, Int> = emptyMap(),
    /** New work on its way there, and what did not start. */
    val starts: List<Starting> = emptyList(),
    val hues: Map<String, Int> = hues(workspaces),
    /** The title of the profile each Terminal was started through, where the Sidebar names one (0.25). */
    val titles: Map<Int, String> = emptyMap(),
    /** The colour of the account each Terminal's agent runs in, where new work in its project starts with another one ([accounts]). */
    val accounts: Map<Int, Int> = emptyMap(),
    /** The same of what [starts], by its id here ([begun]). */
    val begun: Map<String, Int> = emptyMap(),
    /** Which start of its Moonship the Terminals are of, where it was kept on this phone. */
    val keeper: String? = null,
    /** What it told last, where another start of its Moonship has other Terminals than those: its projects stand as they stood then. */
    val before: Stock? = null,
    /** What else a workspace is found by: a file that is open there. */
    val holds: (WorkspaceInfo, String) -> Boolean = { _, _ -> false },
) {
    /** The same as it was told last, with what this phone knows of that computer now. How anything goes there is not known; and of another start of its Moonship than [keeper] the
     * Terminals are not those any more. */
    fun now(keeper: String?, name: String, alone: String, here: Boolean, lost: Boolean, starts: List<Starting>, begun: Map<String, Int>, front: Int?): Stock {
        val same = keeper == this.keeper
        val tabs = if (same) tabs.mapValues { (_, tab) -> Tab(tab.facts, Signal.None, tab.name, "") } else emptyMap()
        return Stock(workspaces, if (same) sidebar else Sidebar(list = sidebar.list), tabs, id, name, here, lost, temps, alone, bare, emptyList(), front, last, starts, hues, titles, accounts,
            begun, this.keeper, before = if (same) null else this)
    }
}

/** What moves as one in a project, with all that stands under it: an agent in the project's own folder, a piece of work, a folder without a project, new work on its way. */
internal class Piece(val rows: List<Row>, val time: Wrote, val pinned: Boolean = false, val front: Boolean = false) {
    init { rows.first().pinned = pinned }

    val key get() = rows.first().key
    /** A piece of work without an agent. */
    val empty get() = (rows.first() as? TaskRow)?.entry?.agents?.isEmpty() == true
    fun line() = Order.Line(key, time.wrote, alive = rows.any { !it.signal.rests }, front, pinned)
}

/** A project of one computer: what is in it, and what is on its way to it. */
internal class Block(
    val stock: Stock,
    /** Its folder there; "" for all that stands there without a project. */
    val root: String,
    val name: String,
    /** Its own folder first, where that is there. */
    val entries: List<Entry>,
    val pieces: List<Piece>,
    /** When a person last wrote in it at all, also in what was closed there since, and last looked at it. What an agent or a scheduled task began in it is later than that. */
    val time: Wrote,
    /** It is on its way itself. */
    val coming: Coming? = null,
) {
    /** What it goes by among those of all computers. */
    val key = key(stock.id, root)
    val hue get() = stock.hues[root] ?: 0
    /** The project's own folder. */
    val own = entries.firstOrNull()?.takeIf { it.own && root.isNotEmpty() }
    /** The workspace its heading stands for: that, or the first of its work. */
    val workspace: WorkspaceInfo? get() = entries.firstOrNull()?.workspace
    /** The project itself is pinned. A row in it that is stands first in it and brings it no higher. */
    val pinned = root.isNotEmpty() && entries.any { it.workspace.pinned }
    /** It was taken out of the list with all that is in it. */
    val archived = entries.any { it.workspace.archived }

    /** Where its name leads: to the conversation the person last wrote in, or where there is none, to the Terminal they last looked at. With nothing open there it is the page where new
     * work is written. [pieces] are those the list shows: what was put away is led to only where nothing else is there, and so is what was begun later than they wrote there at all. */
    fun leads(pieces: List<Piece> = this.pieces): Leads? {
        if (coming != null) return coming.terminal?.takeIf { coming.state != Coming.State.Failed }?.let(Leads::Tab) ?: Leads.Way(coming)
        // A piece of work is as late as its row says; of several agents in it each has its own time beside that.
        class Way(val to: Leads, val row: Wrote, val own: Wrote, val terminal: Int)
        fun written(those: List<Piece>): Leads? = those.flatMap { piece ->
            piece.rows.mapNotNull { row ->
                when (row) {
                    is TaskRow -> row.agent
                    is AgentRow -> row.agent
                    is StartRow -> return@mapNotNull Way(Leads.Work(row.start), piece.time, piece.time, 0)
                    else -> null
                }?.takeIf { it.talks }?.let { Way(Leads.Tab(it.terminal), last(listOf(piece.time, it.time)), it.time, it.terminal) }
            }
        }.maxWithOrNull(compareBy({ it.row.wrote <= time.wrote }, { it.row.wrote }, { it.row.looked }, { it.own.wrote }, { it.own.looked }, { -it.terminal }))?.to
        return written(pieces) ?: written(this.pieces) ?: entries.filter { it.last != null }.maxByOrNull { it.time.looked }?.last?.let(Leads::Tab)
            ?: this.pieces.filter { it.rows.first() is ShellRow }.maxByOrNull { it.time.looked }?.rows?.first()?.itself ?: begins
    }

    /** Where new work in it is written; nothing begins in one that is on its way. */
    val begins: Leads? get() = when {
        coming != null -> null
        root.isEmpty() -> Leads.Alone
        else -> workspace?.let { Leads.Page(it) }
    }

    /** What is told of it while it is shut: how many [pieces] the list shows of it, and the sign of the one that asks most. With what was put away the person is through, however it
     * ended: of that only a question counts, and nothing of what was archived. */
    fun sum(pieces: List<Piece>): Sum {
        val most = this.pieces.flatMap { it.rows }.filter { it.put == null || it.put != ListMark.Put.Archived && it.signal == Signal.Waiting }.maxByOrNull { it.signal }
            ?.takeUnless { it.signal.rests }
        // A branch counts by its conversations.
        return Sum(pieces.flatMap { it.rows }.count { it !is HelperRow && (it as? TaskRow)?.entry?.branches != true }, most?.signal ?: Signal.None, most?.takeIf { it.signal.wants }?.itself,
            most?.called.orEmpty())
    }

    companion object {
        fun key(computer: String, root: String) = "$computer/$root"
    }
}

/** The projects of this computer with what goes on in each, in the computer's own order; then what stands there without one, and those that are on their way. */
internal fun Stock.blocks(): List<Block> {
    if (bare) return shells()
    val order = sidebar.ordered.withIndex().associate { (at, id) -> id to at }
    val ways = coming.filter { way -> workspaces.none { it.root == way.folder } }
    val open = (workspaces + temps + ways.map { it.workspace }).associateWith { ws -> ws.terminals.filter { it in order && it in tabs }.sortedBy { order[it] } }
    // A Helper stands under its opener, wherever the computer counts it.
    val inTabs = open.values.flatten().toSet()
    fun opened(id: Int) = sidebar.helps(id, inTabs)
    val making = Making(this, order)
    fun entry(ws: WorkspaceInfo, own: Boolean, way: Coming? = null) = making.entry(ws, own, open.getValue(ws).filterNot(::opened), way)
    fun block(root: String, name: String, entries: List<Entry>, starts: List<Starting>, way: Coming? = null): Block {
        val pieces = entries.flatMap(making::pieces) + starts.map { Piece(listOf(StartRow(id, it, begun[it.id])), Wrote(it.began / 1000, 0)) }
        distinguish(pieces)
        // Its computer knows of all they wrote there. What is on its way from this phone it does not tell yet.
        val told = sidebar.list?.wrote?.projects?.get(root)?.takeIf { it.wrote > 0 }
        val time = if (way != null) Wrote(way.since ?: 0, 0) else last((told?.let(::listOf) ?: entries.map { it.time }) + starts.map { Wrote(it.began / 1000, 0) })
        return Block(this, root, name, entries, pieces, time, way)
    }
    val sent = starts.groupBy { if (it.order.source.temp) "" else it.order.source.root }
    val heads = heads(workspaces)
    return buildList {
        for ((root, those) in workspaces.groupBy { it.root }) {
            // One folder stands for its project: any other is a row under it.
            val head = those.firstOrNull { it in heads }
            add(block(root, those.first().project, (listOfNotNull(head) + those.filter { it !== head }).map { entry(it, own = it === head) }, sent[root].orEmpty()))
        }
        val without = temps.filter { work -> work.saved || work.missing || !open.getValue(work).all(::opened) }.map { entry(it, own = true) }
        if (without.isNotEmpty() || "" in sent) add(block("", this@blocks.alone, without, sent[""].orEmpty()))
        for (way in ways) add(block(way.folder, way.title, if (way.terminal == null) emptyList() else listOf(entry(way.workspace, own = true, way)), emptyList(), way))
        // What is on its way to a project that is not in the list yet: under a heading of its own.
        for ((root, starts) in sent) if (root.isNotEmpty() && none { it.root == root }) {
            val source = starts.first().order.source
            add(block(root, source.project, listOf(Entry(WorkspaceInfo("", source.project, root, source.project, root, "", emptyList()), own = true)), starts))
        }
    }
}

/** The shells of a computer without Moonship, each a row by its name: nobody there tells when a person wrote, and this phone knows when they were last at one. */
private fun Stock.shells(): List<Block> {
    val rows = sidebar.ordered.mapNotNull(tabs::get).map { tab ->
        Piece(listOf(ShellRow(id, tab.id, tab.name, if (lost) Signal.None else tab.signal)), Wrote(tab.used, tab.used), front = tab.id == front)
    }
    return if (rows.isEmpty()) emptyList() else listOf(Block(this, "", alone, emptyList(), rows, last(rows.map { it.time })))
}

/** The workspaces that stand for their projects' own folders: of those that share one, the first that was added there. */
internal fun heads(workspaces: List<WorkspaceInfo>): Set<WorkspaceInfo> {
    val added = workspaces.withIndex().associate { (at, ws) -> ws to (ws.added ?: at) }
    val first = workspaces.groupBy { it.folder }.mapValues { (_, those) -> those.minBy(added::getValue) }
    return workspaces.groupBy { it.root }.mapNotNullTo(HashSet()) { (root, those) ->
        those.firstOrNull { it.folder == root && first[root] === it } ?: those.firstOrNull { it.name == it.project }
    }
}

/** Which workspace each of these agents is the first of, by the order of the tabs, and is called by. The name a person gave a branch with several is that of its own row, and none of
 * theirs. */
internal fun firsts(workspaces: List<WorkspaceInfo>, temps: List<WorkspaceInfo>, ordered: List<Int>, parents: Map<Int, Int>, agent: (Int) -> Boolean): Map<Int, WorkspaceInfo> = buildMap {
    val heads = heads(workspaces)
    fun opened(id: Int, ws: WorkspaceInfo) = generateSequence(parents[id]) { parents[it] }.any { it in ws.terminals }
    for (ws in workspaces.filter { it !in heads } + temps.filter { it.named }) {
        val talks = ordered.filter { it in ws.terminals && agent(it) && !opened(it, ws) }
        if (talks.size == 1 || !ws.named || !ws.apart) talks.firstOrNull()?.let { put(it, ws) }
    }
}

/** The last of all these. */
private fun last(times: List<Wrote>) = Wrote(times.maxOfOrNull { it.wrote } ?: 0, times.maxOfOrNull { it.looked } ?: 0)

/** Makes the rows of one computer. */
private class Making(private val stock: Stock, private val order: Map<Int, Int>) {
    private val sidebar = stock.sidebar
    private val tabs = stock.tabs
    private val told = sidebar.list?.wrote
    private val touched = sidebar.list?.touched.orEmpty()

    /** When a person last wrote to what is in a Terminal. A computer that does not tell it knows when they were last at it, or since when it is as it is: that is taken for it. */
    private fun time(terminal: Int): Wrote =
        if (told != null) told.terminals[terminal] ?: NEVER
        else (touched[ListRow(terminal = terminal)] ?: sidebar.since[terminal] ?: 0).let { Wrote(it, it) }

    /** The same of a workspace: by what is open there, and only where nothing is by itself, since what was closed there counts for it as little as for its project. What was written to a
     * Helper was written to its agent too, and one that nobody wrote to was begun by that. */
    private fun time(ws: WorkspaceInfo): Wrote {
        val open = last(ws.terminals.filter { it in tabs && it !in sidebar.parents }.map(::time))
        if (told == null) return touched[ListRow(workspace = ws.id)]?.let { Wrote(it, it) } ?: open
        val itself = told.workspaces[ws.id] ?: NEVER
        return if (open.wrote > 0) Wrote(open.wrote, maxOf(open.looked, itself.looked)) else last(listOf(itself, open))
    }

    /** By what a row says what is in it. What is neither an agent nor a chat is any program. */
    private fun mark(tab: Tab) = if (tab.isAgent) RowMark.Talk(AgentProgram.running(tab.facts.app, tab.facts.program), stock.accounts[tab.id]) else RowMark.Shell

    /** Whose it is, by the name a person knows that agent by, also one that is a chat alone. Where its maker's name would be, a Terminal started through another profile says that
     * profile's title. */
    private fun made(tab: Tab) = AgentProgram.running(tab.facts.app, tab.facts.program)?.let { stock.titles[tab.id] ?: AgentProgram.called(it) }

    fun entry(ws: WorkspaceInfo, own: Boolean, open: List<Int>, way: Coming?): Entry {
        // What only rings comes after the agents.
        val agents = open.map(tabs::getValue).filter { it.followed }.sortedBy { !it.isAgent }.map { tab ->
            // For as long as its project is on its way its chat works, also before that says so.
            val signal = if (stock.lost) Signal.None else tab.signal.takeUnless { it.rests && way?.goes == true } ?: Signal.Working
            val says = if (tab.ended) Said(word = R.string.space_ended) else tab.says
            // One that said nothing is told of by its maker's name, if the row does not say that already.
            val silent = says.bare && (says.isEmpty || says.text == tab.name)
            Agent(tab.id, tab.maker, tab.name, if (silent) Said(made(tab)?.takeIf { it != tab.name }.orEmpty()) else says, sidebar.since[tab.id] ?: way?.since, signal, made(tab),
                tells = when {
                    stock.lost -> Said()
                    way != null && !signal.wants -> way.says
                    signal.tells && !silent -> says
                    ws.temp && ws.missing -> Said(word = R.string.list_folder_gone)
                    else -> Said()
                }, talks = tab.isAgent, time = time(tab.id), mark = mark(tab))
        }
        val rows = agents.mapTo(HashSet()) { it.terminal }
        val helpers = open.flatMap(sidebar::helpers).distinct().mapNotNull(tabs::get).filter { it.helps }.map { tab ->
            val signal = if (stock.lost) Signal.None else tab.signal
            val says = tab.says.takeUnless { it.bare && it.text == tab.name } ?: Said()
            Helper(tab.id, tab.maker, generateSequence(sidebar.parents[tab.id]) { sidebar.parents[it] }.firstOrNull { it in rows }, tab.name, says, signal, made(tab),
                tells = if (signal.tells) says else Said(), since = sidebar.since[tab.id], time = time(tab.id), mark = mark(tab))
        }
        // Its row leads to one of its tabs: never to a Helper, which has one itself.
        val there = ws.terminals.filter { it in tabs && !sidebar.helps(it, ws.terminals) }.sortedBy { order[it] ?: Int.MAX_VALUE }
        return Entry(ws, own, agents, helpers, time(ws), ws.terminals.any { it in sidebar.pins }, stock.last[ws.id]?.takeIf { it in there } ?: there.firstOrNull(),
            shells = open.filter { it !in rows }.maxOfOrNull { time(it).wrote } ?: 0)
    }

    fun pieces(entry: Entry): List<Piece> {
        if (entry.closed) return emptyList()
        val id = stock.id
        fun helpers(depth: Int, under: (Helper) -> Boolean) = entry.helpers.filter(under).map { HelperRow(id, depth, entry, it) }
        fun piece(rows: List<Row>, time: Wrote, pinned: Boolean, terminals: List<Int>) = Piece(rows, time, pinned, front = stock.front != null && stock.front in terminals)
        if (!entry.each) {
            // Under a branch stand its agents and what else wants the person there; in the project's own folder that belongs to nobody.
            val deep = if (entry.workspace.apart) 2 else 1
            val rows = listOf(TaskRow(id, entry)) + helpers(2) { it.under == null || it.under == entry.first?.terminal } +
                entry.agents.filter { it !== entry.first }.flatMap { agent -> listOf(AgentRow(id, deep, entry, agent)) + helpers(deep + 1) { it.under == agent.terminal } }
            return listOf(piece(rows, entry.time, entry.pinned, entry.workspace.terminals + entry.helpers.map { it.terminal }))
        }
        val agents = entry.agents.map { agent ->
            val under = helpers(2) { it.under == agent.terminal }
            piece(listOf(AgentRow(id, 1, entry, agent)) + under, agent.time, agent.terminal in sidebar.pins, under.map { it.helper.terminal } + agent.terminal)
        }
        // A Helper that a shell opened has nobody to stand under.
        val lone = helpers(1) { it.under == null }.map { row -> row.helper.terminal.let { piece(listOf(row), time(it), it in sidebar.pins, listOf(it)) } }
        if (!entry.workspace.temp || agents.isNotEmpty()) return agents + lone
        return lone + piece(listOf(FolderRow(id, entry)), entry.time, entry.pinned, entry.workspace.terminals)
    }
}

/** One on its way as the workspace it will be: its chat works there already. */
private val Coming.workspace get() = WorkspaceInfo(id, title, folder, title, folder, "", listOfNotNull(terminal.takeIf { state != Coming.State.Failed }))

/** It is fetched right now, or that is being stopped. */
internal val Coming.goes get() = state == Coming.State.Cloning || state == Coming.State.Stopping

/** What the chat of a project on its way says of that. */
private val Coming.says get() = when (state) {
    Coming.State.Cloning -> Said(word = R.string.list_cloning, way = id)
    Coming.State.Stopping -> Said(word = R.string.list_stopping)
    else -> Said()
}

/** Two names in one project that begin alike are cut where they differ. */
private fun distinguish(pieces: List<Piece>) {
    val all = pieces.flatMap { it.rows }.mapNotNull { (it as? TaskRow)?.agent ?: (it as? AgentRow)?.agent }
    for (agent in all) agent.shared = all.filter { it !== agent }.maxOfOrNull { alike(agent.name, it.name) } ?: 0
}

/** Those of a piece's rows that [shows] names, with what they stand under: the work an agent is in, the agent a Helper hangs from. */
internal fun Piece.kept(shows: (Row) -> Boolean): List<Row> {
    val kept = rows.filterTo(HashSet(), shows)
    if (kept.isEmpty()) return emptyList()
    kept += rows.first()
    for (row in rows) if (row is HelperRow && row in kept) rows.firstOrNull { it is AgentRow && it.agent.terminal == row.helper.under }?.let(kept::add)
    return rows.filter { it in kept }
}

/** What a search finds here: all there is where the project itself is found, by its computer too, else the rows that are, with what those stand under; null where nothing is. */
internal fun Block.found(query: String, pieces: List<Piece>): List<Row>? {
    fun at(ws: WorkspaceInfo) = ws.found(query) || stock.holds(ws, query)
    if (stock.name.contains(query, true) || name.contains(query, true) || own?.workspace?.let(::at) == true) return pieces.flatMap { it.rows }
    return pieces.flatMap { piece ->
        piece.kept { row ->
            // All of a piece of work is found by that.
            val work = row.entry?.takeIf { !it.own || row is FolderRow }?.workspace
            work != null && at(work) || when (row) {
                is TaskRow -> row.agent?.found(query) == true
                is AgentRow -> row.agent.found(query)
                is HelperRow -> with(row.helper) { name.contains(query, true) || line.text.contains(query, true) || made?.contains(query, true) == true }
                is StartRow -> row.start.name.contains(query, true)
                is ShellRow -> row.name.contains(query, true)
                else -> false
            }
        }
    }.takeIf { it.isNotEmpty() }
}

private fun WorkspaceInfo.found(query: String) = name.contains(query, true) || folder.contains(query, true) ||
    branches.any { it.contains(query, true) } || project.contains(query, true)

private fun Agent.found(query: String) = name.contains(query, true) || line.text.contains(query, true) ||
    made?.contains(query, true) == true || sleeps(query)

/** Whether [query] looks for those that sleep, in the languages of those who do, and it is one of them, also with an answer nobody read. */
private fun Agent.sleeps(query: String) = line.sleep.off && query.length > 2 && ASLEEP.any { it.startsWith(query, true) }
private val ASLEEP = listOf("asleep", "sleeping", "uykuda", "uyuyor")
