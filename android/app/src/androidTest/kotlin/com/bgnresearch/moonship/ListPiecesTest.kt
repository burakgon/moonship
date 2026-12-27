package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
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
        lateinit var list: ToldList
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
                        val page = ListPage(list.fleet, beside = false, now, remember { OpenRow() }, searching = false, at = { "" }, connect = {})
                        Column { for (one in listOf(asks, works, ageless, rests)) ListLine(page, host, AgentRow(host.id, 0, entry, one), above = null, gone = false) }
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
}
