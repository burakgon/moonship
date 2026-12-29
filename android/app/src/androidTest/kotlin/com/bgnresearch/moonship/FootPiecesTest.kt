package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.requestFocus
import androidx.compose.ui.test.swipe
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.BodyAndFoot
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.StepLine
import com.bgnresearch.moonship.kit.Type
import kotlin.math.abs
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The pieces of a chat's foot by themselves: the conversation over a foot that grows, the pill, and what the kit's pieces do for it. No
 * computer and no sign-in is needed. */
internal class FootPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private fun draw(scale: Float = 1f, content: @Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        ui.setContent {
            MoonTheme(settings) {
                CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, scale)) { content() }
            }
        }
        ui.waitForIdle()
    }

    private fun bounds(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot
    private fun px(value: Dp) = with(ui.density) { value.toPx() }

    @Test fun theConversationsEndStandsOverTheFootAndLinesThatAreReadStayWhereTheyAre() {
        val list = LazyListState()
        var follows by mutableStateOf(true)
        var high by mutableIntStateOf(56)
        draw {
            Box(Modifier.width(360.dp).height(500.dp)) {
                OverFoot(list, { follows }, Modifier.fillMaxSize(), { Box(Modifier.fillMaxWidth().height(high.dp).testTag("foot")) }) {
                    LazyColumn(Modifier.fillMaxSize(), list, reverseLayout = true) { items(40) { Box(Modifier.fillMaxWidth().height(60.dp).testTag("line-$it")) } }
                }
            }
        }
        fun end() = assertEquals(bounds("foot").top, bounds("line-0").bottom, 1f)
        end()
        for (more in listOf(120, 56, 240)) { high = more; ui.waitForIdle(); end() }
        // Somebody scrolled up: whatever the foot does now, the lines they read do not move.
        high = 56
        follows = false
        ui.runOnUiThread { list.requestScrollToItem(9, px(20.dp).toInt()) }
        ui.waitForIdle()
        val at = bounds("line-12").top
        for (more in listOf(104, 152, 240, 56)) {
            high = more
            ui.waitForIdle()
            assertEquals("with a foot of $more", at, bounds("line-12").top, 1f)
        }
    }

    /** Whatever comes and goes round the words and wherever the controls stand for them, the field is the same one and keeps the keyboard; all of
     * it is inside the pill. */
    @Test fun theFieldStaysTheSameWhereverItsControlsStand() {
        val field = TextFieldState()
        var wide by mutableIntStateOf(300)
        var files by mutableStateOf(false)
        var high by mutableIntStateOf(400)
        var full by mutableStateOf(false)
        draw {
            ChatPill(field, Modifier.width(wide.dp).heightIn(max = high.dp).testTag("pill"), full = full, corner = { PillCorner(full) { full = !full } }, files = { if (files) Box(Modifier.fillMaxWidth().height(52.dp).testTag("files")) },
                add = { Box(Modifier.width(Measure.target).height(Measure.target).testTag("add")) }, who = { Box(Modifier.width(Measure.target).height(Measure.target).testTag("who")) },
                act = { Box(Modifier.width(Measure.target).height(Measure.target).testTag("act")) }) {
                BasicTextField(field, Modifier.fillMaxWidth().testTag("words"), textStyle = Type.body, lineLimits = TextFieldLineLimits.MultiLine(1))
            }
        }
        ui.onNodeWithTag("words").requestFocus()
        val texts = listOf("", "One line", "Words that are longer than what stands beside the controls", "And so many of them that no pill of this width " +
            "shows them all beside its controls, so these stand under the words, where they take no line of them away, however long it all becomes, for it scrolls " +
            "from five lines on and the rest of what was written is a turn of the finger away.")
        for (width in listOf(300, 460, 260)) for (with in listOf(false, true)) for (text in texts) {
            ui.runOnUiThread { wide = width; files = with; field.setTextAndPlaceCursorAtEnd(text) }
            ui.waitForIdle()
            val case = "“${text.take(12)}” in $width dp" + if (with) " with files" else ""
            ui.onNodeWithTag("words").assertIsFocused()
            val pill = bounds("pill")
            for (tag in listOf("words", "add", "act")) {
                val at = bounds(tag)
                assertTrue("$case: $tag $at in $pill", at.left >= pill.left - 1 && at.right <= pill.right + 1 && at.top >= pill.top - 1 && at.bottom <= pill.bottom + 1)
            }
            assertTrue("$case: the controls are under the words", bounds("words").bottom <= bounds("act").bottom - px(20.dp) && bounds("who").left >= bounds("add").right - 1)
            assertEquals("$case: a corner for more than two lines", text.length > 200, ui.onAllNodesWithTag("chat-field-full").fetchSemanticsNodes().any { it.layoutInfo.isPlaced })
            assertEquals("$case: the button is at the end", pill.right, bounds("act").right, 1f)
            if (with) assertTrue("$case: the files are over the words", bounds("files").bottom <= bounds("words").top + px(1.dp))
        }
        // All of the height, by the corner, and back.
        ui.runOnUiThread { files = false; wide = 300 }
        ui.waitForIdle()
        val low = bounds("pill").height
        ui.onNodeWithTag("chat-field-full").performClick()
        ui.waitForIdle()
        assertEquals("all of the height", px(400.dp), bounds("pill").height, 2f)
        assertEquals("the controls are at the foot of it", bounds("pill").bottom, bounds("act").bottom, 1f)
        ui.onNodeWithTag("words").assertIsFocused()
        ui.onNodeWithTag("chat-field-full").performClick()
        ui.waitForIdle()
        assertEquals("and back", low, bounds("pill").height, 1f)
        // A room too low for two rows: the controls stand beside the words, whole.
        ui.runOnUiThread { high = 56 }
        ui.waitForIdle()
        assertTrue("in one row", bounds("pill").height <= px(57.dp) && bounds("act").height >= px(Measure.target) - 1)
        assertEquals("beside the words", bounds("add").right, bounds("words").left, 1f)
        assertTrue("and who answers has no place", ui.onAllNodesWithTag("who").fetchSemanticsNodes().none { it.layoutInfo.isPlaced })
        ui.onNodeWithTag("words").assertIsFocused()
    }

    @Test fun eachAnswerOfAPairCanHaveANameOfItsOwn() {
        val said = mutableListOf<String>()
        draw {
            Column {
                AnswerPair("Send Now", "Queue", { said += "now" }, { said += "queue" }, plainTag = "send-now", mainTag = "queue")
                AnswerPair("Skip", "Answer", { said += "skip" }, { said += "answer" }, tag = "asks")
            }
        }
        for (tag in listOf("send-now", "queue", "asks-plain", "asks-main")) ui.onNodeWithTag(tag).performClick()
        assertEquals(listOf("now", "queue", "skip", "answer"), said)
    }

    /** One of those that work beside it asks: the line says so, and not that all of it goes on. */
    @Test fun aHelperThatAsksIsSaidInTheLineOfWhatGoesOn() {
        var asks by mutableStateOf(false)
        draw { StepLine("Compare both builds", tag = "step", count = "2/4", detail = if (asks) "Asks you" else "1 agent · 4 min", asks = asks) {} }
        fun says() = ui.onNodeWithTag("step").fetchSemanticsNode().config.let { all ->
            (all.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text } + all.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
                listOfNotNull(all.getOrNull(SemanticsProperties.StateDescription))).joinToString(" ")
        }
        assertTrue(says(), "Compare both builds" in says() && "1 agent" in says())
        asks = true
        ui.waitForIdle()
        assertTrue(says(), "Asks you" in says() && "Compare both builds" in says() && ui.activity.getString(R.string.kit_working) !in says())
    }

    /** The round way back to a conversation's end lies over its words: on the ground of every theme it has a ground and an edge of its own, and
     * all of what a finger needs takes the press. */
    @Test fun theWayToTheEndIsSeenOnTheGroundOfEveryTheme() {
        var theme by mutableStateOf(day)
        var pressed = 0
        draw {
            CompositionLocalProvider(LocalInk provides theme) {
                Box(Modifier.size(80.dp).background(chatGround()).testTag("ground"), contentAlignment = Alignment.Center) { ToEnd { pressed++ } }
            }
        }
        for ((name, one) in listOf("light" to day, "dark" to night, "OLED" to black)) {
            ui.runOnUiThread { theme = one }
            ui.waitForIdle()
            val image = ui.onNodeWithTag("ground").captureToImage().toPixelMap()
            val middle = image.height / 2
            fun left(of: Dp) = image[(image.width / 2 - px(of)).toInt(), middle]
            fun apart(a: Color, b: Color) = maxOf(abs(a.red - b.red), abs(a.green - b.green), abs(a.blue - b.blue))
            // Beside it, on its edge, and between that and its sign.
            val ground = left(39.dp)
            val edge = left(18.5.dp)
            val own = left(15.dp)
            assertTrue("$name: $own on $ground", apart(own, ground) > .08f)
            assertTrue("$name: $edge round $own on $ground", apart(edge, own) > .03f && apart(edge, ground) > apart(own, ground))
        }
        assertEquals(px(Measure.target), bounds("chat-end").width, 1f)
        ui.onNodeWithTag("chat-end").performTouchInput { click(Offset(3f, center.y)) }
        assertEquals(1, pressed)
    }

    /** It never lies over what waits at the conversation's end and can be pressed there: with that in sight one is as good as at the end. */
    @Test fun theWayToTheEndGivesWayToWhatWaitsThere() {
        lateinit var chat: ToldChat
        fun mine(id: String, text: String) = JSONObject().put("id", id).put("kind", "user").put("text", text)
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer", "stop", "move")
            chat.tells(*Array(30) { mine("u$it", "Question $it") }, mine("q1", "Run the tests"), mine("q2", "Then measure it"),
                more = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1)).put("queue", JSONArray(listOf("q1", "q2"))))
        }
        draw { InWindow(360.dp, 560.dp, 2f) { chat.Screen() } }
        ui.onNodeWithTag("queue-send-all").assertExists()
        fun up(by: Dp) {
            ui.onNodeWithTag("chat-list").performTouchInput { swipe(Offset(centerX, 20f), Offset(centerX, 20f + px(by)), 600) }
            ui.waitForIdle()
        }
        up(110.dp)
        ui.onNodeWithTag("chat-queue-list", useUnmergedTree = true).assertExists()
        ui.onNodeWithTag("chat-end").assertDoesNotExist()
        repeat(6) { up(200.dp) }
        ui.onNodeWithTag("chat-queue-list", useUnmergedTree = true).assertDoesNotExist()
        ui.onNodeWithTag("chat-end").assertExists()
    }

    // A window with little height.

    private fun whole(tag: String) = ui.whole(tag)

    /** On a phone on its side what stands over the field has what the head, the field and the system's bar leave of the window: none of them covers
     * another, a card's answers are whole and in sight, and what they answer scrolls. */
    @Test fun inAWindow360HighACardsAnswersTheFieldAndTheSystemsBarDoNotMeet() {
        lateinit var chat: ToldChat
        ui.runOnUiThread { chat = ToldChat(ui.activity, "queue", "steer", "stop") }
        // The bars of the emulator the app is looked at on, which are high; the head is one line there.
        draw { InWindow(840.dp, 360.dp) { chat.Page(over = 100.dp, under = 24.dp) } }
        val cards = listOf(
            question("c1", "Keep its last frame", "Drop its frame", "Ask each time") to listOf("question-skip", "question-answer"),
            approval("a1", 40, standing("always", "Always allow cp in this chat")) to listOf("deny-a1", "allow-main-a1", "standing-always"),
        )
        for ((card, answers) in cards) {
            ui.runOnUiThread { chat.asks(card) }
            ui.waitForIdle()
            val field = whole("chat-composer")
            val asked = whole(if (answers.size == 2) "question-c1" else "allow-a1")
            for (answer in answers) {
                val at = whole(answer)
                assertTrue("$answer $at in its card $asked", at.top >= asked.top && at.bottom <= asked.bottom + 1)
            }
            assertTrue("the card $asked is over the field $field", asked.bottom <= field.top + 1)
            assertTrue("the field $field is over the system's bar", field.bottom <= whole("under").top + 1)
            assertTrue("the card $asked is under the head", asked.top >= whole("over").bottom - 1)
        }
        // What is asked goes on under the edge of the card, which says so.
        ui.onNodeWithTag("allow-more-a1").assertExists()
        // A card takes no press in its first moment.
        Thread.sleep(500)
        ui.onNodeWithTag("deny-a1").performClick()
        ui.waitUntil(3_000) { chat.heard("answer").isNotEmpty() }
        assertEquals("deny", chat.heard("answer").single().getString("choice"))
    }

    /** A command is no reason for a no, also where its agent has not told yet which it has: it waits its turn, and the approval stands. */
    @Test fun aCommandSentUnderAnApprovalBeforeTheAgentsOwnAreKnownWaitsItsTurn() {
        lateinit var chat: ToldChat
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer", "stop")
            chat.waits += "commands"
            chat.asks(approval("a1", 1))
        }
        draw { InWindow(411.dp, 860.dp) { chat.Page(over = 60.dp, under = 24.dp) } }
        ui.onNodeWithTag("chat-field").performTextInput("/bench the idle one")
        ui.waitUntil(3_000) { chat.heard("commands").isNotEmpty() }
        // The button takes no press in the moment it becomes another.
        Thread.sleep(500)
        ui.onNodeWithTag("chat-queue-button").performClick()
        ui.waitUntil(3_000) { chat.heard("send").isNotEmpty() }
        assertEquals("/bench the idle one" to "after", chat.heard("send").single().let { it.getString("text") to it.getString("when") })
        assertTrue(chat.heard("answer").isEmpty())
        assertEquals("a1", chat.room.asking?.id)
    }

    /** The field has its room first: a line over it is there whole, or not at all. */
    @Test fun aLineOverTheFieldIsThereWholeOrNotAtAll() {
        lateinit var chat: ToldChat
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer", "stop")
            chat.tells(JSONObject("""{"id":"b","kind":"step","at":1,"verb":"run","title":"Ran","what":"npm start","state":"doing","background":true}"""),
                more = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1)))
        }
        var high by mutableStateOf(360.dp)
        draw { InWindow(840.dp, high) { chat.Page(over = 100.dp, under = 24.dp) } }
        assertTrue(whole("chat-going").bottom <= whole("chat-composer").top + 1)
        // Thirty are left over the field.
        ui.runOnUiThread { high = 202.dp }
        ui.waitForIdle()
        ui.onNodeWithTag("chat-going").assertIsNotDisplayed()
        assertTrue(whole("chat-composer").bottom <= whole("under").top + 1)
    }

    /** Answers stand under what they answer, and beside it only where the window is low and wide. */
    @Test fun answersStandBesideWhatTheyAnswerOnlyInALowAndWideWindow() {
        var window by mutableStateOf(DpSize(411.dp, 923.dp))
        draw {
            InWindow(window.width, window.height) {
                BodyAndFoot(Modifier.width(window.width - 60.dp).heightIn(max = 220.dp).testTag("card"), gap = 12.dp, beside = true, head = { Box(Modifier.fillMaxWidth().height(20.dp).testTag("head")) },
                    foot = { Column(Modifier.testTag("answers")) { repeat(2) { Box(Modifier.fillMaxWidth().height(48.dp)) } } }) { Box(Modifier.fillMaxWidth().height(300.dp).testTag("asked")) }
            }
        }
        for (size in listOf(DpSize(411.dp, 923.dp), DpSize(411.dp, 380.dp), DpSize(951.dp, 669.dp))) {
            ui.runOnUiThread { window = size }
            ui.waitForIdle()
            assertTrue("$size: under", whole("answers").top >= bounds("head").bottom && whole("answers").left < bounds("head").right)
        }
        ui.runOnUiThread { window = DpSize(840.dp, 360.dp) }
        ui.waitForIdle()
        val beside = whole("answers")
        assertTrue("beside", beside.left >= whole("head").right)
        assertTrue("at its foot", beside.bottom >= bounds("card").bottom - 1)
        // It has all the height the card has.
        assertEquals(bounds("card").bottom, bounds("asked").bottom, 1f)
    }

    /** A title stands still over what is read under it. Where that would have no row left, both scroll: nothing of either is out of reach. */
    @Test fun aHeadGoesAlongWhereWhatIsUnderItHasNoRoom() {
        var high by mutableStateOf(200.dp)
        draw {
            Column {
                BodyAndFoot(Modifier.width(360.dp).height(high).testTag("card"), gap = 12.dp, head = { Box(Modifier.fillMaxWidth().height(80.dp).testTag("head")) }, foot = null) {
                    Column { repeat(12) { Box(Modifier.fillMaxWidth().height(40.dp).testTag("row-$it")) } }
                }
            }
        }
        ui.onNodeWithTag("row-11").performScrollTo()
        whole("row-11")
        whole("head")
        ui.runOnUiThread { high = 110.dp }
        ui.waitForIdle()
        fun turn(up: Boolean) = repeat(4) {
            ui.onNodeWithTag("card").performTouchInput { if (up) swipeUp() else swipeDown() }
            ui.waitForIdle()
        }
        turn(up = true)
        whole("row-11")
        turn(up = false)
        whole("head")
    }
}
