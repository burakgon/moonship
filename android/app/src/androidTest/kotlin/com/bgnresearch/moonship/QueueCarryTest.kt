package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** The messages that wait in a chat, held and moved among each other. No computer is needed: the test tells the chat ([ToldChat]). */
internal class QueueCarryTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat

    @Before fun moves() = motion(on = true)
    @After fun rests() = motion(on = false)

    private val words = mapOf("q1" to "Run the tests", "q2" to "Then measure how long the first picture takes on the oldest phone we have, and write it down", "q3" to "Commit it")
    private fun works(vararg queue: String) = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1)).put("queue", JSONArray(queue.toList()))

    private fun show(vararg queue: String) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer", "stop", "move")
            chat.tells(*Array(12) { said("u$it", "Question $it") }, *(words.keys + queue).map { said(it, words[it] ?: "Message $it") }.toTypedArray(), more = works(*queue))
        }
        ui.setContent { MoonTheme(settings) { InWindow(411.dp, 860.dp) { chat.Screen() } } }
        ui.waitForIdle()
        main { chat.isThere() }
        ui.waitForIdle()
    }
    private fun said(id: String, text: String) = JSONObject().put("id", id).put("kind", "user").put("text", text)

    private fun px(value: Dp) = with(ui.density) { value.toPx() }
    private fun bounds(tag: String): Rect = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot
    private fun exists(tag: String) = ui.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.TestTag, tag)).fetchSemanticsNodes().isNotEmpty()
    private fun main(run: () -> Unit) = ui.runOnUiThread(run)

    /** What of [these] is in sight, from the first on. */
    private fun inSight(these: Collection<String>) = these.filter { exists("waiting-$it") && ui.onNodeWithTag("waiting-$it").fetchSemanticsNode().stands && bounds("waiting-$it").height > 0 }
        .sortedBy { bounds("waiting-$it").top }
    private fun seen() = inSight(words.keys).joinToString(" ")
    private fun moved() = chat.heard("move").map { it.getString("id") to it.getInt("place") }

    private val finger by lazy { Finger(ui, "window") }
    private fun hold(id: String) = finger.hold(bounds("waiting-$id"))

    @Test fun oneThatWaitsIsHeldAndGoesBeforeAnother() {
        show("q1", "q2", "q3")
        assertEquals("q1 q2 q3", seen())
        val row = bounds("waiting-q3")
        hold("q3")
        // It has its menu, in which there is nothing to move it by any more.
        assertTrue(exists("waiting-copy") && !exists("waiting-up") && !exists("waiting-down"))
        finger.go(finger.at.y - px(6.dp))
        // As it lies in the hand it is a fiftieth larger, half of that at its top.
        val held = bounds("in-hand")
        assertEquals("under the finger", row.top - px(6.dp), held.top + held.height / 102, 1.5f)
        finger.go(bounds("waiting-q2").center.y - px(20.dp))
        assertFalse(exists("waiting-copy"))
        finger.pass(400)
        assertEquals("q1 q3 q2", seen())
        assertEquals(emptyList<Pair<String, Int>>(), moved())
        finger.up()
        assertFalse(exists("in-hand"))
        ui.waitUntil(3_000) { moved().isNotEmpty() }
        assertEquals(listOf("q3" to 1), moved())
        assertEquals("q1 q3 q2", seen())
        main { chat.tells(more = works("q1", "q3", "q2")) }
        ui.waitForIdle()
        assertEquals("q1 q3 q2", seen())
    }

    /** Refused, it goes back, and the foot says why. */
    @Test fun refusedItGoesBack() {
        show("q1", "q2", "q3")
        main { chat.refuses["move"] = "That message was sent." }
        hold("q1")
        finger.go(bounds("waiting-q3").bottom)
        finger.up()
        ui.waitUntil(3_000) { moved().isNotEmpty() }
        ui.waitForIdle()
        assertEquals(listOf("q1" to 2), moved())
        ui.waitUntil(3_000) { exists("chat-problem") }
        ui.waitForIdle()
        assertEquals("q1 q2 q3", seen())
    }

    /** Beyond the first and the last there is no place: it goes along a little, and stands at the end of them. */
    @Test fun itStaysAmongThoseThatWait() {
        show("q1", "q2", "q3")
        val first = bounds("waiting-q1")
        hold("q3")
        finger.go(px(60.dp))
        val held = bounds("in-hand")
        assertTrue("$held at $first", held.top > first.top - px(40.dp) && held.top < first.top)
        finger.pass(400)
        assertEquals("q3 q1 q2", seen())
        finger.up()
        ui.waitUntil(3_000) { moved().isNotEmpty() }
        assertEquals(listOf("q3" to 0), moved())
    }

    /** The first is said while the last is held: that is seen once the finger is up, and the last stands before the one it was put before. */
    @Test fun whatIsSaidMeanwhileIsSeenOnceTheFingerIsUp() {
        show("q1", "q2", "q3")
        hold("q3")
        finger.go(bounds("waiting-q2").center.y - px(20.dp))
        main { chat.tells(more = works("q2", "q3")) }
        finger.pass(400)
        assertEquals("q1 q3 q2", seen())
        finger.up()
        ui.waitUntil(3_000) { moved().isNotEmpty() }
        assertEquals(listOf("q3" to 0), moved())
        assertEquals("q3 q2", seen())
    }

    /** More wait than there is room for, and all of them are shown: the conversation goes on by itself under the one that is held, to the first of them and back to the last. */
    @Test fun amongManyTheConversationGoesOnByItself() {
        val all = Array(24) { "w$it" }
        show(*all)
        ui.onNodeWithTag("queue-all").performClick()
        ui.waitForIdle()
        fun inSight() = inSight(all.asList())
        assertEquals("w23", inSight().last())
        assertFalse("w0" in inSight())
        hold("w23")
        finger.go(bounds("chat-list").top + px(6.dp))
        finger.pass(6_000)
        assertEquals(listOf("w23", "w0", "w1"), inSight().take(3))
        assertEquals("under the finger, as far as the first of them lets it", bounds("waiting-w0").top, bounds("in-hand").bottom, px(24.dp))
        finger.up()
        ui.waitUntil(3_000) { moved().isNotEmpty() }
        assertEquals(listOf("w23" to 0), moved())
        assertEquals(listOf("w23", "w0", "w1"), inSight().take(3))
        main { chat.tells(more = works("w23", *all.dropLast(1).toTypedArray())) }
        ui.waitForIdle()
        assertEquals("nothing moves as the chat has it there", listOf("w23", "w0", "w1"), inSight().take(3))
        hold("w23")
        finger.go(bounds("chat-list").bottom - px(6.dp))
        finger.pass(6_000)
        assertEquals(listOf("w22", "w23"), inSight().takeLast(2))
        finger.up()
        ui.waitUntil(3_000) { moved().size == 2 }
        assertEquals("w23" to 23, moved().last())
    }

    @Test fun oneAloneGivesWayALittle() {
        show("q1")
        val row = bounds("waiting-q1")
        hold("q1")
        assertTrue(exists("waiting-copy"))
        finger.go(finger.at.y - px(200.dp))
        val far = row.top - (bounds("in-hand").top + px(6.dp))
        assertTrue("$far", far > px(10.dp) && far < px(48.dp))
        finger.up()
        assertFalse(exists("in-hand"))
        assertEquals(row, bounds("waiting-q1"))
        assertEquals(emptyList<Pair<String, Int>>(), moved())
    }

    @Test fun talkBackMovesOneByItsActions() {
        show("q1", "q2", "q3")
        fun actions(id: String) = ui.onNodeWithTag("waiting-$id").fetchSemanticsNode().config.getOrNull(SemanticsActions.CustomActions).orEmpty()
        val (up, down) = listOf(R.string.queue_up, R.string.queue_down).map(ui.activity::getString)
        assertEquals(listOf(listOf(down), listOf(up, down), listOf(up)), listOf("q1", "q2", "q3").map { id -> actions(id).map { it.label } })
        main { assertTrue(actions("q2").first { it.label == up }.action()) }
        ui.waitUntil(3_000) { moved().isNotEmpty() }
        assertEquals(listOf("q2" to 0), moved())
    }
}
