package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.kit.MenuRow
import com.bgnresearch.moonship.kit.MenuRows
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The top of a session without its picture: which tabs stand in the row, what "…" offers for a Terminal, a chat and a file and in which
 * order, how a project's actions stand in it, and when a tab goes without a question. */
class SessionRowsTest {
    private val ran = mutableListOf<String>()

    private fun words(key: Int) = "#$key"
    private fun menu(build: MenuRows.() -> Unit) = MenuRows { key, values -> (listOf(words(key)) + values).joinToString(" ") }.apply(build)
    private fun session(can: SessionOffers, actions: (MenuRows.() -> Unit)? = null) =
        menu { sessionRows(can, actions, { ran += "shows $it" }) { ran += it.name } }
    private fun tags(rows: MenuRows) = rows.groups.map { group -> group.rows.map(MenuRow::tag) }
    private fun MenuRows.row(tag: String) = groups.flatMap { it.rows }.single { it.tag == tag }
    private fun everything(rows: MenuRows, way: List<String> = emptyList()): List<String> = rows.at(way).second.groups.flatMap { it.rows }
        .flatMap { row -> listOf(row.tag) + if (row.opens == null) emptyList() else everything(rows, way + row.key) }

    private val bench: MenuRows.() -> Unit = { group { item("Bench", tag = "action-run-bench") { ran += "bench" } } }

    @Test fun aTerminalsMenuHasTheWorkspacesPlacesThenItsOwnThenItsNameAndItsEnd() {
        val rows = session(SessionOffers(changed = "+4 −1", pull = "#12", issues = true, screens = true), bench)
        assertEquals(listOf(
            listOf("workspace-changes", "workspace-files", "workspace-pull"),
            listOf("workspace-issues"),
            listOf("terminal-find", "workspace-browser", "workspace-screens", "workspace-full", "workspace-actions"),
            listOf("tab-rename", "tab-close"),
        ), tags(rows))
        assertTrue(rows.groups.first().beside)
        assertEquals("+4 −1", rows.row("workspace-changes").note)
        assertEquals("#12", rows.row("workspace-pull").note)
        assertEquals(listOf("tab-close"), rows.groups.flatMap { it.rows }.filter(MenuRow::danger).map(MenuRow::tag))
        assertEquals(listOf("action-run-bench"), rows.at(listOf("workspace-actions")).second.groups.flatMap { it.rows }.map(MenuRow::tag))
    }

    @Test fun aChatsMenuHasItsFormItsActionsAndAboutAndNowhereFind() {
        val rows = session(SessionOffers(chat = true, pull = "#12", issues = true, screens = true, form = false,
            panels = setOf("status", "context", "todos", "mcp"), forks = true, continues = true), bench)
        assertEquals(listOf(
            listOf("workspace-changes", "workspace-files", "workspace-pull"),
            listOf("workspace-issues"),
            listOf("chat-form", "workspace-actions", "chat-status", "workspace-browser", "workspace-screens", "workspace-full"),
            listOf("tab-rename", "tab-close"),
        ), tags(rows))
        assertEquals(words(R.string.chat_show_terminal), rows.row("chat-form").words)
        assertEquals(listOf(
            listOf("chat-context", "chat-todos", "chat-mcp", "chat-fork", "chat-continue", "chat-shows"),
            listOf("action-run-bench"),
        ), tags(rows.at(listOf("workspace-actions")).second))
        assertFalse("terminal-find" in everything(rows))
    }

    /** An agent that tells nothing of itself, in a workspace with no actions: a chat's menu still says how much of the work it shows. */
    @Test fun aChatOffersOnlyWhatItsAgentCanTell() {
        val rows = session(SessionOffers(chat = true, form = false))
        assertEquals(listOf("chat-form", "workspace-actions", "workspace-browser", "workspace-full"), tags(rows)[1])
        assertEquals(listOf(listOf("chat-shows")), tags(rows.at(listOf("workspace-actions")).second))
    }

    @Test fun howMuchOfTheWorkChatsShowIsChosenInTheMenu() {
        val rows = session(SessionOffers(chat = true, shows = Shows.HIDE))
        assertEquals(words(R.string.shows_hide), rows.at(listOf("workspace-actions")).second.row("chat-shows").note)
        val choice = rows.at(listOf("workspace-actions", "chat-shows")).second
        assertEquals(listOf("shows-${Shows.EVERYTHING}" to false, "shows-${Shows.HIDE}" to true, "shows-${Shows.MESSAGES}" to false),
            choice.groups.flatMap { it.rows }.map { it.tag to it.chosen })
        choice.row("shows-${Shows.MESSAGES}").run()
        assertEquals(listOf("shows ${Shows.MESSAGES}"), ran)
    }

    /** Over plain SSH a Terminal has no name to change and its folder no changes to read. */
    @Test fun aShellOverPlainSshOffersWhatItHas() {
        val rows = session(SessionOffers(named = false, screens = true))
        assertEquals(listOf(listOf("workspace-files"), listOf("terminal-find", "workspace-browser", "workspace-screens", "workspace-full"), listOf("tab-close")), tags(rows))
        assertEquals(emptyList<String>(), tags(session(SessionOffers(named = false, files = false))).flatten().filter { it.startsWith("workspace-f") && it != "workspace-full" })
    }

    @Test fun aFileIsClosedByWhatItIsAndStaysWhileItIsSaved() {
        val rows = session(SessionOffers(file = true))
        assertEquals(listOf(listOf("workspace-changes", "workspace-files"), listOf("workspace-browser", "workspace-full"), listOf("file-tab-close")), tags(rows))
        assertTrue(rows.row("file-tab-close").enabled)
        assertFalse(session(SessionOffers(file = true, saving = true)).row("file-tab-close").enabled)
    }

    @Test fun theOtherFormIsNamedByWhatItShowsAndAChatInTheTerminalsPlaceOnlyWhereThereIsNoOther() {
        assertEquals(words(R.string.chat_show), session(SessionOffers(form = true)).row("chat-form").words)
        assertEquals("terminal-find, as-chat, workspace-browser, workspace-full", tags(session(SessionOffers(asChat = true)))[1].joinToString())
        assertFalse("as-chat" in everything(session(SessionOffers(form = true, asChat = true))))
    }

    @Test fun theThirdColumnIsShownAndPutAwayWhereTheWindowHasRoomForOne() {
        assertFalse("panel-toggle" in everything(session(SessionOffers())))
        assertEquals(words(R.string.session_hide_side), session(SessionOffers(side = true)).row("panel-toggle").words)
        assertEquals(words(R.string.session_show_side), session(SessionOffers(side = false)).row("panel-toggle").words)
    }

    @Test fun aLongPressOffersWhatTheMenuHasForTheTab() {
        assertEquals(tags(session(SessionOffers())).last(), tags(menu { tabRows(true, {}) {} }).single())
        assertEquals(tags(session(SessionOffers(named = false))).last(), tags(menu { tabRows(false, {}) {} }).single())
        assertEquals(tags(session(SessionOffers(file = true))).last(), tags(menu { fileRows(true) {} }).single())
    }

    // A project's actions

    private fun action(id: String, command: String = "make $id", asks: Boolean = false, icon: String = "") = ProjectAction(JSONObject()
        .put("id", id).put("name", id.replaceFirstChar(Char::uppercase)).put("command", command).put("icon", icon)
        .apply { if (asks) put("source", "repository").put("when", "made") })
    private fun actions(vararg list: ProjectAction, tab: ActionTab? = null, said: String? = null) =
        menu { projectRows(list.toList(), { tab }, said, { ran += "again" }) { action, at, act -> ran += "${act.name} ${action.id}" + if (at == null) "" else " ${at.id}" } }

    @Test fun aPressRunsAnActionAndItsCommandStandsUnderItsName() {
        val row = actions(action("bench")).row("action-run-bench")
        assertEquals("Bench", row.words)
        assertEquals("make bench", row.note)
        assertNull(row.opens)
        row.run()
        assertEquals(listOf("Run bench"), ran)
    }

    @Test fun anActionThatRunsIsShownOrStoppedAndNotRunOnceMore() {
        val rows = actions(action("dev"), tab = ActionTab(7, running = true))
        assertEquals(listOf(listOf("action-dev")), tags(rows))
        assertEquals(words(R.string.action_running), rows.row("action-dev").note)
        val inside = rows.at(listOf("action-dev")).second
        assertEquals(listOf(listOf("action-terminal-dev", "action-stop-dev")), tags(inside))
        inside.row("action-stop-dev").run()
        inside.row("action-terminal-dev").run()
        assertEquals(listOf("Stop dev 7", "Show dev 7"), ran)
    }

    @Test fun anActionThatFailedSaysSoAndRunsAgainOrShowsWhatItSaid() {
        val rows = actions(action("test"), tab = ActionTab(9, running = false, code = 101))
        assertEquals("${words(R.string.action_ended)} 101", rows.row("action-test").note)
        assertEquals(listOf(listOf("action-run-test", "action-terminal-test")), tags(rows.at(listOf("action-test")).second))
        // One that ended well is as it was before it ran, and so is one that the person stopped.
        for (code in listOf(0, 130)) assertEquals(listOf(listOf("action-run-test")), tags(actions(action("test"), tab = ActionTab(9, running = false, code = code))))
    }

    @Test fun anActionThatAsksToRunByItselfIsRunByHandOrAllowed() {
        val rows = actions(action("dev", asks = true))
        assertEquals(words(R.string.session_action_asks), rows.row("action-dev").note)
        val inside = rows.at(listOf("action-dev")).second
        assertEquals(listOf(listOf("action-run-dev", "action-allow-dev")), tags(inside))
        inside.row("action-allow-dev").run()
        assertEquals(listOf("Ask dev"), ran)
        // One that asks and failed says that it failed, and still asks inside.
        val failed = actions(action("dev", asks = true), tab = ActionTab(3, running = false, code = 2))
        assertEquals("${words(R.string.action_ended)} 2", failed.row("action-dev").note)
        assertEquals(words(R.string.session_action_asks), failed.at(listOf("action-dev")).second.row("action-allow-dev").note)
    }

    @Test fun anActionWhoseFileChangedIsNotTheOneThatWasShown() {
        fun shown(name: String = "Dev", command: String = "make dev", moment: String = "made", hash: String = "a1") = ProjectAction(JSONObject()
            .put("id", "dev").put("name", name).put("command", command).put("source", "repository").put("when", moment).put("hash", hash))
        assertTrue(shown().same(shown()))
        // Its name belongs to what is allowed: of that only the computer's own mark tells.
        assertFalse(shown(name = "DEV", hash = "b2").same(shown()))
        // A computer that gives no mark.
        assertTrue(shown(hash = "").same(shown(hash = "")))
        assertFalse(shown(command = "make all", hash = "").same(shown(hash = "")))
        assertFalse(shown(moment = "deleting", hash = "").same(shown(hash = "")))
    }

    @Test fun whatIsWrongWithTheActionsIsSaidOverThemAndAloneCanBeTriedAgain() {
        val none = actions(said = "It could not be read.")
        assertEquals("It could not be read.", none.groups.single().heading)
        none.row("actions-again").run()
        assertEquals(listOf("again"), ran)
        assertEquals(listOf(listOf("action-run-bench")), tags(actions(action("bench"), said = "It could not be read.")))
        assertEquals(emptyList<List<String>>(), tags(actions()))
    }

    @Test fun onlyTheBeginningOfACommandStandsInTheMenu() {
        assertEquals("make bench", action("bench", " make bench \n").line)
        assertEquals("cd site …", action("bench", "cd site\nnpm run dev").line)
        assertEquals("a".repeat(60) + " …", action("bench", "a".repeat(61)).line)
        assertEquals("a".repeat(60), action("bench", "a".repeat(60)).line)
        assertNull(action("bench", " ").line)
        // What would turn the words round, or hide some of them, is shown.
        assertFalse('\u202e' in action("bench", "echo \u202ecod.exe").line!!)
    }

    // The tabs of the row

    private fun ShownTab.told() = "$chipId $target $panes"

    @Test fun onAPhoneEveryPaneIsATab() =
        assertEquals(listOf("tab 1 1 [1]", "tab 2 2 [2]", "tab 3 3 [3]"), shownTabs(listOf(1, 2, 3), emptyList(), 2).map { it.told() })

    @Test fun theSplitsOfAWideWindowAreOneTabThatStaysTheSameWhicheverPaneIsInFront() {
        val order = listOf(4, 1, 2, 3)
        val together = listOf(listOf(1, 2, 3))
        assertEquals(listOf("tab 4 4 [4]", "tab 1 2 [1, 2, 3]"), shownTabs(order, together, 2).map { it.told() })
        assertEquals(listOf("tab 4 4 [4]", "tab 1 3 [1, 2, 3]"), shownTabs(order, together, 3).map { it.told() })
        assertEquals("Another tab in front: it goes to its first pane", listOf("tab 4 4 [4]", "tab 1 1 [1, 2, 3]"), shownTabs(order, together, 4).map { it.told() })
        assertEquals("A pane of another workspace is none of this one's", listOf("tab 2 2 [2, 3]"), shownTabs(listOf(2, 3), together, null).map { it.told() })
    }

    @Test fun onlyATerminalWithNothingToTellHasATerminalsSign() {
        fun bare(signal: Signal = Signal.None, agent: AgentProgram? = null, chat: Boolean = false, status: String = "", conversation: Boolean = false) =
            bareShell(signal, agent, chat, status, conversation)
        assertTrue(bare())
        assertFalse(bare(Signal.Working))
        assertFalse(bare(agent = AgentProgram.Claude))
        assertFalse(bare(chat = true))
        assertFalse(bare(status = "idle"))
        assertFalse(bare(conversation = true))
    }

    // Closing

    @Test fun aTabGoesAtOnceOnlyWhereNothingRunsAndNothingIsLost() {
        assertTrue(closesAtOnce(running = false, helpers = 0, files = 0))
        assertFalse(closesAtOnce(running = true, helpers = 0, files = 0))
        assertFalse("What runs there is not known", closesAtOnce(running = null, helpers = 0, files = 0))
        assertFalse(closesAtOnce(running = false, helpers = 1, files = 0))
        assertFalse(closesAtOnce(running = false, helpers = 0, files = 1))
    }

    @Test fun aTabThatWasNamedStillKnowsWhatItIsCalledWithoutThatName() {
        val shell = Facts(7, program = "zsh", folder = "/work/orbit/")
        assertEquals("orbit · zsh", shell.programTitle)
        assertEquals("orbit · zsh", shell.copy(name = "Release notes").programTitle)
        assertEquals("orbit · zsh", shell.copy(program = "-zsh").programTitle)
        assertEquals("zsh", shell.copy(folder = "/").programTitle)
        assertEquals("notes.md", shell.copy(name = "Release notes", title = "notes.md").programTitle)
    }
}
