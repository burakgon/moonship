package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import org.junit.Assert.*
import org.junit.Test

/** The text that a finger moves over a program that scrolls by itself: what is known of it, where it is shown, and what the wheel does for it. */
class ReelTest {
    /** Rows with these [words], some on a [ground] of their own. */
    private fun rows(words: List<String>, ground: Map<Int, Long> = emptyMap(), middle: Map<Int, Long> = emptyMap()) =
        words.mapIndexed { index, text ->
            ReelText.Row(ReelRow(mark(text), mark(text), ground[index] ?: 0, middle = middle[index] ?: 0), text)
        }

    /** The same number for the same words, 0 for none. */
    private fun mark(words: String) = words.encodeToByteArray().fold(if (words.isEmpty()) 0L else 7L) { hash, byte ->
        (hash xor byte.toLong()) * 1099511628211
    }

    private fun marks(vararg words: String) = LongArray(words.size) { mark(words[it]) }

    // Which rows moved

    @Test fun scrollingAProgramLeavesThePromptAndStatusRowsInPlace() {
        val a = marks("Title", "First", "", "Second", "", "Third", "", "Fourth", "Status", "Input")
        val b = marks("Title", "", "First", "", "Second", "", "Third", "", "Status", "Input")
        assertEquals(RowTranslation(1..7, 1, 1..7), RowTranslation.measure(a, b, 1))
        assertEquals(RowTranslation(1..7, -1, 1..7), RowTranslation.measure(b, a, -1))
        // The answer to a notch from before the finger turned round.
        assertEquals(-1, RowTranslation.measure(b, a, 1)?.distance)
        assertNull(RowTranslation.measure(a, a, -1))
        assertNull(RowTranslation.measure(marks("Title", "First", "", "selected", "", "updated", "", "Fourth", "Status", "Input"), a, -1))
        assertNull(RowTranslation.measure(a, a.copyOf(9), -1))
    }

    @Test fun aFewRowsThatAreKnownToScrollAreToldByWhatTheyHave() {
        val table = marks("a", "──", "b", "──", "c", "──", "d", "──", "e")
        fun measure(from: Int, to: Int, known: IntRange? = 0..3) = RowTranslation.measure(
            table.copyOfRange(from, from + 4), table.copyOfRange(to, to + 4), if (from > to) 1 else -1, known)?.distance
        assertEquals(1, measure(3, 2))
        assertEquals(-1, measure(2, 3))
        assertEquals(1, measure(3, 2, known = null))
        // Of four rows one alone is left to tell it.
        assertEquals(3, RowTranslation.measure(marks("5", "6", "7", "8"), marks("2", "3", "4", "5"), 1, 0..3)?.distance)
        val words = listOf(marks("x", "", "y", ""), marks("", "x", "", "y"), marks("", "", "x", ""))
        assertEquals(1, RowTranslation.measure(words[0], words[1], 1, 0..3)?.distance)
        assertEquals(1, RowTranslation.measure(words[1], words[2], 1, 0..3)?.distance)
        assertNull(RowTranslation.measure(words[1], words[2], 1))
        // Its one word is another: nothing says that it moved.
        assertNull(RowTranslation.measure(words[1], marks("", "", "z", ""), 1, 0..3))
    }

    @Test fun aLineOfATableAtTheEdgeOfTheTextBelongsToIt() {
        // The last row says the same before and after: another line of the same table came there.
        val table = marks("a", "──", "b", "──", "c", "──", "$").toList()
        val before = table.subList(1, 6) + table[6]
        val after = listOf(mark("z"), mark("a")) + table.subList(1, 4) + table[6]
        val found = RowTranslation.measure(before.toLongArray(), after.toLongArray(), 1)
        assertEquals(2, found?.distance)
        assertEquals(0..4, found?.rows)
    }

    /** The rows of a conversation from [top], with what Claude Code lays over the first and the last of them, over a prompt. */
    private fun page(top: Int, changed: Set<Int> = emptySet(), pill: Boolean = false, message: Boolean = false): List<ReelText.Row<String>> {
        val words = (0 until 10).map { "row ${top + it}" }.toMutableList()
        val ground = (0 until 10).filter { top + it in changed }.associateWith { 5L }.toMutableMap()
        if (pill) { words[9] = "Jump to bottom"; ground[9] = 9 }
        if (message) { words[0] = "❯ my message"; ground[0] = 7 }
        return rows(words + "" + "prompt", ground)
    }

    /** What a taller screen of the program shows is known at once, as far up as that goes. */
    @Test fun aTallerScreenTellsTheRowsAbove() {
        /** The rows of a conversation from [top], and what is below it. */
        fun view(top: Int) = rows((0 until 12).map { "row ${top + it}" } + "" + "prompt")
        /** Its screen at the end of the text, from the [first] row on; the message that it belongs to lies over that one. */
        fun tall(first: Int, blank: Int = 0): List<ReelText.Row<String>> {
            val words = ((first until 512).map { "row $it" } + "" + "prompt").toMutableList()
            words[0] = "the message"
            for (row in 0 until blank) words[row] = ""
            return rows(words, if (blank > 0) emptyMap() else mapOf(0 to 5L))
        }
        assertTrue(ReelText.fits(tall(100), view(500)))
        assertFalse(ReelText.fits(tall(100), view(40)))
        assertFalse(ReelText.fits(view(500), view(500)))
        var text = ReelText(view(500), leaps = true)
        // Which rows are text is only known once they went.
        assertEquals(ReelText.Lesson.Later, text.learnAbove(tall(100)))
        assertEquals(ReelText.Change.Moved(2), text.take(view(498), 1, asked = true))
        assertEquals(0..2, text.reach)
        assertEquals(ReelText.Lesson.Above(498 - 101), text.learnAbove(tall(100)))
        assertEquals(0..500 - 101, text.reach)
        assertEquals(500 - 101, text.measured)
        for (row in 101 until 512) assertEquals("$row", mark("row $row"), text[row - 500]?.row?.words)
        assertNull(text[100 - 500])
        // It is found among them wherever it goes, and all of them stay.
        text.keep(-700, 700)
        assertEquals(ReelText.Change.Moved(198), text.take(view(300), 1, asked = true))
        assertEquals(200, text.place)
        assertEquals(0..500 - 101, text.reach)
        // The next drag has them, too.
        assertEquals(0..500 - 101, text.again(view(300)).reach)
        // One that is still at it has drawn the last rows alone.
        text = ReelText(view(500), leaps = true)
        text.take(view(498), 1, asked = true)
        assertEquals(ReelText.Lesson.Above(498 - 400), text.learnAbove(tall(100, blank = 300)))
        // The text has gone on since.
        text = ReelText(view(503), leaps = true)
        text.take(view(501), 1, asked = true)
        assertEquals(ReelText.Lesson.Above(501 - 101), text.learnAbove(tall(100)))
        // Another part of it.
        text = ReelText(view(700), leaps = true)
        text.take(view(698), 1, asked = true)
        assertEquals(ReelText.Lesson.None, text.learnAbove(tall(100)))
        assertEquals(0..2, text.reach)
        // A short one begins there: blank rows stand between its end and the foot.
        val short = rows((0 until 30).map { "row $it" } + List(80) { "" } + "" + "prompt")
        text = ReelText(view(18), leaps = true)
        text.take(view(17), 1, asked = true)
        assertEquals(ReelText.Lesson.Above(17), text.learnAbove(short))
        assertEquals(0..18, text.reach)
    }

    /**
     * What Claude Code writes before the finger's first answer is there has its text go to newer rows. What the finger took hold of stays
     * under it all the same.
     */
    @Test fun whatIsWrittenBeforeTheFirstAnswerIsKnownToBeText() {
        // A finger that only rests there asked for nothing: the text goes on.
        val rests = ReelText(page(20), leaps = true)
        assertEquals(ReelText.Change.None, rests.take(page(26), 1))
        assertNull(rests.band)
        val text = ReelText(page(20), leaps = true)
        assertEquals(ReelText.Change.Moved(-6), text.take(page(26), 1, asked = true))
        assertEquals(-6, text.place)
        assertEquals(0..9, text.band)
        assertEquals(-6..0, text.reach)
        for (row in 0..9) assertEquals("row ${row + 20}", text[row]?.ink)
        assertEquals(ReelText.Change.Moved(1), text.take(page(25), 1))
        // Of another program it is not known yet that it scrolls.
        val other = ReelText(page(20))
        assertEquals(ReelText.Change.None, other.take(page(26), 1, asked = true))
        assertNull(other.band)
        // Some rows of a list below it are not the text.
        fun list(first: Int) = rows(List(9) { "row $it" } + List(4) { "to do ${first + it}" } + "" + "prompt")
        val few = ReelText(list(1), leaps = true)
        assertEquals(ReelText.Change.None, few.take(list(2), 1, asked = true))
        assertNull(few.band)
    }

    /**
     * The end of the text of Claude Code, whose last row tells how long it works: [up] rows from its end, where it lays its words over the
     * first row and over the last. Below it stands what [waits], if anything does.
     */
    private fun working(newest: Int, up: Int = 0, waits: Int = 0): List<ReelText.Row<String>> {
        val all = (0..newest).map { "row $it" } + listOf("", "works for $newest")
        val view = 12 - waits
        val text = all.subList(all.size - up - view, all.size - up).toMutableList()
        if (up > 0) {
            text[0] = "a message"
            text[view - 1] = "Jump to bottom"
        }
        val grid = text + (0 until waits).map { "waits $it" } + "" + "prompt"
        if (up == 0) return rows(grid)
        // A row of a change is under its words now and then.
        val under = if (up % 2 == 0) 3L else 0L
        return rows(grid, mapOf(0 to 5L, view - 1 to 9L + under), mapOf(view - 1 to 9L))
    }

    /**
     * Text that was written tells where most of it is, and not that its last rows are some of it. Taken for one that ends before them, it was
     * at its end wherever it stood, and went back up as the finger let go.
     */
    @Test fun whereAWrittenTextEndsIsSeenOnceItGoesUp() {
        for (rows in 1..3) {
            var text = ReelText(working(30), leaps = true)
            assertEquals(ReelText.Change.Moved(-rows), text.take(working(30 + rows), 1, asked = true))
            assertEquals(ReelText.Change.Moved(3), text.take(working(30 + rows, up = 3), 1, asked = true))
            assertEquals(0..11, text.area)
            assertEquals(1..10, text.band)
            assertTrue(text.overLast && text.marked && !text.unsure)
            assertEquals(-rows..3 - rows, text.reach)
            // Its own drag, or the next one: it is known.
            text = text.again(working(30 + rows, up = 3))
            assertEquals(ReelText.Change.Moved(4), text.take(working(30 + rows, up = 7), 1, asked = true))
            assertEquals(0..11, text.area)
            assertTrue(text.overLast)
            assertEquals(ReelText.Change.Moved(-7), text.take(working(30 + rows), -1, asked = true))
            assertEquals(0..11, text.area)
            assertFalse(text.overLast)
            assertEquals(-rows, text.place)
        }
    }

    /**
     * A message that waits comes below the text while that is scrolled, and goes again. The text has fewer rows then, and more, and the word
     * over its last one goes with that.
     */
    @Test fun theWordOverTheTextGoesWithItsLastRow() {
        val text = ReelText(working(30), leaps = true)
        assertEquals(ReelText.Change.Moved(6), text.take(working(30, up = 6), 1, asked = true))
        assertTrue(text.marked)
        fun stands(grid: List<ReelText.Row<String>>, last: Int) {
            // The first row of the text stays where it is.
            assertEquals(ReelText.Change.None, text.take(grid, 1, asked = true))
            assertEquals(0..last, text.area)
            assertTrue(text.overLast && !text.unsure)
            assertEquals(6, text.place)
        }
        stands(working(30, up = 8, waits = 2), 9)
        assertEquals(ReelText.Change.Moved(3), text.take(working(30, up = 11, waits = 2), 1, asked = true))
        assertEquals(0..9, text.area)
        assertTrue(text.overLast)
        assertEquals(ReelText.Change.Moved(-3), text.take(working(30, up = 8, waits = 2), -1, asked = true))
        stands(working(30, up = 6), 11)
        assertEquals(ReelText.Change.Moved(3), text.take(working(30, up = 9), 1, asked = true))
        assertEquals(0..11, text.area)
        assertEquals(1..10, text.band)
        assertTrue(text.overLast)
        for (row in 21..30) assertEquals("row $row", text[row - 21]?.ink)
    }

    /** Lines of a change have a ground of their own, as what a program lays over its text has. That one stays while the text goes. */
    @Test fun aLineOfAChangeAtTheEdgeGoesWithTheTextAndWhatLiesOverItStays() {
        val changed = setOf(20, 28)
        val text = ReelText(page(21, changed))
        assertEquals(ReelText.Change.Moved(1), text.take(page(20, changed), 1))
        assertEquals(0..9, text.area)
        assertEquals(0..9, text.band)
        assertEquals(ReelText.Change.Moved(1), text.take(page(19, changed), 1))
        assertEquals(0..9, text.band)
        assertEquals(2, text.place)
        // It comes over a text that stands, and stays as that goes on.
        assertEquals(ReelText.Change.None, text.take(page(19, changed, pill = true), 1))
        assertEquals(0..8, text.band)
        assertEquals(ReelText.Change.Moved(2), text.take(page(17, changed, pill = true), 1))
        assertEquals(0..8, text.band)
        assertTrue(text.overLast)
        // At the end it is gone, in the same frame as the text moves.
        assertEquals(ReelText.Change.Moved(-4), text.take(page(21, changed), -1))
        assertEquals(0..9, text.band)
        assertEquals(0, text.place)
        assertFalse(text.overLast)
        // Every row that was seen is known, and none of what lay over it.
        for (row in -4..9) assertEquals("row ${21 + row}", text[row]?.ink)
        assertEquals(0..4, text.reach)
    }

    @Test fun whatLaysItselfOverTheTextOnceTheDragIsOverIsNoneOfItsRowsAtTheNext() {
        val first = ReelText(page(21))
        first.take(page(20), 1)
        first.take(page(19), 1)
        // The words of Claude Code come some moments after its first frame, and the finger was gone by then.
        val text = first.again(page(19, pill = true, message = true))
        assertEquals(1..8, text.band)
        assertEquals(2, text.place)
        assertFalse(first.marked)
        assertTrue(text.marked && text.overLast)
        assertEquals("row 28", text[7]?.ink)
        // The rows that the first drag saw are there at once: the three newer ones, and the one under the message.
        assertEquals(0..2, text.reach)
        assertEquals("row 30", text[9]?.ink)
        assertEquals("row 19", text[-2]?.ink)
        // What has a ground stays where it is as the text goes on.
        assertEquals(ReelText.Change.Moved(3), text.take(page(16, pill = true, message = true), 1))
        assertEquals(1..8, text.band)
        assertEquals("row 17", text[-4]?.ink)
    }

    /** A line of a change has a ground, too: at the foot of the text it is no word that Claude Code lays there. */
    @Test fun aLineOfAChangeAtTheFootOfTheTextIsNotTakenForAWordOverIt() {
        val changed = (28..33).toSet()
        for (way in listOf(1, -1)) {
            val text = ReelText(page(20, changed))
            for (step in 1..6) {
                assertEquals(ReelText.Change.Moved(way), text.take(page(20 - way * step, changed), way))
                assertFalse("$step rows, $way", text.marked)
                assertEquals("$step rows, $way", 0..9, text.band)
            }
        }
    }

    /**
     * A message in the text has the very ground of the words that Claude Code lays over it. What is known of the row tells the one from the
     * other.
     */
    @Test fun theWordOverTheTextIsToldFromAMessageUnderIt() {
        val messages = setOf(20, 21, 40, 41)
        fun row(number: Int) = if (number in messages) "message $number" else "row $number"
        fun grid(top: Int, laid: Boolean = true): List<ReelText.Row<String>> {
            val words = (0 until 10).map { row(top + it) }.toMutableList()
            val ground = (0 until 10).filter { top + it in messages }.associateWith { 5L }.toMutableMap()
            if (laid) {
                listOf(40, 20).firstOrNull { it < top }?.let { words[0] = row(it); ground[0] = 5 }
                words[9] = words[9].take(2) + " Jump to bottom"
                ground.putIfAbsent(9, 9)
            }
            return rows(words + "" + "prompt", ground)
        }
        val text = ReelText(grid(50, laid = false))
        assertEquals(ReelText.Change.Moved(1), text.take(grid(49, laid = false), 1))
        assertFalse(text.marked)
        assertEquals(0..9, text.band)
        assertEquals(ReelText.Change.None, text.take(grid(49), 1))
        for ((top, way) in (48 downTo 5).map { it to 1 } + (6 until 50).map { it to -1 }) {
            assertEquals(ReelText.Change.Moved(way), text.take(grid(top), way))
            assertTrue("$top", text.marked && text.overLast && !text.unsure)
            assertEquals("$top", 8, text.band?.last)
        }
        // At the end it is gone.
        assertEquals(ReelText.Change.Moved(-1), text.take(grid(50, laid = false), -1))
        assertEquals(0..9, text.band)
        assertFalse(text.overLast || text.unsure)
        for (n in -45 until 10) assertEquals(row(50 + n), text[n]?.ink)

        // Rows that were never seen come from below: of a message it cannot be told whether the word still lies over it.
        val below = ReelText(grid(25))
        for (top in 26 until 40) {
            assertEquals(ReelText.Change.Moved(-1), below.take(grid(top), -1))
            assertTrue("$top", below.overLast && below.marked)
            assertEquals("$top", top in 31..32, below.unsure)
        }
    }

    @Test fun whatLiesOverTheTextBeforeItFirstMovesIsNoneOfItsRows() {
        val up = ReelText(page(15, pill = true, message = true))
        assertEquals(ReelText.Change.Moved(2), up.take(page(13, pill = true, message = true), 1))
        assertEquals(1..8, up.band)
        for (row in -1..8) assertEquals("row ${15 + row}", up[row]?.ink)
        assertNull(up[9])
        // It goes with the first move, as the text comes to its end: that row is one of the text all the same.
        val down = ReelText(page(15, pill = true, message = true))
        assertEquals(ReelText.Change.Moved(-2), down.take(page(17), -1))
        assertEquals(0..9, down.area)
        assertEquals("row 26", down[11]?.ink)
    }

    @Test fun anotherPageKeepsWhereTheTextIsAndTakesNoRowOnAGroundForOneOfIt() {
        val text = ReelText(rows((0 until 12).map { "row ${it + 20}" } + "" + "prompt"))
        assertEquals(ReelText.Change.Moved(2), text.take(rows((0 until 12).map { "row ${it + 18}" } + "" + "prompt"), 1))
        // Another page, with another prompt.
        assertEquals(ReelText.Change.Torn, text.take(rows((0 until 12).map { "other $it" } + "" + "question"), 1))
        assertEquals(0..11, text.band)
        assertNull(text.leapt)
        val other = text.again(rows(listOf("❯ my message") + (1 until 12).map { "else $it" } + "" + "prompt", mapOf(0 to 7L)))
        assertEquals(0..11, other.area)
        assertEquals(1..11, other.band)
        assertEquals(0..0, other.reach)
        assertNull(text.again(rows((0 until 12).map { "else $it" } + "question" + "yes")).area)
    }

    /** Twelve rows of a long text from there on, over a prompt. */
    private fun long(top: Int) = rows((0 until 12).map { "row ${it + top}" } + "" + "prompt")

    /**
     * Claude Code leaps over what it had only guessed the height of. The rows seen before stay where they are until those of the program meet
     * them again.
     */
    @Test fun aTextThatLeaptIsPutTogetherOnTheWayBack() {
        for (way in listOf(1, -1)) {
            val text = ReelText(long(500))
            assertEquals(ReelText.Change.Moved(2 * way), text.take(long(500 - 2 * way), way))
            val place = text.place
            val reach = text.reach
            // None of the rows is one of those seen: how far it went cannot be told.
            assertEquals(ReelText.Change.Leapt, text.take(long(500 - 80 * way), way, leapt = way))
            assertEquals(way, text.leapt)
            assertEquals(0..11, text.band)
            // It goes on, and comes back a part of the way. Meanwhile it can leap again.
            assertEquals(ReelText.Change.Moved(3 * way), text.take(long(500 - 83 * way), way))
            assertEquals(ReelText.Change.Leapt, text.take(long(500 - 70 * way), -way, leapt = -way))
            assertEquals(way, text.leapt)
            var at = 70
            while (text.leapt != null && at > 0) {
                at -= 5
                assertEquals(ReelText.Change.Moved(-5 * way), text.take(long(500 - at * way), -way))
            }
            // As soon as enough of them are seen both are one text.
            assertEquals(5, at)
            assertEquals(place + (at - 2) * way, text.place)
            assertTrue("${text.reach} for $reach", reach.first in text.reach && reach.last in text.reach)
            for (row in 430..570) text[row - 500]?.let { assertEquals("row $row", it.ink) }
        }
        // It lands among the rows that were seen: nothing is to be looked for.
        val text = ReelText(long(500))
        for (top in 495 downTo 450 step 5) text.take(long(top), 1)
        assertEquals(ReelText.Change.Moved(-40), text.take(long(490), -1, leapt = -1))
        assertNull(text.leapt)
        assertEquals(10, text.place)
        assertEquals(0..50, text.reach)
        // Where it does not get back, the text goes on from what is there.
        assertEquals(ReelText.Change.Leapt, text.take(long(100), 1, leapt = 1))
        text.alight(7)
        assertNull(text.leapt)
        assertEquals(7, text.place)
        assertEquals(7..7, text.reach)
        assertEquals(ReelText.Change.Moved(2), text.take(long(98), 1))
        assertEquals(7..9, text.reach)
    }

    /**
     * It can go further by itself than its view is high, and against what it was asked. The few rows at its edge that were seen before, too few
     * to be found by them, tell on which side of those it stands.
     */
    @Test fun aFewRowsAtItsEdgeTellOnWhichSideTheProgramStands() {
        for (way in listOf(1, -1)) {
            val text = ReelText(long(500))
            for (step in 1..5) assertEquals(ReelText.Change.Moved(5 * way), text.take(long(500 - 5 * step * way), way))
            assertEquals(ReelText.Change.Moved(-15 * way), text.take(long(500 - 10 * way), -way, leapt = -way))
            assertEquals(ReelText.Change.Leapt, text.take(long(500 - 34 * way), -way, leapt = -way))
            assertEquals(way, text.leapt)
        }
    }

    /**
     * A text of Claude Code over its input, [up] rows from its end. What it lays over the last row by itself is known by its own words, which end
     * with an arrow. Below the text stands a [list], if one does.
     */
    private fun shown(text: List<String>, view: Int = 35, up: Int = 0, list: List<String> = emptyList()): List<ReelText.Row<String>> {
        val top = text.size - view - up
        val part = text.subList(top, top + view).toMutableList()
        val ground = HashMap<Int, Long>()
        for ((row, words) in part.withIndex()) when {
            words.startsWith("❯") -> ground[row] = 5
            words.startsWith("+") -> ground[row] = 6
            words.startsWith("-") -> ground[row] = 7
        }
        if (up > 0) {
            part[view - 1] = part[view - 1].take(5) + " Jump to bottom (ctrl+end) ↓ "
            ground.putIfAbsent(view - 1, 9)
        }
        val grid = rows(part + list + listOf("", "────", "❯", "────", "manual mode"), ground, if (up > 0) mapOf(view - 1 to 5L) else emptyMap())
        return grid.mapIndexed { row, it -> if (up > 0 && row == view - 1) ReelText.Row(it.row.copy(points = true), it.ink) else it }
    }

    private fun answer(rows: IntRange) = rows.map { if (it % 6 == 5) "" else "row $it" }

    /**
     * As a command ends or a message is taken up, Claude Code lays the last rows of its text anew, also in the frame that goes on for a notch: the
     * text above goes, and what comes after it stands. That was taken for no text at all, and nothing moved for half a minute.
     */
    @Test fun theTextGoesOnWhereItsLastRowsAreLaidAnew() {
        val list = listOf("", "* Puzzling…", "  ◻ one", "  ◻ two")
        val runs = answer(0..59) + listOf("Counting", "  ⎿  $ seq", "", "❯ more", "  ⎿  Queued") + list
        val ran = answer(0..59) + listOf("Ran 1 shell command", "", "❯ more") + list
        val text = ReelText(shown(runs), leaps = true)
        assertEquals(ReelText.Change.Moved(2), text.take(shown(ran), 1))
        assertNull(text.leapt)
        assertEquals(0, text.band?.first)
        assertEquals(ReelText.Change.Moved(3), text.take(shown(ran, up = 3), 1))
        assertEquals(5, text.place)
        assertEquals(0..33, text.band)
        assertEquals(ReelText.Change.Moved(9), text.take(shown(ran, up = 12), 1))
        assertEquals(ReelText.Change.Moved(-11), text.take(shown(ran, up = 1), -1))
        // Its end is known by the words that are gone.
        assertTrue(text.overLast)
        assertEquals(0..33, text.band)
        assertEquals(ReelText.Change.Moved(-1), text.take(shown(ran), -1))
        assertFalse(text.overLast)
        assertEquals(0..34, text.band)
        assertEquals(2, text.place)
        for (row in 0..34) assertEquals("$row", shown(ran)[row].ink, text[row - 2]?.ink)
    }

    /**
     * A list of steps under the text goes, and the text gets its rows: the words over the last one stand further down then, over a line of a
     * change, too. Of the text no more than a few rows were shown there.
     */
    @Test fun theTextGetsTheRowsOfAListThatGoes() {
        val change = (0..13).map { (if (it % 3 == 2) "+ line " else "- line ") + it }
        val text = answer(0..79) + change + (80..98).map { "row $it" }
        val list = listOf("", "2/2 tasks done", "  ✔ one", "  ✔ two")
        // The words lie over a line that was taken out.
        val with = shown(text, view = 31, up = 20, list)
        val reel = ReelText(shown(text, view = 31, up = 18, list), leaps = true)
        assertEquals(ReelText.Change.Moved(2), reel.take(with, 1))
        assertEquals(0..29, reel.band)
        val without = shown(text, up = 16)
        assertEquals(with.size, without.size)
        assertEquals(ReelText.Change.None, reel.take(without, 1))
        assertEquals(0..33, reel.band)
        assertEquals(2, reel.place)
        assertEquals(ReelText.Change.Moved(9), reel.take(shown(text, up = 25), 1))
        assertEquals(ReelText.Change.Moved(4), reel.take(shown(text, up = 29), 1))
        assertEquals(0..33, reel.band)
        assertEquals(15, reel.place)
        // It comes back, and takes them again.
        assertEquals(ReelText.Change.None, reel.take(shown(text, view = 31, up = 33, list), 1))
        assertEquals(0..29, reel.band)
        assertNull(reel.leapt)
        assertEquals(ReelText.Change.Moved(5), reel.take(shown(text, view = 31, up = 38, list), 1))
        assertEquals(20, reel.place)
    }

    /**
     * The program went almost as far as it shows rows. The few that are left at an edge tell how far, or at least which way, whatever it was asked
     * for.
     */
    @Test fun theFewRowsLeftAtAnEdgeTellWhichWayTheTextWent() {
        val text = answer(0..199)
        for (way in listOf(1, -1)) {
            fun gone(): ReelText<String> {
                val reel = ReelText(shown(text, up = 60), leaps = true)
                assertEquals(ReelText.Change.Moved(2 * way), reel.take(shown(text, up = 60 + 2 * way), way))
                return reel
            }
            val near = gone()
            assertEquals(ReelText.Change.Moved(26 * way), near.take(shown(text, up = 60 + 28 * way), -way, leapt = -way))
            assertNull(near.leapt)
            assertEquals(28 * way, near.place)
            val far = gone()
            assertEquals(ReelText.Change.Leapt, far.take(shown(text, up = 60 + 32 * way), -way, leapt = -way))
            assertEquals(way, far.leapt)
        }
    }

    /** Rows that come again and again are no place that was seen. */
    @Test fun aTextIsOnlyFoundAgainWhereItsRowsTellOnePlace() {
        fun table(top: Int) = rows((0 until 12).map { listOf("──", "a", "──", "b")[(it + top) % 4] } + "" + "prompt")
        val text = ReelText(long(500))
        text.take(long(498), 1)
        assertEquals(ReelText.Change.Leapt, text.take(table(0), 1, leapt = 1))
        text.take(table(1), 1)
        assertEquals(1, text.leapt)
        // From there on its rows are looked for, and found by what they say.
        assertEquals(ReelText.Change.Leapt, text.take(long(490), -1, leapt = -1))
        assertEquals(ReelText.Change.Moved(-3), text.take(long(493), -1))
        assertNull(text.leapt)
        assertEquals(7, text.place)
        // It can have leapt the other way than was thought: it is looked for there then.
        assertEquals(ReelText.Change.Leapt, text.take(long(700), 1, leapt = 1))
        text.turnRound()
        assertEquals(-1, text.leapt)
        assertEquals(ReelText.Change.Moved(5), text.take(long(695), 1))
        assertEquals(-1, text.leapt)
    }

    /** What lies over the last row goes where the text ends: with less than all of its rows it would run past that. */
    @Test fun theTextGoesNoFurtherThanItsLastRowUnderAWord() {
        val text = ReelText(page(50))
        text.take(page(49), 1)
        text.take(page(49, pill = true, message = true), 1)
        text.take(page(44, pill = true, message = true), 1)
        assertEquals(1..8, text.band)
        assertEquals(6, text.place)
        assertEquals(0, text.reach.first)
    }

    @Test fun rowsFromBeforeAJumpAreNotShownAtTheNextDrag() {
        val text = ReelText(page(50))
        text.take(page(48), 1)
        assertEquals(ReelText.Change.Leapt, text.take(page(20), 1))
        // They stay in sight, but nobody knows how far they are from what the program shows now.
        assertNotNull(text[9])
        val next = text.again(page(20))
        assertEquals(next.place..next.place, next.reach)
        assertEquals(ReelText.Change.Moved(3), next.take(page(17), 1))
        assertEquals(3, next.reach.last - next.reach.first)
        for (row in next.band!!) assertEquals("row ${17 + row}", next[row - next.place]?.ink)
    }

    // Where it is shown

    private val known = ReelMotion.Ends(older = 90.0, newer = -90.0, view = 30.0)
    private val friction = ReelTrial.FRICTION

    @Test fun theTextIsWhereTheFingerHasItAndComesToRestOnARow() {
        for (rate in listOf(60.0, 120.0)) {
            val motion = ReelMotion(30.0, friction = friction)
            motion.step(1 / rate, known)
            for (step in 1..40) {
                motion.drag(0.3)
                motion.step(1 / rate, known)
                assertEquals(0.3 * step, motion.place, 0.0001)
            }
            motion.drag(-0.4)
            motion.step(1 / rate, known)
            assertEquals(11.6, motion.place, 0.0001)
            motion.release(0.0, now = 1.0, least = 3.0)
            assertEquals(12.0, motion.goal, 0.0)
            var ticks = 0
            while (!motion.rests(0.005) && ticks < 100) {
                val before = motion.place
                motion.step(1 / rate, known)
                assertTrue(motion.place >= before)
                ticks++
            }
            assertTrue("$ticks frames", ticks / rate < 0.4)
        }
    }

    /** The numbers are those of `android.widget.OverScroller` on a display of 480 dots an inch. */
    @Test fun aFlickGoesAsFarAndAsLongAsInEveryOtherList() {
        val held = 0.015 * 9.80665 * 39.37 * 480 * 0.84
        for ((speed, way, time) in listOf(Triple(300.0, 10.7, 0.102), Triple(3000.0, 582.9, 0.555), Triple(8000.0, 3200.5, 1.143))) {
            assertEquals(way, Glide.rows(speed, held), 0.1)
            assertEquals(-way, Glide.rows(-speed, held), 0.1)
            assertEquals(time, Glide.seconds(way, speed), 0.001)
            assertEquals(speed, Glide.speed(Glide.rows(speed, held), held), 0.01)
        }
        assertEquals(0.0, Glide.rows(0.0, held), 0.0)
        // It sets out as fast as the finger went, and stands still at its end.
        assertEquals(1 / 0.35, (1 - Glide.left(0.001)) / 0.001, 0.05)
        assertEquals(0.0, Glide.left(0.999), 0.0001)
        assertEquals(1.0, Glide.left(0.0), 0.0)
        assertEquals(0.0, Glide.left(1.0), 0.0)
    }

    @Test fun aFlickRunsAsFarAtEitherRefreshRateAndASecondOneAddsUp() {
        fun flick(speed: Double, view: Double = 30.0, rate: Double = 60.0, then: Double? = null): Pair<Double, Double> {
            val motion = ReelMotion(view, friction = friction)
            val ends = ReelMotion.Ends(9000.0, -9000.0, view)
            var time = 1.0
            motion.release(speed, time, least = 3.0)
            if (then != null) {
                repeat((0.2 * rate).toInt()) { motion.step(1 / rate, ends) }
                time += 0.2
                motion.hold(time)
                motion.release(then, time + 0.05, least = 3.0)
            }
            while (!motion.rests(0.005) && time < 20) {
                motion.step(1 / rate, ends)
                time += 1 / rate
            }
            return motion.place to time - 1
        }
        val (slow, fast) = listOf(60.0, 120.0).map { flick(100.0, rate = it) }
        assertEquals(nearest(Glide.rows(100.0, friction)), slow.first, 0.01)
        assertEquals(slow.first, fast.first, 0.01)
        assertEquals(slow.second, fast.second, 0.02)
        assertTrue("${fast.second} s", fast.second < 1)
        assertEquals(-slow.first, flick(-100.0).first, 0.01)
        assertTrue(flick(100.0, then = 100.0).first > slow.first * 2)
        assertTrue(flick(100.0, then = -100.0).first < 0)
        // One too weak for another row, or for a list, is none.
        assertEquals(0.0, flick(4.0).first, 0.001)
        assertEquals(0.0, flick(2.0).first, 0.001)
        assertEquals(0.0, flick(Double.POSITIVE_INFINITY).first, 0.0)
        // A question left five rows of the text: a short flick does not run to its top, also where that is known only after it.
        assertEquals(25.0, flick(500.0, view = 5.0).first, 0.01)
        val motion = ReelMotion(40.0, friction = friction)
        motion.release(500.0, 1.0, least = 3.0)
        assertEquals(200.0, motion.goal, 0.0)
        motion.step(1 / 60.0, ReelMotion.Ends(9000.0, -9000.0, 5.0))
        assertEquals(25.0, motion.goal, 0.0)
    }

    @Test fun rowsThatComeLateAreMadeGoodWithoutALeap() {
        for (sign in listOf(1, -1)) for (rate in listOf(60.0, 120.0)) {
            val motion = ReelMotion(30.0, friction = friction)
            var place = 0.0
            var speed = 0.0
            for (tick in 0 until rate.toInt()) {
                val time = tick / rate
                // The finger goes on; 12 rows come after a third of a second.
                if (time < 0.5) motion.drag(sign * 20 / rate)
                val far = if (time < 0.33) 0.0 else 12.0
                motion.step(1 / rate, ReelMotion.Ends(if (sign > 0) far else 0.0, if (sign > 0) 0.0 else -far, 30.0))
                val now = (motion.place - place) * rate
                // It never runs past the rows, nor back, and no frame leaps ahead of the one before.
                assertTrue(now * sign >= -0.001)
                assertTrue(abs(now - speed) / rate < 1)
                assertTrue(motion.place * sign <= far + 0.001)
                place = motion.place
                speed = now
            }
            assertEquals(10.0, place * sign, 0.05)
        }
    }

    @Test fun theTextStandsAtItsEndAndTellsHowFarItIsPulled() {
        val motion = ReelMotion(30.0, friction = friction)
        val ends = ReelMotion.Ends(older = 4.0, newer = 0.0, view = 30.0, first = true)
        motion.step(0.0, ends)
        repeat(60) {
            motion.drag(0.5)
            motion.step(1 / 60.0, ends)
        }
        assertEquals(4.0, motion.place, 0.0)
        assertEquals(26.0, motion.past, 0.001)
        // Pulled back, it is where it was before it goes.
        motion.drag(-20.0)
        motion.step(1 / 60.0, ends)
        assertEquals(4.0, motion.place, 0.0)
        assertEquals(6.0, motion.past, 0.001)
        motion.drag(-7.0)
        motion.step(1 / 60.0, ends)
        assertEquals(3.0, motion.place, 0.001)
        assertEquals(0.0, motion.past, 0.0)
        motion.drag(5.0)
        motion.step(1 / 60.0, ends)
        motion.release(40.0, now = 1.0, least = 3.0)
        motion.step(1 / 60.0, ends)
        assertTrue(motion.rests(0.001))
        assertEquals(4.0, motion.place, 0.0)
        assertEquals("a finger that lets go at the end", 0.0, motion.struck(), 0.0)
    }

    /** A finger that turns round where the text waits for rows takes it along at once: it gives nothing back first. */
    @Test fun aFingerThatTurnsWhereTheTextWaitsTakesItAlongAtOnce() {
        for (ends in listOf(ReelMotion.Ends(4.0, 0.0, 30.0), ReelMotion.Ends(4.0, 0.0, 30.0, first = true, firm = false))) {
            val motion = ReelMotion(30.0, friction = friction)
            repeat(60) {
                motion.drag(0.5)
                motion.step(1 / 60.0, ends)
            }
            assertEquals(4.0, motion.place, 0.0)
            motion.drag(-0.5)
            motion.step(1 / 60.0, ends)
            assertEquals(3.5, motion.place, 0.05)
        }
    }

    @Test fun aGlideThatRunsIntoAnEndStandsThereAndTellsHowFastItCame() {
        val motion = ReelMotion(30.0, friction = friction)
        val ends = ReelMotion.Ends(older = 12.0, newer = 0.0, view = 30.0, first = true)
        motion.step(0.0, ends)
        motion.release(120.0, now = 1.0, least = 3.0)
        var struck = 0.0
        repeat(90) {
            val before = motion.place
            motion.step(1 / 60.0, ends)
            assertTrue(motion.place >= before && motion.place <= 12)
            if (struck == 0.0) struck = motion.struck()
        }
        assertTrue("$struck rows a second", struck > 20)
        assertEquals("told once", 0.0, motion.struck(), 0.0)
        assertEquals(12.0, motion.place, 0.0)
        assertTrue(motion.rests(0.0))
    }

    /** A flick that ran into what looked as the end goes on once there are more rows, and does not turn round there. */
    @Test fun aFlickGoesOnWhereTheEndWasNone() {
        // The rows come soon, or once the text has long come to rest.
        for (frames in listOf(30, 240)) for (sign in listOf(1, -1)) {
            fun ends(far: Double, end: Boolean) = if (sign > 0) ReelMotion.Ends(far, newer = -90.0, view = 30.0, first = end)
                else ReelMotion.Ends(older = 90.0, -far, view = 30.0, last = end)
            val motion = ReelMotion(30.0, friction = friction)
            motion.release(sign * Glide.speed(40.0, friction), now = 1.0, least = 3.0)
            assertEquals(sign * 40.0, motion.goal, 0.0)
            repeat(frames) { motion.step(1 / 60.0, ends(9.0, end = true)) }
            assertEquals(sign * 9.0, motion.goal, 0.0)
            assertTrue(motion.rests(0.001))
            var place = motion.place * sign
            repeat(240) {
                motion.step(1 / 60.0, ends(200.0, end = false))
                assertTrue(motion.place * sign >= place - 0.001)
                place = motion.place * sign
            }
            assertEquals(40.0, place, 0.001)
        }
    }

    /** The text goes on the way that it was flung, also where the program cannot go to every row. */
    @Test fun aFlickNeverRoundsBack() {
        for (sign in listOf(1, -1)) for ((from, to) in listOf(7.4 to 10.0, 12.0 to 20.0)) {
            val motion = ReelMotion(30.0, friction = friction)
            motion.step(1 / 60.0, known)
            motion.drag(sign * from)
            motion.step(1 / 60.0, known)
            // Two rows further, and only every tenth is one that it can go to.
            motion.release(sign * Glide.speed(2.0, friction), now = 1.0, least = 3.0) { row, way ->
                10 * (if (way == 0) nearest(row / 10) else if (way < 0) floor(row / 10) else ceil(row / 10))
            }
            assertEquals(sign * to, motion.goal, 0.0)
            repeat(240) { motion.step(1 / 60.0, known) }
            assertEquals(sign * to, motion.place, 0.001)
        }
    }

    @Test fun anEndThatIsKnownOnlyWhileTheFingerIsPastItDoesNotTakeTheTextBack() {
        val motion = ReelMotion(30.0, friction = friction)
        val open = ReelMotion.Ends(older = 0.0, newer = 0.0, view = 30.0)
        motion.step(0.0, open)
        repeat(20) {
            motion.drag(0.5)
            motion.step(1 / 60.0, open)
        }
        // No row came: it stands.
        assertEquals(0.0, motion.place, 0.0)
        // One answer that did not come is no sure end: nothing pulls at it, or it would spring back once more rows are there.
        val late = open.copy(first = true, firm = false)
        motion.step(1 / 60.0, late)
        motion.drag(2.0)
        motion.step(1 / 60.0, late)
        assertEquals(0.0, motion.past, 0.0)
        val end = open.copy(first = true)
        motion.step(1 / 60.0, end)
        assertEquals(0.0, motion.place, 0.0)
        assertEquals("what the finger was ahead by then pulls at nothing", 0.0, motion.past, 0.001)
        motion.drag(2.0)
        motion.step(1 / 60.0, end)
        assertEquals(0.0, motion.place, 0.0)
        assertEquals(2.0, motion.past, 0.001)
        motion.release(0.0, now = 1.0, least = 3.0)
        repeat(60) { motion.step(1 / 60.0, end) }
        assertEquals(0.0, motion.place, 0.005)
    }

    // The wheel

    /**
     * Above what it ever drew Claude Code leaps where it is to go further than with one frame. Where all is known, or nothing has to be, it
     * goes as fast as it can.
     */
    @Test fun claudeCodeGoesGentlyWhereItNeverWas() {
        fun sent(pace: ReelWheel.Pace): Pair<Double, Int> {
            val wheel = ReelWheel(claude = true)
            wheel.notches(1.0, 30.0, now = 1.0, exactly = false)
            assertTrue(wheel.went(1, now = 1.02, known = true))
            var rows = 0.0
            var packets = 0
            for (tick in 0 until 30) {
                val before = wheel.ahead
                if (wheel.notches(200.0, 30.0, now = 1.1 + tick / 60.0, exactly = false, pace) == 0) continue
                rows = maxOf(rows, wheel.ahead - before)
                packets++
            }
            return rows to packets
        }
        val gentle = sent(ReelWheel.Pace.GENTLE)
        assertTrue("$gentle", gentle.first <= ReelWheel.STEP)
        // It does not wait for an answer to go on: over a long way none would come in time.
        assertTrue("$gentle", gentle.second >= 9)
        val full = sent(ReelWheel.Pace.FULL)
        assertTrue("$full", full.first > 30 && full.second >= 9)
    }

    /** Notches that left a moment ago are no reason for what the program shows now. It reads them in turn. */
    @Test fun aLeapBelongsToTheNotchesThatCanBeAnswered() {
        val wheel = ReelWheel(claude = true)
        wheel.allow(0.2)
        assertNull(wheel.heeded(1.0))
        assertTrue(wheel.notches(4.0, 30.0, now = 1.0, exactly = false, ReelWheel.Pace.GENTLE) > 0)
        assertNull(wheel.heeded(1.1))
        assertEquals(1, wheel.heeded(1.21))
        assertTrue(wheel.notches(-9.0, 30.0, now = 1.3, exactly = false) < 0)
        assertEquals(1, wheel.heeded(1.35))
        // The last one up can come late, too. Once it cannot, it went down.
        assertEquals(1, wheel.heeded(1.6))
        assertEquals(-1, wheel.heeded(1.99))
        assertNull(wheel.heeded(9.0))
        // It went down for the later one: the one before that is done.
        val read = ReelWheel(claude = true)
        read.allow(0.2)
        assertTrue(read.notches(4.0, 30.0, now = 1.0, exactly = false, ReelWheel.Pace.GENTLE) > 0)
        assertTrue(read.notches(-9.0, 30.0, now = 1.1, exactly = false) < 0)
        assertEquals(1, read.heeded(1.3))
        assertTrue(read.went(-2, now = 1.31, known = true))
        assertEquals(-1, read.heeded(1.32))
    }

    /** Of what a program goes once it leapt some is for notches from before: that tells nothing of how far one goes. */
    @Test fun howFarANotchGoesIsNotLearnedAfterALeap() {
        val wheel = answered()
        assertTrue(wheel.notches(4.0, 30.0, now = 1.0, exactly = false, ReelWheel.Pace.GENTLE) > 0)
        wheel.leapt(1.05)
        assertFalse(wheel.waits)
        assertEquals(-2, wheel.notches(-1.0, 30.0, now = 1.1, exactly = true))
        assertTrue(wheel.went(-9, now = 1.12, known = true))
        assertEquals(1.0, wheel.stride, 0.0)
        wheel.expire(now = 1.9, many = 1)
        assertEquals(1.0, wheel.stride, 0.0)
        // It stood still since: from here on it does.
        assertEquals(-1, wheel.notches(-1.0, 30.0, now = 2.0, exactly = true))
        assertTrue(wheel.went(-3, now = 2.02, known = true))
        wheel.expire(now = 2.9, many = 1)
        assertEquals(3.0, wheel.stride, 0.0)
    }

    /**
     * It leapt, and is found again: what is left of that way comes with its next frames, and tells nothing of the notch that left meanwhile.
     */
    @Test fun whatIsLeftOfALeapTellsNothingOfTheNotchesAfterIt() {
        val wheel = answered(after = 0.1)
        assertTrue(wheel.notches(-60.0, 34.0, now = 1.0, exactly = false, ReelWheel.Pace.FULL) < -9)
        for (frame in 1..13) wheel.expire(1 + frame / 60.0, many = null)
        assertTrue(wheel.jumped(-33, now = 1.22))
        wheel.expire(1.23, many = null)
        assertFalse(wheel.knows)
        assertEquals(2, wheel.notches(1.0, 34.0, now = 1.25, exactly = true))
        assertTrue(wheel.went(-9, now = 1.27, known = true) && wheel.went(-3, now = 1.33, known = true))
        assertEquals(1.0, wheel.stride, 0.0)
        assertTrue(wheel.went(1, now = 1.36, known = true))
        assertEquals(1.0, wheel.stride, 0.0)
        for (frame in 0..30) wheel.expire(1.38 + frame / 60.0, many = null)
        assertTrue(wheel.knows && wheel.settled(1.9))
    }

    /** One answer that does not come can be late. An end is sure once it was asked again, or where the program shows it. */
    @Test fun anEndIsSureOnceItWasAskedTwice() {
        val wheel = answered()
        assertTrue(wheel.notches(3.0, 30.0, now = 1.0, exactly = false) > 0)
        assertTrue(wheel.notches(3.0, 30.0, now = 1.05, exactly = false) > 0)
        wheel.expire(now = 1.21, many = 1)
        assertEquals(1, wheel.ended)
        assertFalse(wheel.firm)
        // What was on its way by then says no more than that.
        wheel.expire(now = 1.26, many = 1)
        assertFalse(wheel.firm)
        wheel.anew()
        assertTrue(wheel.notches(3.0, 30.0, now = 1.7, exactly = false) > 0)
        wheel.expire(now = 1.95, many = 1)
        assertTrue(wheel.firm)
        assertTrue(wheel.went(2, now = 2.0, known = true))
        assertFalse(wheel.firm)
        wheel.arrive(-1, there = true)
        assertTrue(wheel.firm)
        wheel.arrive(-1, there = false)
        assertFalse(wheel.firm)
    }

    @Test fun claudeCodeGetsItsNotchesApartAndOneMoreAfterATurn() {
        val wheel = ReelWheel(claude = true)
        assertEquals(2, wheel.notches(0.6, 30.0, now = 1.0, exactly = false))
        assertEquals(1.0, wheel.ahead, 0.0)
        assertEquals("two packets within 40 ms", 0, wheel.notches(3.0, 30.0, now = 1.03, exactly = false))
        assertEquals(1, wheel.notches(1.0, 30.0, now = 1.05, exactly = true))
        assertTrue(wheel.went(1, now = 1.06, known = true))
        assertEquals(1.0, wheel.ahead, 0.0)
        assertTrue(wheel.went(1, now = 1.11, known = true))
        assertFalse(wheel.waits)
        // Closer notches go further: 1, 1, 1, 1, 2 and 2 rows.
        assertEquals(6, wheel.notches(8.0, 30.0, now = 1.2, exactly = true))
        assertEquals(8.0, wheel.ahead, 0.0)
        // It goes there in two frames, and is still to go what the first left.
        assertTrue(wheel.went(6, now = 1.26, known = true))
        assertTrue(wheel.waits)
        assertEquals(2.0, wheel.ahead, 0.0)
        assertTrue(wheel.went(2, now = 1.28, known = true))
        assertFalse(wheel.waits)
        assertEquals(-2, wheel.notches(-1.0, 30.0, now = 1.4, exactly = true))
        // Without an answer it has no more rows that way, but it has on the other.
        wheel.expire(now = 2.0, many = 1)
        assertEquals(-1, wheel.ended)
        assertFalse(wheel.waits)
        assertEquals(0, wheel.notches(-1.0, 30.0, now = 2.1, exactly = true))
        assertEquals(2, wheel.notches(1.0, 30.0, now = 2.2, exactly = true))
    }

    /** Where it is known which rows move, and that an answer takes so many seconds. */
    private fun answered(after: Double = 0.02) = ReelWheel(claude = true).also {
        it.notches(1.0, 30.0, now = 0.1, exactly = true)
        assertTrue(it.went(1, now = 0.1 + after, known = true))
        it.expire(now = 0.9, many = 1)
    }

    /**
     * The way to the computer can hold notches up and bring them together: Claude Code then goes further for each, and its rows have to tell
     * how far.
     */
    @Test fun noMoreNotchesAreOnTheirWayThanTheRowsInSightCanTell() {
        val wheel = answered()
        val sent = (0 until 40).sumOf { wheel.notches(90.0, 31.0, now = 1 + it * 0.05, exactly = false) }
        assertTrue("$sent notches", sent in 8..39)
        // They count as well once they had their time, for they can come yet.
        val late = answered()
        var first = 0
        for (tick in 0 until 8) first += late.notches(90.0, 31.0, now = 1 + tick * 0.05, exactly = false)
        late.forget()
        assertFalse(late.waits)
        assertEquals("$first notches", 0, late.notches(90.0, 31.0, now = 1.4, exactly = false))
        // A question leaves four rows of the text: they go one by one.
        val few = answered()
        assertEquals(1, few.notches(9.0, 4.0, now = 1.0, exactly = false))
        assertEquals(0, few.notches(8.0, 4.0, now = 1.05, exactly = false))
        assertTrue(few.went(1, now = 1.06, known = true))
        // That one was held up: what is sent now would come close after it.
        assertEquals(0, few.notches(8.0, 4.0, now = 1.07, exactly = false))
        assertEquals(1, few.notches(8.0, 4.0, now = 1.11, exactly = false))
        // Before it is known which rows move, there are a few only.
        assertTrue(answered().again(known = false).notches(90.0, 31.0, now = 1.0, exactly = false) <= 2)
        assertTrue(answered().again(known = true).notches(90.0, 31.0, now = 1.0, exactly = false) > 4)
    }

    @Test fun theWheelLearnsHowFarANotchGoes() {
        // Claude Code set to three times its own speed.
        val claude = ReelWheel(claude = true)
        assertEquals(3, claude.notches(9.0, 30.0, now = 1.0, exactly = false))
        assertTrue(claude.went(4, now = 1.02, known = true))
        assertTrue(claude.went(2, now = 1.03, known = true))
        // All three of them close together could have gone as far at twice its speed.
        assertEquals(2.0, claude.stride, 0.0)
        claude.expire(now = 2.0, many = 1)
        assertEquals(2, claude.notches(6.0, 30.0, now = 2.1, exactly = true))
        assertTrue(claude.went(4, now = 2.12, known = true))
        assertTrue(claude.went(2, now = 2.13, known = true))
        assertEquals(3.0, claude.stride, 0.0)
        claude.expire(now = 3.0, many = 1)
        assertEquals(2, claude.notches(6.0, 30.0, now = 3.1, exactly = true))
        assertEquals(6.0, claude.ahead, 0.0)
        // Any other: three rows for each.
        val other = ReelWheel(claude = false)
        assertEquals(1, other.notches(1.0, 30.0, now = 1.0, exactly = false))
        assertTrue(other.went(3, now = 1.02, known = true))
        assertEquals(3.0, other.stride, 0.0)
        assertEquals(2, other.notches(7.0, 30.0, now = 1.1, exactly = true))
        // Another was on its way by the time that the first was answered.
        val slow = ReelWheel(claude = false)
        slow.allow(0.2)
        assertEquals(1, slow.notches(1.0, 30.0, now = 1.0, exactly = false))
        assertEquals(1, slow.notches(1.0, 30.0, now = 1.05, exactly = false))
        assertTrue(slow.went(3, now = 1.2, known = true))
        assertEquals(3.0, slow.stride, 0.0)
        assertEquals(3.0, slow.ahead, 0.0)
    }

    /** What the way to the computer held up is an answer all the same. Text that goes on long after the last notches is new output. */
    @Test fun aLateAnswerIsOneAndNewOutputIsNone() {
        val wheel = ReelWheel(claude = false)
        assertTrue(wheel.notches(-3.0, 30.0, now = 1.0, exactly = true) < 0)
        wheel.expire(now = 1.3, many = null)
        assertFalse(wheel.waits)
        assertFalse(wheel.settled(1.3))
        assertEquals(0, wheel.ended)
        assertTrue(wheel.went(-3, now = 1.35, known = false))
        assertFalse("it can still glide in the frame that comes next", wheel.settled(1.35))
        assertTrue(wheel.settled(1.4))
        assertFalse(wheel.went(-1, now = 3.0, known = false))
        // Claude Code shows that it has more: then nothing else can move it.
        assertTrue(wheel.went(-1, now = 3.0, known = true))
        // On a busy computer an answer can take seconds: it is one as long as notches that way wait for theirs.
        val slow = ReelWheel(claude = false)
        assertTrue(slow.notches(-3.0, 30.0, now = 1.0, exactly = true) < 0)
        slow.expire(now = 1.3, many = null)
        assertTrue(slow.went(-1, now = 2.9, known = false))
    }

    /**
     * A program that is behind goes a part of its way with each frame. What waits behind that is not lost: taken for that it would be sent
     * again, and the program go too far.
     */
    @Test fun whatASlowProgramDidNotComeToYetIsNotLost() {
        val wheel = ReelWheel(claude = false)
        val first = wheel.notches(3.0, 33.0, now = 1.0, exactly = true)
        assertTrue(wheel.went(first, now = 1.012, known = true))
        assertFalse(wheel.waits)
        val asked = (0..8).sumOf { wheel.notches(2.0, 33.0, now = 2 + it * 0.1, exactly = true) }
        assertEquals(12, asked)
        var now = 2.6
        for (frame in 1..asked) {
            assertTrue(wheel.went(1, now, known = true))
            assertEquals("after $frame frames", (asked - frame).toDouble(), wheel.ahead, 0.0)
            // It stands for as long before it draws the next.
            repeat(5) {
                now += 0.1
                wheel.expire(now, many = 2) { true }
            }
            now += 0.1
        }
    }

    /** Sent again too soon, notches have a slow program go too far. Text that stands where it ends gives them more time than one that goes. */
    @Test fun textThatStandsGivesItsNotchesTime() {
        fun sent() = answered(after = 0.05).also { assertEquals(3, it.notches(3.0, 30.0, now = 1.2, exactly = true)) }
        val stands = sent()
        stands.expire(now = 2.6, many = null) { true }
        assertEquals(3.0, stands.ahead, 0.0)
        stands.expire(now = 2.8, many = null) { true }
        assertEquals(0.0, stands.ahead, 0.0)
        val goes = sent()
        goes.expire(now = 1.9, many = 2) { true }
        assertEquals(3.0, goes.ahead, 0.0)
        goes.expire(now = 2.1, many = 2) { true }
        assertEquals(0.0, goes.ahead, 0.0)
    }

    @Test fun lessThanItWentBeforeCanBeTheEndOfItsText() {
        val wheel = ReelWheel(claude = false)
        fun flick(at: Double, rows: Int) {
            assertEquals(4, wheel.notches(12.0, 30.0, at, exactly = false))
            assertTrue(wheel.went(rows, at + 0.02, known = true))
            for (frame in 2..20) wheel.expire(at + frame / 60.0, many = 2)
        }
        assertEquals(1, wheel.notches(1.0, 30.0, now = 1.0, exactly = false))
        assertTrue(wheel.went(3, now = 1.02, known = true))
        wheel.expire(now = 1.8, many = 1)
        assertEquals(3.0, wheel.stride, 0.0)
        // Of twelve rows it had five.
        flick(2.0, 5)
        assertEquals("seen once", 3.0, wheel.stride, 0.0)
        flick(3.0, 12)
        flick(4.0, 5)
        assertEquals("not twice in a row", 3.0, wheel.stride, 0.0)
        flick(5.0, 5)
        assertEquals(1.0, wheel.stride, 0.0)
    }

    /** Whether a program goes as far for each of many notches is learned, too. */
    @Test fun theWheelLearnsWhetherManyNotchesGoFurther() {
        val pager = ReelWheel(claude = false)
        fun flick(at: Double) {
            for (packet in 0 until 4) {
                val now = at + packet * 0.05
                val sent = pager.notches(12.0, 30.0, now, exactly = false)
                pager.went(sent, now + 0.02, known = false)
            }
            pager.expire(at + 1.2, many = null)
        }
        flick(1.0)
        assertEquals("a few could go as far", ReelWheel.Gain.UNKNOWN, pager.gain)
        flick(4.0)
        assertEquals(ReelWheel.Gain.EVEN, pager.gain)
        assertEquals(1.0, pager.stride, 0.0)
        // Three rows for each are known at once. That it goes less far counts once it went on, and again no further: its text may have ended.
        fun scroll(wheel: ReelWheel, at: Double, rows: Int): Double {
            for (packet in 0 until 4) {
                val now = at + packet * 0.05
                val sent = wheel.notches(12.0, 30.0, now, exactly = false)
                if (rows > 0) wheel.went(rows * sent, now + 0.02, known = false)
            }
            wheel.expire(at + 1.2, many = null)
            return at + 2.2
        }
        val far = ReelWheel(claude = false)
        var time = scroll(far, 1.0, 3)
        time = scroll(far, time, 1)
        assertEquals(3.0, far.stride, 0.0)
        scroll(far, time, 1)
        assertEquals(1.0, far.stride, 0.0)
        // It ran into the end of its text, stood there, and after a turn did so again.
        val ending = ReelWheel(claude = false)
        time = scroll(ending, 1.0, 3)
        time = scroll(ending, time, 1)
        time = scroll(ending, time, 0)
        time = scroll(ending, time, 1)
        assertEquals(3.0, ending.stride, 0.0)
        assertEquals(-1, ending.notches(-3.0, 30.0, time, exactly = true))
        assertTrue(ending.went(-3, time + 0.02, known = false))
        scroll(ending, time + 0.05, 1)
        assertEquals(3.0, ending.stride, 0.0)
        // Closer notches that go further and further, as Claude Code's do.
        val other = ReelWheel(claude = false)
        assertEquals(1, other.notches(1.0, 30.0, now = 1.0, exactly = false))
        assertTrue(other.went(1, now = 1.02, known = false))
        val sent = (1..4).sumOf { other.notches(12.0, 30.0, now = 1 + it * 0.05, exactly = false) }
        assertTrue("$sent notches", sent > 4)
        assertTrue(other.went(sent * 3, now = 1.3, known = false))
        assertEquals(ReelWheel.Gain.GROWS, other.gain)
    }

    /** The first notch after a turn only turns Claude Code round. Once the others are answered nothing is waited for, over a slow line either. */
    @Test fun aTurnThatIsAnsweredLeavesNothingToCome() {
        val wheel = ReelWheel(claude = true)
        assertEquals(3, wheel.notches(3.0, 31.0, now = 0.5, exactly = true))
        assertTrue(wheel.went(2, now = 0.52, known = true))
        wheel.allow(0.02)
        wheel.allow(0.3)
        assertTrue(wheel.isSlow)
        assertEquals(-5, wheel.notches(-4.0, 31.0, now = 1.4, exactly = true))
        assertTrue(wheel.went(-4, now = 1.7, known = true))
        assertEquals(0.0, wheel.ahead, 0.0)
        // Without a turn as many can go further, and the rest of it comes with the next frame.
        assertEquals(-5, wheel.notches(-6.0, 31.0, now = 1.8, exactly = true))
        assertTrue(wheel.went(-4, now = 2.1, known = true))
        assertEquals(-2.0, wheel.ahead, 0.0)
    }

    @Test fun rowsThatCameTogetherAreNoAnswerToNotchesThatHaveOnlyJustLeft() {
        val wheel = answered(after = 0.18)
        assertTrue(wheel.notches(4.0, 31.0, now = 1.0, exactly = false) > 0)
        assertTrue(wheel.notches(4.0, 31.0, now = 1.05, exactly = false) > 0)
        val last = wheel.ahead
        assertTrue(wheel.notches(6.0, 31.0, now = 1.18, exactly = false) > 0)
        val sent = wheel.ahead - last
        // On their way the first two came close to each other: Claude Code goes further for them, three quarters of it with the first frame.
        assertTrue(wheel.went(20, now = 1.2, known = true))
        assertEquals(sent + 7, wheel.ahead, 0.0)
        assertTrue(wheel.went(5, now = 1.21, known = true))
        assertTrue(wheel.went(2, now = 1.22, known = true))
        assertEquals(sent, wheel.ahead, 0.0)
    }

    /**
     * A finger goes up, and down again before there is an answer. The program reads its notches in turn: what comes first is for the way up.
     */
    @Test fun answersBelongToTheNotchesInTheirTurn() {
        val wheel = answered(after = 0.15)
        assertEquals(4, wheel.notches(4.0, 30.0, now = 1.0, exactly = true))
        assertTrue(wheel.waits(against = -1.0))
        assertFalse(wheel.waits(against = 1.0))
        assertEquals(-6, wheel.notches(-6.0, 30.0, now = 1.1, exactly = true))
        assertEquals(-2.0, wheel.ahead, 0.0)
        // What it still has to go for the way up is no less for the way down.
        assertTrue(wheel.went(4, now = 1.16, known = true))
        assertEquals(-6.0, wheel.ahead, 0.0)
        assertFalse(wheel.waits(against = -1.0))
        assertTrue(wheel.went(-4, now = 1.26, known = true))
        assertEquals(-2.0, wheel.ahead, 0.0)
        assertTrue(wheel.went(-2, now = 1.27, known = true))
        assertFalse(wheel.waits)
        assertTrue(wheel.settled(1.4))
    }

    /**
     * A program that draws slowly answers late. Where rows were seen before, an end is not taken for granted because of that, and no more
     * notches go there.
     */
    @Test fun aSlowProgramHasNoEndWhereRowsWereSeen() {
        val wheel = answered()
        assertEquals(-4, wheel.notches(-3.0, 30.0, now = 1.0, exactly = true))
        wheel.expire(now = 1.3, many = 1) { true }
        assertEquals(0, wheel.ended)
        assertEquals(-3.0, wheel.ahead, 0.0)
        wheel.expire(now = 1.9, many = 1) { true }
        assertFalse(wheel.waits)
        assertEquals(0, wheel.ended)
        // Its answer comes yet, and is one.
        assertFalse(wheel.settled(1.35))
        assertTrue(wheel.went(-3, now = 2.0, known = true))
        assertFalse(wheel.waits)
        assertTrue("${wheel.patience}", wheel.patience > 1)
        // Nobody asks a program for ever that does not go there.
        val last = answered()
        var time = 1.0
        var asked = 0
        while (last.ended == 0 && time < 9) {
            if (last.notches(-3.0, 30.0, time, exactly = true) != 0) asked++
            time += 0.05
            last.expire(time, many = 1) { true }
        }
        assertEquals("until $time", -1, last.ended)
        assertTrue("$asked times until $time", asked < 8 && time < 2.1)
    }

    /**
     * A program that draws slowly still goes for many notches as the next one leaves. The rows for those do not tell how far it goes for
     * this one.
     */
    @Test fun rowsForOthersDoNotTellHowFarANotchGoes() {
        val wheel = answered(after = 0.15)
        assertEquals(-9, wheel.notches(-16.0, 34.0, now = 1.0, exactly = true))
        wheel.expire(now = 1.5, many = 1)
        assertTrue(wheel.went(-12, now = 1.53, known = true))
        assertEquals(-4.0, wheel.ahead, 0.0)
        assertEquals(-1, wheel.notches(-1.0, 34.0, now = 1.54, exactly = true))
        assertTrue(wheel.went(-4, now = 1.73, known = true))
        assertTrue(wheel.went(-1, now = 1.87, known = true))
        assertEquals(1.0, wheel.stride, 0.0)
        assertFalse(wheel.waits)
    }

    /**
     * Notches that got lost do not take the answers to later ones, and leave the room to those. A few that would only take the last of it
     * wait for an answer.
     */
    @Test fun notchesThatWereNeverAnsweredHoldNothingUp() {
        val wheel = answered(after = 0.05)
        assertEquals(3, wheel.notches(3.0, 30.0, now = 1.2, exactly = true))
        wheel.expire(now = 1.7, many = null)
        assertEquals(3, wheel.notches(3.0, 30.0, now = 1.7, exactly = true))
        assertTrue(wheel.went(3, now = 1.76, known = true))
        assertFalse(wheel.waits)
        assertEquals(0.0, wheel.ahead, 0.0)
        val low = answered(after = 0.05)
        assertEquals(4, low.notches(20.0, 12.0, now = 1.0, exactly = false))
        low.expire(now = 1.5, many = null)
        assertEquals(4, low.notches(20.0, 12.0, now = 1.5, exactly = false))
        val far = answered(after = 0.2)
        assertEquals(-7, far.notches(-60.0, 20.0, now = 1.0, exactly = false))
        assertEquals(0, far.notches(-60.0, 20.0, now = 1.05, exactly = false))
    }

    /** What a shell wrote before glides on as every list on the phone, at any rate of the display and over a missed frame. */
    @Test fun aShellsHistoryGlidesAsEveryList() {
        val friction = ReelTrial.FRICTION
        fun way(speed: Double, rate: Int): Double {
            val coast = Coast()
            coast.release(speed, friction, least = 3.0, now = 1.0)
            var rows = 0.0
            var frames = 0
            while (coast.goes) {
                val step = coast.travel(1.0 / rate)
                assertTrue("back", step * speed >= 0)
                rows += step
                assertTrue("without an end", frames++ < 10 * rate)
            }
            assertEquals(0.0, coast.speed, 0.0)
            return rows
        }
        for (speed in listOf(20.0, 60.0, 250.0, -120.0)) for (rate in listOf(30, 60, 90, 120, 144, 240))
            assertEquals("$speed rows/s at $rate Hz", Glide.rows(speed, friction), way(speed, rate), 1e-9)
        val coast = Coast()
        coast.release(2.9, friction, least = 3.0, now = 1.0)
        assertFalse("lifted slowly", coast.goes)
        coast.release(Double.NaN, friction, least = 3.0, now = 1.0)
        assertFalse(coast.goes)
        assertEquals(0.0, coast.travel(0.1), 0.0)
    }

    @Test fun oneFlickAfterAnotherAddsUpInTheHistoryToo() {
        val coast = Coast()
        fun flick(speed: Double, at: Double): Double {
            coast.release(speed, ReelTrial.FRICTION, least = 3.0, now = at)
            return coast.speed
        }
        assertEquals(60.0, flick(60.0, at = 1.0), 0.0)
        repeat(6) { coast.travel(1.0 / 120) }
        val caught = coast.speed
        assertTrue(caught in 30.0..60.0)
        coast.hold(now = 1.1)
        assertFalse(coast.goes)
        assertEquals(60 + caught * 0.8, flick(60.0, at = 1.3), 1e-9)
        // Another way, or after a rest, it is a flick of its own.
        coast.hold(now = 1.4)
        assertEquals(-60.0, flick(-60.0, at = 1.5), 0.0)
        coast.hold(now = 2.0)
        assertEquals(-60.0, flick(-60.0, at = 2.5), 0.0)
    }
}
