package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Notice
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.Status
import org.json.JSONObject

/** A computer's notifications by what they are of: each tab, pull request and task once, its newest word in front, however often it spoke.
 * Every notification not read yet is behind one of them, so what the Inbox counts is what it shows. */
internal data class InboxNews(
    /** Newest first, as the computer tells them. */
    val items: List<Item> = emptyList(),
) {
    sealed interface Subject {
        /** A Terminal: its agent, or a scheduled task's run there. */
        data class Tab(val terminal: Int) : Subject
        /** A pull request, by its address. */
        data class Pull(val link: String) : Subject
        /** A scheduled task whose run left no Terminal, by its name. */
        data class Task(val name: String) : Subject
        /** One that stands for itself. */
        data class Alone(val number: Long) : Subject
    }

    data class Item(
        val subject: Subject,
        val newest: Notice,
        /** The numbers of those not read yet, newest first. */
        val unread: List<Long>,
        /** The scheduled task whose run is among them, by its name: empty where that was not said, null where there is none. */
        val run: String?,
    )

    companion object {
        /** [marks]: what the person marked here that the computer's list does not say yet, by the notification's number. */
        fun of(notices: List<Notice>, marks: Map<Long, Boolean> = emptyMap()): InboxNews {
            val items = LinkedHashMap<Subject, Item>()
            for (notice in notices) {
                val subject = subject(notice)
                val fresh = if (marks[notice.number] ?: notice.read) emptyList() else listOf(notice.number)
                val run = if (notice.kind == "tasks") TaskNews.of(notice)?.name.orEmpty() else null
                items[subject] = items[subject]?.let { it.copy(unread = it.unread + fresh, run = it.run ?: run) } ?: Item(subject, notice, fresh, run)
            }
            return InboxNews(items.values.toList())
        }

        private fun subject(notice: Notice): Subject {
            val task = TaskNews.of(notice)
            val tab = if (notice.terminal == 0) null else Subject.Tab(notice.terminal)
            val of = when {
                // That an agent made a task is told from the agent's own Terminal: it is of the task, which waits for the person's switch.
                task?.what == TaskNews.What.Made -> Subject.Task(task.name)
                // What a program in a Terminal posted stands for itself: its title is its own, and says more than whose it is.
                notice.byProgram -> null
                notice.kind == "checks" -> notice.link.takeIf { it.isNotEmpty() }?.let { Subject.Pull(it) }
                notice.kind == "tasks" -> tab ?: task?.let { Subject.Task(it.name) }
                notice.kind in OF_AN_AGENT -> tab
                else -> null
            }
            return of ?: Subject.Alone(notice.number)
        }

        /** The kinds an agent's own turn brings: it finished, asked, failed, or its plan stopped it. */
        private val OF_AN_AGENT = setOf("done", "asks", "failed", "limit")
    }
}

/** A program in a Terminal posted it, in words of its own: what it is about says so ("From Terminal 3"). */
internal val Notice.byProgram get() = about == "From a program" || FROM_TERMINAL.matches(about)
private val FROM_TERMINAL = Regex("From Terminal [0-9]+")

/** The second it came, by its computer's clock. */
internal val Notice.second get() = if (at > 100_000_000_000) at / 1000 else at

/** What a scheduled task's notification says, in its parts. */
internal data class TaskNews(val name: String, val what: What) {
    enum class What(val ending: String) {
        Asks(" asks you something"), SwitchedOff(" switched itself off"), DidNotStart(" did not start"), Stopped(" was stopped"), Failed(" failed"),
        /** An agent or another program made it. */
        Made("")
    }

    companion object {
        private const val MADE = "Made by "

        fun of(notice: Notice): TaskNews? {
            if (notice.kind != "tasks") return null
            What.entries.firstOrNull { it != What.Made && notice.title.endsWith(it.ending) }?.let { return TaskNews(notice.title.removeSuffix(it.ending), it) }
            if (!notice.title.startsWith(MADE)) return null
            // “Dependency audit”, Monthly on the 15th at 08:00. …
            val open = notice.body.indexOf('“')
            val close = notice.body.indexOf("”, ")
            return if (open in 0..<close) TaskNews(notice.body.substring(open + 1, close), What.Made) else null
        }

        /** Who made it, as its notification names them: "Claude Code in Terminal 25". */
        fun by(notice: Notice) = notice.title.removePrefix(MADE)
    }
}

/** One row of the Inbox: whose it is, what it says, how it stands, and where a press on it leads. */
internal data class InboxRow(
    /** By what it is of: the same row through everything that is said of it. */
    val id: String,
    /** Its computer, by the id of that. */
    val host: String,
    val mark: Mark,
    val title: String,
    /** Its agent works in a workspace made for one task, not in the project's own folder: signed as in the list of agents. */
    val apart: Boolean = false,
    /** The project it is of; empty for none. */
    val place: String = "",
    val line: Said = Said(),
    val sign: Signal = Signal.None,
    /** Its sign says how it was: that no longer holds. */
    val past: Boolean = false,
    /** How it stands in words, for who does not see the sign; 0 where the sign is of the past, or the line says it. */
    @param:StringRes val state: Int = 0,
    /** Since which second of this phone's clock; null where that was not told. */
    val since: Long? = null,
    /** The numbers of what is not read yet of it. */
    val unread: List<Long> = emptyList(),
    /** The newest of it, to be marked unread again; null where the computer would take that back at once, as of a tab the person saw. */
    val again: Long? = null,
    val muted: Boolean = false,
    /** It cannot go on without the person. */
    val waits: Boolean = false,
    val goes: Goes = Goes.Nowhere,
    /** Its title as it is read aloud, where a long name is cut in it. */
    val aloud: String? = null,
) {
    val key get() = "$host/$id"

    sealed interface Mark {
        /** An agent by its maker's mark; any other program where that is null. */
        data class Maker(val maker: AgentProgram?) : Mark
        data class Icon(val glyph: G) : Mark
    }

    /** Where a press leads: to where it can be answered. */
    sealed interface Goes {
        data class Tab(val terminal: Int) : Goes
        /** The workspace of a tab that was closed since. */
        data class Workspace(val id: String) : Goes
        /** A repository that did not come here, or is still on its way: its page, or its chat, as from the list. */
        data class Coming(val id: String) : Goes
        /** [of]: whose it is, the workspace's or that of one of its repositories, by its id. */
        data class Pull(val workspace: String, val number: Long?, val link: String, val of: String = workspace) : Goes
        data class Page(val link: String) : Goes
        /** A scheduled task; its id where its computer's tasks were read. */
        data class Task(val id: String?, val name: String) : Goes
        data object Usage : Goes
        /** What it was of is no longer there. */
        data object Gone : Goes
        /** It was of nothing that opens. */
        data object Nowhere : Goes
    }

    companion object {
        /** What waits for the person, and what happened, each newest first. */
        fun arranged(rows: List<InboxRow>): Pair<List<InboxRow>, List<InboxRow>> =
            rows.sortedByDescending { it.since ?: if (it.waits) Long.MAX_VALUE else 0L }.partition { it.waits }
    }
}

/** What the rows are said in: the app's own words, and the engine's, one fixed line or a note of several sentences, in this phone's language. */
internal class InboxWords(val own: Words, val say: (String) -> String = { it }, val sentences: (String) -> String = { it })

/** What the rows of one computer are made from, so that the tests and the page show the same. */
internal class InboxComputer(
    val id: String,
    val words: InboxWords,
    /** This phone's clock in seconds, and how far that computer's is ahead of it. */
    val now: Long,
    val ahead: Long = 0,
    val news: InboxNews = InboxNews(),
    val agents: List<Agent> = emptyList(),
    /** Every open tab, an agent's or not. */
    val tabs: Set<Int> = emptySet(),
    /** Those whose news the person has not seen. */
    val unseen: Set<Int> = emptySet(),
    /** By their ids. */
    val workspaces: Map<String, Place> = emptyMap(),
    /** Each project's name, by its folder. */
    val projects: Map<String, String> = emptyMap(),
    /** How each workspace's pull request stood as that was read last. */
    val pulls: Map<String, PullNote> = emptyMap(),
    val tasks: Read<List<JSONObject>>? = null,
    val mutes: (Notice) -> Boolean = { false },
    /** The ids of the repositories that are on their way here, or did not come and wait for their person. */
    val coming: Set<String> = emptySet(),
) {
    /** An agent or a Helper of the list: called there as here. */
    class Agent(
        val terminal: Int, val maker: AgentProgram?, val name: String, val project: String, val line: Said, val signal: Signal, val since: Long? = null,
        /** What its conversation waits for, where its plan stopped it. */
        val plan: PlanStop? = null,
        /** It works in a copy of its own. */
        val apart: Boolean = false,
    ) {
        /** Whether it cannot go on without the person: a question, a failure, a plan that ran out with nothing set to go on at its reset. */
        fun waits(now: Long) = when (signal) {
            Signal.Waiting, Signal.Failed, Signal.PlanNeedsYou -> true
            Signal.Plan -> plan != null && plan.caseAt(now) != PlanStop.Case.GoesOn
            else -> false
        }
    }

    class Place(
        val project: String, val name: String, val apart: Boolean = false,
        /** The ids of its repositories by their names, where the computer names them. */
        val repositories: Map<String, String> = emptyMap(),
    )

    /** What was read of a computer, and in which second by its clock it was asked. */
    class Read<out T>(val of: T, val at: Long)

    /** A row of whoever waits now, whether or not its notification was kept, and one of each thing else that was told of. */
    fun rows(): List<InboxRow> {
        val rows = ArrayList<InboxRow>()
        val shown = HashSet<Int>()
        for (agent in agents) {
            if (!agent.waits(now) || !shown.add(agent.terminal)) continue
            val item = news.items.firstOrNull { it.subject == InboxNews.Subject.Tab(agent.terminal) }
            val run = runName(agent.terminal, item)
            rows += InboxRow(
                tabId(agent.terminal), id, if (run == null) InboxRow.Mark.Maker(agent.maker) else CLOCK, visibleText(run?.ifEmpty { null } ?: agent.name),
                apart = run == null && agent.apart, agent.project, agent.line, agent.signal,
                state = if (agent.signal == Signal.Plan) Signal.PlanNeedsYou.label else agent.signal.label,
                since = agent.since ?: item?.let { since(it.newest) }, unread = item?.unread.orEmpty(), muted = item != null && mutes(item.newest), waits = true,
                goes = InboxRow.Goes.Tab(agent.terminal))
        }
        for (item in news.items) when (val subject = item.subject) {
            is InboxNews.Subject.Tab -> if (subject.terminal !in shown) rows += tab(subject.terminal, item)
            is InboxNews.Subject.Pull -> rows += pull(subject.link, item)
            is InboxNews.Subject.Task -> rows += task(subject.name, item)
            is InboxNews.Subject.Alone -> rows += alone(item)
        }
        return rows
    }

    /** The scheduled task whose run a Terminal is, by its name: the workspace made for the run is called after the task and its day. Empty where
     * only that it is one is known. A conversation that a task writes into keeps its own name. */
    private fun runName(terminal: Int, item: InboxNews.Item?): String? {
        val all = tasks?.of.orEmpty()
        val task = all.firstOrNull { it.text("name") == item?.run } ?: all.firstOrNull { it.optJSONObject("last")?.whole("terminal") == terminal.toLong() }
        if (task?.optJSONObject("place")?.text("kind") == "conversation") return null
        return task?.text("name") ?: item?.run
    }

    private fun row(item: InboxNews.Item, key: String, mark: InboxRow.Mark, title: String, place: String, line: String, sign: Signal, goes: InboxRow.Goes,
        apart: Boolean = false, past: Boolean = false, @StringRes state: Int = sign.label, waits: Boolean = false, again: Boolean = true, aloud: String = title) =
        InboxRow(key, id, mark, visibleText(title), apart, place.takeIf { it != title }.orEmpty(), Said(visibleText(line)), sign, past,
            if (past) 0 else state, since(item.newest), item.unread,
            item.newest.number.takeIf { again }, mutes(item.newest), waits, goes, visibleText(aloud).takeIf { aloud != title })

    private fun since(notice: Notice) = notice.second.takeIf { it > 0 }?.let { it - ahead }

    private fun title(notice: Notice) = words.say(notice.title)

    /** The id of the workspace a notification is of. One of a second repository has that repository's own. */
    private fun home(notice: Notice): String = if (notice.workspace in workspaces) notice.workspace else
        workspaces.entries.firstOrNull { (_, place) -> notice.workspace in place.repositories.values }?.key ?: notice.workspace

    /** What was said, under a name, in one line: the notification's words, else what it is titled. */
    private fun said(notice: Notice) = words.sentences(notice.body).summaryLine().ifEmpty { title(notice) }

    private fun joined(vararg parts: String?) = parts.filterNot { it.isNullOrEmpty() }.joinToString(" · ")

    /** A tab whose agent waits for nobody now, or that was closed. */
    private fun tab(terminal: Int, item: InboxNews.Item): InboxRow {
        val notice = item.newest
        val agent = agents.firstOrNull { it.terminal == terminal }
        val home = home(notice)
        val workspace = workspaces[home]
        val run = runName(terminal, item)
        val name = listOf(run, agent?.name, workspace?.name, notice.about).firstOrNull { !it.isNullOrEmpty() }
        val sign = when (notice.kind) {
            "done" -> Signal.Done
            "asks" -> Signal.Waiting
            "limit" -> Signal.Plan
            "tasks" -> sign(TaskNews.of(notice)?.what)
            else -> Signal.Failed
        }
        val open = terminal in tabs || agent != null
        return row(item, tabId(terminal), if (run == null) InboxRow.Mark.Maker(agent?.maker ?: maker(notice.title)) else CLOCK, name ?: title(notice),
            agent?.project ?: workspace?.project.orEmpty(), if (name == null && notice.body.isEmpty()) "" else said(notice), sign,
            when {
                open -> InboxRow.Goes.Tab(terminal)
                workspace != null -> InboxRow.Goes.Workspace(home)
                else -> InboxRow.Goes.Gone
            },
            apart = run == null && (agent?.apart ?: (workspace?.apart == true)),
            // Its question was answered, its failure left behind.
            past = sign != Signal.Done && agent?.let { Status.of(it.signal) } != Status.of(sign),
            again = !open || terminal in unseen)
    }

    /** It goes by its own title where its computer's note of it is known, else by its workspace; and it waits only while that note says that somebody
     * has to see to it. */
    private fun pull(link: String, item: InboxNews.Item): InboxRow {
        val notice = item.newest
        val number = link.substringBefore('?').substringBefore('#').trimEnd('/').substringAfterLast('/').toLongOrNull()
        val home = home(notice)
        val workspace = workspaces[home]
        val there = workspace?.repositories.orEmpty()
        val own = if (home == notice.workspace) null else there.entries.firstOrNull { it.value == notice.workspace }
        // The name of a repository there stands before what is said ("server: Merged into main."). Any other belongs to the words, as that of whoever wrote
        // a comment does; the repository is then the one whose request this is.
        val named = (own?.let(::listOf) ?: there.entries).filter { notice.body.startsWith(it.key + ": ") }.maxByOrNull { it.key.length }
        val said = notice.body.drop(named?.let { it.key.length + 2 } ?: 0)
        val one = own ?: named ?: there.entries.firstOrNull { pulls[it.value]?.link == link }
        // Each repository of several has a note of its own, and so has the only one in a folder without Git.
        val of = if (there.isEmpty()) home else one?.value
        val note = of?.let { pulls[it] }?.takeIf { it.number == number }
        val merged = notice.title == "Merged"
        val waits = !merged && note?.waits == true
        val asks = notice.title == "A review came" || notice.title.startsWith("Comments came")
        // Why its agent was not told stands beside what came. A reason that begins with that says it alone.
        val untold = ", and the agent was not told"
        val why = notice.title.endsWith(untold) && said.isNotEmpty()
        val came = if (said.startsWith("The agent was not told")) notice.title.removeSuffix(untold) else notice.title
        val told = words.sentences(said).summaryLine().ifEmpty { title(notice) }
        // The only one goes without its name.
        val several = one?.key?.takeIf { there.size > 1 }.orEmpty()
        // Without its own title it goes by the name of its work. The project is no title of a request of one of its repositories: in "server #8 web" web would
        // be read as that, or as another one of them.
        val called = note?.title?.let(::visibleText).orEmpty()
            .ifEmpty { (workspace?.name ?: notice.about).takeUnless { several.isNotEmpty() && it == workspace?.project }.orEmpty() }
        fun named(repository: String) = listOf(repository, number?.let { "#$it" }.orEmpty(), called).filter { it.isNotEmpty() }.joinToString(" ")
            .ifEmpty { title(notice) }
        return row(item, "pull-$link", InboxRow.Mark.Icon(G.GitPullRequest), named(RepositoryWords.short(several, there.keys.toList())),
            // The project's own folder is called as the project is: that once.
            workspace?.project?.takeIf { it != called }.orEmpty(),
            if (why) joined(words.say(came), told) else told, if (merged) Signal.Done else if (asks) Signal.Waiting else Signal.Failed,
            // A page of the web where it is of no workspace, or of a repository, that is there.
            if (workspace == null || of == null) InboxRow.Goes.Page(link) else InboxRow.Goes.Pull(home, number, link, of), past = !merged && !waits, waits = waits,
            aloud = named(several))
    }

    /** A task's news that left no tab. One an agent made, or that switched itself off, waits until it is switched on or taken away. */
    private fun task(name: String, item: InboxNews.Item): InboxRow {
        val notice = item.newest
        val what = TaskNews.of(notice)?.what
        val made = what == TaskNews.What.Made
        val task = tasks?.of?.firstOrNull { it.text("name") == name && (!made || it.text("by").isNotEmpty()) }
        val fresh = item.unread.isNotEmpty()
        val waits = if (tasks == null || tasks.at < notice.second) fresh else task != null && when (what) {
            TaskNews.What.Made -> !task.optBoolean("on")
            TaskNews.What.SwitchedOff -> !task.optBoolean("on") && task.optJSONObject("last")?.text("end") == "paused"
            else -> fresh
        }
        val folder = task?.optJSONObject("place")?.takeIf { it.text("kind") == "new" }?.text("folder").orEmpty()
        val did = when (what) {
            TaskNews.What.Made, TaskNews.What.Asks, null -> 0
            TaskNews.What.Stopped -> R.string.inbox_stopped
            TaskNews.What.SwitchedOff -> R.string.inbox_switched_off
            TaskNews.What.DidNotStart -> R.string.inbox_not_started
            TaskNews.What.Failed -> R.string.space_failed
        }
        val line = when {
            // Once it is on, or was looked at, there is nothing left to do about it.
            made && madeBy(TaskNews.by(notice)).startsWith("a program", ignoreCase = true) ->
                own(if (waits) R.string.inbox_by_program_waits else R.string.inbox_by_program)
            made -> own(if (waits) R.string.inbox_by_agent_waits else R.string.inbox_by_agent)
            did == 0 -> said(notice)
            else -> joined(own(did), said(notice).takeIf { notice.body.isNotEmpty() })
        }
        return row(item, "task-$name", CLOCK, name, projects[folder] ?: visibleText(folder.substringAfterLast('/')), line, sign(what),
            InboxRow.Goes.Task(task?.text("id")?.ifEmpty { null }, name), past = !waits, state = if (did == 0) sign(what).label else 0, waits = waits)
    }

    /** What stands for itself: a plan that renewed, what a program posted. */
    private fun alone(item: InboxNews.Item): InboxRow {
        val notice = item.newest
        val plan = notice.kind == "renewed" || notice.kind == "resets"
        val home = home(notice)
        val mark = when {
            plan -> maker(notice.title)?.let { InboxRow.Mark.Maker(it) } ?: InboxRow.Mark.Icon(G.Gauge)
            notice.kind == "checks" -> InboxRow.Mark.Icon(G.ListChecks)
            notice.kind == "tasks" -> CLOCK
            else -> InboxRow.Mark.Icon(G.Bell)
        }
        val goes = when {
            plan -> InboxRow.Goes.Usage
            notice.terminal in tabs -> InboxRow.Goes.Tab(notice.terminal)
            home in workspaces -> InboxRow.Goes.Workspace(home)
            home in coming -> InboxRow.Goes.Coming(home)
            notice.link.isNotEmpty() -> InboxRow.Goes.Page(notice.link)
            notice.terminal != 0 || notice.workspace.isNotEmpty() -> InboxRow.Goes.Gone
            else -> InboxRow.Goes.Nowhere
        }
        val (sign, state) = when (notice.kind) {
            "renewed" -> Signal.Done to R.string.notice_renewed
            "resets" -> Signal.Plan to R.string.notice_resets
            else -> Signal.None to 0
        }
        // A banked reset in its last day is gone unless the person uses it.
        val waits = notice.kind == "resets" && item.unread.isNotEmpty()
        return row(item, notice.number.toString(), mark, title(notice), workspaces[home]?.project.orEmpty(),
            joined(if (notice.byProgram) words.say(notice.about) else null, words.sentences(notice.body).summaryLine()), sign, goes,
            past = sign == Signal.Plan && !waits, state = state, waits = waits)
    }

    private fun own(@StringRes key: Int) = words.own(key, emptyArray())

    private fun sign(what: TaskNews.What?) = when (what) {
        TaskNews.What.Made, TaskNews.What.Asks -> Signal.Waiting
        TaskNews.What.Stopped -> Signal.Plan
        else -> Signal.Failed
    }

    companion object {
        private val CLOCK = InboxRow.Mark.Icon(G.Clock3)

        private fun tabId(terminal: Int) = "tab-$terminal"

        /** The agent a notification names first ("Codex asks you", "Claude Code · third can work again"), or whose banked reset it tells of. */
        fun maker(title: String): AgentProgram? = AgentProgram.entries.firstOrNull {
            title.startsWith(it.label + " ") || " banked reset of ${it.label} " in title || " banked resets of ${it.label} " in title
        }
    }
}

/** What there is to see of one computer in the Inbox. [here]: it answers now; [lists]: its Moonship keeps a list, null before it said so; [read]
 * and [failed]: whether its list was ever read, and whether that did not come when it was asked last. [bare]: it has no Terminal and tells of
 * no list, which a Moonship of any age does where nothing has happened yet. */
internal fun inboxPlace(here: Boolean, dialing: Boolean, lists: Boolean?, read: Boolean, failed: Boolean, rows: Boolean, bare: Boolean = false): PlaceState =
    PlaceState.of(here, dialing, if (bare) true else lists, read || rows || bare, failed, empty = !rows)
