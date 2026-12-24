package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.pending
import com.bgnresearch.moonship.bridge.waiting

/* The one list of a computer, as the window has it (`crates/moonship/src/app/sidebar/list.rs`, ADR-0024): under each
 * project its heading, the agents in its own folder in the order of the tabs, then the workspaces made for a task, each
 * agent with the Helpers it has at work. Nothing here reads a clock or a word of the phone's: the page and the table of
 * cases (`docs/cases/list.txt`, `ListCasesTest`) draw the same rows. */

/** What a Terminal's agent is doing, by how much it asks of the person. A conversation its plan stopped ([plan], 0.29) is
 * no failure: it waits for its plan, and needs the person only where nothing goes on without them at [now]. */
internal fun signal(facts: Facts, turn: Turn?, unseen: Boolean, ended: Boolean = false, plan: PlanStop? = null, now: Long = 0): Signal {
    // One its shell holds stopped with Ctrl-Z (0.29) rings nothing until `fg`.
    if (facts.exitStatus != null || ended || facts.stopped) return Signal.None
    if (facts.sleep.off) return when {
        facts.sleep == Sleep.Waking -> Signal.Waking
        facts.sleep == Sleep.NotWoken -> Signal.Failed
        // An answer or a failure nobody looked at keeps its sign, as of any agent; the moon comes once it was read.
        facts.status == "error" -> failure(plan, now)
        turn?.unread == true || facts.status == "done" && unseen -> Signal.Done
        else -> Signal.Asleep
    }
    return when {
        // A question that is open waits for the person, however the rest goes.
        facts.openAsyncQuestions > 0 -> Signal.Waiting
        facts.status == "error" -> failure(plan, now)
        turn?.state == Turn.State.Failed -> Signal.Failed
        turn?.waiting == true || facts.status == "blocked" -> Signal.Waiting
        turn?.pending == true || facts.status == "working" -> Signal.Working
        turn?.unread == true || facts.status == "done" && unseen -> Signal.Done
        else -> Signal.None
    }
}

/** The sign of one that stopped with an error: that is no failure where its plan stopped it. */
private fun failure(plan: PlanStop?, now: Long) = when {
    plan == null -> Signal.Failed
    plan.needsYou(now) -> Signal.PlanNeedsYou
    else -> Signal.Plan
}

/** A line of a row: the words its computer or its agent gave, one of the app's own, or the way its plan's stop waits, which
 * the row says by this phone's clock. [stopped]: the computer's line of an agent its shell holds stopped with Ctrl-Z, more
 * than at rest and no failure, in the secondary ink and the phone's language. [sleep]: that it sleeps, which comes before the
 * words, or that it wakes or did not, for which they are why. */
internal data class Said(val text: String = "", @param:StringRes val word: Int = 0, val plan: PlanStop? = null, val stopped: Boolean = false,
    val sleep: Sleep = Sleep.None) {
    val isEmpty get() = bare && text.isEmpty()
    /** It is the words alone. */
    val bare get() = word == 0 && plan == null && sleep == Sleep.None
}

/** Whether [line] is only the beginning of [name], whatever marks either of them has: a question's first line, where the name is the whole of it. */
internal fun repeats(name: String, line: String): Boolean {
    fun bare(text: String) = text.filter(Char::isLetterOrDigit)
    return bare(line).let { it.isNotEmpty() && bare(name).startsWith(it) }
}

/** What the list knows of one Terminal, as its computer told it. */
internal class Tab(
    val facts: Facts,
    val signal: Signal,
    /** What it is called, as its tab is. */
    val name: String = facts.label,
    /** What its agent says or asks now, one line in this phone's words; empty while it says nothing. */
    val said: String = facts.message.summaryLine(),
    val ended: Boolean = facts.exitStatus != null,
    /** It holds an answer nobody looked at yet. */
    val unseen: Boolean = false,
    /** Its conversation waits for its plan, as its computer told (0.29): only while its program runs with the Status `error`. */
    val plan: PlanStop? = null,
    /** [said] is one of the engine's sentences, put into this phone's language by its table. */
    private val translated: Boolean = false,
) {
    val id get() = facts.id
    val maker get() = AgentProgram.told(facts.app, facts.program)

    /** Its agent has told how it goes or asked something, or holds a conversation. */
    private val reports get() = facts.status.isNotEmpty() || facts.openAsyncQuestions > 0 || facts.conversation

    /** Followed in the list: an agent from the moment it is opened until its tab is closed, any other program while it
     * wants the person. */
    val followed get() = maker != null || facts.program.substringAfterLast('/') == "moonship" || facts.conversation ||
        facts.status.isNotEmpty() && !facts.inferred || signal != Signal.None || unseen

    /** A Helper is listed while it works, asks or has an answer nobody read, and while it is the one open. */
    fun shows(front: Int?) = front == id || signal != Signal.None || unseen || !ended && !reports

    /** What it says: what its agent asks or says, or what runs there. */
    val says: Said get() {
        val f = facts
        if (!reports) {
            // An agent that has reported nothing yet has nothing to say.
            if (f.app.isNotEmpty()) return Said()
            val shell = f.name.isEmpty() && (f.title.isEmpty() || f.title == f.program)
            return if (shell && f.program.substringAfterLast('/') in shells) Said(abbreviate(f.folder)) else Said(name)
        }
        if (ended) return Said(word = R.string.space_ended)
        // Whatever sign it keeps, one that sleeps says so.
        if (f.sleep.off) return Said(visibleText(f.sleepSays.summaryLine()), sleep = f.sleep)
        if (f.stopped) return Said(Facts.STOPPED_JOB, stopped = true)
        val blocked = f.status == "blocked"
        // A question it asked and went on from comes before what it is at now, and after what it cannot go on without.
        if (f.openAsyncQuestions > 0 && !(blocked && (f.kind == "permission" || f.kind == "auth")))
            return Said(word = if (f.openAsyncQuestions == 1) R.string.space_question else R.string.home_questions)
        // Its plan's stop says the way it waits, whatever its agent said.
        if (plan != null && f.status == "error") return Said(plan = plan)
        if (f.message == TRUST) return Said(word = R.string.home_trust)
        // What an agent asks is a sentence, however it writes it. One of the table's stays as it is: where it begins with a command, that is no
        // word to write with a capital.
        if (said.isNotEmpty()) return Said(if (signal == Signal.Waiting && !translated) said.replaceFirstChar { it.uppercase() } else said)
        return when {
            // A bell says no more than that.
            blocked && f.inferred -> Said(word = R.string.list_attention)
            blocked && f.kind == "auth" -> Said(word = R.string.list_sign_in)
            blocked && f.kind == "permission" -> Said(word = R.string.list_approval)
            blocked -> Said(word = R.string.list_answer)
            f.status == "error" -> Said(word = R.string.list_stopped)
            else -> Said(name)
        }
    }

    companion object {
        /** The computer's words for an agent that asks whether its folder is trusted (`core::TRUST_QUESTION`). */
        private const val TRUST = "Asks whether you trust this folder"

        /** As the computer's messages alone tell it, without a conversation read on the phone; [plan] at [now]. */
        fun of(facts: Facts, unseen: Boolean = false, plan: PlanStop? = null, now: Long = 0) =
            Tab(facts, signal(facts, null, unseen, plan = plan, now = now), unseen = unseen, plan = plan)

        /** As its row on this phone tells it: what its computer says of it, its agent's own last message or what that asks. [say] puts the engine's words into
         * the phone's language; it is given for a chat, which asks in them, and not for a Terminal, whose words are all its agent's. [cut] makes room in a
         * line for what a long name in it would push out. */
        fun told(facts: Facts, signal: Signal, name: String, say: ((String) -> String)?, ended: Boolean, unseen: Boolean, plan: PlanStop?,
            cut: (String) -> String = { it }): Tab {
            val line = cut(facts.message.summaryLine())
            // At work on the first thing another agent asked, it is called by that already.
            val here = if (facts.conversation && facts.status == "working" && repeats(name, line)) "" else say?.invoke(line) ?: line
            return Tab(facts, signal, name, visibleText(here), facts.exitStatus != null || ended, unseen, plan, translated = here != line)
        }
    }
}

/** An agent in a tab, or another program there while it wants the person. */
internal class Agent(
    val terminal: Int,
    val maker: AgentProgram?,
    val name: String,
    /** How much of its name it shares from the start with another one's under the same project. */
    val shared: Int,
    val line: Said,
    /** Since which second (of this phone's clock) it is as it is; null where the computer did not tell. */
    val since: Long?,
    val signal: Signal,
    /** Its maker's name, or the title of the profile it was started through where that is not its agent's own (0.25). */
    val made: String? = maker?.label,
    /** Which of its computer's tabs it is in, by their order: those of a Split are in one. None where the computer told of no such tab. */
    val tab: Int? = null,
    /** That tab is pinned, and stands before those that are not. */
    val pinned: Boolean = false,
) {
    val says get() = !line.isEmpty || since != null
}

/** A Helper at work, under the agent that opened it. */
internal class Helper(val terminal: Int, val maker: AgentProgram?, val under: Int?, val name: String, val line: Said, val signal: Signal,
    val made: String? = maker?.label)

/** Where a project stands in its computer's list, as a person put it there from any device. */
internal class Stand(
    /** It is pinned itself, or a Terminal in it is: it stands before the others, by the order of those Terminals where it has any. */
    val top: Top? = null,
    /** It is pinned itself, also where a Terminal is what puts it in its place. */
    val pinned: Boolean = false,
    /** It was taken out of the list with all that is in it. */
    val archived: Boolean = false,
    /** The group it was put in. */
    val group: ProjectGroup? = null,
) {
    enum class Top { Pinned, Terminal }

    /** The group whose heading it stands under. Before the others it stands by itself, and is back in its group once nothing puts it there. */
    val under get() = if (top == null) group else null
}

/** A workspace as the list shows it. */
internal class Entry(
    val workspace: WorkspaceInfo,
    val hue: Int,
    /** It is the project's own folder, which the project's heading stands for. */
    val own: Boolean,
    /** In the order of their tabs. */
    val agents: List<Agent> = emptyList(),
    val helpers: List<Helper> = emptyList(),
    /** The Terminal that asks most, which speaks for it, and what it says. */
    val speaker: Int? = null,
    val signal: Signal = Signal.None,
    val line: Said = Said(),
    val since: Long? = null,
    /** Where its project stands. */
    val stand: Stand = Stand(),
    /** A pinned Terminal is in it. */
    val pinned: Boolean = false,
) {
    val name get() = if (own) workspace.project else workspace.name
    /** Nothing is open in the project's own folder: its heading steps back. */
    val closed get() = own && workspace.terminals.isEmpty() && agents.isEmpty()

    /** Whether its agents have rows of their own: a workspace made for a task is called by what its one agent is at. */
    val spreads get() = agents.size > if (own) 0 else 1
    val one get() = agents.firstOrNull()?.takeIf { !spreads }

    /** Whether its row has a second line: for what its one agent says, and for news of any other program. */
    val says get() = one?.says == true || agents.isEmpty() && signal != Signal.None

    /** Whether a Terminal of it has a row to itself. */
    fun hasRow(id: Int) = helpers.any { it.terminal == id } || spreads && agents.any { it.terminal == id }
}

/** A tab that has no row in the list: a plain Terminal. */
internal data class Plain(val terminal: Int, val name: String, val ended: Boolean = false)

/** Those of [workspace], in the order of its tabs. */
internal fun plain(workspace: WorkspaceInfo, sidebar: Sidebar, tabs: Map<Int, Tab>): List<Plain> {
    val open = sidebar.ordered.filter { it in workspace.terminals && it in tabs }
    return open.filter { id -> generateSequence(sidebar.parents[id]) { sidebar.parents[it] }.none { it in open } }.map(tabs::getValue).filterNot { it.followed }.map {
        // A bare shell goes by its name: the project is said over it.
        val shell = it.facts.label.trim().removePrefix("-")
        Plain(it.id, if (it.facts.name.isBlank() && shell in shells) shell else it.name, it.ended)
    }
}

/** Who is at work in [folder]: the agents of every workspace there, who helps them, and those that are on their way there. [titles] as for [listRows]. */
internal fun atWork(folder: String, workspaces: List<WorkspaceInfo>, sidebar: Sidebar, tabs: Map<Int, Tab>, titles: Map<Int, String> = emptyMap(),
    starts: List<Starting> = emptyList()): List<Worker> {
    val there = LinkedHashSet<Int>()
    fun take(id: Int) { if (there.add(id)) sidebar.helpers(id).forEach(::take) }
    for (workspace in workspaces) if (workspace.folder == folder) workspace.terminals.forEach(::take)
    val coming = starts.filter { start ->
        val order = start.order
        start.failure == null && start.made !in there && order.agent.isNotEmpty() && order.source.folder == folder &&
            (order.place == StartPlace.Folder || order.place == StartPlace.Row)
    }
    return there.mapNotNull(tabs::get).filter { it.signal == Signal.Working || it.signal == Signal.Waiting }
        .map { Worker(titles[it.id] ?: it.maker?.label ?: it.name, it.signal == Signal.Waiting) } +
        coming.map { Worker(it.order.profile?.title ?: AgentProgram.named(it.order.agent)?.label ?: it.order.agent) }
}

/** Where a press in the list leads. No press there starts a Terminal by itself. */
internal sealed interface Leads {
    /** The page of the project that [of] is in, where new work is written; with [folder] it is to begin in the folder that [of] itself has. */
    data class Page(val of: WorkspaceInfo, val folder: Boolean = false) : Leads
    data class Tab(val terminal: Int) : Leads
    /** New work that has not come about, on its page. */
    data class Work(val start: Starting) : Leads
}

/** What a folded project or group tells in its heading: how many agents are there, and the sign of the one that asks most, [name]. The sign leads there where that one wants the
 * person: who sleeps, wakes, works, or waits for its plan, wants nobody. */
internal class Sum(val agents: Int, val signal: Signal, val wants: Leads?, val name: String)

internal sealed class Row(val key: String, val depth: Int) {
    /** Where it was put away, as the list shows it now ([putAway] says it). */
    var put: ListMark.Put? = null
    /** By the same words go all it is moved among there; none where it stays in its place ([arranged] says it). */
    var among: List<String?>? = null
    /** What of that a person can move it past. */
    var steps: Steps? = null
}

/** A project's heading, by its first workspace: [folds] where something is under it, [sum] while that is folded, and [under] what
 * stands there then. [saved]: its computer keeps it; one that is only on its way has no place there yet, and the Terminals of no project never have. */
internal class ProjectRow(key: String, val entry: Entry, val folds: Boolean, val sum: Sum?, val under: List<Row> = emptyList(),
    val saved: Boolean = entry.workspace.id.isNotEmpty()) : Row(key, 0) {
    val name get() = entry.workspace.project
    val branch get() = if (entry.own) entry.workspace.on else ""
    /** A press on it opens its page, and starts nothing. */
    val leads: Leads get() = Leads.Page(entry.workspace)
    /** It is in no group and comes right after a group's rows: a line over it ends the group, or it would stand there as one of it ([putAway] says it). */
    var endsGroup = false

    /** The same heading, with that line or without. */
    fun ending(ends: Boolean) = if (ends == endsGroup) this else ProjectRow(key, entry, folds, sum, under, saved).also {
        it.put = put
        it.among = among
        it.steps = steps
        it.endsGroup = ends
    }
}

/** The heading over the projects of a group that stand under it, by their [roots]; [sum] while that is folded. */
internal class GroupRow(key: String, val group: ProjectGroup, val roots: Set<String>, val sum: Sum?) : Row(key, 0) {
    /** What is in sight of a folded one all the same ([putAway] says it). */
    var sight: List<Row> = emptyList()
}

/** A workspace made for a task: one row by its name, or with several agents its name on a line of its own. */
internal class TaskRow(key: String, val entry: Entry) : Row(key, 0) {
    /** Its one agent works in a copy of its own, which a sign at the row's end says. */
    val copy get() = entry.one != null && entry.workspace.apart

    /** Where a press on it leads: to the agent it speaks of, once that wants the person or has something for them; else back to the tab used there [last]. Where each
     * agent has a row of its own, this one speaks of none. Without a tab it is the project's page, to begin there. */
    fun leads(last: Int?): Leads =
        (entry.speaker?.takeIf { !entry.spreads && !entry.signal.rests && entry.signal != Signal.Waking && entry.signal != Signal.Working } ?: last)?.let(Leads::Tab)
            ?: Leads.Page(entry.workspace, folder = true)
}
internal class AgentRow(key: String, depth: Int, val entry: Entry, val agent: Agent) : Row(key, depth)
internal class HelperRow(key: String, depth: Int, val entry: Entry, val helper: Helper) : Row(key, depth)

/** New work on its way, or that did not start: last of its project. */
internal class StartRow(key: String, val start: Starting, val hue: Int) : Row(key, 0)

/** A shell of a computer that is reached over SSH alone, by the name of its tab. */
internal class ShellRow(val terminal: Int, val name: String, val signal: Signal) : Row("t/$terminal", 0)

/** The shells of a computer without Moonship: it has no projects and no agents that tell, so each is a row by its name. */
internal fun shellRows(sidebar: Sidebar, tabs: Map<Int, Tab>, query: String = ""): List<Row> = sidebar.ordered.mapNotNull(tabs::get)
    .filter { query.isEmpty() || it.name.contains(query, true) }.map { ShellRow(it.id, it.name, it.signal) }

/** One computer's list from the top down. [folded] holds the roots of the projects folded here, [last] the Terminal used
 * last in each workspace, [query] what is typed in the search (a folded project shows all then), and [holds] what else
 * finds a workspace: a file open there of that name. */
internal fun listRows(
    workspaces: List<WorkspaceInfo>,
    sidebar: Sidebar,
    tabs: Map<Int, Tab>,
    folded: Set<String> = emptySet(),
    query: String = "",
    front: Int? = sidebar.focus,
    last: Map<String, Int> = emptyMap(),
    starts: List<Starting> = emptyList(),
    hues: Map<String, Int> = hues(workspaces),
    /** The title of the profile each Terminal was started through, where the Sidebar names one (0.25). */
    titles: Map<Int, String> = emptyMap(),
    groups: List<ProjectGroup> = emptyList(),
    /** What the list has no row of, as it was archived: no folded heading counts it. */
    gone: (ListRow) -> Boolean = { false },
    holds: (WorkspaceInfo) -> Boolean = { false },
): List<Row> {
    val order = sidebar.ordered.withIndex().associate { (at, id) -> id to at }
    val open = workspaces.associateWith { ws -> ws.terminals.filter { it in order && it in tabs }.sortedBy { order[it] } }
    /** The first of a workspace's pinned Terminals, by its place in the Sidebar. */
    fun pin(ws: WorkspaceInfo) = ws.terminals.filter { it in sidebar.pins }.minOfOrNull { order[it] ?: Int.MAX_VALUE } ?: Int.MAX_VALUE
    val stands = stands(workspaces, groups, ::pin)
    val places = HashMap<Int, Pair<Int, Boolean>>()
    sidebar.rows.forEachIndexed { at, tab -> tab.ids.let { ids -> for (id in ids) places[id] = at to ids.any { it in sidebar.pins } } }
    // A Helper stands under its opener, wherever the computer counts it.
    val inTabs = open.values.flatten().toSet()
    fun opened(id: Int) = generateSequence(sidebar.parents[id]) { sidebar.parents[it] }.any { it in inTabs }
    val entries = mutableListOf<Entry>()
    for (ws in inOrder(workspaces, stands, ::pin)) {
        val mine = open.getValue(ws).filterNot(::opened)
        // What the computer did not place in a workspace is there only for its Terminals.
        if (ws.id.isEmpty() && mine.isEmpty()) continue
        // One folder stands for its project: any other is a row under it.
        val own = own(ws) && entries.lastOrNull()?.workspace?.root != ws.root
        entries += entry(ws, hues[ws.root] ?: 0, own, mine, tabs, sidebar, front, last[ws.id], titles, stands.getValue(ws.root), places)
    }
    val rows = mutableListOf<Row>()
    val blocks = entries.groupBy { it.workspace.root }.map { (root, all) -> Block(all, starts.filter { it.order.source.root == root }) }
    val headed = HashSet<String>()
    for (block in blocks) {
        // Over the first of a group's projects stands its heading. What is typed finds projects, and says no groups.
        val group = block.stand.under?.takeIf { query.isEmpty() && headed.add(it.id) }
        if (group != null) blocks.filter { it.stand.under?.id == group.id && !it.stand.archived }.let { all ->
            rows += GroupRow("g/" + group.id, group, all.mapTo(HashSet()) { it.root }, if (group.id in folded) sum(all, gone) else null)
        }
        block(block, block.root in folded, query, rows, gone) { it.found(query) || holds(it) }
    }
    // Those on their way to a project not in the list yet: under a heading of their own.
    val away = starts.filter { started -> entries.none { it.workspace.root == started.order.source.root } }
    for ((root, together) in away.groupBy { it.order.source.root }) {
        val source = together.first().order.source
        val heading = Entry(WorkspaceInfo("", source.project, root, source.project, root, "", emptyList()), hues[root] ?: 0, false)
        val shown = together.filter { query.isEmpty() || it.name.contains(query, true) || source.project.contains(query, true) }
        if (shown.isEmpty()) continue
        rows += ProjectRow("p/$root", heading, false, null)
        rows += shown.map { StartRow("s/" + it.id, it, heading.hue) }
    }
    return rows
}

/** The workspaces of each project together, in the computer's order, its own folder first, what holds a pinned Terminal before the rest. Pinned projects come
 * first, then those with a pinned Terminal, then the rest as the computer gave them. */
private fun inOrder(workspaces: List<WorkspaceInfo>, stands: Map<String, Stand>, pin: (WorkspaceInfo) -> Int): List<WorkspaceInfo> =
    workspaces.groupBy { it.root }.entries.sortedWith(compareBy({ (root, _) -> !stands.getValue(root).pinned }, { (_, all) -> all.minOf(pin) }))
        .flatMap { (_, all) -> all.sortedWith(compareBy({ !own(it) }, pin)) }

/** Where each project stands, by its folder. */
private fun stands(workspaces: List<WorkspaceInfo>, groups: List<ProjectGroup>, pin: (WorkspaceInfo) -> Int): Map<String, Stand> {
    val grouped = groups.flatMap { group -> group.projects.map { it to group } }.toMap()
    return workspaces.groupBy { it.root }.mapValues { (root, all) ->
        val pinned = all.any { it.pinned }
        val top = if (all.any { pin(it) != Int.MAX_VALUE }) Stand.Top.Terminal else if (pinned) Stand.Top.Pinned else null
        Stand(top, pinned, all.any { it.archived }, grouped[root])
    }
}

/** A copy of its own and not work in the project's folder, by the two folders as the computer tells them. */
internal val WorkspaceInfo.apart get() = folder != root

/** Whether a workspace is its project's own folder. */
private fun own(ws: WorkspaceInfo) = ws.folder == ws.root || ws.name == ws.project

private fun entry(ws: WorkspaceInfo, hue: Int, own: Boolean, open: List<Int>, tabs: Map<Int, Tab>, sidebar: Sidebar, front: Int?, used: Int?,
    titles: Map<Int, String>, stand: Stand, places: Map<Int, Pair<Int, Boolean>>): Entry {
    // Where its maker's name would be, a Terminal started through another profile says that profile's title.
    fun made(tab: Tab) = tab.maker?.let { titles[tab.id] ?: it.label }
    fun name(tab: Tab) = if (tab.name == tab.maker?.label) made(tab) ?: tab.name else tab.name
    val all = ws.terminals.filter { it in tabs }
    val last = used?.takeIf { it in all } ?: all.firstOrNull()
    // The one that asks most of the person speaks for the workspace; of two that ask the same, the last used does, else
    // the later tab, as the window has it. Where every agent sleeps one of them does, and not a shell beside it.
    fun sleeps(id: Int) = tabs.getValue(id).signal == Signal.Asleep
    val asleep = all.any(::sleeps) && all.all { sleeps(it) || !tabs.getValue(it).followed }
    var speaker: Tab? = null
    for (id in all) {
        val tab = tabs.getValue(id)
        if (asleep && !sleeps(id)) continue
        val best = speaker
        if (best == null || compareValuesBy(tab, best, { it.signal }, { it.id == last }) >= 0) speaker = tab
    }
    val agents = open.map(tabs::getValue).filter { it.followed }.map { tab ->
        val name = name(tab)
        var line = tab.says
        if (tab.ended) line = Said(word = R.string.space_ended)
        // One that said nothing is told of by its maker's name, if the row does not say that already.
        if (line.bare && (line.isEmpty || line.text == tab.name || line.text == name)) line = Said(made(tab)?.takeIf { it != name }.orEmpty())
        val (place, pinned) = places[tab.id] ?: (null to false)
        Agent(tab.id, tab.maker, name, 0, line, sidebar.since[tab.id], tab.signal, made(tab), place, pinned)
    }
    val rows = agents.map { it.terminal }.toSet()
    val helpers = open.flatMap { sidebar.helpers(it) }.distinct().mapNotNull(tabs::get).filter { it.shows(front) }.map { tab ->
        val line = tab.says.takeUnless { it.bare && it.text == tab.name } ?: Said()
        val under = generateSequence(sidebar.parents[tab.id]) { sidebar.parents[it] }.firstOrNull { it in rows }
        Helper(tab.id, tab.maker, under, name(tab), line, tab.signal, made(tab))
    }
    return Entry(ws, hue, own, agents, helpers, speaker?.id, speaker?.signal ?: Signal.None,
        speaker?.says?.takeUnless { it.isEmpty } ?: Said(abbreviate(ws.folder)),
        speaker?.takeIf { it.followed }?.let { sidebar.since[it.id] }, stand, ws.terminals.any { it in sidebar.pins })
}

/** A project of the list: its workspaces, and what is on its way to it. */
private data class Block(val entries: List<Entry>, val starts: List<Starting>) {
    val root get() = entries.first().workspace.root
    val stand get() = entries.first().stand
}

/** A project's heading and what stands under it. */
private fun block(of: Block, folded: Boolean, query: String, rows: MutableList<Row>, gone: (ListRow) -> Boolean, found: (WorkspaceInfo) -> Boolean) {
    val (entries, starts) = of
    // Two names under one project that begin alike are cut where they differ.
    val all = entries.flatMap { it.agents }
    val block = entries.map { entry ->
        val agents = entry.agents.map { agent ->
            val shared = all.filter { it !== agent }.maxOfOrNull { alike(agent.name, it.name) } ?: 0
            Agent(agent.terminal, agent.maker, agent.name, shared, agent.line, agent.since, agent.signal, agent.made, agent.tab, agent.pinned)
        }
        Entry(entry.workspace, entry.hue, entry.own, agents, entry.helpers, entry.speaker, entry.signal, entry.line, entry.since, entry.stand, entry.pinned)
    }
    val first = block.first()
    val folds = block.size > 1 || starts.isNotEmpty() || block.any { !it.own || it.spreads || it.helpers.isNotEmpty() }
    val root = first.workspace.root
    val under = mutableListOf<Row>()
    for (entry in block) under += rowsOf(entry)
    under += starts.map { StartRow("s/" + it.id, it, first.hue) }
    fun heading(sum: Sum? = null) = ProjectRow("p/$root", first, folds, sum, if (sum == null) emptyList() else under, entries.any { it.workspace.id.isNotEmpty() })
    if (query.isEmpty()) {
        val away = folded && folds
        rows += heading(if (away) sum(listOf(of), gone) else null)
        if (!away) rows += under
        return
    }
    // A project that is found, by its group's name too, or a workspace shows all under it; an agent or a Helper that is found, its heading over it.
    if (first.workspace.project.contains(query, true) || first.own && found(first.workspace) || of.stand.group?.name?.contains(query, true) == true) {
        rows += heading()
        rows += under
        return
    }
    val found = under.filter { row ->
        when (row) {
            is TaskRow -> found(row.entry.workspace) || row.entry.one?.sleeps(query) == true
            is AgentRow -> found(row.entry.workspace) && !row.entry.own || row.agent.found(query)
            is HelperRow -> found(row.entry.workspace) && !row.entry.own || row.helper.name.contains(query, true) ||
                row.helper.line.text.contains(query, true) || row.helper.made?.contains(query, true) == true
            is StartRow -> row.start.name.contains(query, true)
            is GroupRow, is ProjectRow, is AwayRow, is ShellRow -> false
        }
    }.toMutableSet()
    // What a found row stands under comes with it: the agent a Helper hangs under, the name of a task with several.
    for (row in found.toList()) {
        if (row is HelperRow) under.filterIsInstance<AgentRow>().firstOrNull { it.agent.terminal == row.helper.under }?.let(found::add)
    }
    for (row in found.toList()) {
        if (row is AgentRow && !row.entry.own) under.filterIsInstance<TaskRow>().firstOrNull { it.entry === row.entry }?.let(found::add)
        if (row is HelperRow && !row.entry.own) under.filterIsInstance<TaskRow>().firstOrNull { it.entry === row.entry }?.let(found::add)
    }
    if (found.isEmpty()) return
    rows += heading()
    rows += under.filter { it in found }
}

private fun WorkspaceInfo.found(query: String) = name.contains(query, true) || folder.contains(query, true) ||
    branches.any { it.contains(query, true) } || project.contains(query, true)

private fun Agent.found(query: String) = name.contains(query, true) || line.text.contains(query, true) ||
    made?.contains(query, true) == true || sleeps(query)

/** Whether [query] looks for those that sleep, in the languages of those who do, and it is one of them, also with an answer nobody read. */
private fun Agent.sleeps(query: String) = line.sleep.off && query.length > 2 && ASLEEP.any { it.startsWith(query, true) }
private val ASLEEP = listOf("asleep", "sleeping", "uykuda", "uyuyor")

/** The rows a workspace has under its project's heading. */
private fun rowsOf(entry: Entry): List<Row> {
    val key = entry.workspace.id.ifEmpty { "folder:" + entry.workspace.folder }
    // The agents of a task that has several stand under its name.
    val step = if (entry.own || !entry.spreads) 0 else 1
    fun helpers(under: (Helper) -> Boolean) = entry.helpers.filter(under).map { HelperRow("h/${it.terminal}", step + 1, entry, it) }
    val rows = mutableListOf<Row>()
    if (!entry.own) rows += TaskRow("w/$key", entry)
    if (!entry.spreads) return rows + helpers { true }
    for (agent in entry.agents) {
        rows += AgentRow("a/${agent.terminal}", step, entry, agent)
        rows += helpers { it.under == agent.terminal }
    }
    return rows + helpers { it.under == null }
}

/** All that goes on in these projects, told as one: asleep only where every agent in them is. What is [gone] is not among it. */
private fun sum(blocks: List<Block>, gone: (ListRow) -> Boolean): Sum {
    var agents = 0
    var told = false
    var signal = Signal.Asleep
    var wants: Leads? = null
    var name = ""
    fun tell(state: Signal, leads: Leads?, of: String) {
        told = true
        if (state <= signal) return
        signal = state
        wants = leads.takeUnless { state.rests || state == Signal.Waking || state == Signal.Working || state == Signal.Plan }
        name = of
    }
    for (block in blocks) {
        for (entry in block.entries) {
            // A workspace goes as one row; in the project's own folder each agent does, with its Helpers.
            if (!entry.own && gone(ListRow(workspace = entry.workspace.id))) continue
            fun left(terminal: Int?) = entry.own && terminal != null && gone(ListRow(terminal = terminal))
            for (agent in entry.agents) if (!left(agent.terminal)) {
                agents++
                tell(agent.signal, Leads.Tab(agent.terminal), agent.name)
            }
            for (helper in entry.helpers) if (!left(helper.under)) tell(helper.signal, Leads.Tab(helper.terminal), helper.name)
            // A shell at rest beside them says nothing.
            if (entry.agents.isEmpty() && entry.signal > Signal.None) tell(entry.signal, entry.speaker?.let(Leads::Tab), entry.name)
        }
        for (start in block.starts) tell(if (start.failure != null) Signal.Failed else Signal.Working, Leads.Work(start), start.name)
    }
    return Sum(agents, if (told) signal else Signal.None, wants, name)
}

/** How much two names have in common from the start. */
internal fun alike(a: String, b: String): Int {
    var at = 0
    while (at < a.length && at < b.length && a[at] == b[at]) at++
    return at
}

/** A name cut to [room] letters in its middle where it shares [shared] letters from the start with another one, so that the
 * two still differ; whole where that is not needed (the window's `project_name`). */
internal fun middleCut(name: String, shared: Int, room: Int): String {
    if (shared == 0 || name.length <= room || shared + 6 <= room) return name
    val ends = "-_/. "
    val word = name.substring(0, shared).trimEnd { it in ends }.indexOfLast { it in ends }.coerceAtLeast(0)
    val cut = whole(name, when {
        shared - word <= room / 3 -> word
        // Some of what they share stays where one or two letters differ, or one name is the start of the other.
        name.length - shared < room / 3 -> (name.length - room / 3).coerceAtLeast(0)
        else -> shared
    })
    val tail = name.substring(cut)
    return name.substring(0, whole(name, minOf(cut, (room - 2 - tail.length).coerceAtLeast(0)))) + "…" + tail
}

/** Never between the two halves of one letter. */
private fun whole(text: String, at: Int) = if (at in 1 until text.length && text[at - 1].isHighSurrogate()) at - 1 else at
