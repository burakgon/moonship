package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The rows of the list by themselves, on a narrow phone and in every size of the words. No computer and no sign-in is needed. */
internal class ListPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    /** The name of an agent that says nothing to the person stands in the middle of its row, whether or not that tells since when. One that asks has its words under the name, and since
     * when at the end of those; its sign stays in the column of the others'. */
    @Test fun whatIsAtTheEndOfARowStandsInOneColumnWithAndWithoutALine() {
        val settings = Preferences(ui.activity)
        val now = System.currentTimeMillis()
        val entry = Entry(WorkspaceInfo("w1", "orbit", "/work/orbit", "", "/work/orbit", "main", listOf(1, 2, 3, 4)), own = true)
        fun agent(id: Int, name: String, signal: Signal, tells: String = "", since: Long? = now / 1000 - 180) =
            Agent(id, AgentProgram.Claude, name, Said(tells), since, signal, tells = Said(tells), time = Wrote(now / 1000 - 180, 0))
        val asks = agent(1, "Tiles", Signal.Waiting, "Which of them?")
        val works = agent(2, "Layers", Signal.Working)
        val ageless = agent(3, "Threads", Signal.Working, since = null)
        val rests = agent(4, "Drafts", Signal.None)
        lateinit var host: Computer
        ui.runOnUiThread {
            list = ToldList(ui.activity)
            host = list.computer("Studio").host
        }
        var text by mutableStateOf(1f)
        ui.setContent {
            MoonTheme(settings) {
                key(text) {
                    InWindow(320.dp, 700.dp, text) {
                        val page = ListPage(list.fleet, beside = false, now, remember { OpenRow() }, searching = false, at = { "" }, connect = {}, listStep(beside = false))
                        Column { for (one in listOf(asks, works, ageless, rests)) ListLine(page, host, AgentRow(host.id, 1, entry, one), above = null, gone = false) }
                    }
                }
            }
        }
        for (size in listOf(1f, 1.3f, 2f)) {
            ui.runOnUiThread { text = size }
            ui.waitForIdle()
            fun row(one: Agent): Rect = ui.onNodeWithTag("agent-row-${one.terminal}").fetchSemanticsNode().boundsInRoot
            fun at(one: Agent, what: SemanticsMatcher) = ui.onNode(what and hasAnyAncestor(hasTestTag("agent-row-${one.terminal}")), useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
            fun name(one: Agent) = at(one, hasText(one.name))
            val sign = SemanticsMatcher.keyIsDefined(SemanticsProperties.ContentDescription)
            val age = hasText(ui.activity.getString(Ago.Minutes.words, 3L))
            val high = row(works).height
            for (one in listOf(works, ageless, rests)) {
                assertEquals("how high the row of ${one.name} is at $size", high, row(one).height, 1f)
                assertEquals("where ${one.name} stands at $size", high / 2, name(one).center.y - row(one).top, 1.5f)
            }
            assertTrue("one that asks has room for its words at $size", row(asks).height > high)
            assertEquals("the names begin in one column at $size", 1, listOf(asks, works, ageless, rests).map { name(it).left.toInt() }.distinct().size)
            assertEquals("the signs at $size", 1, listOf(asks, works, ageless).map { at(it, sign).right.toInt() }.distinct().size)
            assertEquals("its sign is beside the name at $size", name(asks).center.y, at(asks, sign).center.y, 1.5f)
            assertTrue("since when stands before the sign at $size", at(works, age).right < at(works, sign).left)
            assertTrue("and under it beside words at $size", at(asks, age).top > at(asks, sign).center.y)
            assertEquals("at the end of the line at $size", at(asks, sign).right, at(asks, age).right, 1f)
            assertEquals("also where there is no sign at $size", at(asks, age).right, at(rests, age).right, 1f)
        }
        ui.runOnUiThread { list.over() }
    }

    private lateinit var list: ToldList

    /** The list of the computers that are told so, with what it asks. */
    private fun shows(tells: ToldList.() -> Unit) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { list = ToldList(ui.activity).apply(tells) }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) { Home(list.fleet) }
                ListQuestions(list.fleet)
            }
        }
        ui.waitForIdle()
    }

    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun wait(tag: String) = ui.waitUntil("$tag is there", 5_000) { there(tag) }
    private fun said(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().config[SemanticsProperties.ContentDescription].joinToString()
    private fun words(id: Int, vararg values: Any) = ui.activity.getString(id, *values)

    /** Whoever does not see the marks hears what they say: whose a conversation is, the branch it is alone on or that has several, and which computer a project is on. */
    @Test fun whatTheMarksSayIsHeard() {
        shows {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still", wrote = hours(1)), ToldTab(2, "Say why a build failed", wrote = hours(2), maker = AgentProgram.Codex), works = listOf(
                    ToldWork("w1", ToldTab(3, "Retry uploads", wrote = hours(3), maker = AgentProgram.Antigravity), branch = "retry-uploads"),
                    ToldWork("w2", ToldTab(4, "Name the layers", wrote = hours(4)), ToldTab(5, "Read the tiles once", wrote = hours(5)), branch = "tiles")), branch = "next")
            }
            computer("workbench") { project("atlas", ToldTab(1, "Draw the coast", wrote = days(3))) }
        }
        fun has(tag: String, vararg parts: String) = said(tag).let { said -> for (part in parts) assertTrue("“$part” in “$said”", part in said.split(", ")) }
        has("project-orbit", words(R.string.list_on, "Studio"), words(R.string.list_branch, "next"))
        has("project-atlas", words(R.string.list_on, "workbench"))
        has("agent-row-1", "Keep the list still", AgentProgram.Claude.label)
        has("agent-row-2", AgentProgram.Codex.label)
        has("workspace-w-orbit-w1", "Retry uploads", AgentProgram.Antigravity.label, words(R.string.list_branch, "retry-uploads"))
        // The branch's own row is that alone, by its name, and those on it stand a step in under it.
        assertEquals(words(R.string.list_branch, "tiles"), said("workspace-w-orbit-w2"))
        has("agent-row-4", "Name the layers", AgentProgram.Claude.label)
        fun left(name: String) = ui.onNode(hasText(name), useUnmergedTree = true).fetchSemanticsNode().positionInRoot.x / ui.density.density
        for (name in listOf("Keep the list still", "Retry uploads", "tiles")) assertEquals("“$name” is a step in under its project", ListSize.step.value, left(name) - left("orbit"), 1f)
        assertEquals(ListSize.step.value, left("Name the layers") - left("tiles"), 1f)
        ui.runOnUiThread { list.over() }
    }

    /** That something is pinned is heard right after its name: of a project, of a conversation, of work on a branch and of a branch with several. */
    @Test fun aPinIsHeardAfterTheNameOfWhatIsPinned() {
        shows {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still", wrote = hours(1), pinned = true), ToldTab(2, "Say why a build failed", wrote = hours(2)), works = listOf(
                    ToldWork("w1", ToldTab(3, "Retry uploads", wrote = hours(3), pinned = true), branch = "retry-uploads"),
                    ToldWork("w2", ToldTab(4, "Name the layers", wrote = hours(4), pinned = true), ToldTab(5, "Read the tiles once", wrote = hours(5)), branch = "tiles")))
            }
            computer("workbench") { project("atlas", ToldTab(1, "Draw the coast", wrote = days(3)), pinned = true) }
        }
        val pinned = words(R.string.list_pinned)
        for ((row, name) in listOf("project-atlas" to "atlas", "agent-row-1" to "Keep the list still", "workspace-w-orbit-w1" to "Retry uploads", "workspace-w-orbit-w2" to words(R.string.list_branch, "tiles")))
            assertEquals(listOf(name, pinned), said(row).split(", ").take(2))
        for (row in listOf("project-orbit", "agent-row-2", "agent-row-4", "agent-row-5")) assertTrue("$row: ${said(row)}", pinned !in said(row).split(", "))
        ui.runOnUiThread { list.over() }
    }

    /** Beside the work nothing in the list moves as one goes to something in sight, whichever computer that is on. */
    @Test fun theListKeepsStillAsOneGoesFromOneComputerToAnother() {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { list = ToldList(ui.activity) }
        val fleet = list.fleet
        ui.setContent { MoonTheme(settings) { InWindow(1_000.dp, 640.dp) { CompositionLocalProvider(LocalFleet provides fleet) { ClientWindow(fleet) {} } } } }
        ui.waitUntil("what this phone keeps", 10_000) { fleet.loaded }
        ui.runOnUiThread {
            // Every other project is of the other computer.
            for ((n, name) in listOf("Studio", "workbench").withIndex()) list.computer(name) {
                for (at in 0 until 8) project("$name-$at", ToldTab(10 * n + at + 1, "What goes on in $at", wrote = minutes(20 * (2 * at + n) + 5)), color = at % 7)
                wire()
            }
        }
        fun rows() = ui.onAllNodes(hasClickAction() and hasAnyAncestor(hasTestTag("workspace-list"))).fetchSemanticsNodes().associate { it.config[SemanticsProperties.TestTag] to it.positionInRoot }
        wait("project-Studio-1")
        ui.onNodeWithTag("workspace-list").performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, 170 * ui.density.density) }
        ui.waitForIdle()
        val stood = rows()
        assertTrue("it was scrolled", "project-Studio-0" !in stood)
        val (one, two) = fleet.saved
        // Those in sight, but for what an edge of the list cuts: down, and up again.
        val seen = stood.keys.mapNotNull { it.removePrefix("agent-row-").toIntOrNull() }.drop(1).dropLast(1)
        assertTrue("of both computers: ${stood.keys}", seen.any { it > 10 } && seen.any { it < 10 })
        for (terminal in seen + seen.reversed().drop(1)) {
            val (host, row) = (if (terminal > 10) two else one) to "agent-row-$terminal"
            ui.onNodeWithTag(row).performClick()
            ui.waitUntil("$row is open beside the list", 5_000) { fleet.selected === host && host.selected == terminal }
            ui.waitForIdle()
            ui.mainClock.advanceTimeBy(1_000)
            ui.waitForIdle()
            assertEquals("after $row", stood, rows())
        }
        ui.runOnUiThread {
            fleet.reset()
            list.over()
        }
    }

    /** What is in a project stands further in, and the room before it is its own: a finger that comes down there finds the row. */
    @Test fun theRoomBeforeARowIsItsOwn() {
        shows {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still", wrote = hours(1)), works = listOf(
                    ToldWork("w1", ToldTab(3, "Retry uploads", wrote = hours(3)), branch = "retry-uploads"),
                    ToldWork("w2", ToldTab(4, "Name the layers", wrote = hours(4)), ToldTab(5, "Read the tiles once", wrote = hours(5)), branch = "tiles")))
                wire()
            }
        }
        val host = list.fleet.saved.first()
        for ((row, terminal) in listOf("agent-row-4" to 4, "workspace-w-orbit-w1" to 3, "agent-row-1" to 1, "agent-row-5" to 5)) {
            ui.onNodeWithTag(row).performTouchInput { click(Offset(2f, centerY)) }
            ui.waitUntil("$row was opened", 5_000) { list.fleet.selected === host && host.selected == terminal }
        }
        ui.runOnUiThread { list.over() }
    }

    /** A branch with several conversations is given a name of its own, and none of those there has that; and what one of them is given is its tab's alone. */
    @Test fun aNewNameOnABranchWithSeveralIsOfWhatItWasGivenTo() {
        lateinit var studio: ToldComputer
        shows {
            studio = computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still", wrote = hours(1)), works = listOf(
                    ToldWork("w2", ToldTab(4, "Name the layers", wrote = hours(4), name = "Layers"), ToldTab(5, "Read the tiles once", wrote = hours(5)), branch = "tiles")))
                wire()
            }
        }
        fun rename(row: String, choice: String, field: String, name: String, was: String) {
            ui.onNodeWithTag(row).performTouchInput { longClick() }
            wait(choice)
            ui.onNodeWithTag(choice).performClick()
            wait("$field-field")
            assertEquals(was, ui.onNodeWithTag("$field-field").fetchSemanticsNode().config[SemanticsProperties.EditableText].text)
            ui.onNodeWithTag("$field-field").performTextReplacement(name)
            ui.onNodeWithTag("$field-save").performClick()
            ui.waitUntil("“$name” is heard", 5_000) { studio.heard.any { it.endsWith(name) } }
        }
        rename("workspace-w-orbit-w2", "row-rename", "rename", "The coast", was = "tiles")
        rename("agent-row-5", "tab-rename", "terminal-name", "Tiles", was = "")
        assertEquals(listOf("rename w-orbit-w2 The coast", "tab 5 Tiles"), studio.heard.filter { it.startsWith("rename ") || it.startsWith("tab ") })
        ui.runOnUiThread { list.over() }
    }
}
