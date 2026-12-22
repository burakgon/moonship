package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.Status
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a phone knows of a computer's scheduled tasks: from its answers, from those that did not come or came late, and from what was asked of a task. */
class TaskBookTest {
    /** A task as its computer tells it. */
    private fun task(id: String, name: String = "Nightly", rest: String = """"on":true""") =
        """{"id":"$id","name":"$name","words":"Run the tests","place":{"kind":"new","folder":"/w/orbit"},"edited":"00ff",$rest}"""

    private fun list(vararg tasks: String, now: Long = NOW, rest: String = "") =
        """{"version":1,"now":$now,"zone":0,"tasks":[${tasks.joinToString(",")}]${if (rest.isEmpty()) "" else ",$rest"}}"""

    private fun runs(vararg runs: String) = """{"version":1,"runs":[${runs.joinToString(",")}]}"""

    /** Its words where it refused, and no answer. */
    private fun no(words: String): Nothing = throw LinkException(Failure.Remote, words)
    private fun silence(): Nothing = throw LinkException(Failure.Timeout)

    /** A computer that is asked. What it answers is what was so when it was asked, however late that comes. */
    private class Mac(var answers: (List<String>) -> String) {
        val asked = mutableListOf<String>()
        var holds: (String) -> Boolean = { false }
        var here = true
        var link = 1L
        private val held = mutableListOf<CompletableDeferred<Unit>>()

        suspend fun ask(args: Array<out String>): JSONObject {
            asked += args.joinToString(" ")
            val answer = runCatching { JSONObject(answers(args.toList())) }
            if (holds(args.joinToString(" "))) CompletableDeferred<Unit>().also { held += it }.await()
            return answer.getOrThrow()
        }

        fun count(words: String) = asked.count { it == words }
        suspend fun held(many: Int) { while (held.size < many) yield() }
        fun letGo(at: Int) = held.removeAt(at).complete(Unit)
        fun letGo() { while (held.isNotEmpty()) letGo(0) }
    }

    private fun asking(mac: Mac, test: suspend CoroutineScope.(TaskBook) -> Unit): Unit = runBlocking {
        val job = SupervisorJob()
        withTimeout(20_000) { test(TaskBook(CoroutineScope(coroutineContext + job), { mac.here }, { mac.link }, mac::ask)) }
        job.cancelAndJoin()
    }

    private fun TaskBook.name(id: String) = task(id)?.text("name")
    private fun TaskBook.isOn(id: String) = on(task(id)!!)
    private fun TaskBook.place() = place(here = true, dialing = false)

    // The list

    /** A list that was asked for first and is told last is old news. */
    @Test fun aLateListDoesNotReplaceANewerOne() {
        val mac = Mac { list(task("t1", "Old")) }
        asking(mac) { book ->
            mac.holds = { true }
            val first = async { book.fetch() }
            mac.held(1)
            mac.answers = { list(task("t1", "New")) }
            val second = async { book.fetch() }
            mac.held(2)
            assertTrue(book.asking)
            mac.letGo(1)
            assertTrue(second.await())
            assertEquals("New", book.name("t1"))
            mac.letGo()
            // It answered all the same, and what is here is newer than that.
            assertTrue(first.await())
            assertEquals("New", book.name("t1"))
            assertFalse(book.asking)
        }
    }

    /** One that did not come leaves the one before, and is said once it is more than a single answer that was lost. */
    @Test fun aListThatDoesNotComeLeavesTheOneBefore() {
        val mac = Mac { list(task("t1")) }
        asking(mac) { book ->
            assertTrue(book.fetch())
            mac.answers = { silence() }
            assertFalse(book.fetch())
            assertFalse(book.failed)
            assertEquals(5_000L, book.pause())
            assertFalse(book.fetch())
            assertTrue(book.failed)
            assertEquals(1, book.tasks?.size)
            assertEquals(PlaceState.Full, book.place())
            // Asked once more, that is said no longer, and again where it was in vain.
            mac.holds = { true }
            book.tryAgain()
            mac.held(1)
            assertFalse(book.failed)
            mac.letGo()
            while (book.asking) yield()
            yield()
            assertTrue(book.failed)
            mac.holds = { false }
            mac.answers = { list(task("t1")) }
            assertTrue(book.fetch())
            assertFalse(book.failed)
        }
    }

    /** That one connection broke says nothing of the next, and that the computer went away is no answer it did not give. */
    @Test fun aBrokenConnectionIsNotAMissingAnswer() {
        val mac = Mac { silence() }
        asking(mac) { book ->
            book.fetch()
            assertTrue(book.failed)
            mac.link = 2
            assertFalse(book.failed)
            assertEquals(PlaceState.Reading, book.place())
            mac.holds = { true }
            val gone = async { book.fetch() }
            mac.held(1)
            mac.here = false
            mac.letGo()
            assertFalse(gone.await())
            assertFalse(book.failed)
            assertEquals(2, mac.asked.size)
            // Nothing is asked of one that is not there.
            assertFalse(book.fetch())
            assertEquals(2, mac.asked.size)
        }
    }

    /** Each reason why no task is seen is told apart, and none of them is guessed from a list that is empty. */
    @Test fun whyNoTaskIsSeenIsToldApart() {
        val mac = Mac { list() }
        asking(mac) { book ->
            assertEquals(PlaceState.Reading, book.place())
            assertEquals(PlaceState.Dialing, book.place(here = false, dialing = true))
            assertEquals(PlaceState.Offline, book.place(here = false, dialing = false))
            book.fetch()
            assertEquals(PlaceState.Empty, book.place())
            // That one is away is said also where it had none.
            assertEquals(PlaceState.Offline, book.place(here = false, dialing = false))
            // Its file could not be read: that there are none is not known.
            mac.answers = { list(rest = """"unreadable":"The tasks file could not be read."""") }
            book.fetch()
            assertEquals(PlaceState.Full, book.place())
            assertTrue(book.unreadable)
            assertEquals("The tasks file could not be read.", book.warning)
            mac.answers = { list(task("t1")) }
            book.fetch()
            assertFalse(book.unreadable)
            assertNull(book.warning)
            assertEquals(PlaceState.Full, book.place())
            assertEquals(PlaceState.Full, book.place(here = false, dialing = false))
            assertEquals(PlaceState.Full, book.place(here = false, dialing = true))
        }
        val refuses = Mac { no("The tasks are locked.") }
        asking(refuses) { book ->
            book.fetch()
            assertEquals(PlaceState.Failed, book.place())
            assertEquals("The tasks are locked.", book.refused)
            assertFalse(book.failed)
        }
    }

    /** Why a Core runs none of its tasks is said over them. */
    @Test fun aClockThatDoesNotGoIsSaid() {
        val mac = Mac { list(task("t1"), rest = """"clock":false,"clockWhy":"Its clock has not started."""") }
        asking(mac) { book ->
            book.fetch()
            assertEquals("Its clock has not started.", book.warning)
            assertFalse(book.unreadable)
            mac.answers = { list(task("t1"), rest = """"clock":true,"clockWhy":""""") }
            book.fetch()
            assertNull(book.warning)
        }
    }

    /** Only the computer itself says that it is too old. One of long ago ends the stream; of one that told its tasks before, that is an answer that was lost. */
    @Test fun onlyAComputerThatSaysSoIsTooOld() {
        for (old in listOf(TaskBook.UNKNOWN, TaskBook.OLDER)) asking(Mac { no(old) }) { book ->
            assertTrue(book.able)
            book.fetch()
            assertEquals(PlaceState.Old, book.place())
            assertEquals(PlaceState.Offline, book.place(here = false, dialing = false))
            assertFalse(book.able)
            assertNull(book.refused)
            assertFalse(book.failed)
        }
        asking(Mac { throw LinkException(Failure.Ended) }) { book ->
            book.fetch()
            assertEquals(PlaceState.Old, book.place())
        }
        val mac = Mac { list(task("t1")) }
        asking(mac) { book ->
            book.fetch()
            mac.answers = { throw LinkException(Failure.Ended) }
            book.fetch()
            assertEquals(PlaceState.Full, book.place())
            assertTrue(book.able)
            // Moonship there was replaced by an older one: its tasks are nobody's to see now.
            mac.answers = { no(TaskBook.UNKNOWN) }
            book.fetch()
            assertEquals(PlaceState.Old, book.place())
            assertNull(book.tasks)
            // And by a newer one.
            mac.answers = { list() }
            book.fetch()
            assertEquals(PlaceState.Empty, book.place())
            assertTrue(book.able)
        }
    }

    /** What no answer should hold does no harm: an answer that is no list, a task without an id, one that is told twice. */
    @Test fun aStrangeAnswerDoesNoHarm() {
        val mac = Mac { """{"version":1}""" }
        asking(mac) { book ->
            assertFalse(book.fetch())
            assertTrue(book.failed)
            mac.answers = { list(task("t1", "One"), task("t1", "Two"), task(""), """"no task"""", """{"name":"Nameless"}""") }
            assertTrue(book.fetch())
            assertEquals(listOf("One"), book.tasks?.map { it.text("name") })
        }
    }

    /** A page asks again when something will have changed: soon while a run goes or an answer is missing, just after the next run's time, else once a minute. */
    @Test fun itIsAskedAgainWhenSomethingWillHaveChanged() {
        val mac = Mac { list(task("t1")) }
        asking(mac) { book ->
            // Nothing was told yet, or another page's answer is on its way.
            assertEquals(2_000L, book.pause())
            book.fetch()
            assertEquals(60_000L, book.pause())
            mac.answers = { list(task("t1", rest = """"on":true,"next":${NOW + 30}"""), task("t2", rest = """"on":true,"next":${NOW + 500}""")) }
            book.fetch()
            assertTrue("${book.pause()}", book.pause() in 30_000L..32_000L)
            // One that is off does not run then.
            mac.answers = { list(task("t1", rest = """"on":false,"next":${NOW + 30}""")) }
            book.fetch()
            assertEquals(60_000L, book.pause())
            mac.answers = { list(task("t1", rest = """"on":true,"next":${NOW + 1},"running":true""")) }
            book.fetch()
            assertEquals(10_000L, book.pause())
        }
    }

    /** Two pages that show the same tasks do not both ask for them. */
    @Test fun twoPagesSideBySideAskOnce() {
        val mac = Mac { list(task("t1")) }
        asking(mac) { book ->
            mac.holds = { true }
            val first = async { book.refresh() }
            mac.held(1)
            book.refresh()
            mac.letGo()
            first.await()
            book.refresh()
            assertEquals(1, mac.count("tasks list"))
        }
    }

    // The switch

    /** It stands as it was pressed last, however fast, and the presses between are not sent. */
    @Test fun theLastPressOfASwitchIsTheOneThatStands() {
        var on = true
        val mac = Mac { words ->
            if (words[1] == "pause") on = false
            if (words[1] == "resume") on = true
            list(task("t1", rest = """"on":$on"""))
        }
        asking(mac) { book ->
            book.fetch()
            mac.holds = { it.startsWith("tasks pause") }
            val off = async { book.turn("t1", false) }
            mac.held(1)
            assertFalse(book.isOn("t1"))
            // Pressed again and again while the first is on its way.
            for (wish in listOf(true, false, true)) assertNull(book.turn("t1", wish))
            assertTrue(book.isOn("t1"))
            mac.letGo()
            assertNull(off.await())
            assertEquals(listOf(1, 1), listOf(mac.count("tasks pause t1"), mac.count("tasks resume t1")))
            assertTrue(book.isOn("t1"))
            assertTrue(book.task("t1")!!.optBoolean("on"))
        }
    }

    /** One that was refused goes back and says why; one whose answer alone was lost was not refused. */
    @Test fun aRefusedSwitchGoesBackAndALostAnswerIsNoRefusal() {
        val mac = Mac { if (it[1] == "pause") no("Not now.") else list(task("t1")) }
        asking(mac) { book ->
            book.fetch()
            assertEquals("Not now.", book.turn("t1", false)?.words)
            assertTrue(book.isOn("t1"))
            // The computer did it, and only its answer was lost.
            mac.answers = { if (it[1] == "pause") silence() else list(task("t1", rest = """"on":false""")) }
            assertNull(book.turn("t1", false))
            assertFalse(book.isOn("t1"))
            // It did not, and cannot say so.
            mac.answers = { if (it[1] == "resume") silence() else list(task("t1", rest = """"on":false""")) }
            val lost = book.turn("t1", true)
            assertNotNull(lost)
            assertNull(lost?.words)
            assertFalse(book.isOn("t1"))
        }
    }

    /** The list that was on its way when a switch was pressed is of before that. */
    @Test fun aListOfBeforeThePressDoesNotTurnItBack() {
        val mac = Mac { if (it[1] == "pause") """{"task":${task("t1", rest = """"on":false""")}}""" else list(task("t1")) }
        asking(mac) { book ->
            book.fetch()
            mac.holds = { it == "tasks list" }
            val late = async { book.fetch() }
            mac.held(1)
            assertNull(book.turn("t1", false))
            assertFalse(book.isOn("t1"))
            mac.letGo()
            late.await()
            assertFalse(book.isOn("t1"))
        }
    }

    // Orders

    /** One task's order does not hold up another's, and is not given twice. */
    @Test fun eachTaskIsOnAnOrderOfItsOwn() {
        val mac = Mac { list(task("t1"), task("t2")) }
        asking(mac) { book ->
            book.fetch()
            mac.holds = { it == "tasks stop t1" }
            var stopped = 0
            val first = async { book.order("stop", "t1", emptyList()) { stopped++ } }
            mac.held(1)
            assertEquals("stop", book.order("t1"))
            assertNull(book.order("t2"))
            assertNull(book.order("stop", "t1", emptyList()) { stopped += 10 })
            assertNull(book.order("stop", "t2", emptyList()) { stopped += 100 })
            assertEquals(100, stopped)
            mac.letGo()
            assertNull(first.await())
            assertEquals(101, stopped)
            assertNull(book.order("t1"))
            assertEquals(listOf(1, 1), listOf(mac.count("tasks stop t1"), mac.count("tasks stop t2")))
        }
    }

    /** Run Now is not over once the computer took it: the run shows a moment after, and is waited for. */
    @Test fun aRunIsFollowedUntilItShows() {
        val before = list(task("t1", rest = """"on":true,"last":{"run":"r1","end":"done"}"""))
        val after = list(task("t1", rest = """"on":true,"running":true,"last":{"run":"r2","end":"running"}"""))
        var reads = 0
        val mac = Mac {
            when (it[1]) {
                "list" -> if (++reads > 2) after else before
                "history" -> runs("""{"run":"r1","end":"done"}""")
                else -> "{}"
            }
        }
        asking(mac) { book ->
            book.fetch()
            var taken = 0
            assertNull(book.order("run", "t1", listOf(0, 0, 0)) { taken++ })
            assertEquals(1, taken)
            assertTrue(book.task("t1")!!.optBoolean("running"))
            assertNull(book.order("t1"))
            // It is not asked for any more once it shows.
            assertEquals(3, mac.count("tasks list"))
            // The run that goes stands first, before its history has it.
            assertEquals(listOf("r2", "r1"), book.runs(book.task("t1")!!).map { it.text("run") })
        }
    }

    /** A task that ran and was over before it could be seen to run is followed no longer. */
    @Test fun aRunThatWasOverAtOnceShowsToo() {
        var reads = 0
        val mac = Mac {
            when (it[1]) {
                "list" -> list(task("t1", rest = """"on":true,"last":{"run":"r${if (++reads > 1) 2 else 1}","end":"failed"}"""))
                "history" -> runs("""{"run":"r1","end":"done"}""")
                else -> "{}"
            }
        }
        asking(mac) { book ->
            book.fetch()
            assertNull(book.order("run", "t1", listOf(0, 0, 0)))
            assertEquals(2, mac.count("tasks list"))
        }
    }

    /** An order whose answer was lost was given all the same: how things stand there tells. */
    @Test fun anOrderWhoseAnswerWasLostIsLookedUp() {
        // A copy.
        var copied = false
        val mac = Mac {
            if (it[1] == "duplicate") { copied = true; silence() }
            if (copied) list(task("t1"), task("t9", "Nightly Copy", """"on":false""")) else list(task("t1"))
        }
        asking(mac) { book ->
            book.fetch()
            var copy: JSONObject? = null
            assertNull(book.order("duplicate", "t1") { copy = it })
            assertEquals("t9", copy?.text("id"))
        }
        // One that is gone.
        var there = true
        val deletes = Mac {
            if (it[1] == "remove") { there = false; silence() }
            if (there) list(task("t1")) else list()
        }
        asking(deletes) { book ->
            book.fetch()
            var gone = 0
            assertNull(book.order("remove", "t1") { gone++ })
            assertEquals(1, gone)
            assertNull(book.task("t1"))
        }
        // One that is still there was not deleted, and neither was one the computer refused to.
        for (words in listOf(null, "It is running. Stop its run first.")) {
            val keeps = Mac { if (it[1] == "remove") { if (words == null) silence() else no(words) } else list(task("t1")) }
            asking(keeps) { book ->
                book.fetch()
                var gone = 0
                val why = book.order("remove", "t1") { gone++ }
                assertNotNull(why)
                assertEquals(words, why?.words)
                assertEquals(0, gone)
                assertNotNull(book.task("t1"))
            }
        }
    }

    /** A copy is in the list as soon as the computer has made it, for its page opens with it; what was made in a form too. */
    @Test fun aCopyIsInTheListAtOnce() {
        val copy = task("t9", "Nightly Copy", """"on":false""")
        val mac = Mac { if (it[1] == "list") list(task("t1")) else """{"version":1,"task":$copy}""" }
        asking(mac) { book ->
            book.fetch()
            mac.holds = { it == "tasks list" }
            val late = async { book.fetch() }
            mac.held(1)
            var there = false
            assertNull(book.order("duplicate", "t1") { there = book.task(it!!.text("id")) != null })
            assertTrue(there)
            // The list that was on its way meanwhile does not have it yet, and is of before.
            mac.letGo()
            late.await()
            assertEquals("Nightly Copy", book.name("t9"))
        }
        val made = Mac { if (it[1] == "list") list(task("t1")) else """{"version":1,"task":${task("t2", "Weekly")}}""" }
        asking(made) { book ->
            book.fetch()
            made.holds = { it == "tasks list" }
            assertEquals("t2", book.save(listOf("tasks", "add", "--name", "Weekly"))?.text("id"))
            assertEquals("Weekly", book.name("t2"))
        }
    }

    @Test fun aDeletedTaskIsGoneAtOnceWithItsRuns() {
        val mac = Mac { if (it[1] == "history") runs("""{"run":"r1","end":"done"}""") else if (it[1] == "remove") """{"removed":"t1"}""" else list(task("t1"), task("t2")) }
        asking(mac) { book ->
            book.fetch()
            book.fetchRuns("t1")
            mac.holds = { it == "tasks list" }
            val late = async { book.fetch() }
            mac.held(1)
            var gone = 0
            assertNull(book.order("remove", "t1") { assertNull(it); gone++ })
            assertEquals(1, gone)
            assertNull(book.task("t1"))
            assertTrue(book.histories.isEmpty())
            // A list of before does not bring it back.
            mac.letGo()
            late.await()
            assertNull(book.task("t1"))
            assertNotNull(book.task("t2"))
        }
    }

    // Its runs

    /** A history that did not come is not one without runs: the newest run is known all the same, and it is said and asked for again. */
    @Test fun aHistoryThatDoesNotComeIsSaidAndAskedForAgain() {
        val mac = Mac { if (it[1] == "history") silence() else list(task("t1", rest = """"on":true,"last":{"run":"r2","end":"done"}""")) }
        asking(mac) { book ->
            book.fetch()
            val task = book.task("t1")!!
            assertTrue(book.runsBehind(task))
            assertFalse(book.runsFailed("t1"))
            book.fetchRuns("t1")
            assertTrue(book.runsFailed("t1"))
            assertFalse("t1" in book.histories)
            assertEquals(listOf("r2"), book.runs(task).map { it.text("run") })
            // Asked again, that is said no longer.
            mac.answers = { runs("""{"run":"r2","end":"done"}""", """{"run":"r1","end":"failed"}""") }
            mac.holds = { true }
            book.tryRuns("t1")
            mac.held(1)
            assertFalse(book.runsFailed("t1"))
            mac.letGo()
            while ("t1" !in book.histories) yield()
            assertFalse(book.runsFailed("t1"))
            assertFalse(book.runsBehind(task))
            assertEquals(listOf("r2", "r1"), book.runs(task).map { it.text("run") })
            // Over the next connection it is asked anew, and not failed from the start.
            mac.holds = { false }
            mac.answers = { silence() }
            book.fetchRuns("t1")
            assertTrue(book.runsFailed("t1"))
            mac.link = 2
            assertFalse(book.runsFailed("t1"))
            // What was read stays.
            assertEquals(2, book.runs(task).size)
        }
    }

    /** The newest run is as whichever answer told it last: the list, or the history. */
    @Test fun theNewestRunIsAsItWasToldLast() {
        var end = "running"
        val mac = Mac {
            if (it[1] == "history") runs("""{"run":"r2","end":"$end","answer":"Told by the history"}""", """{"run":"r1","end":"done"}""")
            else list(task("t1", rest = """"on":true,"last":{"run":"r2","end":"$end"}"""))
        }
        asking(mac) { book ->
            book.fetch()
            book.fetchRuns("t1")
            assertEquals("Told by the history", book.runs(book.task("t1")!!).first().text("answer"))
            end = "done"
            book.fetch()
            assertTrue(book.runsBehind(book.task("t1")!!))
            assertEquals(listOf("done", "done"), book.runs(book.task("t1")!!).map { it.text("end") })
            book.fetchRuns("t1")
            assertFalse(book.runsBehind(book.task("t1")!!))
            assertEquals("Told by the history", book.runs(book.task("t1")!!).first().text("answer"))
        }
    }

    /** A history that was asked for first and is told last is old news too. */
    @Test fun aLateHistoryDoesNotReplaceANewerOne() {
        val mac = Mac { runs("""{"run":"r1","end":"running"}""") }
        asking(mac) { book ->
            mac.holds = { true }
            val first = async { book.fetchRuns("t1") }
            mac.held(1)
            mac.answers = { runs("""{"run":"r1","end":"done"}""") }
            val second = async { book.fetchRuns("t1") }
            mac.held(2)
            mac.letGo(1)
            second.await()
            mac.letGo()
            first.await()
            assertEquals("done", book.histories.getValue("t1").single().text("end"))
        }
    }

    // Its sign

    /** The one sign of a task is its run's where one goes or waits, else how its last one ended. */
    @Test fun aTaskHasTheSignOfWhatIsTrueOfItNow() {
        fun sign(rest: String) = taskSign(JSONObject(task("t1", rest = rest)))
        assertEquals(Status.Idle, sign(""""on":true"""))
        assertEquals(Status.Working, sign(""""on":true,"running":true,"last":{"run":"r1","end":"failed"}"""))
        assertEquals(Status.Question, sign(""""on":true,"running":true,"last":{"run":"r1","end":"asking"}"""))
        assertEquals(Status.Done, sign(""""on":true,"last":{"run":"r1","end":"quiet"}"""))
        assertEquals(Status.Failed, sign(""""on":false,"last":{"run":"r1","end":"paused"}"""))
        // Neither of them failed.
        assertEquals(Status.Limit, sign(""""on":true,"last":{"run":"r1","end":"stopped"}"""))
        assertEquals(Status.Limit, sign(""""on":true,"last":{"run":"r1","end":"missed"}"""))
        assertEquals(Status.Idle, sign(""""on":true,"last":{"run":"r1","end":"skipped"}"""))
        assertTrue(planStopped(JSONObject("""{"end":"stopped","why":"Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00."}""")))
        assertFalse(planStopped(JSONObject("""{"end":"failed","why":"Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00."}""")))
        assertFalse(planStopped(JSONObject("""{"end":"stopped","why":"Stopped by you."}""")))
    }

    private companion object {
        const val NOW = 1_797_000_000L
    }
}
