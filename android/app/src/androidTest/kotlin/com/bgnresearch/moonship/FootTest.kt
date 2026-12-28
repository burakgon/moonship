package com.bgnresearch.moonship

import android.content.ClipboardManager
import android.content.ContentValues
import android.graphics.Rect
import android.os.SystemClock
import android.provider.MediaStore
import android.view.KeyEvent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect as Area
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.*
import androidx.compose.ui.text.TextRange
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Request
import java.io.File
import kotlin.math.abs
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** A chat's foot against a live computer: what is written there, through all that happens meanwhile to the phone, to the chat and to the
 * way between them; what waits; a card's words; who answers. Each case says what it wants of the lab beside `sample`. */
internal class FootTest : Tour() {
    private val turkish get() = ask { context.resources.configuration.locales[0].language == "tr" }
    private fun <T> ask(what: () -> T): T = ui.runOnUiThread(what)
    private fun seen(tag: String, there: Boolean = true) = ui.waitUntil(12_000) { exists(tag) == there }

    private fun words() = node(FIELD).fetchSemanticsNode().config[SemanticsProperties.EditableText].text
    private fun caret() = node(FIELD).fetchSemanticsNode().config[SemanticsProperties.TextSelectionRange]
    /** What the field says it is for, as it is seen while nothing is written and as TalkBack calls it. */
    private fun hints(words: Int) { node(FIELD).assert(hasContentDescription(context.getString(words))) }
    private fun type(text: String) { node(FIELD).performTextInput(text); settle() }
    private fun replace(text: String) { node(FIELD).performTextReplacement(text); settle() }
    /** Nothing is written in the chat and nothing waits in it. Its field is the computer's too: what a case leaves there is there for the next one. */
    private fun ChatRoom.emptied() {
        main {
            files.toList().forEach(writing::remove)
            writing.write("")
            taken.takeOut(waiting)
        }
        waitFor("nothing waits") { waiting.isEmpty() }
        settle()
    }
    /** The conversation that is at work, with nothing in its field. */
    private fun works(): ChatRoom {
        begin()
        return chat(WORKS).apply { emptied() }
    }

    /** The phone as it was before it was opened or turned, with the chat on it again. */
    private fun refolded() {
        folded()
        seen(FIELD)
        settle()
    }

    /** Android makes the activity anew, as for another language. */
    private fun recreate() {
        ui.activityRule.scenario.recreate()
        ui.waitForIdle()
    }

    private fun key(code: Int, meta: Int = 0) {
        val now = SystemClock.uptimeMillis()
        for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) instrumentation.sendKeySync(KeyEvent(now, SystemClock.uptimeMillis(), action, code, 0, meta))
        settle(2)
    }

    /** A file that goes with the words, as one that was chosen and read. */
    private fun ChatRoom.enclose(name: String) {
        val file = File(ask { writing.folder }.apply { mkdirs() }, name).apply { writeText("frames/hidden   time: [0.42 µs]\n") }
        main { writing.take(name, {}) { ChatFile(name, "text/plain", file.length(), file) } }
        waitFor("the file $name") { files.any { it.name == name } }
    }

    /** Says [words] after the turn, and waits until the computer has them in its queue. */
    private fun ChatRoom.queue(words: String): String {
        type(words)
        tap("chat-queue-button")
        waitFor("“$words” waits") { waiting.any { it.text == words } }
        return ask { waiting.first { it.text == words }.id }
    }

    private fun ChatRoom.said(words: String) = ask { items.filter { it.kind == "user" && it.text == words } }
    private fun ChatRoom.state(id: String) = ask { items.firstOrNull { it.id == id }?.state }
    private fun ChatRoom.answer(id: String) = ask { items.firstOrNull { it.id == id }?.json?.optJSONObject("answer") }

    /** All of [tag], in sight: nothing over it, nothing beyond an edge of the window. */
    private fun whole(tag: String): Area {
        seen(tag)
        val at = node(tag).fetchSemanticsNode()
        val all = Area(at.positionInRoot, Size(at.size.width.toFloat(), at.size.height.toFloat()))
        val sees = at.boundsInRoot
        assertTrue("$tag is cut: $sees of $all", sees.height >= all.height - 1.5f && sees.width >= all.width - 1.5f)
        return all
    }

    /** Presses an answer of the card [id] until it is taken: a card takes none in its first moment, nor before its end was in view. */
    private fun ChatRoom.press(tag: String, id: String) {
        hide()
        seen(tag)
        repeat(4) { if (state(id) == "open") { scroll(tag); tap(tag); settle(18) } }
        waitFor("$id answered", 15_000) { items.firstOrNull { it.id == id }?.state == "answered" }
    }

    // What is written.

    /** Android makes the app anew each time a phone is opened, turned or folded. The keyboard stays with the field all the while: it is waited for, and what comes
     * late is no less there. */
    @Test fun whatIsWrittenStaysThroughFoldsAndTurns() {
        val room = works()
        write(FIELD)
        type("Check the cover too")
        node(FIELD).performTextInputSelection(TextRange(6))
        room.enclose("frames.txt")
        for ((width, height) in FOLDS) {
            unfold(width, height)
            seen(FIELD)
            settle(12)
            assertEquals("Check the cover too", words())
            assertEquals(TextRange(6), caret())
            waitFor("the keyboard on $width × $height") { ime() > 0 }
            assertTrue(exists("chat-files"))
            assertEquals(listOf("frames.txt"), ask { room.files.map { it.name } })
            // Written on where one was.
            type("!")
            assertEquals("Check !the cover too", words())
            replace("Check the cover too")
            node(FIELD).performTextInputSelection(TextRange(6))
            settle()
        }
        refolded()
        assertEquals("Check the cover too", words())
        // Gone back to the list and come again.
        main { fleet.home() }
        seen(FIELD, there = false)
        chat(WORKS)
        seen(FIELD)
        assertEquals("Check the cover too", words())
        main { room.writing.remove(room.files.single()) }
        room.emptied()
    }

    /** Twelve folds, for it stayed away only after some: the system takes the keyboard from a window that comes to the front with nothing to write in, and that
     * order can come after the field asked for it. */
    @Test fun theKeyboardComesBackAfterEachFold() {
        val room = works()
        write(FIELD)
        type("Check the cover too")
        val without = (1..4).flatMap { round -> FOLDS.map { round to it } }.filter { (_, fold) ->
            unfold(fold.first, fold.second)
            seen(FIELD)
            // The order comes in the first moment.
            Thread.sleep(700)
            val until = System.currentTimeMillis() + 5_000
            while (ime() == 0 && System.currentTimeMillis() < until) Thread.sleep(50)
            (ime() == 0).also { if (it) write(FIELD) }
        }
        assertEquals("folds without a keyboard", emptyList<Any>(), without)
        refolded()
        room.emptied()
    }

    /** Who reads on with the keyboard put away, and opens the phone for it, is not met by it again. */
    @Test fun aKeyboardThatWasPutAwayStaysAwayThroughFolds() {
        val room = works()
        write(FIELD)
        type("Check the cover too")
        back()
        waitFor("the keyboard is away") { ime() == 0 }
        // Not in the moment in which the system takes it by itself.
        settle(20)
        for ((width, height) in FOLDS) {
            unfold(width, height)
            seen(FIELD)
            for (moment in 1..20) {
                Thread.sleep(100)
                assertEquals("the keyboard came up on $width × $height", 0, ime())
            }
            assertEquals("Check the cover too", words())
        }
        refolded()
        // A press on the field has it again.
        tap(FIELD)
        waitFor("the keyboard") { ime() > 0 }
        room.emptied()
    }

    /** A note that was handed over, a text that was shared with the app: they come while nobody sees the chat. */
    @Test fun wordsThatCameWhileTheChatWasOutOfSightAreInItsField() {
        val room = works()
        main { fleet.home() }
        seen(FIELD, there = false)
        main { room.write("From the review: the flag is read twice") }
        assertSame(room, chat(WORKS))
        seen(FIELD)
        assertEquals("From the review: the flag is read twice", words())
        // Also where the app is made anew before anybody looks.
        main { fleet.home(); room.write("From the review: the flag is read three times") }
        recreate()
        chat(WORKS)
        seen(FIELD)
        assertEquals("From the review: the flag is read three times", words())
        room.emptied()
        assertEquals("", words())
    }

    /** What is said without a connection stands at the conversation's end and goes once, also where nobody opens its chat again; what is written
     * after it stays in the field. */
    @Test fun aMessageSaidWithoutAConnectionGoesOnceAndWhatFollowsItStays() {
        val room = works()
        val computer = room.host
        main { computer.disconnect() }
        waitFor("no connection", 15_000) { !room.connected }
        seen("net")
        type("Then run the bench again")
        tap("chat-send")
        waitFor("it waits here") { room.outbox.size == 1 }
        assertEquals("", words())
        seen("outgoing-" + ask { room.outbox.single().key })
        type("And say how long it took")
        // Opened meanwhile, with the connection still away.
        unfold(951, 669)
        seen(FIELD)
        assertEquals("And say how long it took", words())
        assertEquals(1, ask { room.outbox.size })
        refolded()
        main { fleet.home() }
        seen(FIELD, there = false)
        main { fleet.connect(computer) }
        waitFor("it went by itself", 40_000) { room.outbox.isEmpty() }
        assertSame(room, chat(WORKS))
        seen(FIELD)
        settle(20)
        assertEquals(1, room.said("Then run the bench again").size)
        assertEquals("And say how long it took", words())
        room.emptied()
    }

    /** Words of a waiting message come into the field to be changed: what stood there is there again afterwards, whether it was changed or left. */
    @Test fun aWaitingMessageIsChangedBesideWhatIsBeingWritten() {
        val room = works()
        fun line() = ask { room.waiting.map { it.text } }
        fun change(id: String) { hide(); tap("waiting-more-$id"); seen("waiting-change-$id"); tap("waiting-change-$id"); settle() }
        val first = room.queue("Measure the shown panes too")
        room.queue("Then write it down")
        type("Half a thought")
        change(first)
        assertEquals("Measure the shown panes too", words())
        // It is out of the queue, and the field says the way back.
        seen("chat-cancel-edit")
        replace("Measure the shown panes first")
        unfold(951, 669)
        seen("chat-cancel-edit")
        assertEquals("Measure the shown panes first", words())
        tap("chat-cancel-edit")
        settle()
        assertEquals("Half a thought", words())
        waitFor("both wait as they did") { room.waiting.map { it.text } == listOf("Measure the shown panes too", "Then write it down") }
        refolded()
        // An emptied field changes nothing, and what is written next is that message still.
        change(ask { room.waiting.first().id })
        replace("")
        tap("chat-queue-button")
        settle()
        assertEquals("", words())
        assertTrue(ask { room.editing != null })
        type("Measure the shown panes first")
        tap("chat-queue-button")
        settle()
        assertEquals("Half a thought", words())
        waitFor("changed, at its place") { room.waiting.map { it.text } == listOf("Measure the shown panes first", "Then write it down") }
        // Two can not be changed at once: the other one says so.
        val (one, two) = ask { room.waiting.map { it.id } }
        change(one)
        // With the keyboard up only the one that is being changed is in sight.
        hide()
        settle()
        tap("waiting-more-$two")
        seen("waiting-change-$two")
        node("waiting-change-$two").assertIsNotEnabled()
        back()
        write(FIELD)
        key(KeyEvent.KEYCODE_ESCAPE)
        waitFor("left by Esc") { room.editing == null && room.waiting.size == 2 }
        assertEquals("Half a thought", words())
        assertEquals(listOf("Measure the shown panes first", "Then write it down"), line())
        // Said now, one goes once and the other waits on.
        hide()
        val now = ask { room.waiting.first().id }
        scroll("waiting-now-$now")
        tap("waiting-now-$now")
        waitFor("sent now", 15_000) { room.waiting.size == 1 && room.items.any { it.text == "Measure the shown panes first" && it.state == "sent" } }
        assertEquals(1, room.said("Measure the shown panes first").size)
        room.emptied()
    }

    /** A keyboard's keys: Return says it, with Ctrl after the turn, with Shift it begins a line; ↑ brings back what was said. */
    @Test fun aKeyboardSaysItQueuesItAndBeginsALine() {
        val room = works()
        write(FIELD)
        type("Measure the hidden panes")
        key(KeyEvent.KEYCODE_ENTER, KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON)
        type("and the shown ones")
        assertEquals("Measure the hidden panes\nand the shown ones", words())
        key(KeyEvent.KEYCODE_ENTER, KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON)
        waitFor("it waits for the turn's end") { room.waiting.any { it.text == "Measure the hidden panes\nand the shown ones" } }
        assertEquals("", words())
        type("Look at the cover first")
        key(KeyEvent.KEYCODE_ENTER)
        waitFor("said into the turn") { room.items.any { it.text == "Look at the cover first" && it.state != "waiting" } }
        assertEquals("", words())
        key(KeyEvent.KEYCODE_DPAD_UP)
        assertTrue(words(), words().isNotEmpty())
        room.emptied()
    }

    /** What the chat would not take says why at the conversation's end; from there it is said again, or comes into the field before what is being
     * written. */
    @Test fun aRefusedMessageCanBeSaidAgainOrTakenBack() {
        val room = works()
        type("What comes next")
        main { room.writing.say("Go on with the bench", now = true, first = JSONObject().put("do", "option").put("id", "none").put("value", "x")) }
        hide()
        seen("unsent-why")
        tap("unsent-again")
        // Asked again, and refused again: it is not answered from what was said before, and not lost.
        settle(16)
        seen("unsent-why")
        assertEquals(1, ask { room.outbox.size })
        tap("unsent-more")
        seen("unsent-edit")
        tap("unsent-edit")
        settle()
        assertEquals("Go on with the bench\n\nWhat comes next", words())
        assertTrue(ask { room.outbox.isEmpty() })
        room.emptied()
    }

    // What the phone is asked for.

    /** The phone's own page of files is turned while a file is looked for, and the app under it is made anew: the file still comes to the words it
     * was asked for with. */
    @Test fun aFileComesAlsoWhereThePhoneWasTurnedWhileItWasChosen() {
        val room = works()
        val name = "frames-${System.currentTimeMillis() % 100_000}.txt"
        val uri = checkNotNull(context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI,
            ContentValues().apply { put(MediaStore.Downloads.DISPLAY_NAME, name); put(MediaStore.Downloads.MIME_TYPE, "text/plain") }))
        context.contentResolver.openOutputStream(uri)!!.use { it.write("frames/hidden   time: [0.42 µs]\n".toByteArray()) }
        try {
            type("What is slow in this?")
            hide()
            tap("chat-add")
            seen("chat-file")
            tap("chat-file")
            pressed("frames-", look = true)
            shell("wm size 1902x1338")
            try {
                Thread.sleep(2_500)
                pressed("frames-")
                waitFor("the file is with the words", 20_000) { room.files.any { it.name == name } }
            } finally { shell("wm size reset"); shell("wm size 822x1846") }
            settle(20)
            seen("chat-files")
            assertEquals("What is slow in this?", words())
            main { room.writing.remove(room.files.single()) }
            room.emptied()
        } finally { context.contentResolver.delete(uri, null, null) }
    }

    /** Presses what carries [words] in whatever app is in front, once it is there; [look]: only waits for it. */
    private fun pressed(words: String, look: Boolean = false) {
        val end = SystemClock.uptimeMillis() + 20_000
        while (SystemClock.uptimeMillis() < end) {
            val found = instrumentation.uiAutomation.rootInActiveWindow?.findAccessibilityNodeInfosByText(words)?.firstOrNull { it.isVisibleToUser }
            if (found != null) {
                val at = Rect().also(found::getBoundsInScreen)
                if (!look) shell("input tap ${at.centerX()} ${at.centerY()}")
                return
            }
            Thread.sleep(300)
        }
        throw AssertionError("nothing in front says $words")
    }

    /** The camera wrote its picture and the app was gone by then, so nobody told of it: it is with the words as soon as the chat is there again. */
    @Test fun aPhotoTheCameraTookIsThereThoughNobodyToldOfIt() {
        val room = works()
        type("Why is this red?")
        hide()
        val shot = SharedDocument.photo(context)
        val picture = checkNotNull(instrumentation.uiAutomation.takeScreenshot())
        shot.outputStream().use { picture.copy(android.graphics.Bitmap.Config.ARGB_8888, false).compress(android.graphics.Bitmap.CompressFormat.JPEG, 80, it) }
        main { room.writing.shot = shot }
        recreate()
        waitFor("the photo is with the words", 20_000) { room.files.size == 1 }
        assertNull(ask { room.writing.shot })
        settle(10)
        assertEquals("Why is this red?", words())
        assertTrue(ask { room.files.single().type }, ask { room.files.single().type.startsWith("image/") })
        main { room.writing.remove(room.files.single()) }
        room.emptied()
    }

    /** The same with the phone's own camera, on a device that has one: it is turned while its picture is taken. */
    @Test fun aPhotoComesFromTheCameraThoughItWasTurned() {
        // An emulator may claim one and have none.
        assumeTrue("this device has no camera", context.getSystemService(android.hardware.camera2.CameraManager::class.java).cameraIdList.isNotEmpty())
        begin()
        shell("pm grant ${context.packageName} android.permission.CAMERA")
        val room = chat(WORKS).apply { emptied() }
        type("Why is this red?")
        hide()
        tap("chat-add")
        seen("chat-camera")
        tap("chat-camera")
        Thread.sleep(6_000)
        shell("wm size 1902x1338")
        try {
            Thread.sleep(4_000)
            shell("input keyevent KEYCODE_CAMERA")
            Thread.sleep(5_000)
            val done = instrumentation.uiAutomation.rootInActiveWindow?.let { root ->
                listOf("com.android.camera2:id/done_button", "com.google.android.GoogleCamera:id/shutter_button").firstNotNullOfOrNull { root.findAccessibilityNodeInfosByViewId(it).firstOrNull() }
            }
            val at = Rect().also { done?.getBoundsInScreen(it) }
            shell("input tap ${at.centerX()} ${at.centerY()}")
            // The app is made anew for the other size as it comes to the front again.
            val end = SystemClock.uptimeMillis() + 20_000
            while (runCatching { ui.activity }.isFailure && SystemClock.uptimeMillis() < end) Thread.sleep(200)
            waitFor("the photo is with the words", 25_000) { room.files.size == 1 }
        } finally { shell("wm size 822x1846") }
        settle(20)
        assertEquals("Why is this red?", words())
        main { room.writing.remove(room.files.single()) }
        room.emptied()
    }

    // What stands over the field.

    /** Lines that are read stay where they are while the foot grows under them; at the conversation's end its last line stays right over the foot. */
    @Test fun whatIsReadAboveStaysWhereItIsWhileTheFootGrows() {
        val room = works()
        hide()
        // By hand: whoever was only taken there still follows the end.
        node("chat-list").performTouchInput { swipeDown() }
        settle()
        node("chat-list").performScrollToNode(hasTestTag("fold-i2"))
        settle()
        fun top() = node("fold-i2").fetchSemanticsNode().positionInRoot.y
        fun stays(what: String, change: () -> Unit) {
            val before = top()
            change()
            settle()
            assertTrue("$what: from $before to ${top()}", abs(top() - before) <= 1.5f)
        }
        // The keyboard stays away: the foot grows by its words alone, by the two ways on over them, and by a line of files.
        stays("with the two ways on") { main { room.write("One line") } }
        stays("with four lines of words") { main { room.write("One line\nand another\nand a third\nand a fourth") } }
        stays("with a file") { room.enclose("frames.txt") }
        stays("with an empty field again") { main { room.writing.remove(room.files.single()); room.write("") } }
        // Back at the end its last line stands right over the foot, whatever comes into that.
        fun end() = node("chat-list").fetchSemanticsNode().let { it.positionInRoot.y + it.size.height }
        fun away() = node("chat-list").fetchSemanticsNode().config[SemanticsProperties.VerticalScrollAxisRange].value()
        node("chat-list").performScrollToIndex(0)
        settle()
        val low = end()
        main { room.write("One line\nand another") }
        settle()
        assertTrue("the list gives the foot its room: $low, then ${end()}", end() < low - 40)
        assertEquals("its last line is over the foot", 0f, away())
        // What one says is seen to go, from wherever one was reading.
        node("chat-list").performTouchInput { swipeDown() }
        settle()
        assertTrue("scrolled up", away() != 0f)
        val said = "Say this from above"
        main { room.write(said) }
        settle()
        tap("chat-queue-button")
        waitFor("it is there") { room.outbox.isEmpty() && room.items.any { it.kind == "user" && it.text == said } }
        ui.waitUntil(5_000) { away() == 0f }
        room.emptied()
    }

    /** "/" lists what can be asked for and "@" the files of the workspace; what is chosen stands where the word was, and the keyboard stays. */
    @Test fun commandsAndFilesAreOfferedOverTheFieldAndTakeThePlaceOfTheWord() {
        val room = works()
        write(FIELD)
        type("/be")
        seen("suggest-/bench")
        val list = node("chat-suggestions").fetchSemanticsNode().boundsInRoot
        val field = node(FIELD).fetchSemanticsNode().boundsInRoot
        assertTrue("$list stands over $field", list.bottom <= field.top + 1 && list.height > 0 && field.height > 0)
        tap("suggest-/bench")
        settle()
        assertEquals("/bench ", words())
        assertEquals(TextRange(7), caret())
        assertTrue("the keyboard stays", ime() > 0)
        replace("Look at @ and say what is in it")
        node(FIELD).performTextInputSelection(TextRange(9))
        seen("chat-suggestions")
        ui.waitUntil(12_000) { runCatching { tag("suggest-") }.isSuccess }
        val file = tag("suggest-")
        val name = file.removePrefix("suggest-")
        tap(file)
        settle()
        assertEquals("Look at @$name and say what is in it", words())
        assertEquals(TextRange(10 + name.length), caret())
        // One of Moonship's own that takes no words runs at once, and leaves nothing behind.
        replace("/tod")
        seen("suggest-/todos")
        tap("suggest-/todos")
        seen("panel-todos")
        // Beside the chat where there is a column for it, else over it.
        main { fleet.panel?.let(fleet::close) }
        seen(FIELD)
        settle()
        assertEquals("", words())
    }

    /** At the largest text and in the longest words nothing of the foot is pushed out of the window or cut. For `font=large`, on the cover. */
    @Test fun nothingFallsOutOfTheFoot() {
        val room = works()
        val screen = ui.onAllNodes(isRoot())[0].fetchSemanticsNode().boundsInRoot
        fun whole(tag: String) {
            seen(tag)
            val at = node(tag).fetchSemanticsNode()
            assertTrue("$tag at ${at.boundsInRoot} of $screen", at.boundsInRoot.left >= 0 && at.boundsInRoot.right <= screen.right + 1 && at.size.width <= at.boundsInRoot.width + 1.5f &&
                at.size.height <= at.boundsInRoot.height + 1.5f)
        }
        write(FIELD)
        type("Measure the hidden panes and the shown ones too")
        for (tag in listOf("chat-queue-button", "chat-send-now", "chat-stop", "workspace-form", "chat-add", FIELD)) whole(tag)
        tap("chat-queue-button")
        waitFor("it waits") { room.waiting.isNotEmpty() }
        val id = ask { room.waiting.first().id }
        settle()
        hide()
        for (tag in listOf("waiting-now-$id", "waiting-more-$id", "chat-options")) whole(tag)
        tap("waiting-more-$id")
        seen("waiting-remove-$id")
        scroll("waiting-remove-$id")
        node("waiting-remove-$id").assertIsDisplayed()
        back()
        write(FIELD)
        type("/")
        for (tag in listOf("chat-suggestions", FIELD, "chat-add")) whole(tag)
        room.emptied()
    }

    // A card, and the words that are written meanwhile.

    /** What stands in the field when a card comes was not written for it: its answers leave it there, and it waits its turn. Only what is begun under
     * a card goes as its no. Two quick presses are one answer. */
    @Test fun onlyWordsBegunUnderACardAreItsNo() {
        begin()
        val room = chat("Release with cards")
        waitFor("the edit's card", 30_000) { room.asking?.id == "a1" }
        seen("allow-main-a1")
        node(FIELD).performTextInput("Also bump the version")
        settle(12)
        // While one types the card is its title, and a press on that brings all of it back.
        if (ime() > 0) { seen("card-folded"); tap("card-folded"); settle(12); assertEquals("the keyboard gave it the room", 0, ime()) }
        seen("allow-main-a1")
        assertEquals("Also bump the version", ask { room.instead })
        // It is allowed instead, by two quick presses.
        repeat(3) {
            if (room.state("a1") == "open") { scroll("allow-main-a1"); node("allow-main-a1").performTouchInput { doubleClick() }; settle(18) }
        }
        waitFor("allowed", 15_000) { room.items.first { it.id == "a1" }.state == "answered" }
        assertEquals(listOf("allow", ""), listOf(room.answer("a1")?.optString("choice"), room.answer("a1")?.optString("words")))
        assertFalse(exists("answered-elsewhere-a1"))
        // The next card comes over the same words: they are a message of their own, and wait their turn.
        waitFor("the tool's card", 20_000) { room.asking?.id == "a2" }
        seen("allow-main-a2")
        assertNull(ask { room.instead })
        assertEquals("Also bump the version", words())
        settle(12)
        tap("chat-queue-button")
        waitFor("they wait their turn", 15_000) { room.waiting.any { it.text == "Also bump the version" } }
        assertEquals("open", room.state("a2"))
        // The field is empty now, under this card, and says what is written there.
        hints(R.string.foot_instead)
        type("Not yet")
        settle()
        tap("chat-send")
        waitFor("refused with words", 15_000) { room.items.first { it.id == "a2" }.state == "answered" }
        assertEquals(listOf("deny", "Not yet"), listOf(room.answer("a2")?.optString("choice"), room.answer("a2")?.optString("words")))
        assertEquals("", words())
        // Nor do words that came into the field from elsewhere go with a no: they stay there.
        waitFor("the card after the turn", 20_000) { room.asking?.id == "a3" }
        main { room.write("Then tag it") }
        room.press("deny-a3", "a3")
        assertEquals(listOf("deny", ""), listOf(room.answer("a3")?.optString("choice"), room.answer("a3")?.optString("words")))
        assertEquals("Then tag it", words())
        room.emptied()
    }

    /** Trust in a folder, asked before anything began: what is written is no answer and waits, only the two buttons answer, with no words; "Don’t
     * Trust" has no ellipsis; answered, the line says what was trusted. */
    @Test fun aQuestionOfTrustTakesNoWords() {
        begin()
        val room = chat("Trust a folder")
        waitFor("the trust question", 30_000) { room.asking?.id == "trust-1" }
        seen("allow-trust-1")
        ui.onNodeWithText(if (turkish) "Güvenme" else "Don’t Trust").assertExists()
        ui.onNodeWithText(context.getString(R.string.card_trust, "Claude Code", "orbit")).assertExists()
        // A pair, equally high also where one of them takes two lines (Turkish on a cover).
        val high = listOf("deny-trust-1", "allow-main-trust-1").map { node(it).fetchSemanticsNode().size.height }
        assertEquals(high.toString(), high[0], high[1])
        hints(R.string.foot_message)
        // Words written now are no answer: they wait behind the first ones.
        type("Also look at the bench")
        assertNull(ask { room.instead })
        tap("chat-send")
        waitFor("said, not answered", 15_000) { room.items.any { it.kind == "user" && it.text == "Also look at the bench" } }
        assertEquals("open", room.state("trust-1"))
        room.press("allow-main-trust-1", "trust-1")
        assertEquals("trust", room.answer("trust-1")?.optString("choice"))
        assertEquals("no words go with it", "", room.answer("trust-1")?.optString("words"))
        seen("answered-trust-1")
        val line = ui.onAllNodes(hasAnyAncestor(hasTestTag("answered-trust-1")), useUnmergedTree = true).fetchSemanticsNodes()
            .flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty().map { words -> words.text } }.joinToString(" ")
        assertTrue(line, (if (turkish) "orbit klasörüne güvenildi" else "Trusted orbit") in line)
    }

    /** An edit's card shows its change and its step stays out of the conversation until it is answered; a tool's input is readable under
     * "server › tool"; a card still open after its turn is done is answered like any. A lab of its own, on a phone. */
    @Test fun aCardStaysAfterItsTurnAndIsAnsweredLikeAny() {
        begin()
        val room = chat("Release with cards")
        fun told(tag: String) = node(tag).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString { it.text }
        /** The lines of what is asked that are in sight, a change's with their signs. */
        fun lines(tag: String) = ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)), useUnmergedTree = true).fetchSemanticsNodes()
            .flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty().map { words -> words.text } }.joinToString("")
        waitFor("the edit's card", 30_000) { room.asking?.id == "a1" }
        seen("allow-a1")
        ui.onNodeWithText(context.getString(R.string.card_edit, "CHANGELOG.md")).assertExists()
        val diff = lines("allow-code-a1")
        assertTrue(diff, "+# 0.18.0" in diff && "+- The direction key" in diff)
        // The step the approval is for is not in the conversation yet.
        assertFalse(exists("step-s1"))
        room.press("allow-main-a1", "a1")
        // Its answered line names the file, not the diff's first line, and opens to the change as a step's diff.
        seen("answered-a1")
        val answered = told("answered-a1")
        assertTrue(answered, "CHANGELOG.md" in answered && "/dev/null" !in answered)
        tap("answered-a1")
        seen("answered-whole-a1")
        val change = lines("answered-whole-a1")
        assertTrue(change, "# 0.18.0" in change && "- The direction key" in change && "␊" !in change)
        waitFor("the tool's card", 20_000) { room.asking?.id == "a2" }
        seen("step-s1")
        val tool = lines("allow-code-a2")
        assertTrue(tool, "\"title\": \"Release 0.18.0\"" in tool)
        ui.onNodeWithText("Allow github › create_pull_request?").assertExists()
        node("allow-code-a2").performScrollToNode(hasText("Runs outside the sandbox."))
        room.press("allow-main-a2", "a2")
        // The turn is done; its last card stays and is answered. It has no turn and is no question of trust: words go along.
        waitFor("done with a card", 20_000) {
            room.items.firstOrNull { it.id == "t1" }?.json?.optString("end") == "done" && room.items.firstOrNull { it.id == "a3" }?.state == "open"
        }
        seen("allow-a3")
        hints(R.string.foot_instead)
        assertFalse("nothing runs that could be stopped", exists("chat-stop"))
        room.press("allow-main-a3", "a3")
        assertEquals("allow", room.answer("a3")?.optString("choice"))
    }

    /** A question that comes over an empty field has the room of the keyboard; words that stood there before it are a message still. For `plain=yes`,
     * where the approval before it is open. */
    @Test fun aQuestionLeavesTheWordsInTheField() {
        begin()
        val room = chat("Skip idle frames")
        waitFor("the approval", 40_000) { room.state?.asks == listOf("i22") }
        write(FIELD)
        main { room.write("Also measure the visible panes") }
        main { room.host.scope.launch { room.line.answer("i22", "allow") } }
        waitFor("the question", 30_000) { room.state?.asks == listOf("i24") }
        settle(12)
        // One was at the field: the question waits under its title, and the words and the keyboard stay.
        seen("card-folded")
        assertEquals("Also measure the visible panes", words())
        assertTrue(ime() > 0)
        tap("card-folded")
        seen("question-i24")
        assertEquals(0, ime())
        assertEquals("Also measure the visible panes", words())
        // An answer is chosen, the phone is opened, and both are there. What only just opened takes no press.
        settle(12)
        scroll("choice-keep")
        tap("choice-keep")
        unfold(951, 669)
        seen("question-i24")
        assertEquals("Also measure the visible panes", words())
        assertEquals(listOf("keep"), ask { room.asks.draft(room.asks.card as ChatAsk.Question).chosen["q1"].orEmpty() })
        refolded()
        room.emptied()
    }

    /** The foot's row, whole and over what the system has of the window: its bar, or the keyboard. */
    private fun row(): Area {
        settle(12)
        val window = ui.onAllNodes(isRoot())[0].fetchSemanticsNode().boundsInRoot
        val bar = ask { ViewCompat.getRootWindowInsets(ui.activity.window.decorView)?.getInsets(WindowInsetsCompat.Type.systemBars())?.bottom ?: 0 }
        return whole("chat-composer").also { assertTrue("the field $it is over what the system has of $window", it.bottom <= window.bottom - maxOf(bar, ime()) + 1) }
    }

    /** A phone on its side has little height for a card. The head, the field and the system's bar stand where they always do, over nothing of it, and
     * its answers are whole and in sight; what they answer scrolls. With the keyboard up the field is whole over that. For `plain=yes`. */
    @Test fun aCardOnAPhoneOnItsSideCoversNothingAndIsNotCovered() {
        begin()
        fun clear(card: String, vararg answers: String) {
            val field = row()
            val asked = whole(card)
            assertTrue("the card $asked is over the field $field", asked.bottom <= field.top + 1)
            for (answer in answers) assertTrue("$answer is in the card", whole(answer).let { it.top >= asked.top - 1 && it.bottom <= asked.bottom + 1 })
        }
        val long = chat("Approve a long command")
        waitFor("the long approval", 30_000) { long.asking?.id == "a1" }
        unfold(840, 360)
        clear("allow-a1", "deny-a1", "allow-main-a1", "standing-always")
        // The rest of what is asked is a turn of the finger away, and the answers stay where they are.
        val deny = whole("deny-a1")
        node("allow-a1").performTouchInput { swipe(Offset(width * .25f, height * .8f), Offset(width * .25f, height * .1f), 300) }
        clear("allow-a1", "deny-a1", "allow-main-a1", "standing-always")
        assertEquals(deny, whole("deny-a1"))
        write(FIELD)
        type("Copy them")
        val field = row()
        // The card is its title then: all of it, or none where the keyboard leaves no room for a line.
        if (node("card-folded").isDisplayed()) assertTrue(whole("card-folded").bottom <= field.top + 1)
        long.emptied()
        hide()
        val asks = chat("Skip idle frames")
        waitFor("the approval", 40_000) { asks.state?.asks == listOf("i22") }
        main { asks.host.scope.launch { asks.line.answer("i22", "allow") } }
        waitFor("the question", 30_000) { asks.state?.asks == listOf("i24") }
        clear("question-i24", "question-skip", "question-answer")
    }

    /** While its agent works Send Now leads at the end of its row and Queue stands beside it, and Stop keeps its place in the field. For `twob`. */
    @Test fun whileItsAgentWorksSendNowLeadsAndQueueStandsBesideIt() {
        val room = works()
        write(FIELD)
        type("Measure the shown panes too")
        assertTrue(whole("chat-queue-button").right <= whole("chat-send-now").left)
        whole("chat-stop")
        tap("chat-send-now")
        waitFor("it went into the turn", 15_000) { room.waiting.isEmpty() && room.said("Measure the shown panes too").size == 1 }
        assertEquals("", words())
        assertTrue("the turn goes on", ask { room.state?.working == true })
        hide()
    }

    /** On a phone on its side the keyboard leaves the field no room for the two ways over it: its round button says the words, and once the keyboard is
     * down both ways are there. For `twob`. */
    @Test fun aMessageGoesByTheFieldsButtonWhereTheKeyboardLeavesNoRoom() {
        val room = works()
        unfold(840, 360)
        write(FIELD)
        type("And the shown ones")
        row()
        assertFalse(exists("chat-queue-button"))
        whole("chat-send")
        hide()
        row()
        whole("chat-queue-button")
        whole("chat-send-now")
        whole("chat-stop")
        write(FIELD)
        settle(12)
        tap("chat-send")
        waitFor("it was said once", 15_000) { room.items.count { it.kind == "user" && it.text == "And the shown ones" } == 1 }
        assertEquals("", words())
        hide()
    }

    // The old walks through it.

    /** While it works a message waits, over an approval too; "@" lists files; what is typed is sent once; the model is changed; in a tunnel it waits in
     * the app and says so, and out of it, it goes once. For `plain=yes`. */
    @Test fun aMessageWaitsGoesOnceAndComesOutOfATunnel() {
        begin()
        val room = chat("Skip idle frames")
        waitFor("the approval", 40_000) { room.state?.asks == listOf("i22") }
        // Put in the queue over an approval, it waits there: the approval is still to answer.
        main { room.write("Also measure the visible panes") }
        settle()
        tap("chat-queue-button")
        waitFor("the queue", 15_000) { room.state?.queue?.isNotEmpty() == true }
        assertEquals("open", room.state("i22"))
        main { room.host.scope.launch { room.line.answer("i22", "allow") } }
        waitFor("the question", 30_000) { room.state?.asks == listOf("i24") }
        main { room.host.scope.launch { room.line.answer("i24", mapOf("q1" to listOf("keep"), "q2" to listOf("tabs"))) } }
        waitFor("quiet", 30_000) { room.state?.working == false }
        type("Look at @Fi")
        seen("chat-suggestions")
        replace("Measure the visible panes too")
        tap("chat-send")
        waitFor("the message", 15_000) { room.items.any { it.kind == "user" && it.text == "Measure the visible panes too" } }
        // Who answers, and its model.
        hide()
        tap("chat-options")
        seen("chat-model")
        tap("chat-model")
        seen("option-model-sonnet")
        tap("option-model-sonnet")
        waitFor("another model", 10_000) { room.state?.option("model")?.value == "sonnet" }
        main { room.host.disconnect() }
        waitFor("no connection", 15_000) { !room.connected }
        type("Then run the bench again")
        tap("chat-send")
        waitFor("waiting in the app") { room.outbox.size == 1 }
        val key = ask { room.outbox.single().key }
        hide()
        seen("waits-$key")
        main { fleet.connect(room.host) }
        waitFor("out of the tunnel", 40_000) { room.ready && room.outbox.isEmpty() }
        settle(20)
        assertEquals(1, room.said("Then run the bench again").size)
    }

    /** A waiting message changed and sent now; the turn stopped; the conversation gone back to an earlier message over words that are being written, and
     * the going back undone. */
    @Test fun theConversationGoesBackAndTheWordsStay() {
        val room = works()
        waitFor("a turn at work", 30_000) { room.state?.working == true && room.items.any { it.id == "i18" } }
        val waiting = room.queue("Measure the hidden panes too")
        hide()
        tap("waiting-more-$waiting")
        seen("waiting-change-$waiting")
        tap("waiting-change-$waiting")
        waitFor("its words in the field") { room.editing?.item == waiting && room.draft == "Measure the hidden panes too" }
        replace("Measure the hidden and the shown panes")
        tap("chat-queue-button")
        waitFor("changed", 15_000) { room.waiting.singleOrNull()?.text == "Measure the hidden and the shown panes" && room.outbox.isEmpty() }
        val changed = ask { room.waiting.single().id }
        hide()
        tap("waiting-now-$changed")
        waitFor("sent now", 15_000) { room.waiting.isEmpty() && room.items.firstOrNull { it.id == changed }?.state == "sent" }
        assertEquals(1, room.said("Measure the hidden and the shown panes").size)
        // Stopped, the conversation can go back to a message of the person's.
        settle(10)
        tap("chat-stop")
        waitFor("quiet", 20_000) { room.state?.working == false }
        settle(10)
        assertFalse("Stop is there only while it works", exists("chat-stop"))
        // One that this phone said and that began a turn: what the agent's own record brought is no place to go back to.
        type("Does a shown pane wake up then?")
        tap("chat-send")
        waitFor("said", 15_000) { room.said("Does a shown pane wake up then?").singleOrNull()?.state == "sent" }
        val back = room.said("Does a shown pane wake up then?").single().id
        type("And one more thing")
        hide()
        node("chat-list").performScrollToNode(hasTestTag("said-$back"))
        tap("said-$back")
        seen("said-edit")
        tap("said-edit")
        waitFor("the question") { room.rewinding?.id == back }
        seen("rewind-keep")
        tap("rewind-keep")
        waitFor("gone back", 20_000) { room.items.none { it.id == back } && undo(room) != null }
        assertTrue(ask { room.items.any { it.id == changed } })
        settle()
        assertEquals("Does a shown pane wake up then?\n\nAnd one more thing", words())
        hide()
        // Undo brings back what went, and takes its words out of the field again.
        val undo = checkNotNull(ask { undo(room) })
        node("chat-list").performScrollToNode(hasTestTag("act-$undo"))
        tap("act-$undo")
        waitFor("undone", 20_000) { room.items.any { it.id == back } }
        settle()
        assertEquals("And one more thing", words())
        room.emptied()
    }

    /** A tab that somebody else closed gives back what was written in its chat and nobody has. The lab has one tab less after it. */
    @Test fun whatWasWrittenInAClosedTabCanBeTakenAlong() {
        begin()
        val room = chat("Copy from a chat")
        write(FIELD)
        type("Nobody has read this yet")
        hide()
        main { host.perform(Request.close(room.terminal, emptyList())) }
        waitFor("the tab gone", 15_000) { room.terminal !in host.sessions }
        seen("chat-unsent")
        tap("chat-unsent-copy")
        val clipboard = context.getSystemService(ClipboardManager::class.java)
        waitFor("its words taken along") { clipboard.primaryClip?.getItemAt(0)?.text?.toString() == "Nobody has read this yet" }
        assertNull("told once", ask { host.unsent })
    }

    private fun undo(room: ChatRoom) = room.items.lastOrNull { it.kind == "note" && it.json.optJSONObject("action")?.optString("id") == "undo" }?.id

    // Agents that answer.

    /** Opens the project's first workspace, whose folder is no copy. */
    private fun main(): Computer {
        val at = ask { fleet.saved.first() }
        val row = ask { at.projects.listing.workspaces.first { it.id.isNotEmpty() && it.folder == it.root && it.git } }
        main { fleet.show(at, row.terminals.first { it !in at.sidebar.chats }) }
        waitFor("a Terminal of ${row.name}", 20_000) { host.selectedSession?.screen?.text?.isNotBlank() == true }
        return at
    }

    /** "+", and from it [agent] in a chat or in its Terminal, as this phone opens them. */
    private fun start(agent: String, chat: Boolean) {
        main { fleet.opensChats = chat }
        tap("workspace-new-tab")
        val own = "new-tab-profile-$agent"
        val plain = "new-tab-agent-$agent"
        ui.waitUntil(12_000) { exists(own) || exists(plain) }
        click(if (exists(own)) own else plain)
    }

    /** Claude Code's own questions, asked in a Terminal one after another, and what to change in its plan: answered from the chat, which says why an
     * answer did not go and leads to the Terminal then. For `claude=chat`, on a tablet. */
    @Test fun questionsOfATerminalAreAnsweredFromTheChat() {
        begin()
        val host = main()
        val before = ask { host.selected }
        start("claude", chat = false)
        var terminal = 0
        waitFor("its conversation is named", 30_000) { terminal = host.selected ?: 0; terminal != before && terminal in host.sidebar.talks }
        val session = ask { host.sessions[terminal]!! }
        fun type(words: String) = main { session.write(words.toByteArray()) }
        fun shows(words: String) = waitFor("$words in its Terminal", 20_000) { session.screen?.text?.contains(words) == true }
        settle(20)
        type("box\r")
        shows("for shortcuts")
        type("ask three\r")
        shows("Which database")
        // Half an answer is typed there, and left.
        type("3")
        settle(6)
        type("half")
        shows("3. half")
        tap("workspace-form")
        seen("chat")
        val room = ask { host.talk(terminal)!! }
        var card = ""
        fun asked(title: String, place: String?) {
            waitFor(title, 20_000) { room.asking?.title == title }
            card = ask { room.asking!!.id }
            if (place != null) ui.waitUntil(10_000) { ui.onAllNodesWithText(place).fetchSemanticsNodes().isNotEmpty() }
            // A card answers nothing in its first half second.
            settle(16)
        }
        asked("Which database should the project use?", context.getString(R.string.chat_plan_of, 1, 3))
        ui.onNodeWithTag("ask-terminal-$card").assertDoesNotExist()
        node("question-skip").assertTextEquals(context.getString(R.string.card_skip))
        tap("choice-choice-2")
        tap("question-answer")
        // It did not go: why, what was chosen still is, and the way there.
        seen("refused-$card")
        node("choice-choice-2").assertIsSelected()
        seen("ask-terminal-$card")
        tap("ask-terminal-$card")
        seen("chat", false)
        type("\r")
        shows("Which checks")
        tap("workspace-form")
        seen("chat")
        // The next one is answered here, with words of one's own.
        asked("Which checks should run before a commit?", context.getString(R.string.chat_plan_of, 2, 3))
        ui.onNodeWithTag("refused-$card").assertDoesNotExist()
        tap("choice-choice-1")
        tap("choice-choice-3")
        // In the field, which says so, and beside what is chosen.
        hints(R.string.card_own)
        node(FIELD).performTextInput("and lint")
        settle()
        if (exists("card-folded")) { tap("card-folded"); settle(12) }
        tap("question-answer")
        asked("Where does it go out?", context.getString(R.string.chat_plan_of, 3, 3))
        tap("choice-choice-1")
        tap("question-answer")
        // One was answered there: all are shown before they go.
        asked("Send these answers?", null)
        ui.onNodeWithTag("ask-terminal-$card").assertDoesNotExist()
        room.press("allow-main-$card", card)
        fun told(words: String) = waitFor(words, 20_000) { room.items.any { it.kind == "text" && words in it.text } }
        told("Told: Which database should the project use? = half")
        for (words in listOf("Which database should the project use?  half", "Where does it go out?  GitHub",
            "Which checks should run before a commit?  Unit tests, Format, and lint"))
            ui.waitUntil(10_000) { ui.onAllNodesWithText(words, substring = true).fetchSemanticsNodes().isNotEmpty() }
        // A plan stands in the conversation. Two quick presses on Send say it once, and the second does not stop what it began.
        node(FIELD).performTextInput("plan burns")
        settle()
        node("chat-send").performTouchInput { doubleClick() }
        asked("Start on this plan?", null)
        told("Landing burns start too late")
        assertEquals(1, room.said("plan burns").size)
        // What to change in it goes with the no.
        node(FIELD).performTextInput("Leave out 2.")
        settle()
        if (exists("card-folded")) { tap("card-folded"); settle(12) }
        seen("deny-$card")
        tap("deny-$card")
        told("Told: to change: Leave out 2.")
        waitFor("what was said with it") { room.items.any { it.kind == "user" && it.text == "Leave out 2." } }
        // A lone question has no other to go on to.
        node(FIELD).performTextInput("ask lone")
        settle(10)
        tap("chat-send")
        asked("Tea or coffee?", null)
        node("question-skip").assertTextEquals(context.getString(R.string.chat_stop))
        tap("question-skip")
        waitFor("stopped") { room.asking == null && room.state?.working != true }
        assertNull("no failure said", ask { host.notice })
    }

    /** The mark in the field: which profile answers, what it may do unasked and its model, each changed from there at once; what its plan has left is
     * where its model is chosen by "/model". For `profiles=yes`, open. */
    @Test fun whoAnswersIsSaidAndChangedInTheField() {
        begin()
        val host = main()
        waitFor("its profiles", 20_000) { host.agentProfiles?.any { it.id == "claude@work" } == true }
        // The second profile is signed in, and its plan tells what it has left.
        main { host.selectedSession!!.write("rm -f ~/work-home/signed-out\r".toByteArray()) }
        val before = ask { host.selected }
        start("claude@work", chat = true)
        var chat: ChatRoom? = null
        waitFor("its chat", 30_000) { chat = host.selected?.takeIf { it != before }?.let(host::chat); chat != null }
        val room = chat!!
        waitFor("its profile said") { host.sidebar.profiles[room.terminal] == "claude@work" }
        seen(FIELD)
        type("Hello")
        tap("chat-send")
        waitFor("the trust question or an answer", 30_000) { room.asking?.json?.optBoolean("trust") == true || room.items.any { it.kind == "text" } }
        main { room.asking?.takeIf { it.json.optBoolean("trust") }?.let { asking -> host.scope.launch { room.line.answer(asking.id, "trust") } } }
        waitFor("its answer", 30_000) { room.items.any { it.kind == "text" } }
        waitFor("its model", 20_000) { room.state?.option("model") != null }
        hide()
        seen("chat-options")
        node("chat-options").assert(hasContentDescription("Claude Code · Work"))
        fun said() = node("chat-options").fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription).orEmpty()
        val model = ask { room.state!!.option("model")!! }
        assertTrue(said(), said().startsWith(model.shown))
        val other = model.choices.first { it.id != model.value }
        tap("chat-options")
        seen("chat-model")
        tap("chat-model")
        seen("option-model-${other.id}")
        tap("option-model-${other.id}")
        waitFor("another model", 10_000) { room.state?.option("model")?.value == other.id }
        ui.waitUntil(10_000) { said().startsWith(ask { room.state!!.option("model")!!.shown }) }
        type("/model")
        tap("suggest-/model")
        seen("chat-start-sheet")
        assertEquals("", words())
        seen("chat-start-model")
        tap("chat-start-done")
        seen("chat-start-sheet", there = false)
        assertEquals(AgentProgram.Claude, ask { ChatStart.agent(host.facts[room.terminal], room.hello?.agent) })
        assertNull("no failure said", ask { host.notice })
    }

    private companion object {
        const val FIELD = "chat-field"
        /** A chat of the sample whose agent works all along. */
        const val WORKS = "Measure the hidden panes"
        /** Opened, turned, and folded to the narrowest. */
        val FOLDS = listOf(951 to 669, 669 to 951, 360 to 840)
    }
}
