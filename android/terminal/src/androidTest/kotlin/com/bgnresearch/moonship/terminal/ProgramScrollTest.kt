package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import android.view.MotionEvent
import android.view.ViewConfiguration
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.terminal.Pager.Companion.COLUMNS
import com.bgnresearch.moonship.terminal.Pager.Companion.LINES
import com.bgnresearch.moonship.terminal.Pager.Companion.MODES
import com.bgnresearch.moonship.terminal.Pager.Companion.ROWS
import com.bgnresearch.moonship.terminal.Pager.Companion.VIEW
import kotlin.math.abs
import kotlin.math.ceil
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Shows a part of a long text between a row above it and one below, and goes one row for each notch of the wheel. It can lay a [word]
 * over the last row of the text wherever that goes on.
 */
internal open class Pager(val screen: TerminalScreen) : Events() {
    var word = false
    var top = 0
        private set
    private var asked = 0

    override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
        val text = bytes.decodeToString()
        asked += text.split("\u001b[<65;").size - text.split("\u001b[<64;").size
        return super.onWrite(bytes, wheel)
    }

    fun show(row: Int) {
        top = row
        // As many colors as rows are seen of one drag.
        val text = MutableList(VIEW) {
            val n = row + it
            line("row $n", 16 + 36 * (2 + n % 4) + 6 * (2 + n / 4 % 4) + 2 + n / 16 % 4)
        }
        if (word && row < LINES - VIEW) text[VIEW - 1] = "\u001b[0;41m Jump to bottom".padEnd(COLUMNS - 1) + "\u001b[0m\u001b[K"
        screen.feed(("\u001b[?2026h\u001b[H" + (listOf(line("title", 46)) + text + line("> ", 51)).joinToString("\r\n") +
            "\u001b[?2026l").encodeToByteArray())
    }

    /** What it was asked for since, in one frame. */
    fun answer(): Boolean {
        if (asked == 0) return false
        show((top + asked).coerceIn(0, LINES - VIEW))
        asked = 0
        return true
    }

    private fun line(words: String, color: Int) = "\u001b[0;38;5;${color}m${words.padEnd(8)}██████████\u001b[0m\u001b[K"

    companion object {
        const val COLUMNS = 20
        const val ROWS = 18
        const val VIEW = ROWS - 2
        const val LINES = 200
        val MODES = "\u001b[?1049h\u001b[?1002h\u001b[?1006h\u001b[?25l".encodeToByteArray()
    }
}

/** A drag over a program that scrolls its text by itself, with a real screen and painter: which rows are seen, and where. */
@RunWith(AndroidJUnit4::class)
class ProgramScrollTest {
    /** One drag after another over a [pager] that is at the row [from], by a clock of its own. */
    private class Stage(val pager: Pager, from: Int = 60, private val scale: Float = 1f) {
        val view = terminalView(pager.screen, pager)
        private val pictures = RowPictures()
        private var time = 1.0
        private val names = HashMap<Int, Int>()
        val grid: GridProjection
        lateinit var scroll: ProgramScroll

        init {
            view.fit((COLUMNS * view.painter.cellWidth * scale).toInt(), (ROWS * view.painter.cellHeight * scale).toInt())
            grid = checkNotNull(view.projection)
            // Which color is which row.
            for (top in listOf(from - 2 * VIEW, from - VIEW, from)) {
                pager.show(top)
                val image = image()
                for (row in 0 until ROWS) names[image.getPixel(x, ((row + 0.5f) * grid.rowHeight).toInt())] =
                    if (row == 0) TITLE else if (row == ROWS - 1) FOOT else top + row - 1
            }
            names[view.painter.background] = NOTHING
            assertEquals(3 * VIEW + 3, names.size)
        }

        private val x get() = (13.5f * grid.colWidth).toInt()

        fun drag(memory: ProgramScroll.Memory? = null) {
            scroll = ProgramScroll(view, pager.screen, GridHit(6, 5, 50, 80), memory) { time }
        }

        /** The next frame of the display, with the program's [answers] or before them. */
        fun frame(answers: Boolean = true): Boolean {
            if (answers && pager.answer()) scroll.output()
            time += FRAME
            return scroll.frame(FRAME)
        }

        /** What is seen of the drag, or else the program's own screen. */
        fun image(drag: Boolean = false): Bitmap {
            val image = Bitmap.createBitmap(ceil(COLUMNS * grid.colWidth).toInt(), ceil(ROWS * grid.rowHeight).toInt(), Bitmap.Config.ARGB_8888)
            val canvas = Canvas(image)
            canvas.drawColor(view.painter.background)
            canvas.scale(grid.scale, grid.scale)
            if (drag) scroll.draw(canvas, pictures) else view.painter.drawGrid(canvas, pager.screen, pager.screen.frame, true)
            return image
        }

        /** Which row is seen at this line of pixels. */
        fun row(image: Bitmap, y: Int) = names[image.getPixel(x, y)]

        /** Whether the lines of one from [from] on look as those of the other from [other] on. Smaller letters are never quite the same. */
        fun alike(one: Bitmap, from: Int, two: Bitmap, other: Int, count: Int): Boolean {
            val a = IntArray(one.width * count).also { one.getPixels(it, 0, one.width, 0, from, one.width, count) }
            val b = IntArray(two.width * count).also { two.getPixels(it, 0, two.width, 0, other, two.width, count) }
            if (scale == 1f) return a.contentEquals(b)
            return a.indices.all { at -> (0..24 step 8).all { abs((a[at] ushr it and 255) - (b[at] ushr it and 255)) <= 4 } }
        }

        /** Which rows are seen from above, each with its first line of pixels and its last. */
        fun rows(image: Bitmap): List<Pair<Int, IntRange>> {
            val rows = ArrayList<Pair<Int, IntRange>>()
            for (y in 0 until image.height) {
                val color = image.getPixel(x, y)
                // The word is the only one whose color no row has.
                val name = names[color] ?: JUMP
                val last = rows.lastOrNull()
                if (last?.first == name) rows[rows.lastIndex] = name to last.second.first..y else rows += name to y..y
            }
            return rows
        }
    }

    @Test fun theNextDragHasTheTextUnderTheFingerByThePixel() = onMain {
        for (scale in listOf(1f, 0.63f)) TerminalScreen(COLUMNS, ROWS, initial = MODES).use { screen ->
            val pager = Pager(screen)
            val stage = Stage(pager, scale = scale)
            assertEquals(scale, stage.grid.scale, 0.02f)
            val height = stage.grid.rowHeight
            stage.drag()
            repeat(32) {
                stage.scroll.move(height / 4)
                assertTrue(stage.frame())
            }
            stage.scroll.release(0f)
            var frames = 0
            while (stage.frame()) assertTrue("it never came to rest", frames++ < 400)
            // Smaller rows are not whole pixels high, and stand up to one of them higher or lower.
            val own = stage.image()
            val seen = stage.image(drag = true)
            if (scale == 1f) assertTrue("the program's own screen is another", seen.sameAs(own))
            for (row in 0 until ROWS) ((row + 0.5f) * height).toInt().let { assertEquals("row $row", stage.row(own, it), stage.row(seen, it)) }
            assertEquals(1..VIEW, stage.scroll.band)
            val top = pager.top
            assertTrue("the program is at $top", top in 51..53)
            val memory = checkNotNull(stage.scroll.memory)
            stage.scroll.end()

            // Of this one the program hears nothing: there are the rows that were seen before.
            stage.drag(memory)
            val still = stage.image(drag = true)
            if (scale == 1f) assertTrue(still.sameAs(stage.image()))
            val first = ceil(height).toInt() + 1
            val last = ((ROWS - 1) * height).toInt() - 2
            for (gone in 3..(6 * height).toInt() step 3) {
                stage.scroll.move(-3f)
                assertTrue(stage.frame(answers = false))
                val image = stage.image(drag = true)
                assertTrue("$gone pixels", stage.alike(still, first + gone, image, first, last - gone - first))
                // What came in below belongs there, and what is beside the text stands.
                for (row in top..top + VIEW + 6) {
                    val y = ((row - top + 1.5f) * height).toInt() - gone
                    if (y in first..last) assertEquals("$gone pixels", row, stage.row(image, y))
                }
                assertTrue(stage.alike(still, 0, image, 0, first - 2))
                assertTrue(stage.alike(still, last + 4, image, last + 4, still.height - last - 4))
            }
            assertEquals(top, pager.top)
            stage.scroll.end()
        }
    }

    /** No row is cut, none stands where another belongs, and only rows that are still on their way are missing. */
    @Test fun answersThatComeLateAndTogetherLeaveNoRowCut() = onMain {
        TerminalScreen(COLUMNS, ROWS, initial = MODES).use { screen ->
            val stage = Stage(Pager(screen))
            val height = stage.grid.cellHeight
            stage.drag()
            for (frame in 1..160) {
                if (frame < 60) stage.scroll.move(0.31f * height) else if (frame == 60) stage.scroll.release(0f)
                if (!stage.frame(answers = frame % 14 == 0)) break
                if (!stage.scroll.shows) continue
                val rows = stage.rows(stage.image(drag = true))
                assertEquals(TITLE to 0..height - 1, rows.first())
                assertEquals(FOOT to (ROWS - 1) * height..ROWS * height - 1, rows.last())
                val text = rows.drop(1).dropLast(1)
                val missing = text.first().takeIf { it.first == NOTHING }
                if (missing != null) assertTrue("frame $frame: ${missing.second}", missing.second.count <= VIEW * height / 8 + 1)
                val seen = if (missing == null) text else text.drop(1)
                for ((above, below) in seen.zipWithNext()) assertEquals("frame $frame: $rows", above.first + 1, below.first)
                for (whole in seen.drop(1).dropLast(1)) assertEquals("frame $frame: $whole", height, whole.second.count)
            }
        }
    }

    @Test fun aWordThatTheProgramLaysOverItsTextStaysWhereItIs() = onMain {
        TerminalScreen(COLUMNS, ROWS, initial = MODES).use { screen ->
            val pager = Pager(screen)
            val stage = Stage(pager, from = LINES - VIEW)
            val height = stage.grid.cellHeight
            pager.word = true
            stage.drag()
            val place = VIEW * height until (VIEW + 1) * height
            var came = false
            for (frame in 1..200) {
                if (frame < 90) stage.scroll.move(0.13f * height) else if (frame == 90) stage.scroll.release(0f)
                if (!stage.frame(answers = frame % 5 == 0)) break
                if (!stage.scroll.shows) continue
                val rows = stage.rows(stage.image(drag = true))
                val words = rows.filter { it.first == JUMP }.map { it.second }
                assertTrue("frame $frame: $words", words.isEmpty() && !came || words == listOf(place))
                came = came || words.isNotEmpty()
                val text = rows.filter { it.first < TITLE }.map { it.first }
                assertEquals("frame $frame", (text.first()..text.last()).toList(), text)
            }
            assertTrue(came)
            assertTrue(stage.image(drag = true).sameAs(stage.image()))
        }
    }

    /** Its mark goes where the finger does, a row for a row, and a flick is not for it. */
    @Test fun aQuestionGetsOneNotchForEachRowOfTheFinger() = onMain {
        TerminalScreen(COLUMNS, ROWS, initial = MODES).use { screen ->
            var mark = 9
            var asked = 0
            val question = object : Events() {
                override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                    asked += bytes.decodeToString().split("\u001b[<64;").size - 1
                    return super.onWrite(bytes, wheel)
                }
            }
            fun show() = screen.feed(("\u001b[?2026h\u001b[H" + List(ROWS) { (if (it == mark) "> " else "  ") + "answer $it" }
                .joinToString("\r\n") + "\u001b[?2026l").encodeToByteArray())
            show()
            val view = terminalView(screen, question)
            view.fit(COLUMNS * view.painter.cellWidth, ROWS * view.painter.cellHeight)
            val height = checkNotNull(view.projection).rowHeight
            var time = 1.0
            val scroll = ProgramScroll(view, screen, GridHit(9, 5, 50, 80)) { time }
            val pictures = RowPictures()
            fun frame(): Boolean {
                if (asked > 0) {
                    mark -= asked
                    asked = 0
                    show()
                    scroll.output()
                }
                time += FRAME
                return scroll.frame(FRAME)
            }
            fun drawn(block: (Canvas) -> Unit) = Bitmap.createBitmap(COLUMNS * view.painter.cellWidth, ROWS * view.painter.cellHeight,
                Bitmap.Config.ARGB_8888).also { block(Canvas(it).apply { drawColor(view.painter.background) }) }
            repeat(100) {
                scroll.move(3.4f * height / 100)
                assertTrue(frame())
                if (scroll.shows) assertTrue(drawn { scroll.draw(it, pictures) }.sameAs(
                    drawn { view.painter.drawGrid(it, screen, screen.frame, true) }))
            }
            assertEquals(6, mark)
            scroll.release(9000f)
            var frames = 0
            while (frame()) assertTrue("it never came to rest", frames++ < 400)
            assertEquals(3, question.writes.sumOf { write -> write.count { it == '\u001b' } })
            assertTrue(question.wheels.all { it })
        }
    }

    @Test fun aDragEndsWithTheInputAndTheGridItBeganOn() {
        val events = Events()
        lateinit var screen: TerminalScreen
        lateinit var view: TerminalView
        var y = 200f
        /** Whether the view goes on with it. */
        fun finger(further: Float): Boolean {
            y += further
            var takes = false
            onMain {
                val time = SystemClock.uptimeMillis()
                val event = MotionEvent.obtain(time - 100, time, MotionEvent.ACTION_MOVE, 200f, y, 0)
                takes = view.onTouchEvent(event)
                event.recycle()
            }
            awaitFrames()
            return takes
        }
        try {
            onMain {
                screen = TerminalScreen(36, 16, initial = MODES)
                view = terminalView(screen, events)
                y += ViewConfiguration.get(view.context).scaledTouchSlop
                view.event(MotionEvent.ACTION_DOWN, 200f, 200f)
            }
            assertTrue(finger(60f))
            assertEquals(1, events.writes.size)
            onMain {
                view.inputEnabled = false
                view.inputEnabled = true
            }
            repeat(3) { assertFalse(finger(120f)) }
            assertEquals(1, events.writes.size)
            onMain {
                view.event(MotionEvent.ACTION_CANCEL, 200f, y)
                val scroll = ProgramScroll(view, screen, GridHit(3, 2, 4, 5))
                assertTrue(scroll.valid)
                view.fit(180, 100)
                assertFalse(scroll.valid)
                scroll.end()
            }
        } finally {
            onMain {
                view.release()
                screen.close()
            }
        }
    }

    private companion object {
        const val FRAME = 1.0 / 120
        /** What stands beside the text, and what is seen where no row is: more than any row of it. */
        const val TITLE = 1000
        const val FOOT = 1001
        const val JUMP = 1002
        const val NOTHING = 1003
    }
}
