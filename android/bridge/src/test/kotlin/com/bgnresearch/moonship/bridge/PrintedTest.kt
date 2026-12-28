package com.bgnresearch.moonship.bridge

import com.bgnresearch.moonship.bridge.Printed.Pen
import com.bgnresearch.moonship.bridge.Printed.Run
import com.bgnresearch.moonship.bridge.Printed.Tint
import kotlin.random.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The cases of a program's output are those of the program's own reader (`chat/printed.rs`), which has them from T3 Code: see LICENSE-T3CODE. */
class PrintedTest {
    private val kept = 64 * 1024
    private fun feed(parts: Iterable<String>, most: Int = kept) = Printed(most).also { printed -> parts.forEach(printed::add) }.text
    private fun feed(vararg parts: String, most: Int = kept) = feed(parts.asList(), most)

    /** Each is read whole, letter by letter, and cut in two at every place. */
    @Test fun outputShowsTheSameHoweverItComes() {
        for ((name, raw, shown) in listOf(
            Triple("progress bar", "[1/3]\r[2/3]\r[3/3] done\nnext", "[3/3] done\nnext"),
            Triple("bar that ends each frame with a return", "10%\r20%\r", "20%"),
            Triple("erased line", "installing\r\u001b[Kadded 3 packages\nold\u001b[2K\u001b[1Gnew", "added 3 packages\nnew"),
            Triple("stray return", "file.cpp\r|\nnext", "|ile.cpp\nnext"),
            Triple("trailing backspace", "[....]\b\nnext", "[....]\nnext"),
            Triple("bar that moves within its line", "[   ] 1/2\u001b[8D=\u001b[4C2\u001b[2G==", "[== ] 2/2"),
            Triple("right-aligned status", "test\u001b[8Gok\u001b[2Cend", "test   ok  end"),
            Triple("tabbed status redraw", "lint:   FAIL\r\tPASS\tok", "lint:   PASS    ok"),
            Triple("spinner cleared at the end", "⠋ working\r\u001b[K", ""),
            Triple("spinner that backs up", "10%\b\b\b20%\b\b\b30%", "30%"),
            Triple("CRLF", "one\tfield\r\ntwo\tfield\r\r\n", "one\tfield\ntwo\tfield\n"),
            Triple("title, link and mode sequences", "a\u001b]0;title\u0007b\u001b]8;;http://x\u001b\\c\u001b[?25l\u001b(Bd", "abcd"),
            Triple("title with a return inside", "a\u001b]0;x\ry\u0007b", "ab"),
            Triple("a picture", "a\u001bPq#0;2;0;0;0-\u001b\\b", "ab"),
            Triple("unterminated title", "ok\u001b]0;title\nafter", "ok\nafter"),
            Triple("interrupted escape", "a\u001b[1;\u001b[32mb\u001b[0m", "a\u001b[32mb\u001b[0m"),
            Triple("redraw inside a cut-off escape", "50%\u001b[1\r\u001b]0;zsh\u0007\u001b[K100%\n", "100%\n"),
            Triple("cursor movement between rows", "a: 10%\n\u001b[1A\u001b[2Ka: 90%\n", "a: 10%\na: 90%\n"),
        )) {
            assertEquals(name, shown, feed(raw))
            assertEquals("$name, letter by letter", shown, feed(raw.map(Char::toString)))
            for (cut in 1 until raw.length) assertEquals("$name, cut at $cut", shown, feed(raw.take(cut), raw.drop(cut)))
            assertEquals("$name, all of it", shown, Printed.settled(raw))
        }
    }

    @Test fun aColourStaysOnceWhereTheTextThatSetItIsWrittenOver() {
        assertEquals("\u001b[31mred\n\u001b[0mplain", feed("\u001b[31mred\nstill\u001b[0m\rplain"))
        assertEquals("\u001b[0;32m49%", feed((0 until 50).map { "\r\u001b[32m$it%" }))
        assertEquals("\u001b[0;32m|\u001b[0m", feed(List(50) { "\u001b[32m|\u001b[0m\b" }))
    }

    @Test fun theEndThatIsKeptBeginsWithALineAndNeverWithinACode() {
        val lines = (0 until 2_000).map { "line $it\n" }
        val end = feed(lines, 1_000)
        assertTrue(end.take(20), end.length <= 1_000 && end.startsWith("line ") && end.endsWith("line 1999\n"))
        assertEquals("klmnop", feed("abcdefgh\nij\nklmnop", most = 8))
        assertEquals("\u001b[0;31mand here", feed("\u001b[31mred\n", "still red\n", "and here", most = 10))
        assertEquals("\u001b[0;31mxxxxxxxx", feed("\u001b[31m!xxxxxxxx", most = 8))
        for (most in 1 until 20) {
            val words = Printed.words(feed("aaaa\u001b[31mbbbb\u001b[0mcccc", most = most))
            assertTrue("$most: $words", words.trimStart('a').trimStart('b').all { it == 'c' } && words.endsWith('c'))
        }
        // Of a sign of two halves none is cut in two.
        for (most in 1 until 8) assertTrue("$most", feed("🙂🙂", "🙂🙂", most = most).codePoints().allMatch { it == 0x1f642 })
    }

    /** However it comes in pieces: what all of it at once gives. */
    @Test fun whatIsAddedBitByBitIsWhatAllOfItGives() {
        val pieces = listOf("one", "\r", "\n", "\t", "\b", "\u001b[31m", "\u001b[0m", "\u001b[K", "\u001b[2K", "\u001b[1K", "\u001b[3D", "\u001b[5C", "\u001b[2G", "\u001b", "[", "1", ";", "m", "\u001b]0;t", "\u0007", "çığ 🙂", " ", "\\")
        val dice = Random(28)
        // Which code sets a look is one of several: what is drawn is the same, and so is what would come next.
        fun looks(text: String) = Printed.runs(text + "x").flatMap { run -> run.words.map { it to run.pen } }
        repeat(4_000) { n ->
            val all = List(1 + dice.nextInt(12)) { pieces[dice.nextInt(pieces.size)] }
            assertEquals("$n: ${all.joinToString("").map { if (it < ' ') "<${it.code}>" else "$it" }.joinToString("")}", looks(feed(all.joinToString(""))), looks(feed(all)))
        }
        assertEquals("a picture that spans lines, where it comes whole", "ab", feed("a\u001bPq#0\n#1-\u001b\\b"))
        val bits = (0 until 400).map { listOf("10%", "\r\u001b[3", "1m20%", "\r\n")[it % 4] }
        assertTrue(Printed.words(feed(bits)).endsWith(Printed.words(feed(bits, 200))))
    }

    @Test fun lettersAloneLoseNothingThatIsNone() {
        val names = "0 Bo\u009ena\n1 Anna\n2 çığ ✓"
        assertEquals(names, Printed.words(names))
        assertEquals("   Compiling orbit\n100%\n", Printed.words("\u001b[1;32m   Compiling\u001b[0m orbit\r\n 10%\r100%\n"))
    }

    @Test fun coloursAreReadHoweverTheyAreWritten() {
        fun looks(text: String) = Printed.runs(text).map { it.pen }
        assertEquals(listOf(Pen(bold = true, ink = Tint.Named(1)), Pen(bold = true), Pen()), looks("\u001b[1;31ma\u001b[39mb\u001b[mc"))
        assertEquals(listOf(Tint.Named(196), Tint.Mixed(0x010203), Tint.Mixed(0x0c2238), Tint.Named(244), Tint.Named(9), Tint.Named(1)),
            looks("\u001b[38;5;196ma\u001b[38;2;1;2;3mb\u001b[38:2::12:34:56mc\u001b[38;5;244md\u001b[91me\u001b[31mf").map { it.ink })
        assertEquals("one that asks for what no colour is changes nothing", listOf(Pen(bold = true, ink = Tint.Named(2))), looks("\u001b[32;38;5;999;1mx"))
        assertEquals(listOf(Pen(underline = true), Pen(), Pen(inverse = true, strike = true)), looks("\u001b[4:3mx\u001b[4:0my\u001b[7;9mz"))
    }

    @Test fun eachLineHasItsPiecesAndAfterVeryManyTheRestIsOne() {
        val red = Pen(ink = Tint.Named(1))
        assertEquals(listOf(listOf(Run("a", Pen()), Run("b", red)), listOf(Run("c", red)), emptyList(), listOf(Run("d", Pen()))), Printed.lines("a\u001b[31mb\nc\n\n\u001b[0md\n\n"))
        val many = Printed.runs("\u001b[31mx\u001b[32my".repeat(50), 10)
        assertEquals(11 to Pen(), many.size to many.last().pen)
        assertEquals("xy".repeat(50), many.joinToString("") { it.words })
        assertEquals(listOf(emptyList<Run>()), Printed.lines(""))
    }

    /** Output that nothing good prints, and very much of it, is read in a time in step with its length. */
    @Test fun hostileOutputIsReadInAMoment() {
        for (raw in listOf("\u001b[".repeat(100_000), "\u001bP".repeat(100_000), "\u001b]0;".repeat(60_000), "\r\u001b[K|".repeat(60_000), "\t\r".repeat(60_000), "\u001b[999999999Cx\r".repeat(20_000), "\b".repeat(200_000), "\u001b[31mx".repeat(50_000))) {
            val began = System.nanoTime()
            Printed.lines(raw)
            val took = (System.nanoTime() - began) / 1_000_000
            assertTrue("${raw.take(4).map { it.code }}: $took ms", took < 3_000)
        }
        assertEquals("a code that never ends is not kept", "a", feed("a\u001b[" + "1".repeat(200_000)))
        assertEquals("ab", feed("a\u001b]1337;File=", "x".repeat(200_000), "\u0007b"))
    }
}
