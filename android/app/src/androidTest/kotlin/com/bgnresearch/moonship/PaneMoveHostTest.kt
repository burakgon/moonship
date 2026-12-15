package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

internal class PaneMoveHostTest : EmulatorClient() {
    private fun request(value: Request) = runBlocking(Dispatchers.Main) { host.request(value) }
    private fun bounds(tag: String): Rect = ui.onNodeWithTag(tag).assertIsDisplayed().fetchSemanticsNode().boundsInRoot

    private fun begin(source: String, destination: Offset) {
        val start = bounds(source).center
        val root = ui.onRoot()
        root.performTouchInput { down(start) }
        ui.mainClock.advanceTimeBy(650L)
        ui.onNodeWithTag("pane-drag-hint").assertIsDisplayed()
        root.performTouchInput {
            moveTo(start + (destination - start) * .35f, 100L)
            moveTo(destination, 110L)
        }
        ui.waitForIdle()
    }

    private fun end(cancelled: Boolean = false) {
        ui.onRoot().performTouchInput { if (cancelled) cancel() else up() }
        ui.onNodeWithTag("pane-drag-hint").assertDoesNotExist()
    }

    private fun row(owner: Session) = host.sidebar.rows.first { owner.id in it.ids }
    private fun index(owner: Session) = host.sidebar.rows.indexOfFirst { owner.id in it.ids }

    private fun list(): Pair<Session, Session> {
        openTerminal()
        val first = ui.runOnUiThread { session }
        openTerminal()
        val second = ui.runOnUiThread { session }
        val pair = "PanelTest${first.id}x"
        request(Request.rename(first.id, "$pair Alpha"))
        request(Request.rename(second.id, "$pair Beta"))
        waitFor("named pair") { first.facts.name.contains(pair) && second.facts.name.contains(pair) }
        ui.onNodeWithTag("workspace-sessions").performClick()
        val search = ui.onNodeWithTag("terminal-filter")
        search.performTextReplacement(pair)
        search.performImeAction()
        waitFor("filtered session list") { (fleet.panel as? Panel.Terminals)?.query == pair }
        ui.onNodeWithTag("select-${first.id}").assertIsDisplayed()
        ui.onNodeWithTag("select-${second.id}").assertIsDisplayed()
        return first to second
    }

    @Test fun directRowsDragJoinAndDetachWithoutSelectingOrClosing() {
        loginDirect()
        val (first, second) = list()
        val previous = ui.runOnUiThread { host.sidebar.rows }
        val source = "select-${first.id}"
        val destination = "select-${second.id}"
        begin(source, bounds(destination).center)
        end(cancelled = true)
        request(Request.programs())
        ui.runOnUiThread {
            assertEquals(previous, host.sidebar.rows)
            assertSame(second, session)
            assertTrue(fleet.panel is Panel.Terminals)
        }
        begin(source, bounds(destination).center)
        capture("move-row")
        end()
        waitFor("drag joined the two original terminals") {
            val split = row(first) as? Pane.Split
            split?.ids == listOf(second.id, first.id) && split.horizontal && session === second
        }
        val heading = "list-heading-${ui.runOnUiThread { host.id }}"
        begin("list-move-${first.id}", bounds(heading).center)
        capture("move-tab")
        end()
        waitFor("split became two adjacent tabs") {
            row(first) is Pane.Terminal && row(second) is Pane.Terminal && index(first) == index(second) + 1
        }
        ui.onNodeWithTag(source).performClick()
        waitFor("original terminal still interactive") { session === first && first.view?.inputEnabled == true }
        submit("printf 'pane %s\\n' moved")
        waitFor("original shell accepted input") { "pane moved" in first.screen!!.text }
    }

    @Test fun sshTitleDragChoosesNearestEdgeAndCancelsTheParentGesture() {
        loginSSH()
        openTerminal()
        val first = ui.runOnUiThread { session }
        ui.runOnUiThread { host.perform(Request.beside(first.id, Side.Right)) }
        waitFor("two live panes") {
            host.expanded && session !== first && first.view != null && session.view?.inputEnabled == true &&
                row(first).ids == listOf(first.id, session.id)
        }
        val second = ui.runOnUiThread { session }
        val from = "pane-title-${second.id}"
        val to = bounds("pane-${first.id}")
        val point = to.topCenter + Offset(0f, to.height * .16f)
        begin(from, point)
        capture("move-edge")
        end()
        waitFor("moved above original split") {
            val split = row(first) as? Pane.Split
            split?.ids == listOf(second.id, first.id) && !split.horizontal && session === second
        }
        begin("pane-title-${first.id}", bounds("workspace-heading").center)
        end()
        waitFor("heading detached original pane") {
            row(first) is Pane.Terminal && row(second) is Pane.Terminal && index(first) == index(second) + 1
        }
        waitFor("no residual input on moved pane") { second.view?.inputEnabled == true && second.issue == null }
        assertNull(ui.runOnUiThread { first.issue })
    }

    @Test fun accessibleMoveRequiresTheSameLayoutAndLiveConnection() {
        loginDirect()
        val (first, second) = list()
        val start = "list-move-${first.id}"
        val destination = "move-to-${second.id}"
        fun choose() {
            ui.onNodeWithTag(start).performClick()
            val search = ui.onAllNodesWithTag("move-search")
            if (search.fetchSemanticsNodes().isNotEmpty()) search[0].performTextReplacement(second.facts.name)
            ui.onNodeWithTag("move-list").performScrollToNode(hasTestTag(destination))
            ui.onNodeWithTag(destination).performClick()
        }
        choose()
        val page = ui.runOnUiThread { fleet.panel as MovePanel }
        capture("move-side")
        request(Request.pin(second.id, true))
        waitFor("review invalidated by changed layout") { !page.move.valid }
        ui.onNodeWithText(context.getString(R.string.pane_lost)).assertIsDisplayed()
        assertFalse(ui.runOnUiThread { page.move.perform(fleet, page, second, Side.Left) })
        ui.runOnUiThread { fleet.back() }
        request(Request.pin(second.id, false))
        waitFor("prior pin state restored") { second.id !in host.sidebar.pins }
        choose()
        click("move-side-Left")
        waitFor("manual join confirmed") {
            fleet.panel is Panel.Terminals && row(first).ids == listOf(first.id, second.id)
        }
        ui.onNodeWithTag(start).performClick()
        click("move-detach")
        waitFor("manual detach confirmed") { fleet.panel is Panel.Terminals && row(first) is Pane.Terminal }
        val intent = ui.runOnUiThread { PaneMove(first) }
        ui.runOnUiThread { host.disconnect(); host.start() }
        waitFor("same session, different connection") { host.interactive && host.sessions[first.id] === first }
        ui.runOnUiThread {
            assertFalse(intent.valid)
            assertFalse(intent.perform(fleet, fleet.panel, second, Side.Down))
            assertTrue(row(first) is Pane.Terminal)
        }
    }

    @Test fun toolbarReorderMovesExactlyOnePositionEachWay() {
        loginDirect()
        openTerminal()
        val first = ui.runOnUiThread { session }
        openTerminal()
        val second = ui.runOnUiThread { session }
        val before = ui.runOnUiThread { index(second) }
        assertEquals(before - 1, ui.runOnUiThread { index(first) })
        fun move(label: Int) {
            ui.onNodeWithTag("workspace-tools").performClick()
            ui.onNodeWithText(context.getString(label)).performScrollTo().performClick()
        }
        move(R.string.move_earlier)
        waitFor("second moved one row earlier") { index(second) == before - 1 && index(first) == before }
        move(R.string.move_later)
        waitFor("second moved back") { index(second) == before && index(first) == before - 1 }
        assertSame(second, ui.runOnUiThread { session })
    }

    @Test fun directToolbarNamesPinsResizesAndBalancesTheSameFolderSplit() {
        loginDirect()
        openTerminal()
        val first = ui.runOnUiThread { session }
        waitFor("launch folder") { first.facts.folder.startsWith('/') }
        val workspace = ui.runOnUiThread { first.facts.folder }
        submit("mkdir -p pane-check && cd pane-check")
        waitFor("terminal folder entered") { first.facts.folder == "$workspace/pane-check" }
        fun menu(label: Int) {
            ui.onNodeWithTag("workspace-tools").performClick()
            ui.onNodeWithText(context.getString(label)).performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        }
        menu(R.string.rename)
        val field = ui.onNodeWithTag("terminal-name")
        val save = ui.onNodeWithTag("terminal-name-save")
        field.performTextReplacement("x".repeat(257))
        save.assertIsNotEnabled()
        val name = "Türkçe şube 📱"
        field.performTextReplacement(name)
        save.assertIsEnabled().performClick()
        waitFor("Unicode name confirmed") { first.facts.name == name }
        menu(R.string.pin)
        waitFor("pinned current row") { first.id in host.sidebar.pins && index(first) == 0 }
        menu(R.string.unpin)
        waitFor("unpinned current row") { first.id !in host.sidebar.pins }
        menu(R.string.split_right)
        waitFor("adjacent live pane in original folder") {
            session !== first && session.ready && session.facts.folder == workspace &&
                first.view != null && session.view != null && row(first).ids == listOf(first.id, session.id)
        }
        val second = ui.runOnUiThread { session }
        fun widths() = (row(first) as Pane.Split).weights
        val separator = ui.onNodeWithTag("split-handle-${first.id}-Right")
        val before = ui.runOnUiThread { widths() }
        val delta = bounds("pane-${first.id}").width * .3f
        separator.performTouchInput { down(center); moveTo(center + Offset(delta, 0f)); cancel() }
        request(Request.programs())
        assertEquals(before, ui.runOnUiThread { widths() })
        separator.performTouchInput { swipe(center, center + Offset(delta, 0f), 300) }
        waitFor("left pane grew") { widths().first() > widths().last() && session === second }
        separator.performSemanticsAction(SemanticsActions.SetProgress) { assertTrue(it(.35f)) }
        waitFor("left pane narrowed with accessibility") { widths().first() < widths().last() }
        menu(R.string.balance_panes)
        waitFor("equalized columns") { widths().first() == widths().last() && session === second }
        assertEquals("$workspace/pane-check", ui.runOnUiThread { first.facts.folder })
        assertEquals(workspace, ui.runOnUiThread { first.workspaceFolder })
    }
}
