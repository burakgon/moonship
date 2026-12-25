package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import com.bgnresearch.moonship.AppWords.Companion.says
import com.bgnresearch.moonship.ChangesBook.Ended
import com.bgnresearch.moonship.ChangesBook.Writing
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.RepositoryLook
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** Changes of a workspace with several Git repositories: which one the button is for, and what is done in it alone. */
class RepositoriesTest {
    private fun CommitWords.type(words: String) = field.setTextAndPlaceCursorAtEnd(words)
    private fun List<ProjectRepository>.names() = map { it.name }

    /** The button's words for the chosen one, as the page writes them. */
    private fun ToldRepositories.button(): Pair<String?, String?> {
        val book = changes(chosen)
        val ship = checkNotNull(book.ship)
        return says(ChangesSteps.title(checkNotNull(ChangesSteps.main(ship)).step, ship, book.choice.taken.size, book.short))
    }

    /** Commits in the chosen one as the page's button and field do. */
    private suspend fun ToldRepositories.commit(words: String) {
        idle()
        val book = changes(chosen)
        until { several.takes(book.id) && book.ship != null }
        book.begin(Writing.Commit)
        book.message.type(words)
        book.commit()
        until { book.step == null }
    }

    /** Commits in all that have something to it, with [words] in the field for all of them, and waits until that is over. */
    private suspend fun ToldRepositories.commitAll(words: String) {
        idle()
        if (several.field == null) several.write(checkNotNull(several.together(push = false)))
        until { several.field?.let(several::isRead) == true && several.ready && several.takesPress }
        several.message.type(words)
        several.commit()
        until { several.round == null }
    }

    /** From now on [name] cannot be read whole, until what this gives back is called. */
    private fun ToldRepositories.breaks(name: String): () -> Unit {
        val answer = checkNotNull(answers["ship"])
        answers["ship"] = { words -> answer(words)?.let { if (words[1] == id(name) && "--repositories" !in words) "Git did not answer in time." else it } }
        return { answers["ship"] = answer }
    }

    /** How often [name] was asked for whole. */
    private fun ToldRepositories.reads(name: String) = asked("ship").count { it[1] == id(name) && "--repositories" !in it }

    // What stands there.

    @Test fun theFirstWithChangesIsChosenAndTheButtonNamesIt() {
        // Beside each other: the work's own has changes.
        withRepositories("beside", 1) {
            open()
            assertEquals("web", chosen)
            assertEquals(listOf("web") to listOf("server"), several.order.let { it.changed.names() to it.quiet.names() })
            assertTrue(several.isOpen(id("web")))
            assertEquals(3, several.files)
            assertEquals("Commit 2 Files in web…" to "web: 2 Dosyayı Commit Et…", button())
            // The second one has a commit to push, and no change: its heading says so.
            val waits = checkNotNull(RepositoryWords.waiting(checkNotNull(several.looks[id("server")])))
            assertEquals("1 commit to push" to "Gönderilecek 1 commit", says(waits.words))
            assertFalse(waits.held)
            assertEquals(day.muted, waits.tint(day))
            assertTrue(several.haveRequest)
        }
        // In a folder without Git.
        withRepositories("inside a folder", 1) {
            open()
            assertEquals("api", chosen)
            val held = checkNotNull(RepositoryWords.waiting(checkNotNull(several.looks[id("api")])))
            assertEquals("2 conflicts" to "2 çakışma", says(held.words))
            assertTrue(held.held)
            // Red as the files in conflict are; amber once they are settled and only Git waits.
            assertEquals(day.danger, held.tint(day))
            val settled = checkNotNull(RepositoryWords.waiting(checkNotNull(several.looks[id("api")]).copy(conflicts = 0)))
            assertEquals(listOf("Merging" to "Birleştiriliyor", true, day.warning), listOf(says(settled.words), settled.held, settled.tint(day)))
        }
        // In a repository that holds another: not the project's own, which has nothing to commit.
        withRepositories("inside a repository", 0) {
            open()
            assertEquals("engine", chosen)
            assertEquals(listOf("engine") to listOf("app", "site"), several.order.let { it.changed.names() to it.quiet.names() })
            // One whose folder is gone says so, and is not to be chosen.
            assertFalse(several.isThere(several.all.last()))
            assertEquals("Its folder is not there.", several.looks[id("site")]?.problem)
            several.press(id("site"))
            assertEquals("engine", chosen)
        }
    }

    /** The folder of the chosen one goes while its page is open: that stands at its name, and there is no branch, message, button or step for it. With the
     * folder all of it is there again. The list of projects is read anew once each time. */
    @Test fun oneWhoseFolderGoesSaysSoAndIsThereAgainWithIt() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false) }) {
        open()
        val book = changes("web")
        book.begin(Writing.Commit)
        book.message.type("Sign in once")
        idle()
        this["web"].gone = true
        several.look()
        until { book.ship?.git == false && several.all.first().missing }
        assertEquals("web", chosen)
        assertFalse(several.isThere(several.all.first()))
        assertEquals("Its folder is not there.", several.looks[id("web")]?.problem)
        assertNull(book.field)
        // Nothing stands there of what was read of it before, nor why it is not read now: its name says that.
        assertNull(ChangesSteps.main(checkNotNull(book.ship)))
        assertTrue(book.files.isEmpty() && book.commits.none && book.name == "web")
        assertNull(book.failure)
        assertEquals(listOf("server"), several.order.changed.names())
        assertNull(footLine(book, typing = false, several))
        several.looked()
        several.looked()
        assertEquals(1, lists)
        // Another one takes a press as ever.
        several.press(id("server"))
        until { chosen == "server" && several.takesPress }
        assertEquals("Commit 1 File in server…" to "server: 1 Dosyayı Commit Et…", button())
        this["web"].gone = false
        several.looked()
        until { several.isThere(several.all.first()) }
        assertEquals(2, lists)
        several.press(id("web"))
        until { chosen == "web" && book.ship?.git == true && several.takesPress }
        assertEquals("Commit 2 Files in web…" to "web: 2 Dosyayı Commit Et…", button())
        assertEquals("Sign in once", book.message.text)
    }

    /** One that was read whole after its folder went, and before the look at all of them told so, does not say that nothing changed there. */
    @Test fun aFolderThatIsGoneIsNotOneWithoutChanges() = withRepositories("beside", 1) {
        open()
        this["web"].gone = true
        look(id("web"), github = false, again = true)
        until { several.looks[id("web")]?.problem == RepositoryWords.GONE }
        assertFalse(several.isThere(several.all.first()))
        assertEquals(false, changes("web").ship?.git)
    }

    @Test fun oneWithoutItsRepositorySaysSoAsSoonAsItIsRead() = withRepositories("beside", 1) {
        open()
        this["web"].bare = true
        look(id("web"), github = false, again = true)
        until { several.looks[id("web")]?.problem == "There is no Git repository in this folder." }
        assertFalse(several.isThere(several.all.first()))
        assertTrue(changes("web").ship?.git == false && lists == 0)
    }

    @Test fun anAmendWaitsForItsFolderWithoutAWord() = withRepositories("beside", 1) {
        answers["amend"] = { """{"version":1,"key":"$KEY","branch":"ms/fix","head":"1","message":"Keep the login","on":"","paths":[],"hooks":false,"signed":false}""" }
        open()
        val book = changes("web")
        idle()
        book.writeAmend()
        until { book.field == Writing.Amend }
        book.amended.type("Keep the login for a month")
        this["web"].gone = true
        several.look()
        until { book.ship?.git == false }
        assertNull(book.field)
        assertNull(book.result)
        this["web"].gone = false
        several.looked()
        until { book.ship?.git == true }
        book.writeAmend()
        until { book.field == Writing.Amend }
        assertEquals("Keep the login for a month", book.amended.text)
    }

    /** The look at all of them asks no server. A pull request that was opened just now stays at its repository's name as another is chosen, though the
     * computer has not noted it yet. What it notes later is taken, and nothing of a pull request goes along to another branch. */
    @Test fun aPullRequestThatWasJustOpenedStaysAtItsName() = withRepositories("beside", 1, change = {
        it[0].files = emptyList()
        it[0].look.remove("pull")
        it[1].files = listOf("db.rs" to false)
    }) {
        open()
        several.press(id("web"))
        until { chosen == "web" && several.takesPress && changes("web").ship != null }
        assertNull(several.looks[id("web")]?.pull)
        fun pull(checks: String) = JSONObject("""{"number":128,"title":"","url":"https://github.com/acme/web/pull/128","state":"open","checks":"$checks"}""")
        val web = this["web"]
        web.look.put("pull", pull("passing"))
        changes("web").refresh(github = true)
        until { several.looks[web.id]?.pull != null }
        // The computer itself has not looked at GitHub since.
        web.look.remove("pull")
        several.press(id("server"))
        until { chosen == "server" }
        repeat(2) { several.looked() }
        fun mark() = several.looks[web.id]?.pull?.let { Triple(it.number, it.state, it.checks) }
        assertEquals(Triple(128, "open", "passing"), mark())
        web.look.put("pull", pull("running"))
        repeat(2) { several.looked() }
        assertEquals(Triple(128, "open", "running"), mark())
        web.look.remove("pull")
        web.look.put("branch", "ms/other")
        several.looked()
        assertNull(mark())
    }

    @Test fun aProjectOfOneRepositoryAndAnEarlierComputerNameNone() {
        for (name in listOf("one", "an earlier version")) for (row in Examples.list(Examples.repositories("lists", name)).workspaces) {
            assertFalse(row.hasSeveral)
            assertSame(row, row.part(row.id))
        }
        // Nor does what is said and asked of a workspace of one.
        withChanges {
            assertNull(book.name)
            assertEquals("Fix it", book.about("Fix it"))
        }
    }

    /** The only one in a folder without Git is not named to a person. An agent is told which one is meant: it may have begun above it. */
    @Test fun theOnlyOneInAFolderIsNamedToAgentsAlone() = runBlocking<Unit> {
        val item = Examples.folderOfOne()[1]
        val web = item.repositories.single()
        assertFalse(item.hasSeveral)
        val job = Job(coroutineContext[Job])
        val desk = object : ChangesComputer(CoroutineScope(coroutineContext + job), mutableMapOf(), WorkWords()) {
            override val rows = listOf(item)
        }
        val book = desk.book(web.id)
        // It is read by its id: a Terminal in the folder above it has no changes of its own to tell.
        assertEquals(web, book.repository)
        assertNull(book.name)
        assertEquals("Fix it\n\nThis is about the repository web, in /home/dev/Moonship Workspaces/acme-0000/fix/web.", book.about("Fix it"))
        assertNull(desk.book(item.id).repository)
        job.cancel()
    }

    /** More without changes than three stand in one row; the chosen one is never among them, nor one that has something else to say. */
    @Test fun manyWithoutChangesStandTogether() = withRepositories("beside", 1, listOf("a", "b", "c", "d", "e")) {
        open()
        assertEquals(5 to listOf("server"), several.order.let { it.folded to it.quiet.names() })
        several.press(id("c"))
        until { chosen == "c" }
        assertEquals(4 to listOf("server", "c"), several.order.let { it.folded to it.quiet.names() })
        several.showQuiet()
        assertEquals(0 to listOf("server", "a", "b", "c", "d", "e"), several.order.let { it.folded to it.quiet.names() })
    }

    /** One whose own programs wait for a yes is as any other until there is something to commit in it: that waits, and its name says so. */
    @Test fun oneWhoseProgramsWaitSaysSoWithItsFiles() = withRepositories("beside", 1, listOf("a", "b", "c"), {
        for (one in it.drop(1)) one.ahead = 0
        it[1].look.put("allow", true).put("problem", "This repository’s own Git settings run programs. Moonship runs none of them until you allow it.").remove("pull")
    }) {
        open()
        val quiet = checkNotNull(several.looks[id("server")])
        assertEquals(Triple(true, "", null), Triple(quiet.waits, quiet.problem, RepositoryWords.waiting(quiet)))
        assertEquals(4, several.order.folded)
        this["server"].files = listOf("db.rs" to true)
        several.look()
        until { several.looks[id("server")]?.files == 1 && changes("server").ship != null }
        val changed = checkNotNull(several.looks[id("server")])
        assertEquals("Waits for your Allow" to "İzninizi bekliyor", says(checkNotNull(RepositoryWords.waiting(changed)).words))
        assertEquals("", changed.problem)
    }

    /** The names stay where they are as one of them is pushed: the next press must not find another there. */
    @Test fun aPushMovesNoName() = withRepositories("beside", 1, listOf("a", "b", "c"), { it.last().ahead = 1 }) {
        open()
        val names = listOf("server", "a", "b", "c") to 0
        assertEquals(names, several.order.let { it.quiet.names() to it.folded })
        this["c"].ahead = 0
        several.look()
        until { several.looks[id("c")]?.ahead == 0 }
        assertEquals(names, several.order.let { it.quiet.names() to it.folded })
    }

    /** With more than four that have changes the page would be all files: only the chosen one's stand there, until a name is pressed. */
    @Test fun ofManyWithChangesOnlyTheChosenOneIsOpen() =
        withRepositories("beside", 1, listOf("a", "b", "c", "d"), { all -> all.forEachIndexed { at, one -> if (at != 1) one.files = listOf("x.rs" to false) } }) {
            fun open() = several.all.filter { several.isOpen(it.id) }.names()
            this.open()
            assertEquals(listOf("web", "a", "b", "c", "d"), several.order.changed.names())
            assertEquals(listOf("web"), open())
            several.press(id("b"))
            until { chosen == "b" }
            assertEquals(listOf("web", "b"), open())
            // Its heading stands behind the files of web and the names before it.
            assertEquals(3, several.placeOf(id("b")))
        }

    // Choosing.

    @Test fun aPressOnANameTurnsTheButtonAndARowDoesNot() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false) }) {
        open()
        val (web, server) = id("web") to id("server")
        assertTrue(several.chosen == web && several.takes(web) && several.isOpen(server))
        several.press(server)
        until { several.chosen == server }
        // The name on the button is new: for half a second it takes nothing, and never a press that was meant for the one before.
        assertFalse(several.takes(server) || several.takes(web))
        assertTrue(several.isOpen(web) && several.isOpen(server))
        until { several.takes(server) }
        assertFalse(several.takes(web))
        assertEquals("Commit 1 File in server…" to "server: 1 Dosyayı Commit Et…", button())
        // Pressed again it folds, and stays the chosen one.
        several.press(server)
        assertTrue(several.chosen == server && !several.isOpen(server))
        // The order is the computer's, whichever is chosen.
        assertEquals(listOf("web", "server"), several.order.changed.names())
    }

    @Test fun whatWasTypedForOneWaitsThere() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false) }) {
        open()
        changes("web").begin(Writing.Commit)
        changes("web").message.type("Half a sentence")
        several.press(id("server"))
        until { chosen == "server" }
        assertNotSame(changes("web"), changes("server"))
        assertFalse(changes("server").message.written)
        changes("server").message.type("Another")
        // The page is left and opened again: both are where they were.
        several.arrive(this)
        assertEquals("Half a sentence" to "Another", changes("web").message.text to changes("server").message.text)
        assertTrue(did.isEmpty())
    }

    /** What is asked for while web is on the button is done in web, however late the answers come and whatever is chosen meanwhile. */
    @Test fun aLateAnswerCommitsAndPushesNowhereElse() = withRepositories("beside", 1, listOf("docs"), {
        it[0].files = listOf("a.rs" to true)
        it[0].ahead = 1
        it[1].files = listOf("db.rs" to true)
        it[2].files = listOf("guide.md" to true)
    }) {
        open()
        val web = changes("web")
        web.begin(Writing.Commit)
        web.message.type("For web")
        holds += "commit web"
        assertTrue(several.takes(web.id))
        web.commit()
        until { asked("commit").isNotEmpty() }
        several.press(id("docs"))
        until { several.takes(id("docs")) }
        answerAll()
        until { web.step == null }
        assertEquals(listOf("commit web: For web"), did)
        // It was done where nobody looks any more: the choice stays, and does not go on to the next one after web either. It is told of there.
        assertTrue(chosen == "docs" && this["server"].files.size == 1 && this["docs"].files.size == 1)
        assertEquals("Committed in web." to "web commit edildi.", says(footLine(changes("docs"), typing = false, several)))
        // Back in web nothing moves by itself.
        several.press(id("web"))
        assertEquals("web" to null, chosen to several.said)
        several.press(id("docs"))
        holds += "push web"
        web.push()
        until { asked("push").isNotEmpty() }
        assertEquals("docs", chosen)
        answerAll()
        until { web.step == null }
        assertEquals(listOf("commit web: For web", "push web"), did)
        assertEquals(1, this["server"].ahead)
    }

    /** All of web is staged but one file. */
    @Test fun onlyACommitThatLeavesNothingGoesOnToTheNext() = withRepositories("beside", 1, change = {
        it[0].files = listOf("a.rs" to true, "b.rs" to false)
        it[1].files = listOf("db.rs" to true)
    }) {
        open()
        commit("One")
        assertEquals(listOf("commit web: One"), did)
        assertTrue(chosen == "web" && several.said == null)
        commit("Two")
        until { chosen == "server" }
        assertEquals("Committed in web." to "web commit edildi.", says(several.said))
        assertEquals(id("server"), several.bring?.id)
        assertFalse(several.takes(id("server")))
        // Neither a push nor a commit with nothing left anywhere moves it.
        commit("Three")
        assertEquals("server", chosen)
        changes("server").push()
        until { changes("server").step == null }
        assertTrue(chosen == "server" && did.last() == "push server" && this["web"].ahead == 2)
    }

    /** With a push after it the whole of it has to go before the next one is chosen; with a pull request the person stays. */
    @Test fun whatFollowsACommitIsDoneBeforeTheNextIsChosen() = withRepositories("beside", 1, change = {
        it[0].files = listOf("a.rs" to true)
        it[1].files = listOf("db.rs" to true)
    }) {
        open()
        val web = changes("web")
        web.write(ChangesBook.After.Push)
        until { web.step == null }
        web.message.type("Both")
        // Hooks ask first: nothing went yet, and web stays in front.
        hooks += "web"
        web.commit()
        until { web.question != null }
        assertEquals("web" to listOf("commit web: Both"), chosen to did)
        assertEquals("Push ms/fix to origin in web?", says(web.question?.title).first)
        web.question!!.yes()
        web.question = null
        until { did.size == 2 && web.step == null }
        assertEquals("web", chosen)
        // Where nothing is asked it goes on, and says what was done last.
        this["web"].files = listOf("b.rs" to true)
        web.refresh()
        hooks.clear()
        until { web.files.isNotEmpty() }
        web.write(ChangesBook.After.Push)
        until { web.step == null }
        web.message.type("Again")
        web.commit()
        until { chosen == "server" }
        assertEquals("Pushed web." to "web gönderildi.", says(several.said))
        assertEquals(listOf("commit web: Again", "push web"), did.takeLast(2))
    }

    // All of them.

    @Test fun oneMessageCommitsInAllAndStopsAtTheFirstThatRefuses() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
        open()
        val step = checkNotNull(several.together(push = false))
        // Of web what is staged there, of server all it has.
        assertEquals(listOf("web", "server") to 4, step.names to step.files)
        assertEquals("Commit 4 Files in web and server…" to "web ve server: 4 Dosyayı Commit Et…", says(RepositoryWords.title(step)))
        refuses["server"] = "A hook stopped the commit."
        several.write(step)
        until { several.field?.let(several::isRead) == true && several.ready }
        several.message.type("Both")
        several.commit()
        assertTrue(several.round != null && several.together(push = false) == null)
        until { several.round == null }
        assertEquals(listOf("commit web: Both") to "server", did to chosen)
        assertEquals("Committed in web. server was not committed: A hook stopped the commit.", says(several.said).first)
        assertTrue(checkNotNull(says(several.said).second).startsWith("web commit edildi. server commit edilmedi: "))
        // The message stands where it was written, for the one that is left, and in no field of one alone.
        val left = checkNotNull(several.field)
        assertEquals("Commit 2 Files in server…" to "server: 2 Dosyayı Commit Et…", says(RepositoryWords.title(left)))
        assertEquals("Both", several.message.text)
        assertTrue(changes("server").field == null && !changes("server").message.written)
        commitAll("Both")
        assertEquals("commit server: Both", did.last())
        assertEquals("Committed in server." to "server commit edildi.", says(several.said))
        assertEquals("" to null, several.message.text to several.field)
    }

    /** The message in sight is the one that goes. What was typed for one alone waits in its own field, and is its message where none is in sight. */
    @Test fun theMessageInSightIsTheOneThatGoes() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
        open()
        val server = changes("server")
        several.press(server.id)
        until { chosen == "server" }
        idle()
        server.begin(Writing.Commit)
        server.message.type("wip, ask Ada")
        server.stopWriting()
        several.press(id("web"))
        until { chosen == "web" }
        commitAll("Add the login")
        assertEquals(listOf("commit web: Add the login", "commit server: Add the login"), did)
        assertEquals("Committed in web and server." to "web ve server commit edildi.", says(several.said))
        assertEquals("wip, ask Ada", server.message.text)
        // Left empty, each gets one of its own; what went leaves its field.
        this["web"].files = listOf("c.rs" to true)
        this["server"].files = listOf("db.rs" to true)
        several.look()
        until { several.looks[id("web")]?.files == 1 && several.looks[server.id]?.files == 1 }
        commitAll("")
        assertEquals(listOf("commit web: Change web", "commit server: wip, ask Ada"), did.takeLast(2))
        assertEquals("", server.message.text)
    }

    /** A message a hook refuses is mended where it stands, and goes as it is then in all that are left: none kept the old one for itself. */
    @Test fun aRefusedMessageIsMendedForAllThatAreLeft() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
        answers["refused"] = { """{"version":1,"output":"feat: or fix: is missing"}""" }
        open()
        refuses["web"] = "A hook of this repository refused the commit. Read what it said, or hand it to the agent."
        val web = changes("web")
        commitAll("add login")
        assertEquals(emptyList<String>() to "web", did to chosen)
        // What its agent is handed has the message that was refused.
        assertEquals("add login" to listOf("src/0.rs", "src/1.rs"), web.refusal?.message to web.refusal?.files)
        assertEquals("add login" to listOf("web", "server"), several.message.text to several.field?.names)
        assertTrue(web.field == null && !web.message.written)
        commitAll("feat: add login")
        assertEquals(listOf("commit web: feat: add login", "commit server: feat: add login"), did)
        assertEquals("" to null, several.message.text to several.field)
    }

    /** A commit would take the place of the one that is amended: nothing goes anywhere, that repository is chosen, and its field says why. */
    @Test fun anAmendThatIsOpenComesBeforeACommitInAll() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to true, "api.rs" to false) }) {
        open()
        val server = changes("server")
        server.begin(Writing.Amend)
        several.write(checkNotNull(several.together(push = false)))
        assertEquals(null to "server", several.field to chosen)
        assertEquals(server.id, several.bring?.id)
        assertEquals("server: Finish or cancel the amend first." to "server: Önce son commit’i düzeltmeyi bitirin ya da vazgeçin.", says(several.said))
        assertEquals(Writing.Amend, server.field)
        // What was said over the field goes with it.
        server.stopWriting()
        assertNull(several.said)
        commitAll("Both")
        assertEquals(listOf("commit web: Both", "commit server: Both"), did)
    }

    /** There is one field at the foot: that of a step in one alone takes the place of the one for all, whose words wait. */
    @Test fun theFieldOfOneTakesThePlaceOfTheOneForAll() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to true) }) {
        open()
        several.write(checkNotNull(several.together(push = false)))
        several.message.type("Both")
        val web = changes("web")
        web.begin(Writing.Amend)
        assertEquals(null to Writing.Amend, several.field to web.field)
        web.stopWriting()
        several.write(checkNotNull(several.together(push = false)))
        assertEquals("Both" to listOf("web", "server"), several.message.text to several.field?.names)
    }

    /** What is done in one chooses it, as a tick does: the yes to a question that has its name, and Undo of what was thrown away there. */
    @Test fun whatIsDoneInOneChoosesIt() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
        answers["discard"] = {
            if (it.size == 2) """{"version":1,"key":"$KEY","paths":["db.rs"]}""" else """{"version":1,"kept":"$KEY","stash":"stash@{0}","message":"Discarded 1 file."}"""
        }
        answers["restore"] = { """{"version":1,"message":"Brought 1 file back."}""" }
        open()
        // It is asked in server while its person went on in web.
        val server = changes("server")
        server.take(Onward.Discard, listOf("db.rs"))
        until { server.question != null && server.step == null }
        val asks = checkNotNull(server.question)
        server.question = null
        assertEquals("web", chosen)
        asks.yes()
        assertEquals("server", chosen)
        until { server.step == null }
        several.turn(id("web"))
        val (name, other) = several.undos.single()
        assertEquals("server" to server, name to other)
        other.undoDiscard()
        assertEquals("server", chosen)
        until { server.step == null }
        assertEquals(Say.theirs("Brought 1 file back.") to null, server.result to server.stash)
    }

    /** The form of the second one's pull request is written in as that of the first comes, after its commit and its push. */
    @Test fun aFormThatIsWrittenStaysUntilItIsPutAway() = withRepositories("beside", 1, change = {
        it[0].files = listOf("a.rs" to true)
        it[0].look.remove("pull")
        it[1].look.remove("pull")
    }) {
        open()
        val (web, server) = changes("web") to changes("server")
        web.write(ChangesBook.After.Open)
        until { web.step == null }
        web.message.type("Fix")
        holds += "push web"
        web.commit()
        until { asked("push").isNotEmpty() }
        several.press(server.id)
        until { chosen == "server" && server.ship != null }
        server.propose()
        until { server.proposing && server.step == null }
        assertSame(server, several.asking)
        checkNotNull(server.proposal).title.setTextAndPlaceCursorAtEnd("Keep the login")
        answerAll()
        until { web.proposing && web.step == null }
        assertSame(server, several.asking)
        // Nor does it go where the other one is chosen by then, and has more to say.
        several.turn(web.id)
        web.issue = listOf(Say.theirs("The connection was lost."))
        assertSame(server, several.asking)
        assertEquals("Keep the login", server.proposal?.title?.text.toString())
        // What the other one asks comes once it is away.
        server.proposing = false
        assertSame(web, several.asking)
        web.issue = null
        web.proposing = false
        assertNull(several.asking)
    }

    /** Where nothing stands over the page yet, the chosen one asks first. */
    @Test fun theChosenOneAsksFirst() = withRepositories("beside", 1) {
        open()
        several.turn(id("server"))
        for (name in listOf("web", "server")) changes(name).issue = listOf(Say.theirs("The connection was lost."))
        assertSame(changes("server"), several.asking)
        changes("server").issue = null
        assertSame(changes("web"), several.asking)
    }

    /** A pull request is opened from its form though its person went on to another repository since: that one is chosen, and says what came of it. */
    @Test fun whatComesOfAFormIsSaidInItsRepository() = withRepositories("beside", 1, change = { it[1].look.remove("pull") }) {
        open()
        val server = changes("server")
        several.turn(server.id)
        until { server.ship != null && server.step == null }
        server.propose()
        several.turn(id("web"))
        until { server.proposing && server.step == null }
        // Out of reach it stays, and nothing else is chosen.
        ready = false
        server.openPull()
        assertTrue(server.proposing && chosen == "web")
        ready = true
        server.openPull()
        assertTrue(!server.proposing && chosen == "server")
        until { server.step == null }
        assertEquals(listOf("open server: Change server"), did)
        assertEquals("Opened #9." to "#9 açıldı.", says(footLine(server, typing = false, several)))
    }

    /** The field of one alone, asked for before its person went on, does not put away the one for all while somebody writes in that. */
    @Test fun aFieldThatComesLateTakesNoOtherOnesPlace() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to true) }) {
        open()
        val server = changes("server")
        several.turn(server.id)
        until { several.takes(server.id) && server.ship != null }
        holds += "commit server"
        server.write()
        several.turn(id("web"))
        idle("web")
        several.write(checkNotNull(several.together(push = false)))
        several.message.type("Both")
        answerAll()
        until { server.step == null }
        assertEquals(listOf("web", "server") to null, several.field?.names to server.field)
        assertEquals("Both", several.message.text)
        // Where nobody writes for all of them it opens as before.
        several.stopWriting()
        server.write()
        until { server.step == null }
        assertEquals(Writing.Commit, server.field)
    }

    /** One that cannot be read is not left out without a word: it goes no further than there, and the message waits. */
    @Test fun oneThatCannotBeReadStopsACommitInAll() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
        val mend = breaks("server")
        open()
        commitAll("Both")
        assertEquals(listOf("commit web: Both") to "server", did to chosen)
        assertEquals("Committed in web. server was not committed: Git did not answer in time.", says(several.said).first)
        assertEquals("Both" to listOf("server"), several.message.text to several.field?.names)
        // As soon as it is read again it goes there too.
        mend()
        several.look()
        until { changes("server").ship != null }
        commitAll("Both")
        assertEquals("commit server: Both", did.last())
    }

    /** One that could not be read before is read once more for a commit in all, whichever is chosen by then: why that did not go may be over. */
    @Test fun aFailureThatIsOverHoldsUpNoCommitInAll() {
        for (name in listOf("web", "server")) withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
            open()
            several.turn(id(name))
            until { changes(name).ship != null }
            val mend = breaks(name)
            several.refresh()
            assertEquals("Git did not answer in time.", says(failure(id(name))).first)
            several.turn(id("web"))
            mend()
            commitAll("Both")
            assertEquals(listOf("commit web: Both", "commit server: Both"), did)
        }
    }

    /** Nor does what stopped one hold up the next press: it is read once more as soon as it stops there. */
    @Test fun theNextPressGoesOnWhereACommitInAllStopped() {
        for (name in listOf("web", "server")) withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
            open()
            several.write(checkNotNull(several.together(push = false)))
            until { several.field?.let(several::isRead) == true && several.ready && several.takesPress }
            several.message.type("Both")
            val mend = breaks(name)
            several.refresh()
            until { failure(id(name)) != null }
            idle()
            holds += "ship $name"
            several.commit()
            until { several.round == null }
            assertEquals(name to if (name == "web") listOf() else listOf("commit web: Both"), chosen to did)
            assertNull(failure(id(name)))
            mend()
            answerAll()
            commitAll("Both")
            assertEquals(listOf("commit web: Both", "commit server: Both"), did)
        }
    }

    /** The next look at all of them reads it again by itself, and once. */
    @Test fun whatCouldNotBeReadIsReadAgainWithTheNextLook() = withRepositories("beside", 1) {
        open()
        val mend = breaks("web")
        several.refresh()
        idle()
        val before = reads("web")
        several.looked()
        until { reads("web") > before }
        delay(100)
        assertEquals(before + 1, reads("web"))
        assertEquals("Git did not answer in time.", says(failure(id("web"))).first)
        mend()
        several.looked()
        until { failure(id("web")) == null }
    }

    /** Nor one where Git began to wait meanwhile, as in the middle of a merge. */
    @Test fun oneWhereGitWaitsByThenStopsACommitInAll() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
        open()
        several.write(checkNotNull(several.together(push = false)))
        until { several.field?.let(several::isRead) == true && several.ready && several.takesPress }
        several.message.type("Both")
        holds += "commit web"
        several.commit()
        this["server"].look.put("paused", "merge")
        several.look()
        until { changes("server").ship?.paused != null }
        answerAll()
        until { several.round == null }
        assertEquals(listOf("commit web: Both") to "server", did to chosen)
        assertEquals("Committed in web. server was not committed: Merging." to "web commit edildi. server commit edilmedi: Birleştiriliyor.", says(several.said))
        assertEquals("Both", several.message.text)
    }

    /** Where no answer came nobody knows whether it went: it is not said that it did not. */
    @Test fun aCommitWithoutAnAnswerIsNotSaidToHaveFailed() = withRepositories("beside", 1, listOf("docs"), {
        for (one in it) one.files = listOf("x.md" to true)
    }) {
        open()
        loses += "server"
        commitAll("All")
        assertEquals(listOf("commit web: All", "commit server: All") to "server", did to chosen)
        val said = checkNotNull(says(several.said).first)
        assertTrue(said, said.startsWith("Committed in web. server: ") && said.endsWith(" docs was not committed."))
        assertFalse(said, "server was not" in said)
    }

    /** What stands where a step for several stopped: all that are left, and why, by the name of the one it stopped at where there are more. */
    @Test fun whatIsLeftIsNamedWithTheReason() {
        fun waits(look: RepositoryLook) = Ended.Waits(checkNotNull(RepositoryWords.waiting(look)))
        fun left(ended: Ended, vararg names: String, push: Boolean = false) = says(RepositoryWords.stopped(push, names.toList(), ended))
        val merging = waits(RepositoryLook("topic", paused = "merge"))
        assertEquals("server was not committed: Merging." to "server commit edilmedi: Birleştiriliyor.", left(merging, "server"))
        assertEquals("server and docs were not committed: Merging in server." to "server ve docs commit edilmedi. server: Birleştiriliyor.", left(merging, "server", "docs"))
        val conflicts = waits(RepositoryLook("topic", files = 2, conflicts = 2, paused = "merge"))
        assertEquals("server and docs were not committed: 2 conflicts in server." to "server ve docs commit edilmedi. server: 2 çakışma.", left(conflicts, "server", "docs"))
        val allow = waits(RepositoryLook("topic", files = 1, waits = true))
        assertEquals("server was not committed: it waits for your Allow." to "server commit edilmedi: izninizi bekliyor.", left(allow, "server"))
        assertEquals("server, docs and api were not committed: server waits for your Allow." to "server, docs ve api commit edilmedi. server izninizi bekliyor.",
            left(allow, "server", "docs", "api"))
        val refused = Ended.Refused(Say.of(R.string.repository_amend_first))
        assertEquals("server was not pushed: Finish or cancel the amend first." to "server gönderilmedi: Önce son commit’i düzeltmeyi bitirin ya da vazgeçin.",
            left(refused, "server", push = true))
        assertEquals("server and docs were not pushed. server: Finish or cancel the amend first." to
            "server ve docs gönderilmedi. server: Önce son commit’i düzeltmeyi bitirin ya da vazgeçin.", left(refused, "server", "docs", push = true))
    }

    /** An agent at work in a folded one changes files while one message is written for all: the field follows, and its button takes a press. */
    @Test fun theFieldForAllFollowsWhatChangesMeanwhile() = withRepositories("beside", 1, change = { it[1].files = listOf("db.rs" to false, "api.rs" to false) }) {
        open()
        several.press(id("server"))
        until { chosen == "server" && several.isOpen(id("server")) }
        several.press(id("server"))
        several.press(id("web"))
        until { chosen == "web" }
        idle()
        assertFalse(several.isOpen(id("server")))
        several.write(checkNotNull(several.together(push = false)))
        until { several.field?.let { it.files == 4 && several.isRead(it) } == true }
        this["server"].files += "new.rs" to false
        several.look()
        until { several.field?.let { it.files == 5 && several.isRead(it) } == true }
        commitAll("Both")
        assertEquals(listOf("commit web: Both", "commit server: Both") to 0, did to this["server"].files.size)
    }

    /** What GitHub knows better of one, as of a branch it has all of, keeps no button from being pressed. */
    @Test fun anotherCountOfGitHubsKeepsNothingFromBeingCommitted() = withRepositories("beside", 1, change = {
        it[0].ahead = 2
        it[1].files = listOf("db.rs" to false)
    }) {
        val answer = checkNotNull(answers["ship"])
        answers["ship"] = { words -> answer(words)?.let { if (words[1] == id("web") && "--repositories" !in words) JSONObject(it).put("ahead", 0).toString() else it } }
        open()
        commitAll("Both")
        assertEquals(listOf("commit web: Both", "commit server: Both"), did)
    }

    /** A step goes on also where its page was left, and what came of it is told once: as its person comes back. */
    @Test fun whatWasDoneOutOfSightIsToldAsItsPersonComesBack() = withRepositories("beside", 1, listOf("docs"), change = {
        it[1].files = listOf("db.rs" to false)
        it[2].files = listOf("guide.md" to false)
    }) {
        open()
        several.write(checkNotNull(several.together(push = false)))
        until { several.field?.let(several::isRead) == true && several.ready }
        several.message.type("All")
        holds += "commit server"
        several.commit()
        until { did.size == 1 }
        several.leave(this)
        answerAll()
        until { several.round == null }
        assertEquals(listOf("web", "server", "docs").map { "commit $it: All" }, did)
        several.arrive(this)
        assertEquals("Committed in 3 repositories." to "3 depo commit edildi.", says(several.said))
        // They were told, and are not told again; nor of what they saw as it ended.
        several.leave(this)
        several.arrive(this)
        assertNull(several.said)
        // The choice went on while nobody looked, and says why.
        this["web"].files = listOf("c.rs" to true)
        this["docs"].files = listOf("more.md" to true)
        several.look()
        until { several.looks[id("web")]?.files == 1 && several.looks[id("docs")]?.files == 1 }
        several.press(id("web"))
        holds += "commit web"
        val web = changes("web")
        until { several.takes(web.id) && web.ship?.files == 1 }
        web.begin(Writing.Commit)
        web.message.type("Once more")
        web.commit()
        several.leave(this)
        answerAll()
        until { chosen == "docs" }
        several.arrive(this)
        assertEquals("Committed in web." to "web commit edildi.", says(several.said))
    }

    /** What comes after the one that refused is left as it is, by a commit and by a push. */
    @Test fun theFirstThatRefusesKeepsTheOthersFromIt() = withRepositories("beside", 1, listOf("docs"), {
        it[0].ahead = 1
        for (one in it.drop(1)) {
            one.files = listOf("x.md" to true)
            one.ahead = 1
        }
    }) {
        open()
        refuses["server"] = "A hook stopped the commit."
        several.write(checkNotNull(several.together(push = false)))
        until { several.field?.let(several::isRead) == true && several.ready }
        several.message.type("All")
        several.commit()
        until { several.round == null }
        assertEquals(listOf("commit web: All") to 1, did to this["docs"].files.size)
        // The line over the field names those it is for from now on: the button in it has no name in sight.
        val left = checkNotNull(several.field)
        assertEquals(listOf("server", "docs"), left.names)
        assertEquals("Committed in web. server and docs were not committed. server: A hook stopped the commit.", says(togetherLine(several, left)).first)
        assertTrue(checkNotNull(says(togetherLine(several, left)).second).startsWith("web commit edildi. server ve docs commit edilmedi. server: "))
        idle()
        refuses["server"] = "The remote has other commits."
        several.push(checkNotNull(several.together(push = true)))
        until { several.round == null && did.size == 2 }
        assertEquals("push web" to 1, did.last() to this["docs"].ahead)
        assertEquals("Pushed web. server and docs were not pushed. server: The remote has other commits." to "server", says(several.said).first to chosen)
        assertTrue(checkNotNull(says(several.said).second).startsWith("web gönderildi. server ve docs gönderilmedi. server: "))
    }

    @Test fun aPushOfAllAsksOnceWhereHooksRun() = withRepositories("beside", 1, change = { it[0].ahead = 2 }) {
        open()
        val step = checkNotNull(several.together(push = true))
        assertEquals("Push web and server" to "web ve server: Gönder", says(RepositoryWords.title(step)))
        hooks += "server"
        several.push(step)
        until { several.asking != null }
        assertTrue(did.isEmpty())
        val asks = checkNotNull(several.asking?.question)
        assertEquals("Push web and server?" to "web ve server gönderilsin mi?", says(asks.title))
        asks.yes()
        until { several.round == null && did.size == 2 }
        assertEquals(listOf("push web", "push server") to "web", did to chosen)
        assertNull(several.together(push = true))
    }

    /** That nothing changed is said once, over all of them. Under the button stands only what is more than that, with the name it is so of. */
    @Test fun thatNothingChangedIsSaidOnceForAll() {
        fun said(why: String, change: (List<ToldRepositories.Repository>) -> Unit, says: Pair<String?, String?>, calm: Boolean = true) =
            withRepositories("beside", 1, change = { change(it); it[0].look.put("why", why) }) {
                open()
                several.turn(id("web"))
                until { several.takesPress && changes("web").ship != null }
                assertEquals(calm, several.calm)
                assertEquals(says, says(footLine(changes("web"), typing = false, several = several)))
            }
        val none = { all: List<ToldRepositories.Repository> -> all.forEach { it.files = emptyList(); it.ahead = 0 } }
        said("Nothing to commit.", none, null to null)
        said("Nothing to commit. Everything is pushed.", none, "web: Everything is pushed." to "web: Her şey gönderildi.")
        said("Nothing to commit. This repository has no remote.", none, "web: This repository has no remote." to "web: Bu deponun uzak deposu yok.")
        // Where another has changes each says what is so of it.
        said("Nothing to commit. Everything is pushed.", { all -> none(all); all[1].files = listOf("db.rs" to false) },
            "Nothing to commit. Everything is pushed." to "Commit edilecek bir şey yok. Her şey gönderildi.", calm = false)
    }

    /** The connection goes in the middle of the look: what was there stays, and the page does not wait for ever. */
    @Test fun aConnectionThatGoesLeavesTheNamesThere() = withRepositories("beside", 1) {
        holds += "ship web"
        several.arrive(this)
        until { asked("ship").isNotEmpty() }
        // For a computer that is only slow it goes on waiting.
        delay(1_100)
        assertFalse(several.shown)
        ready = false
        answers["ship"] = { throw LinkException(Failure.Offline) }
        answerAll()
        until { several.shown }
        assertEquals(listOf("web", "server"), several.order.quiet.names())
        assertTrue(several.looks.isEmpty())
    }

    // Words.

    /** Its computer names a repository whole; the row of its setup cuts a long name in its middle, as the button does, and keeps what runs there. */
    @Test fun theSetupOfOneWithALongNameLeavesRoomForWhatRuns() {
        fun line(said: String, say: (String) -> String) = Tab.told(Facts(1, program = "claude", app = "claude-code", status = "working", message = said),
            Signal.Working, "Fix the list", say, ended = false, unseen = false, plan = null) {
                RepositoryWords.ofSetup(it) { listOf("web", "customer", "customer-notifications-service") }
            }.says.text
        for ((said, english, turkish) in listOf(
            Triple("Setting up customer-notifications-service: uv sync", "Setting up customer-…-service: uv sync", "customer-…-service kuruluyor: uv sync"),
            Triple("Setup of customer-notifications-service failed", "Setup of customer-…-service failed", "customer-…-service kurulumu başarısız oldu"),
            Triple("Setting up web: pnpm install", "Setting up web: pnpm install", "web kuruluyor: pnpm install"),
            // Another's words, and a repository of another project.
            Triple("Look at customer-notifications-service", "Look at customer-notifications-service", "Look at customer-notifications-service"),
            Triple("Setup of customer-notifications-web failed", "Setup of customer-notifications-web failed", "customer-notifications-web kurulumu başarısız oldu"),
        )) assertEquals(english to turkish, line(said) { it } to line(said, AppWords.engine::say))
    }

    @Test fun namesStandAsTheListHasThem() {
        assertEquals("web", RepositoryWords.short("web"))
        assertEquals("a-name-th…for-long", RepositoryWords.short("a-name-that-goes-on-for-long"))
        assertEquals("web and server" to "web ve server", says(RepositoryWords.together(listOf("web", "server"))))
        assertEquals("3 repositories" to "3 depo", says(RepositoryWords.together(listOf("web", "server", "docs"))))
        assertEquals("web, server and docs" to "web, server ve docs", says(RepositoryWords.listed(listOf("web", "server", "docs"))))
        // What ends the words stays at their end.
        assertEquals("Commit 3 Files in web…" to "web: 3 Dosyayı Commit Et…", says(Say.some(R.plurals.changes_commit, 3).within("web")))
        assertEquals("Push Branch in web" to "web: Dalı Gönder", says(Say.of(R.string.changes_push_branch).within("web")))
        assertEquals("Open Pull Request in web…" to "web: Pull Request Aç…", says(Say.of(R.string.changes_open).within("web")))
        assertEquals("View #12 in web" to "Görüntüle: web #12", says(Say.of(R.string.repository_view, "12", "web")))
        // From three on they are how many: on a button in capitals, as its other words.
        val three = Repositories.Together(push = true, listOf("1", "2", "3"), listOf("web", "server", "docs"), 9)
        assertEquals("Push in 3 Repositories" to "3 Depo: Gönder", says(RepositoryWords.title(three)))
        assertEquals("Commit 9 Files in 3 Repositories…" to "3 Depo: 9 Dosyayı Commit Et…", says(RepositoryWords.title(three.copy(push = false))))
        assertEquals("Goes with server #8" to "server #8 ile birlikte", says(Say.of(R.string.repository_goes_with, "server #8")))
        assertEquals("5 more without changes" to "Değişiklik olmayan 5 depo daha", says(Say.some(R.plurals.repository_more, 5)))
    }

    /** Two whose names would read the same where they are cut are told apart there by what sets them apart. A sentence has them whole. */
    @Test fun twoLongNamesDoNotReadTheSame() {
        val (notes, payments, payouts) = listOf("customer-notifications-service", "customer-payments-service", "customer-payouts-service")
        fun shown(vararg names: String) = names.map { RepositoryWords.short(it, names.asList()) }
        assertEquals(listOf("customer-not…rvice", "customer-pay…rvice"), shown(notes, payments))
        assertEquals(listOf("customer-paymen…ice", "customer-payout…ice"), shown(payments, payouts))
        // One that reads otherwise changes nothing.
        assertEquals(listOf("customer-…-service", "customer", "web"), shown(notes, "customer", "web"))
        withRepositories("beside", 1, listOf(notes, payments), { all -> all.forEachIndexed { at, one -> one.files = if (at < 2) emptyList() else listOf("a.rs" to false) } }) {
            open()
            assertEquals(notes, chosen)
            assertEquals("Commit 1 File in customer-not…rvice…" to "customer-not…rvice: 1 Dosyayı Commit Et…", button())
            assertEquals("Commit 2 Files in customer-not…rvice and customer-pay…rvice…" to "customer-not…rvice ve customer-pay…rvice: 2 Dosyayı Commit Et…",
                says(RepositoryWords.title(checkNotNull(several.together(push = false)))))
            commitAll("Fix")
            assertEquals("Committed in customer-notifications-service and customer-payments-service." to
                "customer-notifications-service ve customer-payments-service commit edildi.", says(several.said))
        }
    }

    /** What is said to an agent, which may have begun in another of them, names the one that is meant and its folder. */
    @Test fun anAgentIsToldWhichOneIsMeant() = withRepositories("beside", 1) {
        assertEquals("Fix it\n\nThis is about the repository server, in /home/dev/Moonship Workspaces/web-0000/fix/server.", changes("server").about("Fix it"))
    }

    /** What stands open says what its files say: a look that counts otherwise has them read again, and does not go before them. */
    @Test fun aHeadingFollowsItsFiles() = withRepositories("beside", 1) {
        open()
        this["web"].files += "new.rs" to false
        holds += "ship web"
        val before = asked("ship").size
        several.look()
        until { asked("ship").size > before }
        // The look at all of them was held back with it: web is asked for by the same word.
        answerAll()
        until { several.looks[id("web")]?.files == 4 }
        assertEquals(4, changes("web").files.size)
    }
}
