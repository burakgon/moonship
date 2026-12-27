package com.bgnresearch.moonship

import com.bgnresearch.moonship.InboxNews.Subject
import com.bgnresearch.moonship.InboxRow.Goes
import com.bgnresearch.moonship.InboxRow.Mark
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Notices
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.kit.PlaceState
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the Inbox makes of the notifications of a computer: one row for each thing, what waits first, and a number that is never more than what shows. */
class InboxTest {
    private val pull7 = "https://github.com/a/b/pull/7"
    private val said = mapOf(R.string.inbox_stopped to "Stopped", R.string.inbox_switched_off to "Switched itself off", R.string.inbox_not_started to "Did not start",
        R.string.space_failed to "Failed", R.string.inbox_by_agent to "By an agent", R.string.inbox_by_agent_waits to "By an agent; switch it on",
        R.string.inbox_by_program to "By a program", R.string.inbox_by_program_waits to "By a program; switch it on")
    private val clock = Mark.Icon(G.Clock3)

    private fun notices(vararg list: String, revision: Int = 1) =
        Notices.of("""{"version":1,"unread":0,"revision":$revision,"notifications":[${list.joinToString(",")}]}""")!!

    /** One notification: its number, kind and title, and what else is told of it. */
    private fun notice(number: Int, kind: String, title: String, rest: String = "", at: Long = 1000, read: Boolean = false) =
        """{"number":$number,"kind":"$kind","title":"$title","at":$at,"read":$read${if (rest.isEmpty()) "" else ",$rest"}}"""

    private fun news(vararg list: String) = InboxNews.of(notices(*list).list)

    private fun computer(news: InboxNews, agents: List<InboxComputer.Agent> = emptyList(), tabs: Set<Int> = emptySet(), unseen: Set<Int> = emptySet(),
        workspaces: Map<String, InboxComputer.Place> = emptyMap(), projects: Map<String, String> = emptyMap(),
        pulls: Map<String, PullNote> = emptyMap(), tasks: InboxComputer.Read<List<JSONObject>>? = null, ahead: Long = 0,
        muted: Set<String> = emptySet(), coming: Set<String> = emptySet()) =
        InboxComputer("mac", InboxWords({ id, _ -> said[id] ?: "?" }), now = 2000, ahead, news, agents, tabs, unseen, workspaces, projects, pulls, tasks,
            mutes = { it.workspace in muted }, coming).rows()

    private fun agent(terminal: Int, name: String, signal: Signal, line: String, ago: Long? = null, maker: AgentProgram? = AgentProgram.Claude, project: String = "orbit",
        plan: PlanStop? = null, apart: Boolean = false) =
        InboxComputer.Agent(terminal, maker, name, project, Said(line), signal, ago?.let { 2000 - it }, plan, apart)

    @Test fun aTabThatSpokeOftenIsOneRowAndTheNumberCountsRows() {
        val news = news(
            notice(9, "asks", "Claude Code asks you", """"terminal":3"""),
            notice(8, "done", "Codex finished", """"terminal":4"""),
            notice(7, "done", "Claude Code finished", """"terminal":3"""),
            notice(6, "failed", "Claude Code stopped with an error", """"terminal":3""", read = true),
            notice(5, "checks", "Checks failed", """"workspace":"w1","link":"$pull7""""),
            notice(4, "tasks", "Nightly failed", read = true),
            notice(3, "tasks", "Nightly did not start"),
        )
        assertEquals(listOf(Subject.Tab(3), Subject.Tab(4), Subject.Pull(pull7), Subject.Task("Nightly")), news.items.map { it.subject })
        assertEquals(listOf(listOf(9L, 7L), listOf(8L), listOf(5L), listOf(3L)), news.items.map { it.unread })
        assertEquals(9L, news.items[0].newest.number)

        // What a program posted in words of its own stands for itself.
        val program = news(notice(2, "done", "Deploy finished", """"terminal":3,"about":"From Terminal 3""""), notice(1, "done", "Claude Code finished", """"terminal":3"""))
        assertEquals(listOf(Subject.Alone(2), Subject.Tab(3)), program.items.map { it.subject })

        // A task that an agent made is told from the agent's Terminal, and is the task's row, neither the agent's nor one of its own.
        val made = news(
            notice(3, "tasks", "Made by Claude Code in Terminal 25", """"terminal":25,"about":"From Terminal 25","body":""" +
                """"“Dependency audit”, Monthly on the 15th at 08:00. Switch it on in Scheduled Tasks to let it run.""""),
            notice(2, "tasks", "Nightly failed", """"terminal":25,"about":"From Terminal 25""""))
        assertEquals(listOf(Subject.Task("Dependency audit"), Subject.Alone(2)), made.items.map { it.subject })
    }

    @Test fun whoeverWaitsNowStandsFirst() {
        val rows = computer(news(
            notice(5, "asks", "Claude Code asks you", """"terminal":3""", at = 1900),
            notice(4, "failed", "Codex stopped with an error", """"terminal":4""", at = 1800),
            notice(3, "done", "Codex finished", """"terminal":5""", at = 1700, read = true),
        ), tabs = setOf(3, 4, 5, 6, 7, 8, 9), agents = listOf(
            // Answered since: it works again.
            agent(3, "Fix the header", Signal.Working, "Editing"),
            agent(4, "Crash", Signal.Failed, "It stopped", ago = 200),
            agent(5, "Notes", Signal.Done, "Done"),
            // It waits, and its notification went with the oldest.
            agent(6, "Login", Signal.Waiting, "Which one?", ago = 50),
            // Their plans ran out: one goes on by itself, one could once the person sets it to, one needs them.
            agent(7, "Goes on", Signal.Plan, "Goes on at 14:00", ago = 10, plan = PlanStop(PlanStop.Case.GoesOn, 9000, "5-hour limit")),
            agent(8, "Does not", Signal.Plan, "Used up", ago = 20, plan = PlanStop(PlanStop.Case.UsedUp, 9000, "5-hour limit")),
            agent(9, "Needs you", Signal.PlanNeedsYou, "Write to go on", ago = 30, plan = PlanStop(PlanStop.Case.Anew, 1000, "5-hour limit")),
        ))
        val (waiting, happened) = InboxRow.arranged(rows)
        assertEquals(listOf("Does not", "Needs you", "Login", "Crash"), waiting.map { it.title })
        assertEquals(listOf(8, 9, 6, 4).map { Goes.Tab(it) }, waiting.map { it.goes })
        assertEquals(listOf(Signal.PlanNeedsYou, Signal.PlanNeedsYou, Signal.Waiting, Signal.Failed).map { it.label }, waiting.map { it.state })
        assertEquals(listOf("Fix the header", "Notes"), happened.map { it.title })
        // Its question holds no more: the sign says so, the row stays.
        assertTrue(happened[0].past && happened[0].sign == Signal.Waiting && happened[0].state == 0)
        assertTrue(!happened[1].past && happened[1].sign == Signal.Done && happened[1].state == Signal.Done.label)
        assertEquals(listOf(listOf(5L), emptyList()), happened.map { it.unread })
        assertEquals(listOf(4L), waiting.last().unread)
    }

    /** The words that were written for it wait behind its row: nothing says that they are gone. */
    @Test fun aRepositoryThatDidNotComeLeadsToItsPage() {
        val news = news(notice(9, "failed", "Couldn’t clone arena", """"workspace":"c1","body":"github.com did not answer.""""))
        val row = computer(news, coming = setOf("c1")).single()
        assertEquals(listOf("Couldn’t clone arena", "github.com did not answer.", Goes.Coming("c1")), listOf(row.title, row.line.text, row.goes))
        // Its page took them back.
        assertEquals(Goes.Gone, computer(news).single().goes)
        assertEquals(Goes.Workspace("c1"), computer(news, workspaces = mapOf("c1" to InboxComputer.Place("arena", "arena"))).single().goes)
    }

    @Test fun aRowLeadsToWhatItIsOf() {
        val rows = computer(news(
            notice(9, "done", "Codex finished", """"terminal":4,"workspace":"w1""""),
            notice(8, "done", "Codex finished", """"terminal":5,"workspace":"gone""""),
            notice(7, "checks", "Checks failed", """"workspace":"w1","link":"$pull7""""),
            notice(6, "checks", "Merged", """"workspace":"gone","link":"https://github.com/a/b/pull/8""""),
            notice(5, "renewed", "Claude Code can work again"),
            notice(4, "tasks", "Nightly failed"),
            notice(3, "done", "Deploy finished", """"terminal":7,"about":"From Terminal 7""""),
            notice(2, "done", "Deploy finished", """"about":"From a program""""),
        ), workspaces = mapOf("w1" to InboxComputer.Place("orbit", "Fix the header")))
        assertEquals(listOf(Goes.Workspace("w1"), Goes.Gone, Goes.Pull("w1", 7, pull7), Goes.Page("https://github.com/a/b/pull/8"), Goes.Usage,
            Goes.Task(null, "Nightly"), Goes.Gone, Goes.Nowhere), rows.map { it.goes })
        assertEquals("#7 Fix the header" to "orbit", rows[2].title to rows[2].place)
        assertEquals(Mark.Maker(AgentProgram.Claude), rows[4].mark)
        // Nothing of the first is left but its workspace: it can be marked unread again, as nobody looks at its tab any more.
        assertEquals(9L, rows[0].again)
        // In a project's own folder the workspace has the project's name, which is said once.
        val own = computer(news(notice(1, "done", "Codex finished", """"terminal":4,"workspace":"w0"""")), workspaces = mapOf("w0" to InboxComputer.Place("orbit", "orbit")))
        assertEquals("orbit" to "", own.single().let { it.title to it.place })
    }

    @Test fun aTabThePersonSawIsNotMarkedUnread() {
        val told = news(notice(2, "done", "Codex finished", """"terminal":4""", read = true), notice(1, "done", "Codex finished", """"terminal":5"""))
        val rows = computer(told, tabs = setOf(4, 5), unseen = setOf(5))
        assertEquals(listOf(null, 1L), rows.map { it.again })
    }

    @Test fun anAgentInAWorkspaceOfItsOwnIsSigned() {
        val rows = computer(news(
            notice(4, "done", "Codex finished", """"terminal":3,"workspace":"w1""""),
            notice(3, "done", "Codex finished", """"terminal":4,"workspace":"w0""""),
            notice(2, "done", "Codex finished", """"terminal":5,"workspace":"w1""""),
            notice(1, "tasks", "Nightly asks you something", """"terminal":6,"workspace":"w1""""),
        ), tabs = setOf(3, 4, 6), workspaces = mapOf("w0" to InboxComputer.Place("orbit", "orbit"), "w1" to InboxComputer.Place("orbit", "Fix the header", apart = true)),
            agents = listOf(agent(3, "Header", Signal.Done, "Done", apart = true), agent(4, "Notes", Signal.Done, "Done"),
                agent(6, "Nightly 2026-12-22", Signal.Waiting, "Run it?", apart = true)))
        // A task's run is called by its task, and has no sign of its workspace.
        assertEquals(mapOf("Header" to true, "Notes" to false, "Fix the header" to true, "Nightly" to false), rows.associate { it.title to it.apart })
    }

    /** What its row says and whether it waits, by the note that the computer has of it: the same cases by name as on the iPhone. */
    @Test fun aPullRequestIsCalledByItsTitleAndWaitsByWhatIsNotedOfIt() {
        val body = "It conflicts with main and cannot be merged."
        fun row(note: PullNote?, workspace: String = "Fix the header", title: String = "Merge conflict") =
            computer(news(notice(7, "checks", title, """"workspace":"w1","link":"$pull7","body":"$body"""", at = 1500)),
                workspaces = mapOf("w1" to InboxComputer.Place("orbit", workspace)), pulls = if (note == null) emptyMap() else mapOf("w1" to note)).single()
        fun note(title: String = "Keep the header on one line", number: Long = 7, state: String = "open", checks: String = "passing", conflict: Boolean = true, review: String = "") =
            PullNote(number, state, checks, conflict, review, title)
        val called = "#7 Keep the header on one line"
        val cases = listOf(
            Triple("its title is held", row(note()), listOf(called, "orbit", true)),
            Triple("its title is not held", row(note(title = "")), listOf("#7 Fix the header", "orbit", true)),
            Triple("nothing is noted", row(null), listOf("#7 Fix the header", "orbit", false)),
            Triple("another one is noted", row(note(number = 9)), listOf("#7 Fix the header", "orbit", false)),
            Triple("the workspace is named as the project", row(note(title = ""), workspace = "orbit"), listOf("#7 orbit", "", true)),
            Triple("the same, and its title is held", row(note(), workspace = "orbit"), listOf(called, "orbit", true)),
            Triple("its checks fail", row(note(checks = "failing", conflict = false)), listOf(called, "orbit", true)),
            Triple("changes are asked for", row(note(conflict = false, review = "changes")), listOf(called, "orbit", true)),
            Triple("a draft conflicts", row(note(state = "draft")), listOf(called, "orbit", true)),
            Triple("it was mended since", row(note(conflict = false)), listOf(called, "orbit", false)),
            Triple("it was merged since", row(note(state = "merged")), listOf(called, "orbit", false)),
            Triple("it was closed since", row(note(state = "closed")), listOf(called, "orbit", false)),
            Triple("it is told that it was merged, and the note is still an old one", row(note(), title = "Merged"), listOf(called, "orbit", false)),
        )
        for ((name, row, said) in cases) {
            assertEquals(name, said, listOf(row.title, row.place, row.waits))
            assertEquals(name, body, row.line.text)
            assertEquals(name, !row.waits && row.sign != Signal.Done, row.past)
        }
    }

    @Test fun aPullRequestsRowSaysWhatCameOfIt() {
        // Why its agent was not told stands under that it was not; a review asks, a merge is done.
        val rows = computer(news(
            notice(3, "checks", "Checks failed, and the agent was not told", """"link":"$pull7","body":"No agent runs there."""", at = 1500),
            notice(2, "checks", "A review came", """"link":"https://github.com/a/b/pull/8"""", at = 1500),
            notice(1, "checks", "Merged", """"link":"https://github.com/a/b/pull/9?from=mail"""", at = 1500)))
        assertEquals(listOf("Checks failed, and the agent was not told · No agent runs there.", "A review came", "Merged"), rows.map { it.line.text })
        assertEquals(listOf(Signal.Failed, Signal.Waiting, Signal.Done), rows.map { it.sign })
        assertEquals(listOf("#7", "#8", "#9"), rows.map { it.title })
        // Of none of them anything is noted.
        assertTrue(rows.none { it.waits })
    }

    /** That its agent was not told is said once: by the title, or by a reason that begins with it. */
    @Test fun thatItsAgentWasNotToldIsSaidOnce() {
        fun line(title: String, body: String) = computer(news(notice(3, "checks", title, """"link":"$pull7","body":"$body"""", at = 1500))).single().line.text
        for (came in listOf("Checks failed", "Comments came")) {
            val title = "$came, and the agent was not told"
            for (why in listOf("The agent was not told. Terminal 17 holds no chat.", "The agent was not told: no agent runs in a Terminal of this workspace."))
                assertEquals("$came · $why", line(title, why))
            assertEquals("$title · No agent runs there.", line(title, "No agent runs there."))
            assertEquals(title, line(title, ""))
        }
        // A title that does not say so stays as it is.
        assertEquals("The agent was not told.", line("Checks failed", "The agent was not told."))
    }

    /** Of several repositories a notification names the one its pull request is of: the row has that name, waits by that one's note, and leads to its
     * page. */
    @Test fun ofSeveralRepositoriesTheRowIsOfTheOneThatIsNamed() {
        val item = Examples.list(Examples.repositories("lists", "beside")).workspaces[1]
        val (web, server) = item.repositories.map { it.id }
        val (eight, twelve) = listOf("https://github.com/acme/server/pull/8", "https://github.com/acme/web/pull/12")
        val told = news(
            notice(4, "checks", "Checks failed", """"body":"server: lint failed.","workspace":"${item.id}","link":"$eight"""", at = 1500),
            notice(3, "checks", "Merged", """"body":"web: Merged into main.","workspace":"${item.id}","link":"$twelve"""", at = 1400))
        val place = InboxComputer.Place("web", "Fix", repositories = item.repositories.associate { it.name to it.id })
        fun rows(vararg checks: Pair<String, String>, of: InboxComputer.Place? = place) = computer(told, workspaces = if (of == null) emptyMap() else mapOf(item.id to of),
            pulls = checks.associate { (id, checks) -> id to PullNote(if (id == web) 12 else 8, "open", checks, false, title = if (id == web) "The form" else "", of = id) })
        val rows = rows()
        assertEquals(listOf("server #8 Fix", "web #12 Fix") to listOf("web", "web"), rows.map { it.title } to rows.map { it.place })
        assertEquals(listOf("lint failed.", "Merged into main."), rows.map { it.line.text })
        assertEquals(listOf(null, null), rows.map { it.aloud })
        // Nothing is noted of either yet.
        assertEquals(listOf(Signal.Failed, Signal.Done) to listOf(false, false), rows.map { it.sign } to rows.map { it.waits })
        assertEquals(listOf(Goes.Pull(item.id, 8, eight, server), Goes.Pull(item.id, 12, twelve, web)), rows.map { it.goes })
        // What the other one's checks do says nothing of this one.
        assertTrue(rows(web to "failing", server to "passing")[0].let { !it.waits && it.past })
        assertTrue(rows(web to "passing", server to "failing")[0].waits)
        // Its own title follows the repository's name, where that is known.
        assertEquals(listOf("server #8 Fix", "web #12 The form"), rows(web to "passing", server to "failing").map { it.title })
        // Its workspace is gone, or that repository is no more of it: what is left is its page of the web, and the words as they came.
        assertEquals(listOf("#8", "server: lint failed.", Goes.Page(eight)), rows(of = null)[0].let { listOf(it.title, it.line.text, it.goes) })
        assertEquals(listOf("#8 Fix", "server: lint failed.", Goes.Page(eight)),
            rows(of = InboxComputer.Place("web", "Fix", repositories = mapOf("web" to web)))[0].let { listOf(it.title, it.line.text, it.goes) })
    }

    /** Before the words stands a repository's name only where the workspace has one of that name: who wrote a comment is named there too. */
    @Test fun aNameBeforeTheWordsIsARepositoryOnlyWhereTheWorkspaceHasIt() {
        val (eight, twelve) = listOf("https://github.com/acme/server/pull/8", "https://github.com/acme/web/pull/12")
        val several = InboxComputer.Place("web", "Fix", repositories = mapOf("web" to "row", "server" to "second"))
        fun row(title: String, body: String, place: InboxComputer.Place = several, read: Boolean = false) = computer(
            news(notice(4, "checks", title, """"body":"$body","workspace":"row","link":"$eight"""", at = 1500)), workspaces = mapOf("row" to place),
            pulls = if (!read) emptyMap() else mapOf("row" to PullNote(12, "open", "none", false, link = twelve),
                "second" to PullNote(8, "open", "none", false, link = eight))).single()
        fun InboxRow.says() = listOf(title, line.text, sign, goes)
        val server = Goes.Pull("row", 8, eight, "second")
        assertEquals(listOf("server #8 Fix", "ada: Is it kept?", Signal.Waiting, server), row("A review came", "server: ada: Is it kept?").says())
        assertEquals(listOf("server #8 Fix", "Checks failed, and the agent was not told · No agent runs there.", Signal.Failed, server),
            row("Checks failed, and the agent was not told", "server: No agent runs there.").says())
        // One that names none is of the repository whose request it is; before that was read, its page of the web is certain.
        assertEquals(listOf("#8 Fix", "ada: Is it kept?", Signal.Waiting, Goes.Page(eight)), row("A review came", "ada: Is it kept?").says())
        assertEquals(listOf("server #8 Fix", "ada: Is it kept?", Signal.Waiting, server), row("A review came", "ada: Is it kept?", read = true).says())
        // With one repository the words are as they came.
        assertEquals(listOf("#8 Fix", "server: lint failed.", Signal.Failed, Goes.Pull("row", 8, eight)),
            row("Checks failed", "server: lint failed.", InboxComputer.Place("web", "Fix")).says())
    }

    /** One of a second repository has that one's own id: its row is of the workspace that holds it, leads to that request, and is as quiet as the workspace. */
    @Test fun aNotificationOfASecondRepositoryIsOfTheWorkspaceThatHoldsIt() {
        val list = Examples.list(Examples.repositories("lists", "beside")).workspaces
        val item = list[1]
        val server = item.repositories[1].id
        val eight = "https://github.com/acme/server/pull/8"
        val place = InboxComputer.Place("web", "Fix", repositories = item.repositories.associate { it.name to it.id })
        fun row(body: String, checks: String? = null) = computer(news(notice(4, "checks", "Checks failed", """"body":"$body","workspace":"$server","link":"$eight"""", at = 1500)),
            workspaces = mapOf(item.id to place),
            pulls = checks?.let { mapOf(server to PullNote(8, "open", it, false, of = server)) }.orEmpty()).single()
        for (body in listOf("server: lint failed.", "lint failed.")) assertEquals(listOf("server #8 Fix", "web", "lint failed.", Goes.Pull(item.id, 8, eight, server)),
            row(body).let { listOf(it.title, it.place, it.line.text, it.goes) })
        assertTrue(row("server: lint failed.", "failing").waits && !row("server: lint failed.", "passing").waits)
        // No other's name is taken off the words, as that of whoever wrote a comment.
        assertEquals("web: Is it kept?", row("web: Is it kept?").line.text)
        assertEquals(listOf(true, true, false, false, false), listOf(item.id, server, list[0].id, "gone", "").map { list.isMuted(it, setOf(item.id)) })
        // One that is in no workspace now is muted by its own id alone, as before.
        assertEquals(listOf(true, false), listOf("gone", server).map { list.isMuted(it, setOf("gone")) })
    }

    /** A long name of a repository is cut in what its pull request is called, in the bell as in every other row and on its page: as on a button, and so
     * that two of a project are told apart. Read aloud it is whole. */
    @Test fun aLongNameIsCutInWhatARequestIsCalled() {
        val item = Examples.list(Examples.repositories("lists", "beside")).workspaces[1]
        val (web, server) = item.repositories
        assertEquals(listOf("web #12", "server #8", "#3"), listOf(item.called(12, web.id), item.called(8, server.id), item.called(3, "none")))
        val one = Examples.list(Examples.repositories("lists", "one")).workspaces.first()
        assertEquals("#7", one.called(7, one.id))
        val long = item.copy(repositories = listOf(web.copy(name = "customer-payments-service"), server.copy(name = "customer-notifications-service")))
        assertEquals(listOf("customer-pay…rvice #12", "customer-not…rvice #8"), listOf(long.called(12, web.id), long.called(8, server.id)))
        assertEquals("customer-notifications-service #8 ms/fix", long.headed(8, server.id, whole = true))
        val eight = "https://github.com/acme/notifications/pull/8"
        val told = news(notice(4, "checks", "Checks failed", """"body":"customer-notifications-service: lint failed.","workspace":"${server.id}","link":"$eight"""", at = 1500))
        val row = computer(told, workspaces = mapOf(item.id to InboxComputer.Place("web", "Fix", repositories = long.repositories.associate { it.name to it.id }))).single()
        assertEquals(listOf("customer-not…rvice #8 Fix", "lint failed.", Goes.Pull(item.id, 8, eight, server.id)), listOf(row.title, row.line.text, row.goes))
        assertEquals("customer-notifications-service #8 Fix", row.aloud)
    }

    /** One whose page could not be read is called by its repository too where the workspace has several, with its own title as far as that is known. */
    @Test fun whereThePageOfARequestIsNotThereItIsCalledByItsRepository() {
        val item = Examples.list(Examples.repositories("lists", "beside")).workspaces[1]
        val server = item.repositories.first { it.name == "server" }.id
        fun note(title: String, of: String) = PullNote(8, "open", "failing", false, title = title, of = of)
        assertEquals("server #8 Sign in once", item.called(note("Sign in once", server)))
        assertEquals("server #8", item.called(note("", server)))
        val one = Examples.list(Examples.repositories("lists", "one")).workspaces.first()
        assertEquals("#8 Sign in once", one.called(note("Sign in once", one.id)))
    }

    /** The project is no title of a request of one of its repositories: it stands beside "server #8" where the news is of its own folder. A work goes by its own
     * name there, and with one repository the project's folder by the project's. */
    @Test fun theProjectIsNoTitleOfARequestOfOneOfItsRepositories() {
        fun row(list: String, at: Int, one: Int): Pair<String, String> {
            val item = Examples.list(Examples.repositories("lists", list)).workspaces[at]
            val of = item.repositories.getOrNull(one)
            val body = listOfNotNull(of?.name, "lint failed.").joinToString(": ")
            val told = news(notice(4, "checks", "Checks failed", """"body":"$body","workspace":"${of?.id ?: item.id}","link":"https://github.com/acme/server/pull/8"""", at = 1500))
            val place = InboxComputer.Place(item.project, item.displayName, repositories = item.repositories.associate { it.name to it.id })
            return computer(told, workspaces = mapOf(item.id to place)).single().also { assertEquals("lint failed.", it.line.text) }.let { it.title to it.place }
        }
        assertEquals("server #8" to "web", row("beside", 0, 1))
        assertEquals("web #8" to "web", row("beside", 0, 0))
        assertEquals("server #8 ms/fix" to "web", row("beside", 1, 1))
        assertEquals("api #8" to "acme", row("inside a folder", 0, 0))
        assertEquals("#8 orbit", row("one", 0, 0).first)
        // The page of all requests has the project under each.
        val (own, work) = Examples.list(Examples.repositories("lists", "beside")).workspaces
        assertEquals(listOf("server #8", "server #8 ms/fix"), listOf(own, work).map { it.headed(8, it.repositories[1].id) })
        assertEquals("#8 main", Examples.list(Examples.repositories("lists", "one")).workspaces.first().let { it.headed(8, it.id) })
    }

    /** The only repository in a folder without Git is not named, and its request has a note by an id of its own. */
    @Test fun theOnlyRepositoryOfAFolderHasItsOwnNote() {
        for (said in listOf("lint failed.", "web: lint failed.")) {
            val told = news(notice(4, "checks", "Checks failed", """"body":"$said","workspace":"row","link":"$pull7"""", at = 1500))
            fun row(checks: String) = computer(told, workspaces = mapOf("row" to InboxComputer.Place("acme", "acme", repositories = mapOf("web" to "one"))),
                pulls = mapOf("one" to PullNote(7, "open", checks, false, link = pull7))).single()
            assertTrue(row("failing").waits && !row("passing").waits)
            assertEquals(listOf("#7 acme", "lint failed.", Goes.Pull("row", 7, pull7, "one")), row("failing").let { listOf(it.title, it.line.text, it.goes) })
        }
        // Or it is told of by that id.
        val told = news(notice(4, "checks", "Checks failed", """"body":"lint failed.","workspace":"one","link":"$pull7"""", at = 1500))
        val row = computer(told, workspaces = mapOf("row" to InboxComputer.Place("acme", "acme", repositories = mapOf("web" to "one")))).single()
        assertEquals(listOf("#7 acme", Goes.Pull("row", 7, pull7, "one")), listOf(row.title, row.goes))
    }

    /** A row has one mark, however many repositories have a request: of the one that needs a look first. */
    @Test fun theRequestThatNeedsALookIsTheRowsMark() {
        fun note(of: String, state: String = "open", checks: String = "passing", conflict: Boolean = false, review: String = "none") = PullNote(1, state, checks, conflict, review, of = of)
        val order = listOf(note("fails", checks = "failing"), note("conflicts", conflict = true), note("waits", checks = "waiting"), note("running", checks = "running"),
            note("open"), note("merged", "merged", "failing"), note("closed", "closed", "failing"))
        for (at in order.indices) assertEquals(order[at].of, PullNote.first(order.drop(at).reversed())?.of)
        // Of two alike it is the one that the computer has first.
        assertEquals("web", PullNote.first(listOf(note("web", checks = "failing"), note("server", checks = "failing", conflict = true)))?.of)
        assertEquals("web", PullNote.first(listOf(note("web"), note("server", review = "changes")))?.of)
        assertNull(PullNote.first(emptyList()))
        val item = Examples.list(Examples.repositories("lists", "beside")).workspaces[1]
        assertEquals(listOf("web", "server", null), item.repositories.map { item.called(it.id) } + item.called("none"))
        val one = Examples.list(Examples.repositories("lists", "one")).workspaces.first()
        assertNull(one.called(one.id))
    }

    @Test fun aTasksNewsWaitsUntilItIsLookedAt() {
        val told = news(
            notice(3, "tasks", "Made by an agent in Terminal 4", """"body":"“Tidy”, Every day at 09:00. Switch it on in Scheduled Tasks to let it run."""", at = 1500),
            notice(2, "tasks", "Nightly switched itself off", """"body":"It failed three times in a row."""", at = 1500))
        val first = computer(told)
        assertEquals(listOf("Tidy", "Nightly"), first.map { it.title })
        assertTrue(first.all { it.waits })
        val own = """"place":{"kind":"new","folder":"/w/orbit"}"""
        fun rows(tidy: String, nightly: String) = computer(told, tasks = InboxComputer.Read(listOf(
            JSONObject("""{"id":"t1","name":"Tidy","by":"Agent in Terminal 4",$own,$tidy}"""), JSONObject("""{"id":"t2","name":"Nightly",$own,$nightly}""")), 1600))
        val off = rows(""""on":false""", """"on":false,"last":{"run":"r1","end":"paused"}""")
        assertEquals(listOf(Goes.Task("t1", "Tidy"), Goes.Task("t2", "Nightly")), off.map { it.goes })
        assertTrue(off.all { it.waits && it.place == "orbit" })
        assertEquals(listOf("By an agent; switch it on", "Switched itself off · It failed three times in a row."), off.map { it.line.text })
        // Once it is switched on the row asks for that no more.
        val on = rows(""""on":true""", """"on":true,"last":{"run":"r2","end":"done"}""")
        assertTrue(on.none { it.waits } && on.all { it.past })
        assertEquals("By an agent", on[0].line.text)
        // One that a program made says so, and one that is no longer there does not wait.
        val program = news(notice(1, "tasks", "Made by a program in Terminal 3", """"body":"“Say “hi””, Weekdays at 09:00. Switch it on."""", at = 1500))
        assertEquals("By a program; switch it on", computer(program).single().line.text)
        assertFalse(computer(program, tasks = InboxComputer.Read(emptyList(), 1600)).single().waits)
    }

    @Test fun aRunIsCalledByItsTask() {
        val own = """"on":true,"place":{"kind":"new","folder":"/w/orbit"}"""
        val rows = computer(news(
            notice(4, "tasks", "Nightly asks you something", """"terminal":3,"body":"Run it?"""", at = 1900),
            notice(3, "tasks", "Triage asks you something", """"terminal":5""", at = 1800),
            notice(2, "done", "Claude Code finished", """"terminal":4""", at = 1700),
            notice(1, "tasks", "Gone failed", """"terminal":6""", at = 1600),
        ), tabs = setOf(3, 4, 5, 6), agents = listOf(
            agent(3, "Nightly 2026-12-22 09:30", Signal.Waiting, "Run it?", ago = 1),
            agent(5, "The week's issues", Signal.Waiting, "Which?", ago = 2),
            agent(4, "Notes 2026-12-21 09:30", Signal.Done, "Done"),
        ), tasks = InboxComputer.Read(listOf(
            JSONObject("""{"id":"t1","name":"Nightly",$own}"""),
            // A conversation that a task writes into keeps its own name.
            JSONObject("""{"id":"t2","name":"Triage","on":true,"place":{"kind":"conversation","agent":"claude","id":"s"}}"""),
            JSONObject("""{"id":"t3","name":"Notes",$own,"last":{"run":"r1","end":"done","terminal":4}}"""),
        ), 2000))
        assertEquals(listOf("Nightly", "The week's issues", "Notes", "Gone"), rows.map { it.title })
        assertEquals(listOf(clock, Mark.Maker(AgentProgram.Claude), clock, clock), rows.map { it.mark })
    }

    @Test fun aTasksNotificationIsReadInItsParts() {
        fun news(title: String, rest: String = "") = TaskNews.of(notices(notice(1, "tasks", title, rest)).list[0])
        assertEquals(TaskNews("Nightly tests", TaskNews.What.Failed), news("Nightly tests failed"))
        assertEquals(TaskNews("A", TaskNews.What.Stopped), news("A was stopped"))
        assertEquals(TaskNews("A", TaskNews.What.SwitchedOff), news("A switched itself off"))
        assertEquals(TaskNews("A", TaskNews.What.DidNotStart), news("A did not start"))
        assertEquals(TaskNews("A", TaskNews.What.Asks), news("A asks you something"))
        assertEquals(TaskNews("Say “hi”", TaskNews.What.Made),
            news("Made by a program in Terminal 3", """"body":"“Say “hi””, Weekdays at 09:00. Switch it on in Scheduled Tasks to let it run.""""))
        assertNull(news("Something else"))
        assertNull(news("Made by a program", """"body":"Nothing is named here.""""))
    }

    @Test fun aPlansNewsIsOfItsAgent() {
        val (renewed, resets, read) = computer(news(
            notice(3, "renewed", "Codex · third can work again", """"body":"Its week renewed.""""),
            notice(2, "resets", "A banked reset of Claude Code ends today at 14:00"),
            notice(1, "resets", "2 banked resets of Codex end in 3 h", read = true)))
        assertEquals(listOf(AgentProgram.Codex, AgentProgram.Claude, AgentProgram.Codex).map { Mark.Maker(it) }, listOf(renewed, resets, read).map { it.mark })
        assertEquals(listOf(Signal.Done, Signal.Plan, Signal.Plan), listOf(renewed, resets, read).map { it.sign })
        assertEquals(listOf(R.string.notice_renewed, R.string.notice_resets, 0), listOf(renewed, resets, read).map { it.state })
        // A banked reset is gone after its last day unless the person uses it.
        assertEquals(listOf(false, true, false), listOf(renewed, resets, read).map { it.waits })
        assertTrue(read.past)
    }

    @Test fun whatWasSaidIsOneLineByThisPhonesClock() {
        val rows = computer(news(
            notice(3, "done", "Codex finished", """"terminal":4,"about":"Header","body":"## **Two** findings\nBoth in the resize path"""", at = 5000),
            notice(2, "done", "Codex finished", """"terminal":5""", at = 5000_000),
            notice(1, "done", "Deploy finished", """"about":"From Terminal 3","body":"In 4 minutes"""", at = 0)), ahead = 4000)
        assertEquals(listOf("Two findings Both in the resize path", "", "From Terminal 3 · In 4 minutes"), rows.map { it.line.text })
        assertEquals(listOf("Header", "Codex finished", "Deploy finished"), rows.map { it.title })
        // Its computer's clock is more than an hour ahead of this phone's. When the last one came was not told.
        assertEquals(listOf(1000L, 4_996_000L, null), rows.map { it.since })
        assertEquals("Deploy finished", InboxRow.arranged(rows).second.last().title)
    }

    @Test fun theNumberIsOfTheRowsThatAreNotRead() {
        val told = news(
            notice(5, "asks", "Claude Code asks you", """"terminal":3,"workspace":"w1""""), notice(4, "done", "Claude Code finished", """"terminal":3,"workspace":"w1""""),
            notice(3, "checks", "Checks failed", """"workspace":"w1","link":"$pull7""""), notice(2, "done", "Codex finished", """"terminal":4,"workspace":"w2""""),
            notice(1, "tasks", "Nightly failed", read = true))
        val rows = computer(told, tabs = setOf(3, 4), agents = listOf(agent(3, "Header", Signal.Waiting, "Which?")), muted = setOf("w2"))
        val counted = told.items.count { it.unread.isNotEmpty() && it.newest.workspace != "w2" }
        assertEquals(counted, rows.count { it.unread.isNotEmpty() && !it.muted })
        assertEquals(2, counted)
        // Every row is there once, however often it was told of.
        assertEquals(rows.size, rows.distinctBy { it.key }.size)
    }

    @Test fun aLateAnswerDoesNotBringBackAnOldList() {
        val book = InboxBook()
        val first = book.ask()
        val second = book.ask()
        book.take(notices(notice(2, "done", "New", read = true), revision = 5), second)
        book.take(notices(notice(1, "done", "Old"), revision = 4), first)
        assertEquals(listOf("New"), book.news?.items?.map { it.newest.title })
        assertEquals(5L, book.revision)
        // One that does not come leaves what is known, and says so.
        book.take(null, book.ask())
        assertTrue(book.failed && book.news?.items?.size == 1)
        // A read that failed long ago says nothing of one that came since.
        val third = book.ask()
        book.take(notices(notice(2, "done", "New"), revision = 6), book.ask())
        book.take(null, third)
        assertFalse(book.failed)
    }

    @Test fun whatIsMarkedStandsUntilTheComputerSaysSo() {
        val book = InboxBook()
        val unread = notices(notice(1, "done", "One"))
        val read = notices(notice(1, "done", "One", read = true))
        fun shows() = book.news?.items.orEmpty().flatMap { it.unread }
        book.take(unread, book.ask())
        assertEquals(listOf(1L), shows())

        val press = book.mark(listOf(1), read = true)
        assertTrue(shows().isEmpty())
        // A read that was on its way still says unread.
        val before = book.ask()
        book.settle(press, taken = true)
        book.take(unread, before)
        assertTrue(shows().isEmpty())
        // One that is asked after it was taken is the computer's own word.
        book.take(read, book.ask())
        assertTrue(shows().isEmpty())
        book.take(unread, book.ask())
        assertEquals(listOf(1L), shows())

        book.settle(book.mark(listOf(1), read = true), taken = false)
        assertEquals(listOf(1L), shows())

        // The answer to a press that was taken back since changes nothing.
        val one = book.mark(listOf(1), read = true)
        val two = book.mark(listOf(1), read = false)
        book.settle(one, taken = false)
        assertEquals(listOf(1L), shows())
        book.settle(two, taken = true)
        assertEquals(listOf(1L), shows())
    }

    @Test fun notReadAwayFailedAndTooOldAreToldApart() {
        fun place(here: Boolean = true, dialing: Boolean = false, lists: Boolean? = true, read: Boolean = true, failed: Boolean = false, rows: Boolean = false,
            bare: Boolean = false) = inboxPlace(here, dialing, lists, read, failed, rows, bare)
        assertEquals(PlaceState.Empty, place())
        assertEquals(PlaceState.Reading, place(read = false))
        // It has only just been reached, and has not said what it can do.
        assertEquals(PlaceState.Reading, place(lists = null, read = false))
        assertEquals(PlaceState.Old, place(lists = false, read = false))
        // One on which nothing ran yet tells of no list either: nobody is asked to update it.
        assertEquals(PlaceState.Empty, place(lists = false, read = false, bare = true))
        assertEquals(PlaceState.Failed, place(read = false, failed = true))
        assertEquals(PlaceState.Offline, place(here = false, lists = null, read = false))
        assertEquals(PlaceState.Dialing, place(here = false, dialing = true, lists = null, read = false))
        // What is known stays in sight, whatever became of its computer; an agent that waits is one of its rows also without a notification.
        assertEquals(PlaceState.Full, place(here = false, rows = true))
        assertEquals(PlaceState.Full, place(lists = false, read = false, rows = true))
        assertEquals(PlaceState.Full, place(read = false, failed = true, rows = true))
    }
}
