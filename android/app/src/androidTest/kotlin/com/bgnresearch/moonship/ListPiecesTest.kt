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
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The rows of a computer's list by themselves, on the narrowest phone and in every size of the words. No computer and no sign-in is needed. */
internal class ListPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    /** An agent that says nothing yet is called beside its mark, which stands in the middle of its row, whether or not that says since when. The row is as
     * high as one that says something, with its sign and its age in the same places, so that nothing leaps with the first words. */
    @Test fun anAgentThatSaysNothingYetIsCalledBesideItsMark() {
        val settings = Preferences(ui.activity)
        val now = System.currentTimeMillis()
        val entry = Entry(WorkspaceInfo("w1", "orbit", "/work/orbit", "", "/work/orbit", "main", listOf(1, 2, 3)), 0, own = true)
        fun agent(id: Int, maker: AgentProgram, line: String, since: Long?) = Agent(id, maker, maker.label, 0, Said(line), since, Signal.Done)
        val speaks = agent(1, AgentProgram.OpenCode, "Reads the tests", now / 1000 - 180)
        val silent = agent(2, AgentProgram.Codex, "", now / 1000 - 180)
        val ageless = agent(3, AgentProgram.Pi, "", null)
        lateinit var fleet: Fleet
        lateinit var host: Computer
        ui.runOnUiThread {
            fleet = ViewModelProvider(ui.activity)[Fleet::class.java]
            host = Computer(ui.activity.application as MoonshipApp, Profile("Studio", Endpoint("192.0.2.1", "guest"), automatic = false)) { null }
        }
        var text by mutableStateOf(1f)
        ui.setContent {
            MoonTheme(settings) {
                key(text) {
                    InWindow(360.dp, 700.dp, text) {
                        val page = ListPage(fleet, beside = false, now, remember { OpenRow() }, searching = false, at = { "" }, connect = {})
                        Column { for (one in listOf(speaks, silent, ageless)) ListLine(page, host, AgentRow("a${one.terminal}", 0, entry, one), first = false, gone = false) }
                    }
                }
            }
        }
        for (size in listOf(1f, 1.3f, 2f)) {
            ui.runOnUiThread { text = size }
            ui.waitForIdle()
            fun row(one: Agent): Rect = ui.onNodeWithTag("agent-row-${one.terminal}").fetchSemanticsNode().boundsInRoot
            /** How far under its row's top the middle of [what] stands there. */
            fun at(one: Agent, what: SemanticsMatcher) = ui.onNode(what and hasAnyAncestor(hasTestTag("agent-row-${one.terminal}")), useUnmergedTree = true)
                .fetchSemanticsNode().boundsInRoot.center.y - row(one).top
            fun name(one: Agent) = at(one, hasText(one.name))
            val sign = SemanticsMatcher.keyIsDefined(SemanticsProperties.ContentDescription)
            val age = hasText(ui.activity.getString(Ago.Minutes.words, 3L))
            val high = row(speaks).height
            for (one in listOf(silent, ageless)) {
                assertEquals("how high the row of ${one.name} is at $size", high, row(one).height, 1f)
                assertEquals("where ${one.name} stands at $size", high / 2, name(one), 1.5f)
            }
            assertTrue("what is said stands under the name at $size", name(speaks) < high / 2 - 4)
            assertEquals("the sign at $size", at(speaks, sign), at(silent, sign), 1f)
            assertEquals("the age at $size", at(speaks, age), at(silent, age), 1f)
            // With no age under it the sign is beside the name, as on the row of one that speaks.
            assertEquals("the sign without an age at $size", at(speaks, sign) - name(speaks), at(ageless, sign) - name(ageless), 1f)
        }
    }
}
