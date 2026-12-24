package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A row that is moved with the finger lands where `docs/cases/moving.txt` says, the same table the iPhone reads: each case's computer is built of the messages' types, and what
 * is held goes over the rows as the list has them, each as high as any other. */
class MovingCasesTest {
    /** A computer as a case describes it. */
    private class Told {
        class Work(val id: String, val project: String, val name: String, val terminals: List<Int>)
        val works = ArrayList<Work>()
        val groups = ArrayList<Pair<String, List<String>>>()
        val words = HashMap<String, List<String>>()
        val helpers = LinkedHashMap<Int, Int>()
        val splits = ArrayList<List<Int>>()
        var strip: List<Int>? = null
        var seen: Pair<Float, Float>? = null
        fun of(kind: String) = words[kind].orEmpty()
        fun ids(kind: String) = of(kind).map(String::toInt)

        /** Its tabs, those that are pinned before the others, as it tells them. */
        val sidebar: Sidebar by lazy {
            val tabs = ArrayList<List<Int>>()
            for (id in strip ?: works.flatMap { it.terminals }.filterNot { it in helpers }) if (tabs.none { id in it }) tabs += splits.firstOrNull { id in it } ?: listOf(id)
            Sidebar(tabs.sortedBy { tab -> tab.none { it in ids("pins") } }.map { tab -> if (tab.size > 1) Pane.Split(false, tab.map(Pane::Terminal), tab.map { 1L }) else Pane.Terminal(tab[0]) },
                pins = ids("pins").toSet(), parents = helpers)
        }

        fun rows(): List<Row> {
            val projects = works.map { it.project }.distinct()
            // It tells the projects of a group together, where the first of them stands.
            val order = projects.flatMap { project -> groups.firstOrNull { project in it.second }?.second ?: listOf(project) }.distinct()
            val workspaces = order.flatMap { project -> works.filter { it.project == project } }.map { work ->
                val root = "/code/" + work.project
                WorkspaceInfo(work.id, work.project, root, work.name, if (work.name == work.project) root else "/ws/" + work.id, "main",
                    work.terminals + helpers.filterValues { it in work.terminals }.keys, pinned = work.project in of("pinned"), archived = work.project in of("archived"))
            }
            val tabs = (works.flatMap { it.terminals } + helpers.keys).associateWith { id ->
                val status = if (id in ids("waits")) "blocked" else if (id in helpers) "working" else "idle"
                Tab.of(if (id in ids("shells")) Facts(id, program = "zsh") else Facts(id, title = "Agent $id", program = "claude", app = "claude-code", status = status))
            }
            val folded = of("folded").map { name -> if (groups.any { it.first == name }) name else "/code/$name" }.toSet()
            val marks = ListMarks(marks = ids("done").associate { ListRow(terminal = it) to ListMark(ListMark.Put.Done, 0, 0, ListMark.Why.Person) })
            return putAway(listRows(workspaces, sidebar, tabs, folded, groups = groups.map { (name, all) -> ProjectGroup(name, name, null, all.map { "/code/$it" }) }), marks, 0,
                hideDone = true)
        }
    }

    private val Row.kind get() = when (this) {
        is GroupRow -> "group"
        is ProjectRow -> "project"
        is TaskRow -> "work"
        is AgentRow -> "agent"
        is HelperRow -> "helper"
        else -> "line"
    }
    private val Row.word get() = when (this) {
        is GroupRow -> group.id
        is ProjectRow -> name
        is TaskRow -> entry.workspace.id
        is AgentRow -> agent.terminal.toString()
        is HelperRow -> helper.terminal.toString()
        else -> "line"
    }
    private fun List<Row>.words() = joinToString(" ") { it.word }

    /** What its computer is told as it is let go of there, in the words of the table. */
    private fun told(held: Moving, sidebar: Sidebar): String {
        val landing = held.landing
        landing.words(held.row)?.let { return it.joinToString(" ").replace("/code/", "") }
        return when (landing) {
            Landing.Home -> "home"
            is Landing.Into -> "groups new ${landing.heading.word} ${held.row.word}"
            is Landing.Beside -> "move ${held.row.word} " + sidebar.place(held.row.word.toInt(), landing.other.word.toInt(), landing.after)
        }
    }

    @Test fun aRowThatIsMovedLandsWhereTheCasesSay() {
        var name = ""
        var asked = 0
        var told = Told()
        var held: Moving? = null
        var from: String? = null
        for (line in File("../../docs/cases/moving.txt").readLines()) {
            if (line.isEmpty() || line.startsWith('#')) continue
            val words = line.split('\t').map { if (it == "-") "" else it }
            val said = "$name: $line"
            fun check(expected: String, got: String) {
                asked++
                assertEquals(said, expected, got)
            }
            fun all() = words[1].split(',').filter(String::isNotEmpty)
            when (val what = words[0]) {
                "case" -> {
                    name = words[1]
                    told = Told()
                    held = null
                }
                "workspace" -> told.works += Told.Work(words[1], words[2], words[3], words[4].split(',').filter(String::isNotEmpty).map(String::toInt))
                "group" -> told.groups += words[1] to words[2].split(',')
                "pinned", "pins", "folded", "shells", "done", "archived", "waits" -> told.words[what] = all()
                "helper" -> told.helpers[words[1].toInt()] = words[2].toInt()
                "split" -> told.splits += all().map(String::toInt)
                "strip" -> told.strip = all().map(String::toInt)
                "seen" -> told.seen = words[1].toFloat() to words[2].toFloat()
                "hold" -> {
                    val rows = told.rows()
                    assertEquals("$said: each row has a key of its own", rows.size, rows.map { it.key }.toSet().size)
                    held = rows.firstOrNull { it.kind == words[1] && it.word == words[2] }?.let { Moving.of(rows, it) }
                    from = held?.group
                    check(words[3], if (held != null) "moves" else "stays")
                }
                "over" -> {
                    val one = checkNotNull(held) { said }
                    val at = if (words[1] == "end") one.rows.size else one.rows.indexOfFirst { it.kind == words[1] && it.word == words[2] }
                    assertTrue("$said: it is there", at >= 0)
                    one.hover((at + words[3].toFloat()) * ROW, sight(one, told.seen))
                    check(words[4], one.over?.let { "on ${it.word}" } ?: told(one, told.sidebar))
                }
                "rest" -> held!!.run { join(); check(words[1], told(this, told.sidebar)) }
                "go" -> check(words[1], told(held!!, told.sidebar))
                "rows" -> check(words[1], held!!.rows.words())
                "inside" -> {
                    val one = checkNotNull(held) { said }
                    check(words[1], one.group ?: "none")
                    // The heading of a group it was not in says so.
                    assertEquals(said, one.group.takeIf { it != from }, one.enters?.word)
                }
                else -> throw AssertionError(said)
            }
        }
        assertTrue("the table has its cases", asked > 170)
    }

    /** The rows as they are seen: none where a row is out of sight, as in the list itself. */
    private fun sight(held: Moving, seen: Pair<Float, Float>?): Sight {
        val whole = seen?.let { Span(it.first * ROW, it.second * ROW) } ?: Span(0f, held.rows.size * ROW)
        return Sight(held.rows.indices.map { Span(it * ROW, (it + 1) * ROW).takeIf { row -> row.foot > whole.top && row.top < whole.foot } }, whole, ROW)
    }

    /** Orbit with a task of two agents, Atlas and Lumen in a group, and Kite. */
    private fun list(more: Told.() -> Unit = {}) = Told().apply {
        works += Told.Work("w1", "orbit", "orbit", listOf(1))
        works += Told.Work("w2", "orbit", "fix", listOf(2, 3))
        works += Told.Work("w3", "atlas", "atlas", listOf(4))
        works += Told.Work("w4", "lumen", "lumen", listOf(5, 6))
        works += Told.Work("w5", "kite", "kite", listOf(7))
        groups += "Work" to listOf("atlas", "lumen")
        more()
    }.rows()
    private fun List<Row>.row(word: String) = first { it.word == word }
    private fun List<Row>.ending() = filterIsInstance<ProjectRow>().filter { it.endsGroup }.map { it.name }
    private fun List<Row>.let(word: String, landing: (List<Row>) -> Landing) = moved(row(word).key, landing(this))

    /** Let go of, a thing stands there with all that went into it, until its computer's list shows the same. */
    @Test fun allThatIsItsOwnGoesAlongToWhereItIsLetGo() {
        val rows = list()
        assertEquals("orbit 1 w2 2 3 Work atlas 4 lumen 5 6 kite 7", rows.words())
        assertEquals(listOf("kite"), rows.ending())
        // Between two projects of a group it is one of that, and out of it the line after the group is over the next one.
        val inside = rows.let("orbit") { Landing.Beside(it.row("atlas"), after = true) }
        assertEquals("Work atlas 4 orbit 1 w2 2 3 lumen 5 6 kite 7", inside.words())
        assertEquals(listOf("kite"), inside.ending())
        val after = rows.let("orbit") { Landing.Beside(it.row("Work"), after = true) }
        assertEquals("Work atlas 4 lumen 5 6 orbit 1 w2 2 3 kite 7", after.words())
        assertEquals(listOf("orbit"), after.ending())
        assertEquals(emptyList<String>(), rows.let("kite") { Landing.Into(it.row("Work")) }.ending())
        assertEquals("orbit 1 w2 2 3 Work atlas 4 lumen 5 6 kite 7", rows.let("kite") { Landing.Into(it.row("Work")) }.words())
        assertEquals("kite 7 Work atlas 4 lumen 5 6 orbit 1 w2 2 3", rows.let("Work") { Landing.Beside(it.row("kite"), after = true) }.let("orbit") { Landing.Beside(it.row("Work"), after = true) }.words())
        assertEquals("orbit 1 w2 3 2 Work atlas 4 lumen 5 6 kite 7", rows.let("3") { Landing.Beside(it.row("2"), after = false) }.words())
        // A group is gone with its last project, and one that is folded takes a project out of sight.
        val one = list { groups[0] = "Work" to listOf("atlas") }
        assertEquals("atlas 4 orbit 1 w2 2 3 lumen 5 6 kite 7", one.let("atlas") { Landing.Beside(it.row("orbit"), after = false) }.words())
        val folded = list { words["folded"] = listOf("Work") }
        assertEquals("orbit 1 w2 2 3 Work kite 7", folded.words())
        assertEquals("orbit 1 w2 2 3 Work", folded.let("kite") { Landing.Into(it.row("Work")) }.words())
    }

    /** The computer's list can change before it hears of a move, and it can have made it already. */
    @Test fun whatItWasLetGoBesideMayBeGone() {
        val rows = list()
        val beside = Landing.Beside(rows.row("atlas"), after = true)
        val without = list { works.removeAt(2); groups[0] = "Work" to listOf("lumen") }
        assertEquals(without.words(), without.moved(rows.row("orbit").key, beside).words())
        assertEquals(rows.words(), rows.moved("p//code/gone", beside).words())
        val there = rows.moved(rows.row("orbit").key, beside)
        // The rows that were moved here know no more what stands beside them: what the computer tells does.
        val told = list { works.addAll(works.subList(0, 2).toList()); works.subList(0, 2).clear(); groups[0] = "Work" to listOf("atlas", "orbit", "lumen") }
        assertEquals(there.words(), told.words())
        assertEquals(told.words(), told.moved(rows.row("orbit").key, beside).words())
        assertNull(rows.let { Landing.Beside(it.row("2"), after = true).words(it.row("3")) })
        assertNull(rows.let { Landing.Into(it.row("orbit")).words(it.row("kite")) })
        assertEquals(listOf("order", "/code/kite", "before", "Work"), rows.let { Landing.Beside(it.row("Work"), after = false).words(it.row("kite")) })
    }

    /** The space over a heading is no part of it: held there, a project goes before it. */
    @Test fun rowsAreAsHighAsTheyAreAndTheSpaceBetweenThemIsOfNone() {
        val rows = list { groups.clear() }
        assertEquals("orbit 1 w2 2 3 atlas 4 lumen 5 6 kite 7", rows.words())
        val held = checkNotNull(Moving.of(rows, rows.row("kite")))
        fun sight(): Sight {
            var y = 0f
            return Sight(held.rows.mapIndexed { at, row ->
                if (row is ProjectRow && at > 0) y += 16f
                val high = if (row is ProjectRow) 48f else 56f
                Span(y, y + high).also { y += high }
            }, Span(0f, 900f), 48f)
        }
        val atlas = sight().rows[held.rows.indexOfFirst { it.word == "atlas" }]!!
        held.hover(atlas.top - 8f, sight())
        assertEquals("orbit 1 w2 2 3 kite atlas 4 lumen 5 6", held.rows.words())
        assertEquals(Landing.Beside(rows.row("orbit"), after = true), held.landing)
        // The room for it is before Atlas by now, as high as its heading with the space over that.
        held.hover(atlas.top + 64f + 24f, sight())
        assertEquals("atlas", held.over?.word)
        assertEquals(Landing.Beside(rows.row("orbit"), after = true), held.landing)
        held.join()
        assertEquals(Landing.Into(rows.row("atlas")), held.landing)
        // Off the heading again, the two are no longer together.
        held.hover(4_000f, sight())
        assertNull(held.over)
        assertEquals(Landing.Home, held.landing)
        assertEquals(rows.words(), held.landed(held.landing).words())
    }

    private companion object {
        const val ROW = 40f
    }
}
