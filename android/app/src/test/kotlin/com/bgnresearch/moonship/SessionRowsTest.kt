package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.kit.MenuRow
import com.bgnresearch.moonship.kit.MenuRows
import kotlinx.coroutines.runBlocking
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
        menu { sessionRows(can, actions) { ran += it.name } }
    private fun tags(rows: MenuRows) = rows.groups.map { group -> group.rows.map(MenuRow::tag) }
    private fun MenuRows.row(tag: String) = groups.flatMap { it.rows }.single { it.tag == tag }
    private fun everything(rows: MenuRows, way: List<String> = emptyList()): List<String> = rows.at(way).second.groups.flatMap { it.rows }
        .flatMap { row -> listOf(row.tag) + if (row.opens == null) emptyList() else everything(rows, way + row.key) }

    private val bench: MenuRows.() -> Unit = { group { item("Bench", tag = "action-run-bench") { ran += "bench" } } }

    @Test fun aTerminalsMenuHasTheWorkspacesPlacesThenItsOwnThenItsNameAndItsEnd() {
        val rows = session(SessionOffers(changed = "+4 −1", branch = "ms/fix-the-login", pull = "#12", screens = true, devices = true), bench)
        assertEquals(listOf(
            listOf("workspace-changes", "workspace-files", "workspace-pull"),
            listOf("terminal-find", "workspace-browser", "workspace-screens", "workspace-devices", "workspace-full", "workspace-actions"),
            listOf("tab-rename", "tab-number", "tab-close"),
        ), tags(rows))
        assertTrue(rows.groups.first().beside)
        // Which branch it works on stands over them.
        assertEquals("ms/fix-the-login", rows.groups.first().heading)
        assertEquals("+4 −1", rows.row("workspace-changes").note)
        assertEquals("#12", rows.row("workspace-pull").note)
        assertEquals(listOf("tab-close"), rows.groups.flatMap { it.rows }.filter(MenuRow::danger).map(MenuRow::tag))
        assertEquals(listOf("action-run-bench"), rows.at(listOf("workspace-actions")).second.groups.flatMap { it.rows }.map(MenuRow::tag))
    }

    /** What its agent tells of a conversation, how much of the work is shown and where it can go on are on the one page About; its other form
     * is at the session's foot. */
    @Test fun aChatsMenuHasAboutAndItsActionsAndNowhereFind() {
        val rows = session(SessionOffers(chat = true, pull = "#12", screens = true), bench)
        assertEquals(listOf(
            listOf("workspace-changes", "workspace-files", "workspace-pull"),
            listOf("chat-status", "workspace-browser", "workspace-screens", "workspace-full", "workspace-actions"),
            listOf("tab-rename", "tab-number", "tab-close"),
        ), tags(rows))
        assertEquals(listOf(listOf("action-run-bench")), tags(rows.at(listOf("workspace-actions")).second))
        assertFalse("terminal-find" in everything(rows))
        rows.row("chat-status").run()
        assertEquals(listOf("About"), ran)
    }

    /** A conversation without a project has the way into one before all else that is its own, and it says for what that waits. */
    @Test fun aConversationWithoutAProjectHasTheWayIntoOneFirst() {
        val rows = session(SessionOffers(chat = true, turn = TurnOffer(), computer = "workbench"))
        assertEquals(listOf("turn-into"), tags(rows)[1])
        assertNull(rows.row("turn-into").note)
        rows.row("turn-into").run()
        assertEquals(listOf("Turn"), ran)
        for (wait in TurnWait.entries) session(SessionOffers(turn = TurnOffer(wait), computer = "workbench")).row("turn-into").let {
            assertFalse(it.enabled)
            assertEquals(words(wait.words) + " workbench", it.note)
        }
        assertFalse("turn-into" in everything(session(SessionOffers(chat = true))))
    }

    /** An agent that tells nothing of itself, in a workspace with no actions: About is still there, and no row that opens onto nothing. */
    @Test fun aChatHasAboutWhateverItsAgentTellsAndActionsOnlyWhereThereAreSome() {
        val rows = session(SessionOffers(chat = true))
        assertEquals(listOf("chat-status", "workspace-browser", "workspace-full"), tags(rows)[1])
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

    /** On a computer that shows no conversation both ways; elsewhere the foot changes it. */
    @Test fun aChatInTheTerminalsPlaceIsOfferedWhereThereIsNoOtherWay() {
        val rows = session(SessionOffers(asChat = true))
        assertEquals(listOf("terminal-find", "as-chat", "workspace-browser", "workspace-full"), tags(rows)[1])
        assertEquals(words(R.string.chat_continue_chat), rows.row("as-chat").words)
        assertFalse("as-chat" in everything(session(SessionOffers())))
    }

    @Test fun aLongPressOffersWhatTheMenuHasForTheTab() {
        assertEquals(tags(session(SessionOffers())).last(), tags(menu { tabRows(true, {}, {}) {} }).single())
        assertEquals(tags(session(SessionOffers(named = false))).last(), tags(menu { tabRows(false, {}, {}) {} }).single())
        assertEquals(tags(session(SessionOffers(file = true))).last(), tags(menu { fileRows(true) {} }).single())
    }

    /** Whether its agent sleeps comes last over what closes it, off with why under it where it cannot be put to sleep now. */
    @Test fun anAgentIsPutToSleepAndWokenLastBeforeItsTabCloses() {
        val rows = session(SessionOffers(sleep = SleepOffer.Put(listOf(7), alone = true)))
        assertEquals(listOf("tab-rename", "tab-number", "agent-sleep", "tab-close"), tags(rows).last())
        rows.row("agent-sleep").run()
        assertEquals(listOf("Sleep"), ran)
        assertEquals(listOf("tab-rename", "tab-number", "agent-wake", "tab-close"), tags(session(SessionOffers(chat = true, sleep = SleepOffer.Wake(listOf(7))))).last())
        val works = session(SessionOffers(sleep = SleepOffer.Not("Working"), say = { "said $it" })).row("agent-sleep")
        assertEquals("said Working" to false, works.note to works.enabled)
        // At a long press on its tab as in the menu.
        assertEquals(tags(rows).last(), tags(menu { tabRows(true, {}, {}, { sleepRow(it, SleepOffer.Put(listOf(7), alone = true), { "" }) {} }) {} }).single())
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

    /** Its row is the same one as its server comes up, so that a menu that is open on it stays. */
    @Test fun anActionWhoseServerListensIsNamedWithItsPortAndOpensItsPage() {
        val before = actions(action("dev"), tab = ActionTab(7, running = true)).row("action-dev")
        assertEquals("Dev", before.words)
        val rows = actions(action("dev"), tab = ActionTab(7, running = true, port = 21340))
        val row = rows.row("action-dev")
        assertEquals("Dev · 21340" to words(R.string.action_running), row.words to row.note)
        assertEquals(before.key, row.key)
        val inside = rows.at(listOf("action-dev")).second
        assertEquals(listOf(listOf("action-open-dev", "action-terminal-dev", "action-stop-dev")), tags(inside))
        assertEquals(words(R.string.open), inside.row("action-open-dev").words)
        inside.row("action-open-dev").run()
        assertEquals(listOf("Open dev 7"), ran)
        // One that ended listens no more, whatever was told of it before.
        val ended = actions(action("dev"), tab = ActionTab(7, running = false, code = 1, port = 21340))
        assertEquals("Dev", ended.row("action-dev").words)
        assertEquals(listOf(listOf("action-run-dev", "action-terminal-dev")), tags(ended.at(listOf("action-dev")).second))
    }

    /** A server needs a while until it listens: its port is asked for until it is there, also where the computer did not answer once. */
    @Test fun thePortOfAServerIsAskedForUntilItListens() = runBlocking {
        val ports = ActionPorts()
        val answers = ArrayDeque(listOf<Map<Int, Int>?>(emptyMap(), null, mapOf(9 to 21341), mapOf(9 to 21341, 7 to 21340)))
        val computer: suspend () -> Map<Int, Int> = { answers.removeFirst() ?: throw LinkException(Failure.Ended) }
        ports.follow(1, setOf(7, 9), every = 0, times = 10, ask = computer)
        assertEquals(emptyList<Any>(), answers.toList())
        assertEquals(mapOf(9 to 21341, 7 to 21340), ports.on(1))
        // All that run have theirs: nothing is asked, until one more runs.
        ports.follow(1, setOf(7), every = 0, times = 10, ask = computer)
        answers += mapOf(7 to 21340, 12 to 21350)
        ports.follow(1, setOf(7, 12), every = 0, times = 10, ask = computer)
        assertEquals(21350, ports.on(1)[12])
        // On another connection the same numbers may be other Terminals.
        assertEquals(emptyMap<Int, Int>(), ports.on(2))
    }

    /** One that never listens, as a test that runs, is not asked for without end. */
    @Test fun anActionWithoutAServerIsAskedForOnlyForAWhile() = runBlocking {
        var asked = 0
        ActionPorts().follow(1, setOf(7), every = 0, times = 5) { asked++; emptyMap() }
        assertEquals(5, asked)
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
        val rests = listOf(false)
        assertTrue(closesAtOnce(rests, helpers = 0, words = false))
        assertFalse(closesAtOnce(listOf(true), helpers = 0, words = false))
        assertFalse("What runs there is not known", closesAtOnce(listOf(null), helpers = 0, words = false))
        assertFalse(closesAtOnce(rests, helpers = 1, words = false))
        assertFalse("What was not sent goes with it", closesAtOnce(rests, helpers = 0, words = true))
        // Of several that close together no one may run anything.
        assertTrue(closesAtOnce(listOf(false, false), helpers = 0, words = false))
        for (other in listOf(true, null)) assertFalse("$other", closesAtOnce(listOf(false, other), helpers = 0, words = false))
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
