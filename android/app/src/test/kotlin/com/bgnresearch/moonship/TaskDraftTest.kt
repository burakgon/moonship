package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** The forms of tasks on this phone: what is written in one outlasts its page and the app, a task is made once whatever becomes of the answer, and a change is saved over
 * the task as it is by then. */
class TaskDraftTest {
    /** A computer with its tasks. What it is asked it does, whether its answer arrives or not. */
    private class Desk {
        val tasks = ArrayList<JSONObject>()
        val asked = ArrayList<String>()
        var here = true
        /** Its answers to these are lost. */
        var silent: (String) -> Boolean = { false }
        /** What it says instead of doing it. */
        var refuses: (String) -> String? = { null }
        var next = listOf("Tomorrow at 09:00 (in 14 hours)")
        /** Those it is slow to answer wait for [go]. */
        var slow: (String) -> Boolean = { false }
        private val waiting = ArrayList<CompletableDeferred<Unit>>()

        suspend fun ask(args: Array<out String>): JSONObject {
            val verb = args[1]
            asked += args.joinToString(" ")
            val answer = refuses(verb)?.let { Result.failure<JSONObject>(LinkException(Failure.Remote, it)) } ?: Result.success(does(verb, args.toList()))
            val lost = silent(verb)
            if (slow(verb)) CompletableDeferred<Unit>().also { waiting += it }.await()
            if (lost) throw LinkException(Failure.Timeout)
            return answer.getOrThrow()
        }

        private fun does(verb: String, args: List<String>): JSONObject = when (verb) {
            "list" -> JSONObject().put("now", 1_800_000_000L).put("zone", 0).put("tasks", JSONArray(tasks.map { JSONObject(it.toString()) }))
            "when" -> JSONObject().put("next", JSONArray(next))
            "add" -> task("n${tasks.size + 1}", args[2], after(args, "--words")).also { tasks += it }.let { JSONObject().put("task", it) }
            "edit" -> {
                val task = tasks.first { it.getString("id") == args[2] }
                if (after(args, "--edited") != task.getString("edited")) throw LinkException(Failure.Remote, TaskDraft.CHANGED_ELSEWHERE)
                if ("--name" in args) task.put("name", after(args, "--name"))
                if ("--words" in args) task.put("words", after(args, "--words"))
                if ("--limit" in args) task.put("limit", after(args, "--limit").toInt())
                JSONObject().put("task", task.put("edited", task.getString("edited") + "+"))
            }
            else -> JSONObject()
        }

        private fun after(args: List<String>, name: String) = args[args.indexOf(name) + 1]
        fun count(verb: String) = asked.count { it.startsWith("tasks $verb") }
        suspend fun waits(many: Int = 1) { while (waiting.size < many) yield() }
        fun go() { waiting.removeAt(0).complete(Unit) }
    }

    private class Shelf(override var rows: String? = null) : TaskShelf {
        var settled: () -> Unit = {}
        override suspend fun settle() = settled()
    }

    private companion object {
        fun task(id: String, name: String, words: String): JSONObject = JSONObject().put("id", id).put("name", name).put("words", words).put("edited", "e").put("on", true)
            .put("profile", "claude").put("may", "ask").put("limit", 30).put("overlap", "skip").put("place", JSONObject().put("kind", "new").put("folder", "/w/atlas"))
            .put("shape", JSONObject().put("kind", "weekdays").put("at", "09:00"))
    }

    private fun asking(desk: Desk, test: suspend CoroutineScope.(TaskBook) -> Unit): Unit = runBlocking {
        val job = SupervisorJob()
        withTimeout(20_000) { test(TaskBook(CoroutineScope(coroutineContext + job), { desk.here }, { 1L }, desk::ask)) }
        job.cancelAndJoin()
    }

    private val blank = TaskFields(project = "/w/atlas")
    private fun new(name: String = "", words: String = "", computer: String = "studio") = TaskDraft(computer, start = blank).also { it.write(name, words) }
    private fun TaskDraft.write(name: String = this.name.text.toString(), words: String = this.words.text.toString()) {
        this.name.say(name)
        this.words.say(words)
    }
    private fun TextFieldState.say(words: String) = setTextAndPlaceCursorAtEnd(words)
    private fun TaskDrafts.latest(tasks: List<JSONObject>? = null) = find({ tasks }) { true }

    // What was written stays

    @Test fun whatWasWrittenIsThereAgainAlsoInTheNextApp() {
        val shelf = Shelf()
        val drafts = TaskDrafts(shelf)
        val draft = drafts.begin(new("Nightly", "Run the tests"))
        draft.choose { copy(kind = "weekly", days = 0b0100010, may = "edits", limit = 60, catchUp = true, model = "opus", effort = "high") }
        draft.branch.say("release")
        draft.check.say("make check")
        draft.every.say("15")
        drafts.left(draft)
        assertSame(draft, drafts.latest())
        val again = TaskDrafts(shelf).latest()!!
        assertEquals(draft.form(), again.form())
        assertEquals("weekly mon,fri 09:00", again.line)
        assertEquals("studio", again.computer)
        assertTrue(again.changed)
    }

    @Test fun oneThatNothingWasWrittenInIsNotKept() {
        val shelf = Shelf()
        val drafts = TaskDrafts(shelf)
        drafts.left(drafts.begin(new()))
        assertNull(drafts.latest())
        assertNull(shelf.rows)
        // Written and taken back is as if it never was.
        val draft = drafts.begin(new("Nightly"))
        drafts.keep()
        assertTrue(shelf.rows!!.contains("Nightly"))
        draft.write(name = "")
        drafts.left(draft)
        assertNull(shelf.rows)
    }

    @Test fun anotherOneLeavesTheFirstAsItWas() {
        val drafts = TaskDrafts(Shelf())
        val first = drafts.begin(new("First"))
        first.page = Panel.Settings
        // One that a page shows is not to be had a second time.
        assertNull(drafts.latest())
        val second = drafts.begin(new("Second"))
        assertSame(second, drafts.latest())
        drafts.left(first)
        assertSame(first, drafts.latest())
        assertTrue(drafts.holds(first))
        drafts.end(first)
        assertFalse(drafts.holds(first))
        assertSame(second, drafts.latest())
        assertEquals("Second", second.form().name)
    }

    @Test fun eachTaskHasAFormOfItsOwnToChangeItIn() {
        val shelf = Shelf()
        val drafts = TaskDrafts(shelf)
        for (id in listOf("t1", "t2")) drafts.left(drafts.begin(TaskDraft.of("studio", task(id, "Task $id", "Words"), "2027-01-15")).also { it.write(name = "Mine $id") })
        val again = TaskDrafts(shelf)
        assertEquals("Mine t1", again.find({ null }) { it.editing == "t1" }!!.form().name)
        assertEquals("Task t2", again.find({ null }) { it.editing == "t2" }!!.start.name)
        assertNull(again.find({ null }) { it.editing == null })
        again.forget("studio", "t1")
        assertNull(again.find({ null }) { it.editing == "t1" })
        assertFalse(shelf.rows!!.contains("Mine t1"))
    }

    @Test fun thoseThatWereLeftLongestAgoMakeRoomButNeverOneThatIsSeen() {
        val shelf = Shelf()
        val drafts = TaskDrafts(shelf)
        val seen = drafts.begin(new("Seen"))
        seen.page = Panel.Settings
        for (n in 1..TaskDrafts.MOST) drafts.begin(new("Left $n"))
        drafts.keep()
        assertEquals((TaskDrafts.MOST downTo 2).map { "Left $it" } + "Seen",
            JSONArray(shelf.rows!!).objects().map { it.getJSONObject("form").getString("name") })
    }

    @Test fun whatIsOnThePhoneAndCannotBeReadIsNoForm() {
        for (rows in listOf("", "{", "[1,{},{\"computer\":\"studio\"}]")) assertNull(TaskDrafts(Shelf(rows)).latest())
    }

    // A new task is made once

    @Test fun aNewTaskIsMadeAndItsFormIsOver() {
        val desk = Desk()
        asking(desk) { book ->
            val shelf = Shelf()
            val drafts = TaskDrafts(shelf)
            val draft = drafts.begin(new(" Nightly ", "Run the tests"))
            assertEquals("n1", drafts.send(draft, book))
            assertEquals("Nightly", desk.tasks.single().getString("name"))
            drafts.left(draft)
            assertNull(drafts.latest())
            assertNull(shelf.rows)
            // Its page can open at once.
            assertEquals("Nightly", book.task("n1")?.getString("name"))
        }
    }

    @Test fun whatIsSentIsOnTheDiskBeforeItGoes() {
        val desk = Desk()
        asking(desk) { book ->
            val shelf = Shelf()
            var known: String? = null
            shelf.settled = { if (desk.count("add") == 0) known = shelf.rows }
            TaskDrafts(shelf).let { it.send(it.begin(new("Nightly", "Run the tests")), book) }
            assertEquals("Nightly", JSONArray(known!!).getJSONObject(0).getJSONObject("sent").getString("name"))
        }
    }

    @Test fun oneWhoseAnswerWasLostIsFoundThere() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            desk.silent = { it == "add" }
            assertEquals("n1", drafts.send(drafts.begin(new("Nightly", "Run the tests")), book))
            assertEquals(1, desk.count("add"))
        }
    }

    @Test fun oneThatWasMadeUnheardIsNotMadeAgainAlsoNotByTheNextApp() {
        val desk = Desk()
        val shelf = Shelf()
        asking(desk) { book ->
            val drafts = TaskDrafts(shelf)
            val draft = drafts.begin(new("Nightly", "Run the tests"))
            book.fetch()
            desk.silent = { true }
            assertNull(drafts.send(draft, book, sure = true))
            assertEquals(TaskWhy.Silent, draft.why)
            assertFalse(draft.going)
            // Still nothing is heard: it is not sent once more on the chance.
            assertNull(drafts.send(draft, book, sure = true))
            assertEquals(1, desk.count("add"))
            drafts.left(draft)
        }
        desk.silent = { false }
        asking(desk) { book ->
            val drafts = TaskDrafts(shelf)
            val draft = drafts.latest()!!
            assertEquals("n1", drafts.send(draft, book))
            assertEquals(1, desk.count("add"))
            assertEquals(1, desk.tasks.size)
        }
    }

    @Test fun whatWasWrittenSinceGoesToTheOneThatWasMade() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(new("Nightly", "Run the tests"))
            desk.tasks += task("t0", "Nightly", "Run the tests")
            book.fetch()
            desk.silent = { true }
            drafts.send(draft, book, sure = true)
            desk.silent = { false }
            draft.write(words = "Run all the tests")
            // Not to the one of the same name and words that was there before.
            assertEquals("n2", drafts.send(draft, book))
            assertEquals(listOf("Run the tests", "Run all the tests"), desk.tasks.map { it.getString("words") })
            assertEquals(1, desk.count("add"))
        }
    }

    @Test fun oneThatWasMadeAfterAllIsNotOfferedAgain() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(new("Nightly", "Run the tests"))
            book.fetch()
            desk.silent = { true }
            drafts.send(draft, book, sure = true)
            drafts.left(draft)
            desk.silent = { false }
            // Not known yet: it is there.
            assertSame(draft, drafts.latest(book.tasks))
            book.fetch()
            assertNull(drafts.latest(book.tasks))
        }
    }

    @Test fun oneTheComputerRefusesStaysAndCanBeSentAnew() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(new("Nightly", "Run the tests"))
            desk.refuses = { if (it == "add") "No project there." else null }
            assertNull(drafts.send(draft, book))
            assertEquals(TaskWhy.Said("No project there."), draft.why)
            assertNull(draft.sent)
            drafts.left(draft)
            assertSame(draft, drafts.latest())
            desk.refuses = { null }
            assertEquals("n1", drafts.send(draft, book))
        }
    }

    @Test fun oneLeftOnItsWayIsMadeOnceAndTheOneBegunMeanwhileStays() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            val first = drafts.begin(new("First", "Run the tests"))
            desk.slow = { it == "add" }
            val made = async { drafts.send(first, book) }
            desk.waits()
            drafts.left(first)
            assertTrue(first.going)
            // Opened again it is still on its way, and takes no second press.
            assertSame(first, drafts.latest())
            assertNull(drafts.send(first, book))
            val second = drafts.begin(new("Second"))
            desk.go()
            assertEquals("n1", made.await())
            assertEquals(1, desk.count("add"))
            assertSame(second, drafts.latest())
            drafts.end(second)
            assertNull(drafts.latest())
        }
    }

    @Test fun whyOneThatWasLeftDidNotGoIsKeptWithIt() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(new("First", "Run the tests"))
            desk.slow = { it == "add" }
            desk.refuses = { if (it == "add") "No." else null }
            val made = async { drafts.send(draft, book) }
            desk.waits()
            drafts.left(draft)
            desk.go()
            assertNull(made.await())
            assertEquals(TaskWhy.Said("No."), drafts.latest()?.why)
        }
    }

    /** That is said to who presses, not to who comes back to it. */
    @Test fun whatAFormLackedIsNotSaidAsItIsOpenedAgain() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(new("First"))
            assertNull(drafts.send(draft, book))
            assertEquals(TaskWhy.Lacks(TaskLack.Words), draft.why)
            drafts.left(draft)
            assertNull(drafts.latest()?.why)
            // Nor is it asked again whether it is meant to run never, before it is to go once more.
            draft.write(words = "Say hello")
            desk.next = emptyList()
            assertNull(drafts.send(draft, book))
            assertEquals(TaskWhy.Never, draft.why)
            drafts.left(draft)
            assertNull(drafts.latest()?.why)
        }
    }

    // A change is saved over the task as it is

    @Test fun aChangeSaysWhatWasChangedAlone() {
        val desk = Desk().apply { tasks += task("t1", "Nightly", "Run the tests") }
        asking(desk) { book ->
            book.fetch()
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(TaskDraft.of("studio", book.task("t1")!!, book.today()))
            assertFalse(draft.changed)
            draft.write(words = "Run all")
            assertEquals("t1", drafts.send(draft, book))
            assertTrue("tasks edit t1 --edited e --words Run all" in desk.asked)
            assertEquals(0, desk.count("when"))
            assertNull(drafts.latest())
        }
    }

    @Test fun changedElsewhereTheFormShowsTheTaskAsItIsUnderWhatWasWritten() {
        val desk = Desk().apply { tasks += task("t1", "Nightly", "Run the tests") }
        asking(desk) { book ->
            book.fetch()
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(TaskDraft.of("studio", book.task("t1")!!, book.today()))
            draft.write(words = "Run all")
            draft.choose { copy(limit = 60) }
            desk.tasks[0] = task("t1", "Every night", "Run some").put("edited", "f").put("filePaths", JSONArray(listOf("/kept/a.md")))
            assertNull(drafts.send(draft, book))
            assertEquals(TaskWhy.Said(TaskDraft.CHANGED_ELSEWHERE), draft.why)
            assertEquals("Every night", draft.form().name)
            assertEquals("Run all", draft.form().words)
            assertEquals(60, draft.form().limit)
            assertEquals(1, draft.files)
            assertEquals("t1", drafts.send(draft, book))
            assertEquals("tasks edit t1 --edited f --words Run all --limit 60", desk.asked.last { it.startsWith("tasks edit") })
        }
    }

    @Test fun aChangeThatArrivedWithoutItsAnswerIsSaved() {
        val desk = Desk().apply { tasks += task("t1", "Nightly", "Run the tests") }
        asking(desk) { book ->
            book.fetch()
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(TaskDraft.of("studio", book.task("t1")!!, book.today()))
            draft.write(name = "Weekly")
            desk.silent = { it == "edit" }
            assertEquals("t1", drafts.send(draft, book))
            // And where the list is not heard either, it is not offered again once that tells of it.
            val other = drafts.begin(TaskDraft.of("studio", book.task("t1")!!, book.today()))
            other.write(name = "Monthly")
            desk.silent = { true }
            assertNull(drafts.send(other, book))
            assertEquals(TaskWhy.Silent, other.why)
            drafts.left(other)
            desk.silent = { false }
            book.fetch()
            assertNull(drafts.latest(book.tasks))
        }
    }

    // What is asked before it goes

    @Test fun aFormThatLacksSomethingSaysTheFirstOfItAndAsksNothing() {
        val desk = Desk()
        asking(desk) { book ->
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(TaskDraft("studio", start = TaskFields()))
            suspend fun lack(): TaskLack? {
                assertNull(drafts.send(draft, book))
                return (draft.why as? TaskWhy.Lacks)?.what
            }
            assertEquals(TaskLack.Name, lack())
            draft.write(name = "Nightly")
            assertEquals(TaskLack.Words, lack())
            draft.write(words = "é".repeat(8193))
            assertEquals(TaskLack.Shorter, lack())
            draft.write(words = "Run the tests")
            assertEquals(TaskLack.Project, lack())
            draft.choose { copy(talk = true) }
            assertEquals(TaskLack.Conversation, lack())
            draft.choose { copy(talk = false, project = "/w/atlas", kind = "weekly", days = 0) }
            assertEquals(TaskLack.Day, lack())
            assertEquals(emptyList<String>(), desk.asked)
        }
    }

    @Test fun aScheduleWithNoRunAheadIsAskedAboutOnce() {
        val desk = Desk().apply { tasks += task("t1", "Nightly", "Run the tests") }
        asking(desk) { book ->
            book.fetch()
            val drafts = TaskDrafts(Shelf())
            val draft = drafts.begin(new("Once", "Say hello"))
            draft.choose { copy(kind = "once", date = "2020-01-01") }
            desk.next = emptyList()
            assertNull(drafts.send(draft, book))
            assertEquals(TaskWhy.Never, draft.why)
            assertEquals(0, desk.count("add"))
            // Known from the form already, it is not read a second time.
            assertNull(drafts.send(draft, book, seen = TaskPreview(draft.line)))
            assertEquals(1, desk.count("when"))
            assertEquals("n2", drafts.send(draft, book, sure = true))
            // What the computer says of another schedule tells nothing of this one.
            val other = drafts.begin(new("Daily", "Say hello"))
            desk.next = listOf("Tomorrow at 09:00 (in 14 hours)")
            assertEquals("n3", drafts.send(other, book, seen = TaskPreview("once 2020-01-01 09:00")))
            // A change that leaves the schedule as it is, is not asked about.
            desk.next = emptyList()
            val asked = desk.count("when")
            val change = drafts.begin(TaskDraft.of("studio", book.task("t1")!!, book.today()))
            change.write(name = "Weekly")
            assertEquals("t1", drafts.send(change, book))
            assertEquals(asked, desk.count("when"))
        }
    }

    // Where it goes

    @Test fun onAnotherComputerWhatIsThatOnesOwnIsChosenAnew() {
        val draft = new("Nightly", "Run the tests")
        draft.choose { copy(talk = true, agent = "codex", conversation = "c1", title = "Notes", profile = "codex", model = "gpt", effort = "high") }
        draft.branch.say("release")
        draft.move("laptop", "/l/orbit", null)
        assertEquals("laptop", draft.computer)
        assertEquals(blank.copy(name = "Nightly", words = "Run the tests", talk = true, project = "/l/orbit", profile = "codex"), draft.form())
        draft.move("mini", "/m/hub", "claude")
        assertEquals("claude", draft.form().profile)
        // Where it goes is nothing that was written.
        val moved = new()
        moved.move("laptop", "/l/orbit", "codex")
        assertFalse(moved.changed)
    }

    @Test fun whatTheComputerTellsLateComesIntoAFormThatHasNoneYet() {
        val draft = TaskDraft("studio", start = TaskFields())
        draft.write(name = "Nightly")
        draft.begin("/w/atlas", "codex")
        assertEquals("/w/atlas", draft.form().project)
        assertEquals("codex", draft.form().profile)
        draft.choose { copy(project = "/w/orbit", profile = "pi") }
        draft.begin("/w/hub", "claude")
        assertEquals("/w/orbit", draft.form().project)
        assertEquals("pi", draft.form().profile)
        // Of a profile that is there nothing is said, and it stays.
        val other = TaskDraft("studio", start = TaskFields(words = "Review", profile = "codex"))
        other.begin("/w/atlas", null)
        assertEquals("codex", other.form().profile)
        assertFalse(other.changed)
    }

    @Test fun aRepeatedMessageGoesOnInItsConversationAndIsNothingThatWasWrittenHere() {
        val shelf = Shelf()
        val drafts = TaskDrafts(shelf)
        val draft = drafts.begin(TaskDraft("studio", start = blank.copy(words = "Review what changed", talk = true)))
        draft.held = "claude" to 7
        fun talk(terminal: Int, chat: Boolean = true) = Conversation("claude", "c$terminal", "Talk $terminal", "/w", 1L, chat = chat, terminal = terminal)
        draft.listed(listOf(talk(3)))
        assertEquals("", draft.form().conversation)
        draft.listed(listOf(talk(3), talk(7)))
        assertEquals("c7", draft.form().conversation)
        assertEquals("Talk 7", draft.form().title)
        assertFalse(draft.changed)
        drafts.left(draft)
        assertNull(drafts.latest())
        // One that cannot go on as a chat takes no messages of a task.
        val other = TaskDraft("studio", start = blank.copy(words = "Review", talk = true))
        other.held = "claude" to 7
        other.listed(listOf(talk(7, chat = false)))
        assertEquals("", other.form().conversation)
        assertNull(other.held)
    }
}
