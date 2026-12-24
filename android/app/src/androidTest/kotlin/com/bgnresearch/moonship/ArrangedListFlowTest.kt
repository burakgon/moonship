package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The list as a person arranges it with the finger, kept by its computer. Run with the scene of agents, `scene=yes`, against a computer that keeps an order. */
internal class ArrangedListFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }

    private fun scene() {
        begin(workspaces = 5)
        waitFor("the agents of the scene", 60_000) { host.sessions.values.count { it.facts.app.isNotEmpty() && it.facts.status.isNotEmpty() } >= 11 }
        assumeTrue("a computer that keeps an order", ui.runOnUiThread { host.projects.listing.arranges })
        // It keeps what the case before arranged, too: each begins with projects in no group.
        for (group in groups()) {
            main { host.scope.launch { host.projects.arrange { listOf("groups", "apart", group.id) } } }
            waitFor("${group.name} apart") { group.id !in groups().map { it.id } }
        }
        Thread.sleep(1_000)
    }

    private fun words(id: Int, vararg values: Any): String = context.getString(id, *values)
    private fun own(project: String): WorkspaceInfo = ui.runOnUiThread<WorkspaceInfo> { host.projects.listing.workspaces.first { it.project == project && it.folder == it.root } }
    private fun heading(project: String) = "workspace-" + own(project).id

    private fun see(tag: String) {
        node("workspace-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Holds a row and presses [choices] in its menu, one after the other: a row that opens more rows, and one of those. */
    private fun pick(row: String, vararg choices: String) {
        see(row)
        hold(row)
        for (choice in choices) {
            wait(choice)
            tap(choice)
            gone(choice)
        }
    }

    /** Writes a group's name in its question, and gives it. */
    private fun name(words: String) {
        wait("group-name-field")
        node("group-name-field").performTextReplacement(words)
        ui.waitForIdle()
        tap("group-name-save")
        gone("group-name-field")
    }

    private fun groups() = ui.runOnUiThread<List<ProjectGroup>> { host.projects.listing.groups }

    /** The groups' names in brackets and the projects under them, in the order of the list. */
    private fun order() = ui.runOnUiThread<String> {
        putAway(host.rows(fleet, { "" }, "", host.folded), host.board.marks, 0).mapNotNull {
            when (it) {
                is GroupRow -> "[${it.group.name}]"
                is ProjectRow -> it.name
                else -> null
            }
        }.joinToString(" ")
    }

    private fun awaits(order: String) {
        waitFor("$order in place of ${order()}") { order() == order }
        ui.waitForIdle()
    }

    /** The projects in the order of the list. */
    private fun projects() = ui.runOnUiThread<List<String>> { putAway(host.rows(fleet, { "" }, "", host.folded), host.board.marks, 0).mapNotNull { (it as? ProjectRow)?.name } }

    @Test fun aProjectIsPinnedAndArchivedFromItsHeading() {
        scene()
        val before = projects()
        val last = before.last { own(it).id.isNotEmpty() }
        assertTrue("more than one project", before.size > 1)
        val row = heading(last)
        pick(row, "row-pin")
        waitFor("the project first") { host.projects.listing.workspaces.first { it.project == last }.pinned }
        ui.waitForIdle()
        assertEquals(listOf(last) + (before - last), projects())
        see(row)
        // The list shows it, and nothing is said.
        assertFalse(exists("list-undo"))
        pick(row, "row-pin")
        waitFor("the project at its place") { !host.projects.listing.workspaces.first { it.project == last }.pinned }
        ui.waitForIdle()
        assertEquals(before, projects())

        // Taken out of the list it waits under one line at its end, with all its rows; Undo brings it back.
        pick(row, "project-archive")
        gone(row)
        wait("list-undo")
        see("away-archived")
        assertEquals(context.getString(R.string.home_folded), node("away-archived").fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        tap("list-undo")
        waitFor("the project again") { !host.projects.listing.workspaces.first { it.project == last }.archived }
        see(row)
        assertFalse(exists("away-archived"))
        pick(row, "project-archive")
        gone(row)
        see("away-archived")
        // What was said of it lies over the end of the list for a moment.
        ui.waitUntil(20_000) { !exists("list-undo") }
        tap("away-archived")
        see(row)
        // There it offers Restore in the place of Archive, to TalkBack too.
        val offered = node(row).fetchSemanticsNode().config[SemanticsActions.CustomActions].map { it.label }
        assertTrue("$offered", context.getString(R.string.list_restore) in offered && context.getString(R.string.home_archive) !in offered)
        pick(row, "project-restore")
        waitFor("restored") { !host.projects.listing.workspaces.first { it.project == last }.archived }
        gone("away-archived")
        ui.waitForIdle()
        assertEquals(before, projects())
    }

    /** A person makes a group of a project, puts another one in it and arranges both by their menus, each change once and kept by the computer. */
    @Test fun aGroupIsMadeOfAProjectAndArrangedByItsMenus() {
        scene()
        awaits("orbit atlas ledger notes")
        val (orbit, atlas, ledger) = listOf("orbit", "atlas", "ledger").map(::heading)
        // Where nothing stands above a project it is not offered to go there.
        see(orbit)
        hold(orbit)
        wait("row-down")
        assertFalse(exists("row-up"))
        back()
        gone("row-down")
        pick(atlas, "row-down")
        awaits("orbit ledger atlas notes")
        pick(atlas, "row-up")
        awaits("orbit atlas ledger notes")

        // Without a group there is none to choose, and none to leave.
        see(atlas)
        hold(atlas)
        wait("row-group")
        tap("row-group")
        wait("to-new-group")
        assertFalse(exists("to-no-group"))
        tap("to-new-group")
        name(" Work ")
        awaits("orbit [Work] atlas ledger notes")
        assertEquals("Work", groups().single().name)
        pick(orbit, "row-group", "to-group-Work")
        awaits("[Work] atlas orbit ledger notes")
        pick(orbit, "row-up")
        awaits("[Work] orbit atlas ledger notes")
        // The group goes past a project, a project past the whole group.
        pick("group-Work", "row-down")
        awaits("ledger [Work] orbit atlas notes")
        pick(ledger, "row-down")
        awaits("[Work] orbit atlas ledger notes")

        pick("group-Work", "group-colour", "colour-pink")
        waitFor("its colour") { groups().single().color == WorkspaceInfo.COLORS.indexOf("pink") }
        see("group-Work")
        hold("group-Work")
        wait("group-colour")
        tap("group-colour")
        wait("colour-pink")
        node("colour-pink").assertIsSelected()
        tap("colour-none")
        waitFor("no colour") { groups().single().color == null }

        // Its own name in other letters is no other group's.
        pick("group-Work", "group-rename")
        wait("group-name-field")
        assertEquals("Work", node("group-name-field").fetchSemanticsNode().config[SemanticsProperties.EditableText].text)
        name("WORK")
        waitFor("its name") { groups().single().name == "WORK" }
        pick(atlas, "row-group", "to-no-group")
        awaits("[WORK] orbit atlas ledger notes")
        assertEquals(listOf(own("orbit").root), groups().single().projects)
        // The list shows all of this, and nothing is said.
        assertFalse(exists("list-undo"))
        assertEquals(null, ui.runOnUiThread<Any?> { ListFoot.note?.takeIf { it.failed } })

        // Taken apart it is gone with its name and its colour: that is said, and Undo makes it again as it was.
        pick("group-WORK", "group-colour", "colour-pink")
        waitFor("its colour once more") { groups().single().color == WorkspaceInfo.COLORS.indexOf("pink") }
        pick("group-WORK", "group-apart")
        awaits("orbit atlas ledger notes")
        assertEquals(emptyList<ProjectGroup>(), groups())
        wait("list-undo")
        assertEquals(1, ui.onAllNodesWithText(words(R.string.group_apart_done)).fetchSemanticsNodes().size)
        shot("group-apart")
        tap("list-undo")
        awaits("[WORK] orbit atlas ledger notes")
        waitFor("the colour it had") { groups().single().let { it.color == WorkspaceInfo.COLORS.indexOf("pink") && it.projects == listOf(own("orbit").root) } }
        assertEquals(null, ui.runOnUiThread<Any?> { ListFoot.note?.takeIf { it.failed } })
    }

    /** What another group is called is refused as it is written. A name that the computer did not take is asked for again, with why. */
    @Test fun aGroupsNameStaysInItsQuestionUntilItCanBe() {
        scene()
        pick(heading("atlas"), "row-group", "to-new-group")
        name("Work")
        awaits("orbit [Work] atlas ledger notes")
        pick(heading("ledger"), "row-group", "to-new-group")
        wait("group-name-field")
        fun field() = node("group-name-field").fetchSemanticsNode().config
        node("group-name-save").assertIsNotEnabled()
        assertFalse(SemanticsProperties.Error in field())
        node("group-name-field").performTextReplacement(" work ")
        ui.waitForIdle()
        assertTrue(SemanticsProperties.Error in field())
        node("group-name-save").assertIsNotEnabled()
        node("group-name-field").performTextReplacement("Bank")
        ui.waitForIdle()
        assertFalse(SemanticsProperties.Error in field())
        // It is there after a fold.
        unfold(951, 669)
        wait("group-name-field")
        assertEquals("Bank", field()[SemanticsProperties.EditableText].text)
        folded()
        wait("group-name-field")

        // Another device makes one of that name before it is given.
        val notes = own("notes").root
        val answer = CompletableDeferred<Unit>()
        main { host.scope.launch { ProjectDirectory(host::request).arrange(listOf("groups", "new", "BANK", notes)); answer.complete(Unit) } }
        waitFor("the other group") { answer.isCompleted }
        // What this phone knows of the list is what it was told before that: it asks, and is refused.
        val ledger = own("ledger").root
        main {
            val ask = checkNotNull(ListFoot.naming)
            ListFoot.naming = null
            Arranger(fleet, host).name(ask, "Bank")
        }
        wait("group-name-field")
        assertEquals("Bank", field()[SemanticsProperties.EditableText].text)
        assertTrue(SemanticsProperties.Error in field())
        node("group-name-save").assertIsNotEnabled()
        name("Ledgers")
        waitFor("the group") { groups().any { it.name == "Ledgers" && it.projects == listOf(ledger) } }
        awaits("orbit [Work] atlas [Ledgers] ledger [BANK] notes")
        // A question goes with the group it is about.
        pick("group-BANK", "group-rename")
        wait("group-name-field")
        val bank = groups().first { it.name == "BANK" }.id
        main { host.scope.launch { host.projects.arrange { listOf("groups", "apart", bank) } } }
        gone("group-name-field")
        assertEquals(null, ui.runOnUiThread<Any?> { ListFoot.naming })
    }

    /** A press on a group's heading folds it on this phone alone. Folded it keeps what needs the person in sight, under its project, and its sign leads there. */
    @Test fun aFoldedGroupShowsWhoNeedsThePerson() {
        scene()
        pick(heading("orbit"), "row-group", "to-new-group")
        name("Work")
        pick(heading("atlas"), "row-group", "to-group-Work")
        awaits("[Work] orbit atlas ledger notes")
        val group = groups().single().id
        fun state() = node("group-Work").fetchSemanticsNode().config[SemanticsProperties.StateDescription]
        see("group-Work")
        assertEquals(words(R.string.home_unfolded), state())
        assertFalse(exists("sign-Work"))
        tap("group-Work")
        awaits("[Work] orbit ledger notes")
        assertTrue(ui.runOnUiThread<Boolean> { group in host.folded })
        val sum = ui.runOnUiThread<Sum> { putAway(host.rows(fleet, { "" }, "", host.folded), host.board.marks, 0).firstNotNullOf { it as? GroupRow }.sum!! }
        assertEquals(7, sum.agents)
        assertEquals(listOf(words(R.string.home_folded), context.resources.getQuantityString(R.plurals.list_agents, 7, 7), words(sum.signal.label)).joinToString(", "), state())
        // Under a folded group nothing is moved by itself; the group is.
        fun actions(row: String) = node(row).fetchSemanticsNode().config[SemanticsActions.CustomActions].map { it.label }
        see(heading("orbit"))
        assertFalse(words(R.string.list_down) in actions(heading("orbit")))
        see("group-Work")
        assertTrue(words(R.string.list_down) in actions("group-Work"))
        // TalkBack has no menus in its actions: each choice stands there by itself.
        for (action in listOf(words(R.string.group_colour_to, words(R.string.group_red)), words(R.string.group_colour_to, words(R.string.group_plain)), words(R.string.group_show)))
            assertTrue("$action in ${actions("group-Work")}", action in actions("group-Work"))
        assertFalse(words(R.string.group_colour) in actions("group-Work"))
        see(heading("ledger"))
        assertTrue(words(R.string.group_move_to, "Work") in actions(heading("ledger")) && words(R.string.group_new_ask) in actions(heading("ledger")))
        see("group-Work")
        tap("sign-Work")
        val wants = (sum.wants as Leads.Tab).terminal
        waitFor("the one that needs the person") { fleet.selected === host && host.selected == wants }
        // It is folded when the list is seen again, and a press unfolds it.
        main { fleet.home() }
        wait("group-Work")
        see("group-Work")
        assertTrue(state().startsWith(words(R.string.home_folded)))
        tap("group-Work")
        awaits("[Work] orbit atlas ledger notes")
        assertFalse(ui.runOnUiThread<Boolean> { group in host.folded })
    }
}
