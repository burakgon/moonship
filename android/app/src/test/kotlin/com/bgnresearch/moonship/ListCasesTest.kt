package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote
import com.bgnresearch.moonship.bridge.WroteTimes
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The one list of all computers shows what `docs/cases/list.txt` says, the same table the window and the iPhone read: each case's computers are built of the messages' types, their
 * projects go through the order's machine as at the start of the app, and the rows are read as the case writes them. The app's own words are compared in English, as `res/values`
 * has them. */
class ListCasesTest {
    private val now = 1_800_000_000L

    @Test fun theListShowsWhatTheCasesSay() {
        val file = File("../../docs/cases/list.txt").readText()
        val lines = file.lines().filter { it.isNotEmpty() && !it.startsWith('#') }
        val starts = lines.indices.filter { lines[it].startsWith("case\t") }
        assertTrue("the table has its cases", starts.size > 15)
        var pressed = 0
        for ((n, at) in starts.withIndex()) {
            val case = Case(lines.subList(at + 1, starts.getOrElse(n + 1) { lines.size }))
            val name = lines[at].removePrefix("case\t")
            val rows = case.rows()
            assertEquals(name, case.said.joinToString("\n"), rows.joinToString("\n") { case.shown(it) })
            assertEquals("each row has a key of its own", rows.size, rows.map { it.id }.toSet().size)
            for (press in case.presses) {
                val (what, which, opens, there) = press.split('\t')
                assertEquals("$name: $what $which", opens to there, case.opens(what, which, rows))
            }
            pressed += case.presses.size
        }
        assertTrue("the table has its presses", pressed > 40)
    }

    /** One computer of a case, as its lines tell it. */
    private inner class Computer(val name: String, val how: String) {
        val workspaces = mutableListOf<WorkspaceInfo>()
        val temps = mutableListOf<WorkspaceInfo>()
        val coming = mutableListOf<Coming>()
        val facts = linkedMapOf<Int, Facts>()
        val parents = mutableMapOf<Int, Int>()
        val unseen = mutableSetOf<Int>()
        val since = mutableMapOf<String, Long>()
        val pulls = mutableMapOf<String, String>()
        val wrote = mutableMapOf<String, Wrote>()
        val touched = mutableMapOf<String, Long>()
        var front: Int? = null

        fun works(at: Int, change: WorkspaceInfo.() -> WorkspaceInfo) { workspaces[at] = workspaces[at].change() }

        fun stock(here: Boolean): Stock {
            // Its Terminals work in its folder.
            for (work in workspaces + temps) for (id in work.terminals) facts[id] = (facts[id] ?: Facts(id)).copy(folder = work.folder)
            val tabs = facts.keys.filterNot { it in parents }
            val sidebar = Sidebar(tabs.map { Pane.Terminal(it) }, parents = parents, unseen = unseen, focus = front, since = since.mapNotNull { (id, at) -> id.toIntOrNull()?.let { it to at } }.toMap(),
                list = ListMarks(touched = touched.mapKeys { (key, _) -> key.toIntOrNull()?.let { ListRow(terminal = it) } ?: ListRow(workspace = key) }, wrote = if (wrote.isEmpty()) null else times()))
            val firsts = firsts(workspaces, temps, sidebar.ordered, parents) { Tab.isAgent(facts.getValue(it)) }
            val told = facts.mapValues { (id, it) ->
                Tab.told(it, signal(it, null, id in unseen), it.called(it.programTitle, firsts[id]), say = null, ended = false, id in unseen, plan = null)
            }
            return Stock(workspaces, sidebar, told, name, name, here, how == "lost", temps, "No Project", coming = coming.map { it.copy(since = since[it.id]) }, front = front,
                last = (workspaces + temps).mapNotNull { work -> front?.takeIf(work.terminals::contains)?.let { work.id to it } }.toMap())
        }

        /** As a computer tells it: a workspace, and so a project, was written in when the last of its own was, where the case does not say it. */
        private fun times(): WroteTimes {
            fun last(all: List<Wrote?>) = all.filterNotNull().let { those -> Wrote(those.maxOfOrNull { it.wrote } ?: 0, those.maxOfOrNull { it.looked } ?: 0) }
            val terminals = facts.keys.mapNotNull { id -> wrote[id.toString()]?.let { id to it } }.toMap()
            val works = (workspaces + temps).associate { it.id to (wrote[it.id] ?: last(it.terminals.map(terminals::get))) }
            val projects = workspaces.groupBy { it.root }.mapValues { (_, those) -> wrote[those.first().project] ?: last(those.map { works[it.id] }) }
            return WroteTimes(works, terminals, projects + ("" to last(temps.map { works[it.id] })))
        }
    }

    /** What a case says there is, what it says is shown of that, and what is pressed there. */
    private inner class Case(lines: List<String>) {
        private val computers = mutableListOf<Computer>()
        private val shut = mutableListOf<String>()
        val said = mutableListOf<String>()
        val presses = mutableListOf<String>()

        init {
            for (line in lines) {
                val kind = line.substringBefore('\t')
                val words = line.substringAfter('\t').split('\t').map { if (it == "-") "" else it }
                if (kind == "computer") computers += Computer(words[0], words[1])
                else if (computers.isEmpty()) computers += Computer("Studio", "here")
                with(computers.last()) { take(kind, words, line) }
            }
        }

        private fun Computer.take(kind: String, words: List<String>, line: String) {
            val id = words[0].toIntOrNull() ?: 0
            fun terminals(text: String) = text.split(',').mapNotNull { it.toIntOrNull() }.onEach { facts[it] = Facts(it) }
            fun at() = workspaces.indexOfFirst { it.id == words[0] }
            when (kind) {
                "computer" -> {}
                "workspace" -> {
                    val (key, project, name, branch, ids) = words
                    val root = "/code/$project"
                    workspaces += WorkspaceInfo(key, project, root, name, if (name == project) root else "/ws/$key", branch, terminals(ids))
                }
                "beside" -> works(at()) { copy(folder = root) }
                "named" -> works(at()) { copy(named = true) }
                "temp" -> temps += WorkspaceInfo(words[0], words[2], words[1], words[2], words[1], "", terminals(words[3]), temp = true)
                "coming" -> coming += Coming(words[0], words[0], "/code/" + words[1], words[1], "github.com/orbit/" + words[1], words[3].toIntOrNull(),
                    Coming.State.valueOf(words[2].replaceFirstChar { it.uppercase() }), words[4])
                "pull" -> pulls[words[0]] = words[1]
                "terminal" -> {
                    val (_, program, app, status, message) = words
                    facts[id] = (facts[id] ?: Facts(id)).copy(program = program, app = app, status = status, message = message, title = words[5], name = words[6])
                }
                "chat" -> facts[id] = facts.getValue(id).copy(conversation = true)
                "sleep" -> facts[id] = facts.getValue(id).copy(sleep = SLEEPS.getValue(words[1]), sleepSays = words[2])
                "bell" -> facts[id] = facts.getValue(id).copy(inferred = true)
                "ended" -> facts[id] = facts.getValue(id).copy(exitStatus = 0)
                "helper" -> {
                    parents[id] = words[1].toInt()
                    // It is among the Terminals of its workspace, as a computer tells it.
                    for ((at, work) in workspaces.withIndex()) if (words[1].toInt() in work.terminals) works(at) { copy(terminals = terminals + id) }
                }
                "unseen" -> unseen += id
                "since" -> since[words[0]] = now - words[1].toLong()
                "wrote" -> wrote[words[0]] = Wrote(words[1].toLongOrNull()?.let { now - it } ?: 0, words[2].toLongOrNull()?.let { now - it } ?: 0)
                "touched" -> touched[words[0]] = now - words[1].toLong()
                "shut" -> shut += Block.key(name, "/code/" + words[0])
                "front" -> front = id
                "row" -> said += line.substringAfter('\t')
                "press" -> presses += line.substringAfter('\t')
                else -> throw AssertionError(line)
            }
        }

        fun rows(): List<Row> {
            val there = computers.filter { it.how != "off" }
            val blocks = there.flatMap { it.stock(here = it === computers.first()).blocks() }
            val order = Order()
            order.take(now, told(blocks, now))
            shut.forEach(order::shut)
            return listRows(blocks, order.take(now, told(blocks, now)), now, several = there.size > 1)
        }

        /** A row as the table writes it. */
        fun shown(row: Row): String {
            val computer = computers.first { it.name == row.computer }
            fun how(signal: Signal, rests: String) = if (computer.how == "lost") "lost" else if (signal == Signal.None) rests else signal.word
            fun pull() = row.pulls?.let { computer.pulls[it.id] }.orEmpty()
            fun mark(terminal: Int? = null) = when (val mark = row.mark) {
                // Its agent's word for itself, where it has one; a chat that has not told whose it is is Moonship's.
                is RowMark.Talk -> computer.facts.getValue(terminal!!).app.ifEmpty { mark.agent ?: "moonship" } + if ((row as? TaskRow)?.apart == true) "+branch" else ""
                RowMark.Branch -> "branch"
                RowMark.Shell -> "shell"
                null -> ""
            }
            fun on(on: ProjectRow.On?) = when (on) {
                ProjectRow.On.Here -> "here"
                ProjectRow.On.There -> computer.name
                null -> ""
            }
            val words = when (row) {
                is ProjectRow -> listOf("project", row.block.name, how(row.sum?.signal ?: Signal.None, ""), age(row.since), when (row.open) { true -> "open"; false -> "shut"; null -> "" },
                    row.sum?.count?.takeIf { it > 1 }?.toString().orEmpty(), row.branch, pull(), on(row.on))
                is ComingRow -> listOf("coming", row.coming.title, how(row.signal, ""), "", text(row.line), on(row.on))
                is TaskRow -> listOf("task", row.entry.name, how(row.signal, "quiet"), age(row.since), text(row.agent?.tells ?: Said()), mark(row.agent?.terminal), pull())
                is AgentRow -> listOf("agent", row.agent.name, how(row.agent.signal, "quiet"), age(row.since), text(row.agent.tells), mark(row.agent.terminal), pull())
                is HelperRow -> listOf("helper", row.helper.name, how(row.helper.signal, "quiet"), age(row.since), text(row.helper.tells), mark(row.helper.terminal), pull())
                is FolderRow -> listOf("folder", row.entry.workspace.name, how(Signal.None, "quiet"), age(row.since), "", mark(), pull())
                is OlderRow -> listOf("older", "${row.count} more")
                is StartRow, is AwayRow, is ShellRow -> throw AssertionError(row.id)
            }
            return (listOf(row.depth.toString()) + words).joinToString("\t") { it.ifEmpty { "-" } }
        }

        /** What a press opens, as the table says it: by where the app itself lets that lead. */
        fun opens(what: String, which: String, rows: List<Row>): Pair<String, String> {
            fun named(block: Block) = block.name + if (block.stock.here) "" else "@" + block.stock.name
            val row = rows.first { row ->
                when (row) {
                    is ProjectRow -> what in setOf("project", "arrow", "+", "sign") && named(row.block) == which
                    is ComingRow -> what in setOf("coming", "+") && row.coming.title == which
                    is TaskRow -> what == "task" && row.entry.workspace.id == which
                    is AgentRow -> what == "agent" && row.agent.terminal.toString() == which
                    is HelperRow -> what == "helper" && row.helper.terminal.toString() == which
                    is FolderRow -> what == "folder" && row.entry.workspace.id == which
                    is OlderRow -> what == "older" && named(row.block) == which
                    else -> false
                }
            }
            val block = (row as? ProjectRow)?.block ?: (row as? ComingRow)?.block
            val leads = when (what) {
                "arrow" -> return when ((row as ProjectRow).open) { true -> "shut" to which; false -> "open" to which; null -> "none" to "-" }
                "older" -> return "more" to which
                "+" -> block!!.begins
                "sign" -> (row as ProjectRow).sum?.wants
                "project" -> (row as ProjectRow).leads
                "coming" -> block!!.leads()
                "task" -> (row as TaskRow).leads
                "folder" -> (row as FolderRow).leads
                else -> row.itself
            }
            return when (leads) {
                is Leads.Tab -> (if (computers.first { it.name == row.computer }.how == "lost") "later" else "tab") to leads.terminal.toString()
                is Leads.Page -> if (leads.folder) "folder" to leads.of.id else "page" to named(block!!)
                Leads.Alone -> "page" to named(block!!)
                is Leads.Way -> (if (leads.coming.state == Coming.State.Failed) "back" else "page") to leads.coming.title
                is Leads.Work -> "work" to leads.start.name
                null -> "none" to "-"
            }
        }
    }

    private val Signal.word get() = when (this) {
        Signal.Asleep -> "asleep"
        Signal.None -> "quiet"
        Signal.Waking -> "waking"
        Signal.Plan -> "plan"
        Signal.Done -> "done"
        Signal.Working -> "working"
        Signal.PlanNeedsYou -> "plan-needs-you"
        Signal.Waiting -> "waiting"
        Signal.Failed -> "failed"
    }

    private fun age(since: Long?): String = since?.let { inDays(it, now * 1000) }?.let { (unit, count) ->
        english(unit.words).format(count)
    }.orEmpty()

    private fun text(said: Said) = when {
        said.word != 0 -> english(said.word)
        said.sleep == Sleep.Asleep -> if (said.text.isEmpty()) english(R.string.sleep_asleep) else english(R.string.sleep_last).format(said.text)
        said.sleep == Sleep.Waking -> english(R.string.sleep_waking)
        said.sleep == Sleep.NotWoken -> english(R.string.sleep_not_woken).format(said.text)
        else -> said.text
    }

    companion object {
        private val SLEEPS = mapOf("asleep" to Sleep.Asleep, "waking" to Sleep.Waking, "not-woken" to Sleep.NotWoken)

        /** The app's words in English, by their names in `res/values`. */
        private val strings: Map<String, String> by lazy {
            val found = mutableMapOf<String, String>()
            for (file in File("src/main/res/values").listFiles().orEmpty().filter { it.name.endsWith(".xml") }) {
                val document = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
                val nodes = document.getElementsByTagName("string")
                for (i in 0 until nodes.length) {
                    val node = nodes.item(i)
                    found[node.attributes.getNamedItem("name").nodeValue] = node.textContent.replace("\\'", "'").replace("\\\"", "\"")
                }
            }
            found
        }

        fun english(id: Int): String {
            val name = R.string::class.java.fields.first { it.getInt(null) == id }.name
            return strings.getValue(name)
        }
    }
}
