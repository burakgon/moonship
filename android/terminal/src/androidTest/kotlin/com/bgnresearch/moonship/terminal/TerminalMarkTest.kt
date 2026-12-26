package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.os.Build
import android.os.SystemClock
import android.view.MotionEvent
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/** A finger that stays on the text marks it, also more of it than the screen shows: what is marked then, and what is copied of it. */
@RunWith(AndroidJUnit4::class)
class TerminalMarkTest {
    private lateinit var view: TerminalView

    /** With the [screen] in a real window: only there a finger that stays is told of. */
    private fun over(screen: TerminalScreen, events: Events, block: () -> Unit) =
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            scenario.onActivity {
                view = it.top
                val before = view.screen
                view.callbacks = events
                view.screen = screen
                before?.close()
            }
            block()
        }

    /** The finger is over that place of the grid, in columns and rows. */
    private fun finger(action: Int, column: Float, row: Float) {
        onMain {
            val grid = checkNotNull(view.projection)
            view.event(action, grid.left + column * grid.colWidth, grid.top + row * grid.rowHeight)
        }
        awaitFrames(1)
    }

    private fun press(column: Float, row: Float) {
        finger(MotionEvent.ACTION_DOWN, column, row)
        until("nothing is marked") { view.selection != null }
    }

    private fun until(what: String, frame: () -> Unit = {}, test: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + 8000
        var isSo = false
        while (true) {
            onMain { frame(); isSo = test() }
            if (isSo) return
            assertTrue(what, SystemClock.uptimeMillis() < end)
            awaitFrames(1)
        }
    }

    /** The program has given all that it was asked for, and its own screen is seen again. */
    private fun rest(pager: Pager) {
        var still = 0
        until("it does not come to rest", { if (pager.answer()) still = 0 else still++ }) { still > 60 }
    }

    private fun <T : Any> made(make: () -> T?): T {
        var made: T? = null
        onMain { made = make() }
        return checkNotNull(made)
    }

    private val text: String get() = made { view.selectedText }

    @Test fun aFingerThatStaysMarksTheWordAndGoesOnByCharacters() {
        val word = "./src/東京e\u0301.rs"
        val screen = made { TerminalScreen(48, 15, initial = "\u001b[3;1Hsee $word:12 now".encodeToByteArray()) }
        over(screen, Events()) {
            // On the second half of a wide character.
            press(11.5f, 2.5f)
            assertEquals(word, text)
            finger(MotionEvent.ACTION_MOVE, 19.5f, 2.5f)
            assertEquals("$word:1", text)
            finger(MotionEvent.ACTION_MOVE, 1.5f, 2.5f)
            assertEquals("ee $word", text)
            finger(MotionEvent.ACTION_UP, 1.5f, 2.5f)
            // Each end has a handle, and one can go past the other. The system's Back takes no finger from there.
            if (Build.VERSION.SDK_INT >= 29) until("Back begins at a handle") { view.systemGestureExclusionRects.size == 2 }
            finger(MotionEvent.ACTION_DOWN, 18f, 3f)
            finger(MotionEvent.ACTION_MOVE, 12.5f, 2.5f)
            assertEquals("ee ./src/東京", text)
            finger(MotionEvent.ACTION_UP, 12.5f, 2.5f)
            finger(MotionEvent.ACTION_DOWN, 1f, 2f)
            finger(MotionEvent.ACTION_MOVE, 16.5f, 2.5f)
            assertEquals("京e\u0301.r", text)
            finger(MotionEvent.ACTION_UP, 16.5f, 2.5f)
            // A tap beside it takes it away. What divides words is one by itself.
            finger(MotionEvent.ACTION_DOWN, 30.5f, 10.5f)
            finger(MotionEvent.ACTION_UP, 30.5f, 10.5f)
            onMain { assertNull(view.selection) }
            if (Build.VERSION.SDK_INT >= 29) until("Back stays away") { view.systemGestureExclusionRects.isEmpty() }
            press(18.5f, 2.5f)
            assertEquals(":", text)
            finger(MotionEvent.ACTION_UP, 18.5f, 2.5f)
        }
    }

    @Test fun atAnEdgeTheHistoryGoesOnAndAllOfItIsCopied() {
        fun rows(rows: LongRange) = rows.joinToString("\r\n") { "row $it" }
        for (isHere in listOf(true, false)) {
            var answers = false
            val asked = ArrayList<TerminalSelection>()
            val copies = ArrayList<String>()
            val events = object : Events() {
                override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) {
                    view.postDelayed({ complete(TerminalPage(top, 0, 190, rows(top..top + 9).encodeToByteArray())) }, 30)
                }
                override fun onRequestText(range: TerminalSelection, complete: (String?) -> Unit) {
                    asked += range
                    complete(if (answers) said(range.first, range.last) else null)
                }
                override fun onCopy(text: String) { copies += text }
            }
            val screen = made {
                if (isHere) TerminalScreen(24, 10, initial = rows(0L..199).encodeToByteArray(), history = TerminalHistory.FULL)
                else TerminalScreen(24, 10, 190, rows(190L..199).encodeToByteArray())
            }
            over(screen, events) {
                press(5.5f, 8.5f)
                assertEquals("198", text)
                // One that only rests near an edge pulls nothing. Beyond it the text goes on for as long as the finger stays there.
                awaitFrames(20)
                onMain { assertFalse(view.readingHistory) }
                finger(MotionEvent.ACTION_MOVE, 5.5f, -2f)
                until("the text does not go on") { view.selection!!.first.row < 140 }
                finger(MotionEvent.ACTION_MOVE, 2.5f, 5.5f)
                finger(MotionEvent.ACTION_UP, 2.5f, 5.5f)
                awaitFrames()
                onMain {
                    val range = checkNotNull(view.selection)
                    assertEquals(TerminalPosition(view.pages.rowAt(5.5), 2), range.first)
                    assertEquals(TerminalPosition(198, 6), range.last)
                    // It belongs to the text, wherever that is.
                    view.scrollToBottom()
                    assertEquals(range, view.selection)
                    assertTrue(view.copySelection())
                    if (!isHere) {
                        // Where the computer does not answer it stays marked.
                        assertEquals(range, view.selection)
                        assertTrue(copies.isEmpty())
                        answers = true
                        assertTrue(view.copySelection())
                        assertEquals(listOf(range, range), asked)
                    } else assertTrue(asked.isEmpty())
                    assertEquals(listOf(said(range.first, range.last)), copies)
                    assertNull(view.selection)
                }
            }
        }
    }

    private fun said(first: TerminalPosition, last: TerminalPosition) =
        (first.row..last.row).joinToString("\n") { "row $it".substring(if (it == first.row) first.col else 0) }

    @Test fun atAnEdgeTheTextOfAProgramGoesOnAndAllOfItIsCopied() {
        val copies = ArrayList<String>()
        val pager = made {
            object : Pager(TerminalScreen(COLUMNS, ROWS, initial = MODES)) {
                override fun onCopy(text: String) { copies += text }
            }.apply { show(100) }
        }
        fun answers() { pager.answer() }
        over(pager.screen, pager) {
            press(5.5f, 12.5f)
            assertEquals("111", text)
            finger(MotionEvent.ACTION_MOVE, 5.5f, -2f)
            until("the text does not go on", ::answers) { pager.top < 40 }
            // In the text the finger has the end of it, and lifted it leaves that there.
            finger(MotionEvent.ACTION_MOVE, 2.5f, 6.5f)
            repeat(10) { onMain(::answers); awaitFrames(1) }
            finger(MotionEvent.ACTION_UP, 2.5f, 6.5f)
            rest(pager)
            val said = text
            val rows = said.split("\n")
            val first = "\\d+".toRegex().find(rows.first())!!.value.toInt()
            assertTrue("$first at ${pager.top}", first - pager.top in 4..6)
            fun row(n: Int) = "row $n".padEnd(8) + "██████████"
            assertEquals(listOf(row(first).substring(2)) + (first + 1..110).map(::row) + "row 111", rows)
            picture()

            // It goes with its text, whoever takes that on.
            fun stands() = checkNotNull(view.markSpan()).top
            var before = 0.0
            onMain { before = stands() + pager.top }
            finger(MotionEvent.ACTION_DOWN, 9.5f, 4.5f)
            for (step in 1..8) {
                finger(MotionEvent.ACTION_MOVE, 9.5f, 4.5f + step)
                onMain(::answers)
            }
            finger(MotionEvent.ACTION_UP, 9.5f, 12.5f)
            rest(pager)
            onMain {
                assertTrue("${pager.top}", pager.top < first - 7)
                assertEquals(before, stands() + pager.top, 0.0)
                pager.show(pager.top + 3)
            }
            awaitFrames()
            onMain { assertEquals(before, stands() + pager.top, 0.0) }
            assertEquals(said, text)
            onMain {
                assertTrue(view.copySelection())
                assertNull(view.selection)
            }
            assertEquals(listOf(said), copies)
        }
    }

    /** How it looks, for whoever asks for it. */
    private fun picture() {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        SystemClock.sleep(600)
        val file = File(view.context.getExternalFilesDir(null), "picture-marks.png")
        InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
            ?.let { shot -> file.outputStream().use { shot.compress(Bitmap.CompressFormat.PNG, 100, it) } }
    }

    private companion object {
        const val COLUMNS = Pager.COLUMNS
        const val ROWS = Pager.ROWS
        val MODES = Pager.MODES
    }
}
