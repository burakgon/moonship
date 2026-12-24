package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The list shows what `docs/cases/list.txt` says, the same table the window and the iPhone read: each case's computer
 * is built of the messages' types, and its rows are read as the case writes them. The app's own words are compared in
 * English, as `res/values` has them. */
class ListCasesTest {
    private val now = 1_800_000_000L

    @Test fun theListShowsWhatTheCasesSay() {
        val file = File("../../docs/cases/list.txt").readText()
        val lines = file.lines().filter { it.isNotEmpty() && !it.startsWith('#') }
        val starts = lines.indices.filter { lines[it].startsWith("case\t") }
        assertTrue("the table has its cases", starts.size > 5)
        for ((n, at) in starts.withIndex()) {
            val case = lines.subList(at + 1, starts.getOrElse(n + 1) { lines.size })
            val (said, rows, presses) = case(case)
            val name = lines[at].removePrefix("case\t")
            assertEquals(name, said.joinToString("\n"), shown(rows).joinToString("\n"))
            assertEquals("each row has a key of its own", rows.size, rows.map { it.key }.toSet().size)
            // The tab used last in a workspace is the one in front, where that is one of its own.
            val front = case.firstOrNull { it.startsWith("front\t") }?.substringAfter('\t')?.toInt()
            for (press in presses) {
                val (what, which, opens, there) = press.split('\t')
                assertEquals("$name: $what $which", opens to there, opens(what, which, rows, front))
            }
            pressed += presses.size
        }
        assertTrue("the table has its presses", pressed > 20)
    }
    private var pressed = 0

    /** What a press on a row opens, as the table says it: by where the app itself lets that row lead. */
    private fun opens(what: String, which: String, rows: List<Row>, front: Int?): Pair<String, String> {
        val leads = rows.firstNotNullOfOrNull { row ->
            when (row) {
                is ProjectRow -> if (row.name != which) null else when (what) {
                    "project" -> row.leads
                    "sign" -> row.sum?.wants
                    "fold" -> return if (row.folds) "fold" to which else "none" to "-"
                    else -> null
                }
                is TaskRow -> if (what == "task" && row.entry.workspace.id == which) row.entry.workspace.terminals.let { all -> row.leads(front?.takeIf { it in all } ?: all.firstOrNull()) }
                    else null
                is AgentRow -> if (what == "agent" && row.agent.terminal.toString() == which) Leads.Tab(row.agent.terminal) else null
                is HelperRow -> if (what == "helper" && row.helper.terminal.toString() == which) Leads.Tab(row.helper.terminal) else null
                else -> null
            }
        }
        return when (leads) {
            is Leads.Tab -> "tab" to leads.terminal.toString()
            is Leads.Page -> if (leads.folder) "folder" to leads.of.id else "page" to leads.of.project
            is Leads.Work -> "work" to leads.start.name
            null -> "none" to "-"
        }
    }

    /** What a case says is shown, the rows of the computer it describes, and what is pressed there. */
    private fun case(lines: List<String>): Triple<List<String>, List<Row>, List<String>> {
        val workspaces = mutableListOf<WorkspaceInfo>()
        val facts = linkedMapOf<Int, Facts>()
        val parents = mutableMapOf<Int, Int>()
        val unseen = mutableSetOf<Int>()
        val since = mutableMapOf<Int, Long>()
        val folded = mutableSetOf<String>()
        val said = mutableListOf<String>()
        val presses = mutableListOf<String>()
        var front: Int? = null
        for (line in lines) {
            val kind = line.substringBefore('\t')
            val words = line.substringAfter('\t').split('\t').map { if (it == "-") "" else it }
            val id = words[0].toIntOrNull() ?: 0
            when (kind) {
                "workspace" -> {
                    val (key, project, name, branch, terminals) = words
                    val root = "/code/$project"
                    // Its Terminals work in its folder.
                    val folder = if (name == project) root else "/ws/$key"
                    val ids = terminals.split(',').mapNotNull { it.toIntOrNull() }
                    ids.forEach { facts[it] = Facts(it, folder = folder) }
                    workspaces += WorkspaceInfo(key, project, root, name, folder, branch, ids)
                }
                "terminal" -> {
                    val (_, program, app, status, message) = words
                    facts[id] = (facts[id] ?: Facts(id)).copy(program = program, app = app, status = status, message = message,
                        title = words[5], name = words[6])
                }
                "chat" -> facts[id] = facts.getValue(id).copy(conversation = true)
                "sleep" -> facts[id] = facts.getValue(id).copy(sleep = SLEEPS.getValue(words[1]), sleepSays = words[2])
                "bell" -> facts[id] = facts.getValue(id).copy(inferred = true)
                "ended" -> facts[id] = facts.getValue(id).copy(exitStatus = 0)
                "helper" -> parents[id] = words[1].toInt()
                "unseen" -> unseen += id
                "since" -> since[id] = now - words[1].toLong()
                "folded" -> folded += "/code/" + words[0]
                "front" -> front = id
                "row" -> said += line.substringAfter('\t')
                "press" -> presses += line.substringAfter('\t')
                else -> throw AssertionError(line)
            }
        }
        val tabs = workspaces.flatMap { it.terminals }.filterNot { it in parents }
        val sidebar = Sidebar(tabs.map { Pane.Terminal(it) }, parents = parents, unseen = unseen, focus = front, since = since)
        val all = facts.mapValues { (id, it) -> Tab.of(it, id in unseen) }
        return Triple(said, listRows(workspaces, sidebar, all, folded, front = front), presses)
    }

    /** Each row as the table writes it: how deep, kind, name, state, age, line. A folded project's state is the one that
     * asks most under it, its age how many agents are there; its line is its branch. */
    private fun shown(rows: List<Row>) = rows.map { row ->
        val words = when (row) {
            is GroupRow -> listOf("group", row.group.name, row.sum?.signal?.word.orEmpty(), row.sum?.agents?.toString().orEmpty(), "")
            is ProjectRow -> listOf("project", row.name, row.sum?.signal?.word.orEmpty(), row.sum?.agents?.toString().orEmpty(), row.branch)
            is TaskRow -> {
                val entry = row.entry
                if (entry.says) listOf("task", entry.name, entry.signal.word, age(entry.since), text(entry.line))
                else listOf("task", entry.name, if (entry.spreads) "" else entry.signal.word, "", "")
            }
            is AgentRow -> with(row.agent) { listOf("agent", name, signal.word, age(since), text(line)) }
            is HelperRow -> with(row.helper) { listOf("helper", name, signal.word, "", text(line)) }
            is StartRow -> listOf("start", row.start.name, "", "", "")
            is AwayRow -> listOf("away", row.kind, "", row.count.toString(), "")
            is ShellRow -> listOf("shell", row.name, row.signal.word, "", "")
        }
        (listOf(row.depth.toString()) + words).joinToString("\t") { it.ifEmpty { "-" } }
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

    private fun age(since: Long?): String = since?.let { ago(now * 1000, it * 1000) }?.let { (unit, count) ->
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
