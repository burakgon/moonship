package com.bgnresearch.moonship

import android.content.res.Configuration
import android.graphics.Bitmap
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.Locale
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What ran in a turn: under its answer, in What Ran, and what one of it printed. In windows of several sizes, with the largest words and in Turkish. No computer
 * and no sign-in is needed. */
internal class WhatRanTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private data class Shown(val width: Dp = 411.dp, val high: Dp = 1_300.dp, val text: Float = 1f, val language: String = "en")
    private var shown by mutableStateOf(Shown())
    private var chat by mutableStateOf<ToldChat?>(null)
    private lateinit var settings: Preferences

    /** Draws [content] of a chat that is told [set], in a window of its own size and language. */
    private fun draw(vararg set: JSONObject, content: @Composable ToldChat.() -> Unit = { Rows() }) {
        settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = told(*set) }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    key(shown, chat) { InWindow(shown.width, shown.high, shown.text, shown.language) { chat?.content() } }
                }
            }
        }
        ui.waitForIdle()
    }

    /** The conversation in the phone's own window, and What Ran of its turn "t" opened over it. */
    private fun open(vararg set: JSONObject) {
        settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = told(*set) }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) { chat?.Rows() }
                chat?.let { ChatRanSheet(it.room) }
            }
        }
        tap("ran-of-t")
        seen("ran-sheet")
    }
    private fun told(vararg set: JSONObject) = ToldChat(ui.activity, "fork").apply { tells(*set) }

    private fun <T> main(block: ToldChat.() -> T): T = ui.runOnUiThread<T> { chat!!.block() }.also { ui.waitForIdle() }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun seen(tag: String) = ui.waitUntil("$tag is there", 5_000) { there(tag) }
    private fun gone(tag: String) = ui.waitUntil("$tag is gone", 5_000) { !there(tag) }
    private fun tap(tag: String) {
        seen(tag)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    private fun back() {
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        ui.waitForIdle()
    }

    /** How many pixels a dp of the window is: it is drawn smaller where the device has no room for it. */
    private fun dp() = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / shown.width.value
    /** The app's words in the language of the window. */
    private fun own() = ui.activity.createConfigurationContext(Configuration().apply { setLocale(Locale.forLanguageTag(shown.language)) })
    /** Where all that has a name for a test stands, whether or not it is in sight. */
    private fun places(): Map<String, Rect> = ui.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.TestTag), useUnmergedTree = true).fetchSemanticsNodes()
        .associate { it.config[SemanticsProperties.TestTag] to Rect(it.positionInRoot, Size(it.size.width.toFloat(), it.size.height.toFloat())) }
    /** The words one sees in what carries [tag]. */
    private fun said(tag: String): String =
        ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)) and SemanticsMatcher.keyIsDefined(SemanticsProperties.Text), useUnmergedTree = true).fetchSemanticsNodes()
            .filter { it.layoutInfo.isPlaced }.joinToString(" | ") { node -> node.config[SemanticsProperties.Text].joinToString("") { it.text } }

    /** A turn that is over and tells [ran] of what ran in it; and in [files] how many it changed, and by how many lines. */
    private fun turn(id: String, at: Int, ran: String, files: Triple<Int, Int, Int>? = null) = turn(id).put("at", at).put("ran", JSONObject("{$ran}"))
        .apply { if (files != null) put("files", files.first).put("add", files.second).put("del", files.third) }
    private fun run(id: String, command: String, printed: String? = null) = step(id, "t", "run").put("at", 10 + id.drop(1).toInt()).put("title", "Ran").put("what", command).putOpt("out", printed)
    private fun answer(id: String, turn: String, at: Int) = words(id, turn, "The wait stops growing at the limit.").put("at", at)

    // Under an answer

    /** Beside the files or over them, by what there is room for: no word of it is cut, no button goes, and none lies on another. What is wrong with what ran, or not
     * known, is over them wherever it is. */
    @Test fun nothingUnderAnAnswerIsCutOrMissing() {
        val all = LINES.flatMapIndexed { n, (ran, _) -> FILES.mapIndexed { f, files -> Triple("$n-$f", ran, files) } }
        draw(*all.flatMapIndexed { at, (id, ran, files) -> listOf(turn("t$id", 2 * at, ran, files), answer("x$id", "t$id", 2 * at + 1)) }.toTypedArray())
        val wrong = mutableListOf<String>()
        for (language in listOf("en", "tr")) for ((width, text) in WINDOWS) {
            main { shown = Shown(width.dp, text = text, language = language) }
            val places = places()
            for ((id, _, files) in all) wrong += faults(places, id, files != null, LINES[id.substringBefore('-').toInt()].second).map { "$shown $it" }
            for (words in ui.cutIn("window")) if (words !in buttons()) wrong += "$shown: “$words” is cut"
        }
        // The newest answer's buttons have their words, too, where there is room for them.
        for ((id, ran, files) in all) {
            main {
                shown = Shown()
                chat = told(turn("t$id", 1, ran, files), answer("x$id", "t$id", 2))
            }
            for (language in listOf("en", "tr")) for ((width, text) in WINDOWS) {
                main { shown = Shown(width.dp, text = text, language = language) }
                wrong += faults(places(), id, files != null, LINES[id.substringBefore('-').toInt()].second).map { "newest $shown $it" }
                for (words in ui.cutIn("window")) if (words !in buttons()) wrong += "newest $shown: “$words” is cut"
            }
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    /** The words of the buttons under an answer, which are there whole or not at all. */
    private fun buttons() = listOf(R.string.copy).map { own().getString(it) }

    /** What is wrong with where the foot of the turn t[id] has its parts. */
    private fun faults(places: Map<String, Rect>, id: String, files: Boolean, alone: Boolean): List<String> = buildList {
        val window = places.getValue("window")
        val dp = window.width / shown.width.value
        val told = places["ran-of-t$id"]
        val others = listOfNotNull(if (files) "files-t$id" else null, "copy-x$id", "answer-more-x$id").associateWith { places[it] }
        val all = others + ("ran-of-t$id" to told)
        for ((tag, place) in all) if (place == null) add("$tag is missing") else {
            if (place.height < 47 * dp || place.width < 47 * dp) add("$tag is too small for a finger: ${place.size}")
            if (place.left < window.left - 1 || place.right > window.right + 1) add("$tag is not inside: $place")
            for ((other, there) in all) if (there != null && other > tag && place.deflate(1f).overlaps(there.deflate(1f))) add("$tag $place lies on $other $there")
        }
        if (told == null) return@buildList
        val over = others.values.filterNotNull().all { it.top >= told.bottom - 1.5f }
        val beside = others.values.filterNotNull().all { kotlin.math.abs(it.center.y - told.center.y) < 1.5f }
        if (!over && !beside) add("ran-of-t$id is neither over the others nor beside them: $all")
        if (alone && !over) add("ran-of-t$id is not on a line of its own")
        if (!alone && over && shown.width >= 820.dp && shown.text == 1f) add("ran-of-t$id is on a line of its own")
    }

    /** Where there is less room the others' words go first, then some of its own, and last it stands over them, in all its words again. Whoever listens hears them all. */
    @Test fun itSaysItInFewerWordsBeforeAnyButtonGoes() {
        draw(turn("t", 1, PASSED, Triple(3, 64, 12)), answer("x", "t", 2))
        for ((language, words, short) in listOf(Triple("en", "412 tests passed", "412 tests"), Triple("tr", "412 test geçti", "412 test"))) {
            val ways = (820 downTo 280 step 12).map { width ->
                main { shown = Shown(width.dp, language = language) }
                ui.onNodeWithTag("ran-of-t").assertContentDescriptionEquals(words)
                val (ran, files, copy) = places().let { all -> listOf("ran-of-t", "files-t", "copy-x").map(all::getValue) }
                val seen = said("ran-of-t")
                when {
                    ran.bottom <= files.top + 1 -> "over them, $seen"
                    copy.width > 60 * dp() -> "beside words, $seen"
                    else -> "beside signs, $seen"
                }
            }.distinct()
            // As its own words became fewer the others' may have room once more.
            assertEquals(listOf("beside words, $words", "beside signs, $words", "beside signs, $short", "over them, $words"), ways - "beside words, $short")
        }
    }

    /** A turn that tells nothing of it has the foot it had. */
    @Test fun aTurnThatTellsNothingHasItsFilesAlone() {
        draw(turn("t").put("at", 1).put("files", 3).put("add", 64).put("del", 12), answer("x", "t", 2))
        assertTrue(there("files-t"))
        assertFalse(there("ran-of-t"))
        // As its computer has read it: the button comes, whatever stood there, and goes again.
        main { tells(turn("t", 1, PASSED, Triple(3, 64, 12))) }
        assertEquals("412 tests", said("ran-of-t"))
        main { tells(turn("t", 1, """"line":"failed","about":"tests","n":1,"of":43""", Triple(3, 64, 12))) }
        assertEquals("1 of 43 tests failed", said("ran-of-t"))
        main { tells(turn("t").put("at", 1).put("files", 3).put("add", 64).put("del", 12)) }
        assertFalse(there("ran-of-t"))
        assertTrue(there("files-t"))
    }

    // What Ran

    @Test fun aPressOpensTheRowsAndARunInTheirPlace() {
        open(turn("t", 1, ALL).put("access", "auto"), run("s1", "npm test", "Tests: 96 passed"), run("s2", "cargo clippy --all-targets"), answer("x", "t", 20))
        assertEquals(listOf("run-s1 npm test", "run-s2 cargo clippy --all-targets", "others", "answer-0", "access"), rows())
        ui.onNodeWithTag("ran-title").assertTextEquals("What Ran")
        ui.onNodeWithTag("ran-row-run-s1 npm test").assertTextEquals("npm test", "96 passed · 8\u00A0s", "Files changed after this.")
        ui.onNodeWithTag("ran-row-others").assertTextEquals("4 other commands", "1 failed")
        ui.onNodeWithTag("ran-row-answer-0").assertTextEquals("Allowed git push", "MacBook")
        for ((row, place) in places()) if (row.startsWith("ran-row-")) assertTrue("$row $place", place.height >= 48 * ui.density.density)
        // A run, and back to the rows with the phone's own way back and with the sheet's.
        tap("ran-row-run-s1 npm test")
        seen("ran-output")
        assertEquals(emptyList<String>(), rows())
        ui.onNodeWithTag("ran-title").assertTextEquals("npm test", "96 passed · 8\u00A0s")
        ui.onNodeWithTag("ran-command", useUnmergedTree = true).assertTextEquals("npm test")
        assertEquals("Files changed after this.", said("ran-output").split(" | ")[1])
        assertTrue(said("ran-output"), "Tests: 96 passed" in said("ran-output"))
        back()
        gone("ran-output")
        assertEquals(5, rows().size)
        tap("ran-row-run-s2 cargo clippy --all-targets")
        seen("ran-nothing")
        tap("ran-back")
        gone("ran-output")
        assertEquals(5, rows().size)
        back()
        gone("ran-sheet")
        assertNull(main { room.ran.turn })
        tap("ran-of-t")
        tap("ran-close")
        gone("ran-sheet")
        assertNull(main { room.ran.turn })
    }

    /** In a work with several repositories each says which it was in, and so does the page of one. The command to copy goes where that was. */
    @Test fun aRunSaysWhichOfSeveralRepositoriesItWasIn() {
        open(turn("t", 1, PLACES), run("s1", "cargo test", "42 passed"), answer("x", "t", 20))
        ui.onNodeWithTag("ran-row-run-s1 cargo test").assertTextEquals("cargo test", "in web", "42 passed")
        ui.onNodeWithTag("ran-row-run-s2 cd ../server && cargo test").assertTextEquals("cargo test", "in server", "17 passed · 8\u00A0s", "Files changed after this.")
        ui.onNodeWithTag("ran-row-run-s4 cd /home/dev && npm run build").assertTextEquals("cd /home/dev && npm run build", "passed")
        tap("ran-row-run-s2 cd ../server && cargo test")
        seen("ran-output")
        ui.onNodeWithTag("ran-title").assertTextEquals("cargo test", "in server · 17 passed · 8\u00A0s")
        ui.onNodeWithTag("ran-command", useUnmergedTree = true).assertTextEquals("cd ../server && cargo test")
    }

    /** A command's letters stand as close as those of the other rows, with a repository's name beside it or without one. */
    @Test fun aCommandIsSetAsTheOtherRowsAre() {
        open(turn("t", 1, """$PLACES,"others":4"""), run("s1", "cargo test", "42 passed"), answer("x", "t", 20))
        fun apart(row: String, words: String) = mutableListOf<TextLayoutResult>().also {
            val _ = ui.onNode(hasText(words) and hasAnyAncestor(hasTestTag("ran-row-$row")), useUnmergedTree = true).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(it)
        }.single().layoutInput.style.letterSpacing
        val row = apart("others", "4 other commands")
        assertEquals(row, apart("run-s4 cd /home/dev && npm run build", "cd /home/dev && npm run build"))
        assertEquals(row, apart("run-s1 cargo test", "cargo test"))
    }

    /** The rows of What Ran, from top to bottom. */
    private fun rows() = places().filterKeys { it.startsWith("ran-row-") }.entries.sortedBy { it.value.top }.map { it.key.removePrefix("ran-row-") }

    /** They have no output of their own there: they are in the turn, which is opened at each command. */
    @Test fun thoseWithoutARowAreInTheTurnThatOpens() {
        open(turn("t", 1, ALL), run("s1", "npm test"), run("s2", "cargo clippy --all-targets"), run("s3", "git status"), answer("x", "t", 20))
        assertFalse(there("step-s3"))
        tap("ran-row-others")
        gone("ran-sheet")
        seen("step-s3")
        assertEquals("ft", main { room.goTo?.row })
        assertNull(main { room.ran.turn })
    }

    /** With no row to show the button opens the turn itself. */
    @Test fun aTurnWithoutARowIsOpenedItself() {
        draw(turn("t", 1, """"line":"pictures","pictures":2"""), run("s1", "git status"), answer("x", "t", 20))
        tap("ran-of-t")
        seen("step-s1")
        assertNull(main { room.ran.turn })
    }

    /** They are seen as they were while the conversation comes anew, and go with their turn. */
    @Test fun theRowsStayWhileTheConversationComesAnewAndGoWithTheirTurn() {
        val set = arrayOf(turn("t", 1, ALL), run("s1", "npm test"), answer("x", "t", 20))
        open(*set)
        val rows = rows()
        main { beginsAnew() }
        assertEquals("what was here stands until all of it is told", listOf("t", "s1", "x"), main { room.items.map { it.id } })
        assertEquals(rows, rows())
        main { tells(*set) }
        main { isReady() }
        assertEquals(rows, rows())
        // It has another row now, and then nothing to tell any more.
        main { tells(turn("t", 1, """$ALL,"unseen":true""")) }
        assertEquals(rows + "unseen", rows())
        main { tells(turn("t").put("at", 1)) }
        gone("ran-sheet")
        assertNull(main { room.ran.turn })
    }

    // What a run printed

    /** Line [n] of what one prints. */
    private fun line(n: Int) = "line $n of the output"
    private fun lines(range: IntRange) = range.joinToString("\n", transform = ::line)
    /** Where line [n] stands in the page, if it is laid out. */
    private fun at(n: Int): Rect? {
        val node = ui.onAllNodes(hasText(line(n), substring = true) and hasAnyAncestor(hasTestTag("ran-output")), useUnmergedTree = true).fetchSemanticsNodes().firstOrNull() ?: return null
        val laid = mutableListOf<TextLayoutResult>()
        val _ = node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
        val within = laid.single().let { it.getLineForOffset(it.layoutInput.text.text.lines().takeWhile { one -> one != line(n) }.sumOf { one -> one.length + 1 }) }
        return Rect(0f, node.positionInRoot.y + laid.single().getLineTop(within), 1f, node.positionInRoot.y + laid.single().getLineBottom(within))
    }
    private fun page() = ui.onNodeWithTag("ran-output").fetchSemanticsNode().boundsInRoot
    /** Whether line [n] is in sight whole. */
    private fun sees(n: Int): Boolean = at(n)?.let { it.top >= page().top - 1 && it.bottom <= page().bottom + 1 } == true
    /** Moves what is there by [by] dp, slowly: none of it goes on by itself. */
    private fun drags(by: Int) = ui.onNodeWithTag("ran-output").performTouchInput {
        down(center)
        val step = by.dp.toPx() / 20
        moveBy(Offset(0f, if (by > 0) viewConfiguration.touchSlop else -viewConfiguration.touchSlop))
        repeat(20) { moveBy(Offset(0f, step), 40) }
        advanceEventTime(300)
        up()
    }.also { ui.waitForIdle() }

    /** Opens a run of which the phone has the lines from 301 to 400: the 300 before them are on their way until the chat answers. */
    private fun openLong() {
        val before = lines(1..300).length + 1
        open(turn("t", 1, CHECKED), run("s1", "make check", lines(301..400)).put("cut", before), answer("x", "t", 20))
        main {
            wholes["s1"] = run("s1", "make check", lines(1..400) + "\n\n")
            waits += "item"
        }
        tap("ran-row-run-s1 make check")
        ui.waitUntil("it is asked for", 5_000) { main { heard("item") }.isNotEmpty() }
        assertTrue("${at(400)} in ${page()}", sees(400))
    }
    private fun comes() {
        main { answers() }
        ui.waitUntil("it has come", 5_000) { main { room.ran.whole } != null }
        ui.waitForIdle()
    }

    /** The phone has the end of a long output, which is what one sees; the rest is asked for and comes over it. */
    @Test fun theRestOfAnOutputComesOverWhatIsThere() {
        openLong()
        val stood = listOf(380, 400).map { at(it)!!.top }
        // While it is on its way the page says so where it will be.
        ui.onNodeWithTag("ran-output").performScrollToIndex(1)
        seen("ran-reads")
        ui.onNodeWithTag("ran-output").performTouchInput { repeat(12) { swipeUp(durationMillis = 60) } }
        ui.waitForIdle()
        assertEquals(stood, listOf(380, 400).map { at(it)!!.top })
        comes()
        assertEquals(stood, listOf(380, 400).map { at(it)!!.top })
        ui.onNodeWithTag("ran-output").performScrollToIndex(0)
        assertTrue(sees(1))
        assertFalse(there("ran-reads") || there("ran-again") || there("ran-cut"))
        assertEquals("s1", main { heard("item") }.single().getString("id"))
    }

    /** Whoever went up in it meanwhile has the same lines in front of them. */
    @Test fun whatIsReadStaysWhereItIsAsTheRestComes() {
        openLong()
        drags(300)
        val stood = listOf(370, 380).map { at(it)!!.top }
        assertFalse(sees(400))
        comes()
        assertEquals(stood, listOf(370, 380).map { at(it)?.top })
    }

    @Test fun whatDoesNotComeIsSaidAndIsAskedForAgain() {
        open(turn("t", 1, CHECKED), run("s1", "make check", lines(301..304)).put("cut", 7_000), answer("x", "t", 20))
        main {
            refuses["item"] = "It is busy."
            wholes["s1"] = run("s1", "make check", lines(1..304)).put("cut", 2_500_000)
        }
        tap("ran-row-run-s1 make check")
        seen("ran-again")
        ui.onNodeWithTag("ran-again").assertTextEquals("The rest didn’t come. Press again to fetch it.")
        assertTrue(sees(304))
        main { refuses.clear() }
        tap("ran-again")
        gone("ran-again")
        assertEquals(2, main { heard("item") }.size)
        // The computer has no more of it than this.
        ui.onNodeWithTag("ran-output").performScrollToIndex(1)
        seen("ran-cut")
        ui.onNodeWithTag("ran-cut").assertTextEquals("The first 2.5\u00A0MB are not shown.")
    }

    /** Without a connection there are the rows, and of an output what the phone holds. The rest comes by itself with the next one, asked for once. */
    @Test fun withoutAConnectionWhatIsHereIsReadAndTheRestComesWithTheNext() {
        open(turn("t", 1, CHECKED), run("s1", "make check", lines(301..304)).put("cut", 7_000), answer("x", "t", 20))
        main {
            wholes["s1"] = run("s1", "make check", lines(1..304))
            leaves()
        }
        assertEquals(listOf("run-s1 make check"), rows())
        tap("ran-row-run-s1 make check")
        seen("ran-again")
        assertTrue(sees(304))
        tap("ran-again")
        assertEquals(0, main { heard("item") }.size)
        main { returns() }
        ui.waitUntil("it has come", 5_000) { main { room.ran.whole } != null }
        gone("ran-again")
        assertTrue(sees(304))
        assertEquals(1, main { heard("item") }.size)
        ui.onNodeWithTag("ran-output").performScrollToIndex(0)
        assertTrue(sees(1))
    }

    /** Of one that goes on the end is seen as more of it comes, until someone goes up, however little, and again once they are back at it. */
    @Test fun theEndOfAnOutputIsFollowedUntilSomeoneGoesUp() {
        fun goes(until: Int) = run("s1", "make check", lines(1..until)).put("state", "doing")
        open(turn("t", 1, GOING), goes(120), answer("x", "t", 20))
        ui.onNodeWithTag("ran-row-run-s1 make check").assertTextContains("running")
        tap("ran-row-run-s1 make check")
        seen("ran-output")
        assertTrue("${at(120)} in ${page()}", sees(120))
        main { tells(goes(130)) }
        assertTrue("${at(130)} in ${page()}", sees(130))
        drags(30)
        assertFalse(sees(130))
        val stood = at(110)!!.top
        main { tells(goes(140)) }
        assertEquals(stood, at(110)!!.top, 1f)
        main { tells(goes(150)) }
        assertEquals(stood, at(110)!!.top, 1f)
        // Back at the end by hand.
        ui.onNodeWithTag("ran-output").performTouchInput { repeat(4) { swipeUp(durationMillis = 60) } }
        ui.waitForIdle()
        assertTrue("${at(150)} in ${page()}", sees(150))
        main { tells(goes(160)) }
        assertTrue("${at(160)} in ${page()}", sees(160))
        // It ends, and says so over it.
        main { tells(turn("t", 1, CHECKED), goes(161).put("state", "done")) }
        ui.onNodeWithTag("ran-title").assertTextEquals("make check", "42 passed · 20\u00A0s")
        assertTrue("${at(161)} in ${page()}", sees(161))
        assertEquals("nothing of it is missing", 0, main { heard("item") }.size)
    }

    /** The conversation came anew without one that goes on and is open, so that it was asked for: what it prints after that is seen, and how it ends. */
    @Test fun oneThatGoesOnIsNotLeftAsItWasOnceAskedFor() {
        fun goes(until: Int) = run("s1", "make check", lines(1..until)).put("state", "doing")
        fun told(until: Int) = arrayOf(turn("t", 1, GOING), goes(until), answer("x", "t", 20))
        open(*told(10))
        tap("ran-row-run-s1 make check")
        assertTrue(sees(10))
        main { wholes["s1"] = goes(20) }
        main { beginsAnew() }
        main { tells(turn("t", 1, GOING), answer("x", "t", 20)) }
        main { isReady() }
        ui.waitUntil("it was asked for", 5_000) { main { heard("item") }.isNotEmpty() }
        ui.waitUntil("what it is asked for stands there", 5_000) { sees(20) }
        main { tells(*told(30)) }
        assertTrue("${at(30)} in ${page()}", sees(30))
        main { tells(turn("t", 1, CHECKED), run("s1", "make check", lines(1..40))) }
        assertTrue("${at(40)} in ${page()}", sees(40))
    }

    /** Of one that was begun early in a long turn the phone may hold nothing. What it has printed so far is seen, then what more it prints, and all of it once it has
     * ended, without a touch. */
    @Test fun oneThatGoesOnIsSeenWhereThePhoneHoldsNothingOfIt() {
        fun goes(until: Int) = run("s1", "make check", lines(1..until)).put("state", "doing")
        open(turn("t", 1, GOING), answer("x", "t", 20))
        main { wholes["s1"] = goes(10) }
        tap("ran-row-run-s1 make check")
        ui.waitUntil("it has come", 5_000) { at(10) != null }
        assertTrue("${at(10)} in ${page()}", sees(10))
        assertFalse("nothing more is waited for", there("ran-reads") || there("ran-again"))
        main { tells(goes(20)) }
        assertTrue("${at(20)} in ${page()}", sees(20))
        // The phone is told the end of what it printed, and asks for the rest.
        main {
            wholes["s1"] = run("s1", "make check", lines(1..400))
            tells(turn("t", 1, CHECKED), run("s1", "make check", lines(301..400)).put("cut", lines(1..300).length + 1))
        }
        ui.waitUntil("all of it has come", 5_000) { main { room.ran.whole } != null }
        ui.waitForIdle()
        ui.onNodeWithTag("ran-title").assertTextEquals("make check", "42 passed · 20\u00A0s")
        assertTrue("${at(400)} in ${page()}", sees(400))
        assertEquals(2, main { heard("item") }.size)
        ui.onNodeWithTag("ran-output").performScrollToIndex(0)
        assertTrue(sees(1))
        assertFalse(there("ran-reads") || there("ran-again") || there("ran-cut"))
    }

    /** One that goes on and has printed nothing yet is not waited for, and that it printed nothing is said once it has ended. */
    @Test fun oneThatHasPrintedNothingYetSaysSoOnceItHasEnded() {
        open(turn("t", 1, GOING), answer("x", "t", 20))
        main { wholes["s1"] = run("s1", "make check").put("state", "doing") }
        tap("ran-row-run-s1 make check")
        ui.waitUntil("it has come", 5_000) { main { room.items.any { it.id == "s1" } } }
        ui.waitForIdle()
        ui.onNodeWithTag("ran-title").assertTextEquals("make check", "running")
        assertFalse(there("ran-reads") || there("ran-again") || there("ran-nothing"))
        main { tells(turn("t", 1, CHECKED), run("s1", "make check")) }
        seen("ran-nothing")
        assertFalse(there("ran-reads") || there("ran-again"))
        assertEquals(1, main { heard("item") }.size)
    }

    // How it looks

    /** The button in each of its ways, the rows, and an output, in many looks: no word is cut but of a long command, which is whole once it is opened, and nothing falls
     * out at a side. With `capture=yes` it leaves a picture of each. */
    @Test fun nothingOfItIsCutInAnyLook() {
        draw { if (page) Column(Modifier.fillMaxSize().background(ink.sheet)) { RanPage(room, "t") {} } else Rows() }
        val wrong = mutableListOf<String>()
        for ((theme, window) in LOOKS) for (name in listOf("feet", "rows", "printed", "places", "placed")) {
            main {
                settings.selectTheme(theme)
                shown = window
                page = name != "feet"
                chat = if (name == "feet") feet() else told(turn("t", 1, if (name.startsWith("place")) PLACES else EVERY).put("access", "full"), run("s3", LONG, REPORT), answer("x", "t", 20))
                if (name in setOf("printed", "placed")) chat!!.room.ran.run { open("t"); open(ChatRan.of(chat!!.room.items.first(), appWords(), Locale.forLanguageTag(window.language))!!.runs[2]) }
            }
            ui.mainClock.advanceTimeBy(1_000)
            ui.waitForIdle()
            val at = "$theme-${window.language}-${window.text}-${window.width.value.toInt()}-$name"
            hold(at, wrong)
            shot(at)
        }
        assertEquals("", wrong.joinToString("\n"))
    }
    private var page by mutableStateOf(false)
    private fun appWords(): Words = own().let { words -> { id, values -> words.resources.let { if (it.getResourceTypeName(id) == "plurals") it.getQuantityString(id, values[0] as Int, *values) else it.getString(id, *values) } } }

    private fun feet() = told(turn("a", 1, PASSED, Triple(3, 64, 12)), answer("xa", "a", 2), turn("b", 3, """"line":"failed","about":"tests","n":1,"of":43""", Triple(2, 31, 9)), answer("xb", "b", 4),
        turn("c", 5, """"line":"then","about":"tests","then":"cargo fmt"""", Triple(1, 4, 2)), answer("xc", "c", 6), turn("d", 7, """"line":"untested"""", Triple(1, 6, 1)), answer("xd", "d", 8),
        turn("e", 9, """"line":"pictures","pictures":3,"clips":[{"step":"s","path":"/w/a.mp4"}]"""), answer("xe", "e", 10), turn("f", 11, """"line":"unknown","about":"tests""""), answer("xf", "f", 12),
        turn("g", 13, """"line":"running","about":"tests"""", Triple(12, 1_240, 386)), answer("xg", "g", 14), turn("h", 15, """"line":"commands","n":6"""), answer("xh", "h", 16),
        turn("i", 17, PASSED), answer("xi", "i", 18))

    private fun hold(at: String, wrong: MutableList<String>) {
        val window = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInRoot
        // Of the long command its row has the first lines, and the head of its page the beginning.
        for (words in ui.cutIn("window")) if (words !in buttons() && !LONG.startsWith(words.replace("\u200b", "").take(20))) wrong += "$at: “${words.take(40)}” is cut"
        for (node in ui.onAllNodes(hasClickAction()).fetchSemanticsNodes()) {
            val named = node.config.getOrNull(SemanticsProperties.TestTag) ?: node.config.getOrNull(SemanticsProperties.ContentDescription)?.firstOrNull() ?: "?"
            if (node.size.height < 47 * dp() || node.size.width < 47 * dp()) wrong += "$at: $named is ${node.size} and too small to be pressed"
            val left = node.positionInRoot.x
            if (left < window.left - 1 || left + node.size.width > window.right + 1) wrong += "$at: $named from $left, ${node.size.width} wide, is not inside $window"
        }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()),
            at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-ran-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        all.recycle()
        image.recycle()
    }

    private companion object {
        const val PASSED = """"line":"passed","about":"tests","n":412"""
        const val CHECKED = """"line":"passed","about":"tests","n":42,"runs":[{"step":"s1","kind":"tests","what":"make check","how":"passed","passed":42,"ms":20000}]"""
        const val GOING = """"line":"running","about":"tests","runs":[{"step":"s1","kind":"tests","what":"make check","how":"running"}]"""
        /** Tests that came through before the last change, a check, and what else its turn had. */
        const val ALL = """"line":"stale","was":"passed","about":"tests","runs":[{"step":"s1","kind":"tests","what":"npm test","how":"passed","passed":96,"ms":8200,"stale":true},
            {"step":"s2","kind":"lint","what":"cargo clippy --all-targets","how":"passed","ms":31000}],"others":4,"othersFailed":1,
            "answers":[{"ask":"a1","said":"yes","what":"git push","by":"MacBook"}],"allowed":1"""
        /** Each line, and whether it has one of its own. */
        val LINES = listOf(
            """"line":"passed","about":"tests","n":12418""" to false, """"line":"failed","about":"tests","n":1,"of":43""" to true, """"line":"stale","was":"failed","about":"format"""" to true,
            """"line":"stale","was":"passed","about":"checks"""" to true, """"line":"then","about":"checks","then":"npx prettier --write"""" to true, """"line":"running","about":"checks"""" to false,
            """"line":"none","about":"tests"""" to false, """"line":"unfinished","about":"tests"""" to true, """"line":"unknown","about":"checks"""" to true, """"line":"untested"""" to false,
            """"line":"commands","n":128""" to false, """"line":"pictures","pictures":3,"clips":[{"step":"s","path":"/w/a.mp4"}]""" to false,
            """"line":"answers","allowed":2,"refused":1""" to false, """"line":"of a newer computer"""" to false,
        )
        val FILES = listOf(null, Triple(1, 6, 1), Triple(12, 1_240, 386))
        val WINDOWS = listOf(840 to 1f, 411 to 1f, 360 to 1f, 360 to 1.3f, 411 to 2f, 320 to 2f)

        const val LONG = "cargo nextest run --workspace --all-features --exclude orbit-window --retries 2 --no-fail-fast --test-threads 8 --profile thorough -- retry::backoff retry::client retry::limits queue::order"
        val REPORT = (1..30).joinToString("\n") { "test retry::waits_twice_as_long_$it ... ok" } + "\n\ntest result: ok. 412 passed; 0 failed; 3 ignored; finished in 141.31s\n"
        /** A row of every kind. */
        val EVERY = """"line":"failed","about":"tests","n":1,"of":43,"runs":[
            {"step":"s1","kind":"tests","what":"cargo test -p orbit retry","how":"failed","failed":1,"passed":42,"exit":101,"ms":21000,"stale":true},
            {"step":"s2","kind":"tests","what":"cargo test -p orbit retry","how":"failed","failed":1,"passed":42,"exit":101,"ms":21000},
            {"step":"s3","kind":"tests","what":"$LONG","how":"passed","passed":12412,"skipped":3,"ms":148000,"times":2},
            {"step":"s4","kind":"build","what":"make test | tail -3","how":"unknown","why":"piped","hid":"tail"},
            {"step":"s5","kind":"tests","what":"cargo test --workspace","how":"unfinished"},
            {"step":"s6","kind":"tests","what":"pytest -k nothing","how":"none","ms":1200},
            {"step":"s7","kind":"lint","what":"cargo clippy --all-targets","how":"passed","ms":31000,"in":"a1"},
            {"step":"s8","kind":"tests","what":"npm test","how":"running"}],
            "more":2,"others":4,"othersFailed":1,"clips":[{"step":"s9","path":"/Users/ada/Developer/orbit/recordings/status-page.mp4","bytes":4200000}],
            "answers":[{"ask":"a1","said":"yes","what":"git push","by":"Ada’s phone"},{"ask":"a2","said":"no","what":"rm -rf build","by":"MacBook"}],"allowed":1,"refused":1,"unseen":true"""
        /** In a work with several repositories: in its first, in another one, in one with a long name, and in none of them. */
        val PLACES = """"line":"passed","about":"tests","n":59,"runs":[
            {"step":"s1","kind":"tests","what":"cargo test","at":{"id":"1","name":"web","what":"cargo test"},"how":"passed","passed":42},
            {"step":"s2","kind":"tests","what":"cd ../server && cargo test","at":{"id":"2","name":"server","what":"cargo test"},"how":"passed","passed":17,"ms":8200,"stale":true},
            {"step":"s3","kind":"tests","what":"cd ../notes && $LONG","at":{"id":"3","name":"customer-notifications-service","what":"$LONG"},"how":"passed","passed":12412,"ms":148000},
            {"step":"s4","kind":"build","what":"cd /home/dev && npm run build","how":"passed"}]"""
        val LOOKS = listOf(
            "light" to Shown(360.dp), "dark" to Shown(360.dp, language = "tr"), "oled" to Shown(411.dp), "oled" to Shown(360.dp, text = 1.3f, language = "tr"),
            "light" to Shown(360.dp, high = 2_600.dp, text = 2f, language = "tr"), "oled" to Shown(360.dp, high = 2_600.dp, text = 2f), "light" to Shown(700.dp, high = 900.dp),
        )
    }
}
