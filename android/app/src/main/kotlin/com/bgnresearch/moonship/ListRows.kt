package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote
import com.bgnresearch.moonship.bridge.pending
import com.bgnresearch.moonship.bridge.waiting

/* The one list of all computers, as the window has it (`crates/moonship/src/app/sidebar/list.rs`, ADR-0024): each project
 * with the agents in its own folder and the pieces of work in it, in the order that [Order] keeps, and what stands on a
 * computer without a project in a drawer of its own. Nothing here reads a clock or a word of the phone's: the page and
 * the table of cases (`docs/cases/list.txt`, `ListCasesTest`) draw the same rows. */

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
 * words, or that it wakes or did not, for which they are why. [way]: the project on its way that [word] is about, whose
 * computer says how far that is. */
internal data class Said(val text: String = "", @param:StringRes val word: Int = 0, val plan: PlanStop? = null, val stopped: Boolean = false,
    val sleep: Sleep = Sleep.None, val way: String = "") {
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
    /** When it was in front here last, in seconds of this phone's clock; 0 where it was not. */
    val used: Long = 0,
    /** What it asks beside its work, in this phone's words; "" where its computer does not tell. */
    private val wants: String = "",
) {
    val id get() = facts.id
    val maker get() = AgentProgram.told(facts.app, facts.program)
    val isAgent get() = isAgent(facts)

    /** Its agent has told how it goes or asked something, or holds a conversation. */
    private val reports get() = facts.status.isNotEmpty() || facts.openAsyncQuestions > 0 || facts.conversation

    /** Followed in the list: an agent from the moment it is opened until its tab is closed, any other program while it
     * wants the person. */
    val followed get() = isAgent(facts) || signal != Signal.None || unseen

    /** As a Helper it has a row under its opener: an agent as in a tab of its own, from the moment it is opened until it is closed, any other program also while it runs. Never by what is
     * open here: a row that came as one went to it, and went as one left, was found by nobody. */
    val helps get() = followed || !ended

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
            return if (wants.isNotEmpty()) Said(wants) else Said(word = if (f.openAsyncQuestions == 1) R.string.space_question else R.string.home_questions)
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

        /** Whether an agent runs there, or a chat. Of any other program only what rings is in the list. */
        fun isAgent(facts: Facts) = AgentProgram.told(facts.app, facts.program) != null || facts.program.substringAfterLast('/') == "moonship" ||
            facts.conversation || facts.status.isNotEmpty() && !facts.inferred

        /** As the computer's messages alone tell it, without a conversation read on the phone; [plan] at [now]. */
        fun of(facts: Facts, unseen: Boolean = false, plan: PlanStop? = null, now: Long = 0) =
            Tab(facts, signal(facts, null, unseen, plan = plan, now = now), unseen = unseen, plan = plan, wants = wanted(facts))

        /** What an agent asks beside its work, as its computer words it: these words are its own, whoever is asked and wherever. */
        fun wanted(facts: Facts, say: (String) -> String = { it }): String = visibleText(facts.asksFor.summaryLine()).let { if (it.isEmpty()) "" else say(if (facts.elsewhere) "Waits for you: $it" else it) }

        /** As its row on this phone tells it: what its computer says of it, its agent's own last message or what that asks. [say] puts the engine's words into
         * the phone's language; it is given for a chat, which asks in them, and not for a Terminal, whose words are all its agent's. [cut] makes room in a
         * line for what a long name in it would push out. */
        fun told(facts: Facts, signal: Signal, name: String, say: ((String) -> String)?, ended: Boolean, unseen: Boolean, plan: PlanStop?,
            used: Long = 0, wants: String = "", cut: (String) -> String = { it }): Tab {
            val line = cut(facts.message.summaryLine())
            // At work on the first thing another agent asked, it is called by that already.
            val here = if (facts.conversation && facts.status == "working" && repeats(name, line)) "" else say?.invoke(line) ?: line
            return Tab(facts, signal, name, visibleText(here), facts.exitStatus != null || ended, unseen, plan, translated = here != line, used, wants)
        }
    }
}

/** An agent in a tab, or another program there while it wants the person. */
internal class Agent(
    val terminal: Int,
    val maker: AgentProgram?,
    /** Its one name: its tab and the head of its chat say the same. */
    val name: String,
    /** All it says, also what its row keeps to itself. */
    val line: Said,
    /** Since which second (of this phone's clock) it is as it is; null where the computer did not tell. */
    val since: Long?,
    val signal: Signal,
    /** Its maker's name, or the title of the profile it was started through where that is not its agent's own (0.25). */
    val made: String? = maker?.label,
    /** What stands under its name: only what is said to the person. */
    val tells: Said = Said(),
    /** It holds a conversation. Any other program has a row only while it wants the person. */
    val talks: Boolean = true,
    /** When a person last wrote to it and last looked at it. */
    val time: Wrote = NEVER,
    /** What says at the head of its row what it is. */
    val mark: RowMark = RowMark.Talk(maker?.chatName),
) {
    /** How much of its name it shares from the start with another one's in the same project. */
    var shared = 0
}

/** A Helper, under the agent that opened it. */
internal class Helper(val terminal: Int, val maker: AgentProgram?, val under: Int?, val name: String, val line: Said, val signal: Signal,
    val made: String? = maker?.label, val tells: Said = Said(), val since: Long? = null, val time: Wrote = NEVER, val mark: RowMark = RowMark.Talk(maker?.chatName))

/** Whether [id] is a Helper that one of [those] opened, or a Helper of one: it has a row and a tab of its own beside theirs. */
internal fun Sidebar.helps(id: Int, those: Collection<Int>) = generateSequence(parents[id]) { parents[it] }.any { it in those }

/** What stands at the head of a row and says what it is. */
internal sealed interface RowMark {
    /** A conversation: its agent by its computer's name for it, null where a chat has not told that; and the colour of its account, by its place among those a profile can have,
     * where new work there starts with another one. */
    data class Talk(val agent: String?, val hue: Int? = null) : RowMark
    /** A branch of its own that several conversations are on, or none. */
    data object Branch : RowMark
    /** Shells alone, or a program that is no agent and wants the person. */
    data object Shell : RowMark
}

/** It is not known when. */
internal val NEVER = Wrote(0, 0)

/** A workspace as the list shows it, or a folder that work without a project is in. */
internal class Entry(
    val workspace: WorkspaceInfo,
    /** It has no row itself: it is the project's own folder, which the project's heading stands for, or in no project. */
    val own: Boolean,
    /** In the order of their tabs, and after them the other programs that want the person. */
    val agents: List<Agent> = emptyList(),
    val helpers: List<Helper> = emptyList(),
    /** When a person last wrote in it and last looked at it. */
    val time: Wrote = NEVER,
    /** A pinned Terminal is in it. */
    val pinned: Boolean = false,
    /** The tab used last in it, no Helper; none where nothing is open there. */
    val last: Int? = null,
    /** When a person last gave a command to a shell that is open in it: that has no row. */
    val shells: Long = 0,
) {
    /** Work in the project's own folder of which nothing is open any more: it has no row, and nothing of it counts. A branch has one for as long as it is there, for its files. */
    val closed get() = !own && !workspace.apart && last == null
    /** Several conversations are in it. A program that is no agent and wants the person is none. */
    private val several get() = agents.count { it.talks } > 1
    /** Its row is that of its branch, and each of its conversations has one a step in under that: on a branch of its own, where there are several. */
    val branches get() = !own && workspace.apart && several
    /** Its agents have a row each and stand beside each other, none of another: in the project's own folder, also where several were opened there as one piece of work. */
    val each get() = own || !workspace.apart && several
    /** The one its row is of, where it is a piece of work. */
    val first get() = agents.firstOrNull()?.takeIf { !each && !branches }
    /** What its row is called: as its one conversation. That of a branch with several has the name a person gave that work, or the branch's; and without one it goes by its own. */
    val name get() = first?.takeIf { it.talks }?.name ?: workspace.on.takeIf { branches && !workspace.named && it.isNotEmpty() } ?: workspace.name

    /** Whether a Terminal of it has a row to itself. */
    fun hasRow(id: Int) = helpers.any { it.terminal == id } || agents.any { it.terminal == id && it !== first }
}

/** A tab that has no row in the list: a plain Terminal. */
internal data class Plain(val terminal: Int, val name: String, val ended: Boolean = false)

/** Those of [workspace], in the order of its tabs. */
internal fun plain(workspace: WorkspaceInfo, sidebar: Sidebar, tabs: Map<Int, Tab>): List<Plain> {
    val open = sidebar.ordered.filter { it in workspace.terminals && it in tabs }
    return open.filterNot { sidebar.helps(it, open) }.map(tabs::getValue).filterNot { it.followed }.map {
        // A bare shell goes by its name: the project is said over it.
        val shell = it.facts.label.trim().removePrefix("-")
        Plain(it.id, if (it.facts.name.isBlank() && shell in shells) shell else it.name, it.ended)
    }
}

/** Who is at work in [folder]: the agents of every workspace there, who helps them, and those that are on their way there. [titles] as in a [Stock]. */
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
    /** The page where new work in the project of [of] is written; with [folder] it is to begin in the folder that [of] itself has. */
    data class Page(val of: WorkspaceInfo, val folder: Boolean = false) : Leads
    /** The same for work without a project. */
    data object Alone : Leads
    data class Tab(val terminal: Int) : Leads
    /** New work that has not come about, on its page. */
    data class Work(val start: Starting) : Leads
    /** The page of a project that is on its way, or as it was left of one that did not come. */
    data class Way(val coming: Coming) : Leads
}

/** What a project that is shut tells of what is in it: [count] agents and pieces of work without one, and the sign of the one that asks most, [name]. The sign leads there where
 * that one wants the person: who sleeps, wakes, works, or waits for its plan, wants nobody. */
internal class Sum(val count: Int, val signal: Signal, val wants: Leads?, val name: String)

/** A row of the list of all computers. */
internal sealed class Row(
    /** Whose it is, by the computer's id. */
    val computer: String,
    /** What it goes by among that one's. */
    val key: String,
    /** A project stands at the edge, and all that is in it one step in under its name. What belongs to a row is a step further in. */
    val depth: Int = 1,
) {
    val id get() = "$computer/$key"
    /** Where it was put away, as the list shows it now ([listRows] says it), and whether that was all of the work it is in. */
    var put: ListMark.Put? = null
    var whole = false
    /** It stands first in its project because the person pinned it, as its [Piece] knows: the pin after its name says so. */
    var pinned = false
}

/** A project's heading. */
internal class ProjectRow(
    val block: Block,
    /** Its drawer is open; null where nothing is in it to be shown. */
    val open: Boolean?,
    /** What it tells of itself while that is shut. */
    val sum: Sum?,
    /** Where its name leads. */
    val leads: Leads?,
    /** When the person last wrote in what is there, where it says it: without a sign, and while it is not open or none of its rows says it. */
    val since: Long?,
    /** Its computer, where it says which one that is. */
    val on: On?,
    /** What is in front is in it and was archived, so that it has no row. */
    val front: Boolean = false,
) : Row(block.stock.id, "p/" + block.root, depth = 0) {
    /** The computer beside a project's name. */
    enum class On { Here, There }
    val lost get() = block.stock.lost
    /** Only one that is not the usual. */
    val branch: String get() = block.own?.workspace?.on?.takeIf { it != "main" && it != "master" }.orEmpty()
}

/** A project on its way: how it goes and what it says of that. With a chat of its own that says it. */
internal class ComingRow(val block: Block, val coming: Coming, val signal: Signal, val line: Said, val on: ProjectRow.On?) : Row(block.stock.id, "p/" + block.root, depth = 0)

/** A piece of work in a project: one row for all of it, by the one agent there, or that of a branch which has a row for each of several under it. */
internal class TaskRow(computer: String, val entry: Entry) : Row(computer, "w/" + entry.workspace.id.ifEmpty { "folder:" + entry.workspace.folder }) {
    val agent get() = entry.first
    val signal get() = agent?.signal ?: Signal.None
    /** Since when it goes so, and without a sign when the person last wrote there. A branch says it in the rows of its agents alone. */
    val since: Long? get() {
        val one = agent ?: return entry.time.ago.takeUnless { entry.branches }
        return if (!one.signal.rests) one.since else (if (entry.agents.size > 1 && one.time != NEVER) one.time else entry.time).ago
    }
    /** The branch it works on in a folder of its own, in a line under its name, where that is not the branch's already. Empty where Git stands on none, as in the middle of a rebase: the
     * line says that, and the row stays as high. */
    val on: String? get() = entry.workspace.takeIf { it.apart }?.branchOn?.takeIf { it.isEmpty() || it != entry.name }

    /** With one agent back to the tab used last there, or to the agent, once that wants the person; where others have rows of their own, each leads to its own. Without a tab it is
     * the project's page, to begin there. */
    val leads: Leads get() {
        val one = agent?.takeIf { entry.agents.size > 1 || it.signal.wants }
        return if (entry.last == null) Leads.Page(entry.workspace, folder = true) else Leads.Tab(one?.terminal ?: entry.last)
    }
}

internal class AgentRow(computer: String, depth: Int, val entry: Entry, val agent: Agent) : Row(computer, "a/${agent.terminal}", depth) {
    val since: Long? get() = if (agent.signal.rests) agent.time.ago else agent.since
}

internal class HelperRow(computer: String, depth: Int, val entry: Entry, val helper: Helper) : Row(computer, "h/${helper.terminal}", depth) {
    val since: Long? get() = if (helper.signal.rests) helper.time.ago else helper.since
}

/** A folder without a project that has shells alone, or none now and a conversation that is kept for it. */
internal class FolderRow(computer: String, val entry: Entry) : Row(computer, "f/" + entry.workspace.id.ifEmpty { entry.workspace.folder }) {
    val since: Long? get() = entry.time.ago
    val leads: Leads get() = entry.last?.let(Leads::Tab) ?: Leads.Page(entry.workspace, folder = true)
}

/** New work on its way, or that did not start; [hue] is the colour of the account it was asked for, where that is not the usual one there. */
internal class StartRow(computer: String, val start: Starting, val hue: Int? = null) : Row(computer, "s/" + start.id)

/** The line of [count] rows of a project that were not written in for long. */
internal class OlderRow(val block: Block, val count: Int) : Row(block.stock.id, "o/" + block.root)

/** A shell of a computer that is reached over SSH alone, by the name of its tab. */
internal class ShellRow(computer: String, val terminal: Int, val name: String, val signal: Signal, depth: Int = 1) : Row(computer, "t/$terminal", depth) {
    /** Where that computer stands alone its shells are under no project. */
    val alone get() = ShellRow(computer, terminal, name, signal, depth = 0)
}

/** How what the row is of goes. */
internal val Row.signal: Signal get() = when (this) {
    is TaskRow -> signal
    is AgentRow -> agent.signal
    is HelperRow -> helper.signal
    is StartRow -> if (start.failure != null) Signal.Failed else Signal.Working
    is ShellRow -> signal
    is ComingRow -> signal
    else -> Signal.None
}

/** What stands at its head: none is without one but a heading, which has its tile, and a line that others are under. */
internal val Row.mark: RowMark? get() = when (this) {
    is TaskRow -> agent?.mark ?: if (entry.workspace.apart) RowMark.Branch else RowMark.Shell
    is AgentRow -> agent.mark
    is HelperRow -> helper.mark
    is FolderRow, is ShellRow -> RowMark.Shell
    // It has the mark of the agent it was asked for before that one is there.
    is StartRow -> start.order.let { it.profile?.agent ?: it.agent }.takeIf { it.isNotEmpty() }?.let { RowMark.Talk(AgentProgram.named(it)?.chatName ?: it, hue) } ?: RowMark.Shell
    else -> null
}

/** The Terminal or the start that a row is of. */
internal val Row.itself: Leads? get() = when (this) {
    is TaskRow -> agent?.let { Leads.Tab(it.terminal) }
    is AgentRow -> Leads.Tab(agent.terminal)
    is HelperRow -> Leads.Tab(helper.terminal)
    is ShellRow -> Leads.Tab(terminal)
    is StartRow -> Leads.Work(start)
    else -> null
}

internal val Row.called get() = when (this) {
    is TaskRow -> entry.name
    is AgentRow -> agent.name
    is HelperRow -> helper.name
    is ShellRow -> name
    is StartRow -> start.name
    else -> ""
}

/** When the person last wrote there. That they looked at it is told nowhere. */
private val Wrote.ago: Long? get() = wrote.takeIf { it > 0 }

/** A copy of its own and not work in the project's folder, by the two folders as the computer tells them. */
internal val WorkspaceInfo.apart get() = folder != root

/** What is typed to an agent's shell before the agent, and stays as the tab's title: the folder, as a shell writes it there. */
private val AT_HOST = Regex("^[^\\s@:/]+@[^\\s:/]+: ?")
private fun Facts.shellsOwn(title: String): Boolean {
    if (program.substringAfterLast('/').removePrefix("-") !in shells) return false
    val path = title.trim().replace(AT_HOST, "").removePrefix("…").removePrefix("~").trimEnd('/')
    return path.isEmpty() || path.startsWith('/') && folder.trimEnd('/').endsWith(path)
}

/** The one name of what runs in a tab, wherever that is said: the one a person gave it, or gave the workspace it is the [first] agent of; else its own [title], where that says more
 * than which agent it is; else the first words written there, which that workspace is called by, or the phone knows itself as [words]; else its agent's name, [made] where a profile
 * has another one. */
internal fun Facts.called(title: String, first: WorkspaceInfo? = null, words: String = "", made: String? = null): String {
    if (name.isNotBlank()) return name
    if (first?.named == true) return first.name
    val agent = AgentProgram.told(app, program)?.label
    // One that is no agent goes by what it says of itself.
    if (agent == null && app.isBlank() && !isChat) return title.ifBlank { copy(name = "").label }
    fun bare(text: String) = text.filter(Char::isLetterOrDigit).lowercase()
    val none = setOf(agent, made, app, program.substringAfterLast('/'), AgentProgram.told(app, program)?.command, if (isChat) CHAT else null).mapNotNullTo(HashSet()) { it?.let(::bare) }
    return title.takeIf { bare(it).isNotEmpty() && bare(it) !in none && !shellsOwn(it) } ?: first?.takeUnless { it.temp }?.name ?: words.ifBlank { made ?: copy(name = "", title = "").label }
}

private const val CHAT = "Chat"
private val Facts.isChat get() = program.substringAfterLast('/') == "moonship" || conversation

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
