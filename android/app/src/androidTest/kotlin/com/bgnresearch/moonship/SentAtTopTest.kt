package com.bgnresearch.moonship

import android.content.Context
import android.os.ParcelFileDescriptor
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import androidx.test.platform.app.InstrumentationRegistry
import kotlin.math.abs
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What one says goes to the top of the conversation, and the answer is read from its beginning. No computer and no sign-in is needed. */
internal class SentAtTopTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private lateinit var chat: ToldChat
    private var high by mutableStateOf(800.dp)
    private var width by mutableStateOf(411.dp)
    private var drawn by mutableStateOf(true)
    private var at = 0
    private val works = JSONObject().put("phase", "working")

    private fun item(id: String, kind: String, turn: String? = null) = JSONObject().put("id", id).put("kind", kind).put("at", ++at).putOpt("turn", turn)
    private fun said(id: String, text: String, state: String = "sent") = item(id, "user").put("text", text).put("state", state)
    private fun turn(id: String, end: String? = null) = item(id, "turn").put("began", 5).apply { if (end != null) put("ms", 9_000).put("end", end) }
    private fun words(id: String, turn: String, text: String) = item(id, "text", turn).put("text", text)
    private fun lines(from: Int, to: Int) = (from..to).joinToString("\n\n") { "Line $it of the answer." }

    /** A conversation of [turns] turns that are over, each with an answer of ten lines. */
    private fun draw(turns: Int = 6, before: ToldChat.() -> Unit = {}) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread {
            chat = ToldChat(ui.activity).apply {
                val all = (1..turns).flatMap { listOf(said("q$it", "Question $it"), turn("o$it", "done"), words("a$it", "o$it", (1..10).joinToString("\n\n") { n -> "Older $it, line $n." })) }
                if (all.isNotEmpty()) tells(*all.toTypedArray())
                before()
                isReady()
            }
        }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(width, high) { if (drawn) chat.Screen() } } } }
        shown()
    }
    private fun shown() {
        ui.runOnUiThread { drawn = true }
        ui.waitForIdle()
        ui.runOnUiThread { chat.returns() }
        ui.waitForIdle()
    }
    private fun away() { ui.runOnUiThread { drawn = false }; ui.waitForIdle() }

    /** Somebody says it here: the key it goes with, by which its computer tells it. */
    private fun press(text: String): String {
        var key = ""
        ui.runOnUiThread {
            chat.room.writing.say(text, now = true)
            key = chat.room.writing.outbox.last().key
        }
        ui.waitForIdle()
        return key
    }
    /** The chat has it a moment later, or [late] milliseconds after: it waits, or begins a turn. */
    private fun says(id: String, text: String, waits: Boolean = false, late: Long = 0) {
        val key = press(text)
        if (late > 0) Thread.sleep(late)
        if (waits) tells(said(id, text, "waiting").put("key", key), more = JSONObject().put("phase", "working").put("queue", org.json.JSONArray(listOf(id))))
        else tells(said(id, text).put("key", key), turn("t$id"), more = works)
    }
    private fun tells(vararg items: JSONObject, more: JSONObject = JSONObject()) { ui.runOnUiThread { chat.tells(*items, more = more) }; ui.waitForIdle() }
    private fun grows(id: String, text: String) { ui.runOnUiThread { chat.grows(id, text) }; ui.waitForIdle() }
    private fun finger(does: TouchInjectionScope.() -> Unit) { ui.onNodeWithTag("chat-list").performTouchInput(does); ui.waitForIdle() }

    /** How far under the upper edge of the list a message stands. */
    private fun down(id: String): Float {
        val list = ui.onNodeWithTag("chat-list").fetchSemanticsNode()
        val own = ui.onNodeWithTag("said-$id").fetchSemanticsNode()
        return own.positionInRoot.y - list.positionInRoot.y
    }
    private val top get() = with(ui.density) { 12.dp.toPx() }
    /** What is over the words of a message in its own row. */
    private var over = 0f
    private fun isAtTop(id: String, what: String) {
        val now = down(id)
        assertTrue("$what: $id stands $now under the edge, and its row begins $top under it", now >= top - 2 && now <= top + with(ui.density) { 40.dp.toPx() })
        if (over == 0f) over = now
        assertTrue("$what: it was at $over and is at $now", abs(now - over) <= 1.5f)
    }
    private fun wayToEnd() = ui.onAllNodesWithTag("chat-end").fetchSemanticsNodes().isNotEmpty()
    /** The text in sight. */
    private fun inSight(text: String): Boolean {
        val list = ui.onNodeWithTag("chat-list").fetchSemanticsNode().boundsInRoot
        return ui.onAllNodes(hasAnyAncestor(hasTestTag("chat-list")), useUnmergedTree = true).fetchSemanticsNodes().any { node ->
            node.config.getOrNull(SemanticsProperties.Text)?.any { text in it.text } == true && node.boundsInRoot.let { it.height > 0 && it.top < list.bottom && it.bottom > list.top }
        }
    }

    @Test fun whatOneSaysGoesToTheTopAndTheAnswerFillsWhatIsUnderIt() {
        draw()
        says("m1", "And the timer?")
        isAtTop("m1", "said")
        assertFalse("nothing leads to an end that is in sight", wayToEnd())
        tells(words("w1", "tm1", lines(1, 3)).put("open", true), more = works)
        isAtTop("m1", "the answer began")
        for (n in 4..8) { grows("w1", "\n\nLine $n of the answer."); isAtTop("m1", "line $n came") }
        assertTrue(inSight("Line 8 of the answer.") && !wayToEnd())
        // It goes on under the edge: what is read stays.
        for (n in 9..60) grows("w1", "\n\nLine $n of the answer.")
        isAtTop("m1", "it is longer than the list")
        assertTrue("its beginning is in sight, its end is not", inSight("Line 1 of the answer.") && !inSight("Line 60 of the answer."))
        assertTrue("a button leads there", wayToEnd())
        // The button leads to the end, and that is followed again.
        ui.onNodeWithTag("chat-end").performClick()
        ui.waitForIdle()
        assertTrue(inSight("Line 60 of the answer.") && !wayToEnd())
        for (n in 61..70) grows("w1", "\n\nLine $n of the answer.")
        assertTrue("it is followed", inSight("Line 70 of the answer."))
    }

    @Test fun aTurnThatFoldsLeavesTheMessageWhereItIsAndItsAnswerUnderThat() {
        draw()
        says("m1", "Look for it")
        for (n in 1..30) tells(item("s$n", "step", "tm1").put("verb", "run").put("title", "Ran").put("what", "cargo test part_$n").put("state", "done").put("exit", 0), more = works)
        isAtTop("m1", "it worked")
        tells(words("w1", "tm1", lines(1, 5)), turn("tm1", "done"))
        isAtTop("m1", "it is over")
        assertTrue("the answer is there from its beginning to its end", inSight("Line 1 of the answer.") && inSight("Line 5 of the answer."))
        assertFalse(wayToEnd())
        // The next one goes there in its place.
        says("m2", "And then?")
        isAtTop("m2", "the next one")
        tells(words("w2", "tm2", lines(1, 60)), turn("tm2", "done"))
        isAtTop("m2", "answered at once")
        assertTrue(inSight("Line 1 of the answer.") && !inSight("Line 60 of the answer.") && wayToEnd())
    }

    @Test fun whoMovesTheListKeepsWhatTheyReadAndComesToTheEndWithoutBeingCarriedOn() {
        draw()
        says("m1", "And the timer?")
        tells(words("w1", "tm1", lines(1, 40)).put("open", true), more = works)
        isAtTop("m1", "said")
        finger { down(center); moveBy(Offset(0f, viewConfiguration.touchSlop)); repeat(5) { moveBy(Offset(0f, 40f), 40) }; advanceEventTime(400); up() }
        val now = down("m1")
        assertTrue("it went with the finger: $now", now > over + 150)
        for (n in 41..50) grows("w1", "\n\nLine $n of the answer.")
        tells(item("s1", "step", "tm1").put("verb", "run").put("title", "Ran").put("what", "cargo test").put("state", "doing"), more = works)
        assertEquals("what is read stays", now, down("m1"), 2f)
        // To the end by hand: what comes then goes on under it.
        repeat(12) { finger { down(center); repeat(6) { moveBy(Offset(0f, -height / 14f), 16) }; advanceEventTime(300); up() } }
        assertFalse("it is at its end", wayToEnd())
        for (n in 1..12) tells(words("x$n", "tm1", "More $n"), more = works)
        assertTrue("it is not carried on before the answer is over", wayToEnd() && !inSight("More 12"))
    }

    @Test fun whatWaitsForItsTurnIsSeenAtTheEnd() {
        draw()
        says("m1", "And the timer?")
        tells(words("w1", "tm1", lines(1, 60)).put("open", true), more = works)
        isAtTop("m1", "said")
        says("m2", "And the clock?", waits = true)
        assertTrue("it is at the end, over the field", inSight("And the clock?") && inSight("Line 60 of the answer."))
        for (n in 61..70) grows("w1", "\n\nLine $n of the answer.")
        assertTrue("which is followed as before", inSight("Line 70 of the answer.") && inSight("And the clock?"))
    }

    @Test fun oneThatWaitedGoesThereAsItIsSentNowAndNotAsItGoesByItself() {
        draw()
        says("m1", "And the timer?")
        tells(words("w1", "tm1", lines(1, 60)).put("open", true), more = works)
        says("m2", "And the clock?", waits = true)
        // Its turn comes, and it goes by itself.
        tells(turn("tm1", "done"), said("m2", "And the clock?"), turn("tm2"), words("w2", "tm2", lines(1, 60)).put("open", true), more = works)
        assertTrue("its answer is followed", inSight("Line 60 of the answer.") && !wayToEnd())
        val waits = said("m3", "And the bell?", "waiting")
        ui.runOnUiThread { chat.tells(waits, more = JSONObject().put("phase", "working").put("goes", true).put("queue", org.json.JSONArray(listOf("m3")))) }
        ui.waitForIdle()
        ui.runOnUiThread { chat.room.taken.now(listOf(checkNotNull(chat.room.line.item("m3")))) }
        ui.waitForIdle()
        tells(said("m3", "And the bell?").put("turn", "tm2"), more = works)
        isAtTop("m3", "sent now")
    }

    /** A photo over a phone's own network, or a connection that comes back first: it is known by its key, however long it took. */
    @Test fun whatIsLongOnItsWayGoesThereAsItComes() {
        draw()
        says("m1", "This is the timer", late = ChatTop.COMES + 200)
        isAtTop("m1", "it came")
        tells(words("w1", "tm1", lines(1, 60)).put("open", true), more = works)
        isAtTop("m1", "its answer is longer than the list")
        assertTrue("which is read from its beginning", inSight("Line 1 of the answer.") && !inSight("Line 60 of the answer."))
    }

    /** On a phone on its side, or in large type, a message is soon as high as the list: so much of it goes over the edge that what answers it begins in the upper half. */
    @Test fun theAnswerToAMessageAsHighAsTheListIsInSight() {
        high = 380.dp
        draw()
        says("m1", (1..12).joinToString("\n") { "$it. The timer stands where it is." })
        fun foot(what: String) {
            val list = ui.onNodeWithTag("chat-list").fetchSemanticsNode()
            val own = ui.onNodeWithTag("said-m1").fetchSemanticsNode()
            assertTrue("$what: ${own.size.height} of ${list.size.height}: it is a high one", own.size.height > list.size.height * .7f)
            val foot = own.positionInRoot.y + own.size.height - list.positionInRoot.y
            assertTrue("$what: its foot is at $foot of ${list.size.height}", foot > list.size.height * .3f && foot < list.size.height * .6f)
        }
        foot("said")
        tells(words("w1", "tm1", lines(1, 2)).put("open", true), more = works)
        assertTrue("its answer is seen to begin", inSight("Line 1 of the answer."))
        for (n in 3..30) grows("w1", "\n\nLine $n of the answer.")
        foot("it is answered")
        assertTrue("which stays there", inSight("Line 1 of the answer.") && !inSight("Line 30 of the answer."))
        tells(words("w1", "tm1", lines(1, 2)), turn("tm1", "done"))
        foot("it is over")
        assertTrue(inSight("Line 1 of the answer.") && inSight("Line 2 of the answer."))
        // There is more room, as the keyboard goes: then it stands at the top as any other.
        ui.runOnUiThread { high = 800.dp }; ui.waitForIdle()
        isAtTop("m1", "the list is higher")
    }

    /** As its agent writes its last words, another message comes: it is read once that turn is over, and the next one answers it. */
    @Test fun oneThatIsReadAfterTheTurnItWasSaidIntoStandsThereUntilTheNextAnswersIt() {
        draw()
        val before = at
        fun turnBefore(end: String? = null) = turn("tm1", end).put("at", before + 2)
        fun wordsBefore() = words("w1", "tm1", lines(1, 60)).put("at", before + 3)
        tells(said("m1", "And the timer?").put("at", before + 1), turnBefore(), wordsBefore().put("open", true), more = works)
        val key = press("And the clock?")
        tells(said("m2", "And the clock?").put("key", key).put("turn", "tm1").put("unread", true), more = works)
        isAtTop("m2", "said")
        // That turn is over, and nothing works for a moment.
        tells(turnBefore("done"), wordsBefore())
        isAtTop("m2", "the turn before is over")
        tells(said("m2", "And the clock?").put("key", key), turn("tm2"), more = works)
        isAtTop("m2", "it is read")
        tells(words("w2", "tm2", (1..60).joinToString("\n\n") { "Tick $it of the clock." }).put("open", true), more = works)
        isAtTop("m2", "it is answered")
        assertTrue("from its beginning", inSight("Tick 1 of the clock.") && !inSight("Tick 60 of the clock."))
    }

    /** Between the press and the moment the chat has it, somebody goes up to what was said before. */
    @Test fun whoReadsElsewhereByThenIsLeftThere() {
        draw()
        val key = press("And the timer?")
        finger { down(center); moveBy(Offset(0f, viewConfiguration.touchSlop)); repeat(8) { moveBy(Offset(0f, 60f), 40) }; advanceEventTime(400); up() }
        val there = down("q6")
        tells(said("m1", "And the timer?").put("key", key), turn("tm1"), words("w1", "tm1", lines(1, 20)), more = works)
        assertEquals("it stays", there, down("q6"), 2f)
        assertTrue(wayToEnd())
    }

    @Test fun itStaysThereAsTheListTakesAnotherHeightOrWidthAndForWhoComesBack() {
        draw()
        says("m1", "And the timer?")
        tells(words("w1", "tm1", lines(1, 4)), more = works)
        isAtTop("m1", "said")
        ui.runOnUiThread { high = 520.dp }; ui.waitForIdle()
        isAtTop("m1", "the keyboard came")
        ui.runOnUiThread { high = 800.dp }; ui.waitForIdle()
        isAtTop("m1", "and went")
        ui.runOnUiThread { width = 340.dp }; ui.waitForIdle()
        isAtTop("m1", "narrow")
        ui.runOnUiThread { width = 411.dp }; ui.waitForIdle()
        away()
        ui.runOnUiThread { chat.tells(words("w2", "tm1", lines(5, 8)), more = works) }
        shown()
        isAtTop("m1", "come back to")
        assertTrue(inSight("Line 8 of the answer.") && !wayToEnd())
    }

    @Test fun theFirstMessageOfAConversationStandsAtItsTop() {
        draw(turns = 0)
        says("m1", "Begin with the timer")
        isAtTop("m1", "the first one")
        tells(words("w1", "tm1", lines(1, 4)), turn("tm1", "done"))
        isAtTop("m1", "answered")
    }

    /** Its way, picture by picture, on a phone that moves things. */
    @Test fun itGoesThereOnAWayThatIsSeenAlsoAsItsAnswerBegins() {
        val scale = shell("settings get global animator_duration_scale")
        shell("settings put global animator_duration_scale 1")
        try {
            draw()
            val key = press("And the timer?")
            ui.mainClock.autoAdvance = false
            ui.runOnUiThread { chat.tells(said("m1", "And the timer?").put("key", key), turn("tm1"), more = works) }
            val way = ArrayList<Float>()
            for (n in 0 until 60) {
                if (n == 14) ui.runOnUiThread { chat.tells(words("w1", "tm1", lines(1, 3)), more = works) }
                ui.mainClock.advanceTimeByFrame()
                if (ui.onAllNodesWithTag("said-m1").fetchSemanticsNodes().isNotEmpty()) way += down("m1")
            }
            ui.mainClock.autoAdvance = true
            isAtTop("m1", "at last")
            assertTrue("it sets off where it was said: $way", way.first() > 1_000)
            assertTrue("it never goes back: $way", way.zipWithNext().all { (one, next) -> next <= one + 1 })
            val takes = way.indexOfFirst { it <= over + 1 } * 16
            assertTrue("in $takes ms: $way", takes in 200..560)
        } finally { shell("settings put global animator_duration_scale ${scale.toFloatOrNull() ?: 1}") }
    }

    /** A finger that comes stops it where it is. */
    @Test fun aFingerStopsItOnItsWay() {
        val scale = shell("settings get global animator_duration_scale")
        shell("settings put global animator_duration_scale 1")
        try {
            draw()
            val key = press("And the timer?")
            ui.mainClock.autoAdvance = false
            ui.runOnUiThread { chat.tells(said("m1", "And the timer?").put("key", key), turn("tm1"), more = works) }
            repeat(9) { ui.mainClock.advanceTimeByFrame() }
            ui.onNodeWithTag("chat-list").performTouchInput { down(center) }
            repeat(3) { ui.mainClock.advanceTimeByFrame() }
            val there = down("m1")
            repeat(40) { ui.mainClock.advanceTimeByFrame() }
            ui.mainClock.autoAdvance = true
            ui.onNodeWithTag("chat-list").performTouchInput { up() }
            ui.waitForIdle()
            assertTrue("it was on its way: $there", there > top + 100)
            assertEquals("it stays there", there, down("m1"), 2f)
        } finally { shell("settings put global animator_duration_scale ${scale.toFloatOrNull() ?: 1}") }
    }

    private fun shell(command: String) = ParcelFileDescriptor.AutoCloseInputStream(InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand(command))
        .use { it.readBytes().decodeToString().trim() }

    @Test fun aChatOpensAtItsEndOrWhereItsPersonChoseAtWhatTheySaidLast() {
        val file = ui.activity.getSharedPreferences("appearance", Context.MODE_PRIVATE)
        file.edit(commit = true) { putString("chatOpens", "said") }
        try {
            draw(before = {
                tells(said("m1", "And the timer?"), turn("tm1", "done"), words("w1", "tm1", lines(1, 60)))
                // What a scheduled task says is none of theirs.
                tells(said("m2", "Every morning").put("task", JSONObject().put("id", "t").put("name", "Morning")), turn("tm2", "done"), words("w2", "tm2", "Nothing new."))
            })
            isAtTop("m1", "opened")
            assertTrue(inSight("Line 1 of the answer.") && wayToEnd())
        } finally { file.edit(commit = true) { remove("chatOpens") } }
    }

    /** Nobody but a scheduled task wrote there: it is not read back without an end for a message of one's own, and one that comes much later from another device moves nothing. */
    @Test fun aConversationWithoutAMessageOfOnesOwnIsNotReadBackWithoutAnEnd() {
        val file = ui.activity.getSharedPreferences("appearance", Context.MODE_PRIVATE)
        file.edit(commit = true) { putString("chatOpens", "said") }
        try {
            fun daily(n: Int, at: Double) = listOf(
                JSONObject().put("id", "d$n").put("kind", "user").put("at", at).put("text", "Look at the notes").put("state", "sent").put("task", JSONObject().put("id", "t").put("name", "Morning")),
                JSONObject().put("id", "e$n").put("kind", "turn").put("at", at + .1).put("began", 5).put("ms", 9_000).put("end", "done"),
                JSONObject().put("id", "f$n").put("kind", "text").put("turn", "e$n").put("at", at + .2).put("text", (1..6).joinToString("\n\n") { "Day $n, line $it." }))
            draw(turns = 0) {
                tells(*(1..8).flatMap { daily(it, it.toDouble()) }.toTypedArray())
                tellsPart(JSONObject().put("from", 1).put("more", true))
                var before = 0
                knows["page"] = { before--; JSONObject().put("items", org.json.JSONArray(daily(before, before.toDouble()))).put("more", true) }
                returns()
            }
            ui.waitForIdle()
            val pages = ui.runOnUiThread { chat.heard("page").size }
            assertTrue("$pages pages were read for one", pages <= 16)
            assertTrue("it stands at its end", inSight("Day 8, line 6.") && !wayToEnd())
            // Typed at the desk.
            tells(JSONObject().put("id", "m1").put("kind", "user").put("at", 20).put("text", "And the timer?").put("state", "sent"), turn("tm1", "done").put("at", 21), words("w1", "tm1", lines(1, 60)).put("at", 22))
            assertTrue("whose end is followed", inSight("Line 60 of the answer.") && !wayToEnd())
        } finally { file.edit(commit = true) { remove("chatOpens") } }
    }

    @After fun left() { ui.activity.getSharedPreferences("appearance", Context.MODE_PRIVATE).edit(commit = true) { remove("chatOpens") } }
}
