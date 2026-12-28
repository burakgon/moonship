package com.bgnresearch.moonship

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.Printed
import com.bgnresearch.moonship.bridge.Printed.Pen
import com.bgnresearch.moonship.bridge.Printed.Tint
import com.bgnresearch.moonship.kit.Plane
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a command printed, in the conversation: in colours that can be read on the ground it lies on there, and as much of it as says how it went. */
class ChatPrintedTest {
    /** Every ground that what is printed lies on: the plane of a step and the page of all of it, in each theme, also at the highest contrast. */
    private val looks = listOf(night, black, day).flatMap { ink ->
        listOf(Plane.of(ink, 0f, .094f, .055f), Plane.of(ink, 1f, .094f, .055f), ink.sheet).flatMap { ground -> listOf(ink.text, ink.muted).map { plain -> PrintedLook(ink.terminal, plain, ground, ink.text) } }
    }
    private val tints = (0..255).map(Tint::Named) + listOf(0x000000, 0xffffff, 0x7f7f7f, 0x3355aa, 0xffee00).map(Tint::Mixed)

    // Colours

    @Test fun everyColourOfAProgramCanBeReadOnEveryGround() {
        for (look in looks) for (tint in tints) {
            val (ink, under) = look.inks(Pen(ink = tint))
            assertNull(under)
            assertTrue("$tint on ${look.ground}: ${PrintedLook.contrast(ink, look.ground)}", PrintedLook.contrast(ink, look.ground) >= 4.5f)
            val dim = look.inks(Pen(ink = tint, dim = true)).first
            assertTrue("dim $tint on ${look.ground}: ${PrintedLook.contrast(dim, look.ground)}", PrintedLook.contrast(dim, look.ground) >= 3)
        }
    }

    @Test fun wordsOnAColourOfTheirOwnCanBeReadThere() {
        for (look in looks) for (ground in tints) for (ink in listOf(null) + tints.take(16)) for (inverse in listOf(false, true)) {
            val (color, under) = look.inks(Pen(ink = ink, ground = ground, inverse = inverse))
            // Turned round, words without a colour lie on that of the page, in the badge's own.
            val on = under ?: look.ground
            assertTrue("$ink on $ground, inverse $inverse: ${PrintedLook.contrast(color, on)}", PrintedLook.contrast(color, on) >= 3)
        }
    }

    @Test fun whatCanBeReadKeepsTheColourTheProgramChose() {
        val look = PrintedLook(night.terminal, night.text, Plane.of(night, 0f, .094f, .055f), night.text)
        for (n in listOf(1, 2, 3, 4, 5, 6)) assertEquals(Color(night.terminal.indexed(n) or (0xff shl 24)), look.inks(Pen(ink = Tint.Named(n))).first)
        assertEquals(night.text to null, look.inks(Pen(bold = true)))
        // Black on the dark: it goes towards the words' own, and is still no word without a colour.
        val dark = look.inks(Pen(ink = Tint.Named(0))).first
        assertNotEquals(Color(night.terminal.indexed(0) or (0xff shl 24)), dark)
        assertNotEquals(night.text, dark)
        // " PASS " as a badge: on its green, and in black or white where the program said no colour for the words.
        val (badge, green) = look.inks(Pen(ground = Tint.Named(2)))
        assertEquals(Color(night.terminal.indexed(2) or (0xff shl 24)), green)
        assertEquals(Color(0xFF1F2328), badge)
        // Turned round, the words' colour is the ground's.
        assertEquals(night.text, look.inks(Pen(inverse = true)).second)
    }

    @Test fun lookAndBlanksAreAsTheProgramSaidThem() {
        val look = PrintedLook(day.terminal, day.text, day.sheet, day.text)
        val words = look.words(Printed.lines("  \u001b[1mBuild\u001b[0m\tdone\n\n\u001b[31m✗ 2\u001b[0m failed"))
        // The blanks a line begins with stay with it, and a tab ends where a terminal has it end.
        assertEquals("\u00a0\u00a0Build done\n\n✗ 2 failed", words.text)
        val styled = words.spanStyles.map { words.text.substring(it.start, it.end) to it.item }
        assertEquals(listOf("Build", "✗ 2"), styled.map { it.first })
        assertEquals(SpanStyle(day.text, fontWeight = FontWeight.Bold).fontWeight, styled[0].second.fontWeight)
        assertEquals(look.inks(Pen(ink = Tint.Named(1))).first, styled[1].second.color)
    }

    // How much of it

    private fun lines(count: Int, of: (Int) -> String = { "line $it" }) = Printed.lines((1..count).joinToString("\n", transform = of))
    private fun words(part: PrintedPart) = part.pieces.flatMap { piece -> (if (piece.before > 0) listOf("… ${piece.before}") else emptyList()) + piece.lines.map { line -> line.joinToString("") { it.words } } } +
        if (part.after > 0) listOf("… ${part.after}") else emptyList()

    @Test fun ofACommandTheEndStandsThereAndOfAllElseTheBeginning() {
        assertEquals((1..FIT).map { "line $it" }, words(lines(FIT).part(end = true, letters = 40)))
        // Nothing is left out for one line alone.
        assertEquals((1..FIT + 1).map { "line $it" }, words(lines(FIT + 1).part(end = true, letters = 40)))
        assertEquals(listOf("… 28") + (29..28 + FIT).map { "line $it" }, words(lines(28 + FIT).part(end = true, letters = 40)))
        assertEquals((1..FIT).map { "line $it" } + "… 28", words(lines(28 + FIT).part(end = false, letters = 40)))
        assertTrue(Printed.lines("\n\n").part(end = true, letters = 40).pieces.isEmpty())
    }

    @Test fun aLineThatGoesOnInTheNextRowTakesTheRoomOfBoth() {
        val long = "x".repeat(95)
        // Three rows of it, and nine lines: that is all there is room for.
        assertEquals(listOf("… 2", long) + (1..FIT - 3).map { "line $it" }, words(Printed.lines("a\nb\n$long\n" + (1..FIT - 3).joinToString("\n") { "line $it" }).part(end = true, letters = 40)))
        // Wide signs are as two letters.
        assertEquals(6, Printed.lines("日本語").single().columns())
        assertEquals(10, Printed.lines("\u001b[1ma\u001b[0m\tbe").single().columns())
    }

    @Test fun ofOneLineAsLongAsAFileAPartStandsThere() {
        val file = "a".repeat(5_000) + "b".repeat(5_000)
        val end = Printed.lines("first\n$file").part(end = true, letters = 40)
        assertTrue(end.cut)
        assertEquals("…" + "b".repeat(FIT * 40 - 1), end.pieces.single().lines.single().joinToString("") { it.words })
        assertEquals(1, end.pieces.single().before)
        val first = Printed.lines("$file\nlast").part(end = false, letters = 40)
        assertEquals("a".repeat(FIT * 40 - 1) + "…", first.pieces.single().lines.single().joinToString("") { it.words })
        assertEquals(1, first.after)
        // No sign is cut in two.
        val signs = Printed.lines("🙂".repeat(5_000)).part(end = true, letters = 41).pieces.single().lines.single().joinToString("") { it.words }
        assertFalse(signs.drop(1).first().isLowSurrogate())
    }

    @Test fun ofOneThatFailedWhyStandsOverItsLastLines() {
        val out = (1..40).map { "test part_$it ... ok" } + listOf("error[E0425]: cannot find value `cty` in this scope", "  --> src/search.rs:12:9") + "" + (1..40).map { "   Compiling part_$it" } + "error: could not compile `orbit`"
        val all = Printed.lines(out.joinToString("\n"))
        assertEquals(listOf("… 40", "error[E0425]: cannot find value `cty` in this scope", "  --> src/search.rs:12:9"), words(all.part(end = true, letters = 60, failed = true)).take(3))
        assertEquals(out.takeLast(5), words(all.part(end = true, letters = 60, failed = true)).takeLast(5))
        // Where it went well nothing in it is taken for a reason.
        assertEquals(1, all.part(end = true, letters = 60).pieces.size)
        // The reason is among what stands there anyhow.
        val short = Printed.lines(((1..40).map { "test part_$it ... ok" } + "fatal: no such branch").joinToString("\n"))
        assertEquals(1, short.part(end = true, letters = 60, failed = true).pieces.size)
    }

    // While it comes

    @Test fun ofWhatComesOnlyTheLastLinesAreRead() {
        val out = (1..50_000).joinToString("") { "line $it\n" }
        assertEquals((49_996..50_000).map { "line $it" }, lastOf(out, 5).map { line -> line.joinToString("") { it.words } })
        // A bar that draws itself anew is one line, as it is at last.
        assertEquals(listOf("[######] 100%"), lastOf("[#     ] 10%\r[###   ] 50%\r[######] 100%", 5).map { line -> line.joinToString("") { it.words } })
        val one = lastOf("x".repeat(30_000), 5).single().single().words
        assertTrue("${one.length}", one.length in 1..2_000)
    }

    // What of it is its own

    private fun item(of: JSONObject): ChatItem {
        val line = ChatLine(1, "test", "Ada")
        lateinit var tell: (ByteArray) -> Unit
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { tell = receive }
        }
        tell("""{"hello":1,"version":"0.51.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}${"\n"}""".toByteArray())
        tell(JSONObject().put("n", 1).put("set", org.json.JSONArray().put(of.put("id", "s").put("kind", "step").put("verb", "run").put("at", 1))).put("state", JSONObject().put("phase", "quiet")).toString().plus("\n").toByteArray())
        return line.items.single()
    }

    @Test fun theLineOfItsAgentThatSaysWhatTheStepSaysIsLeftOut() {
        assertEquals("no such file", item(JSONObject().put("exit", 2).put("out", "Exit code 2\nno such file")).printed)
        assertEquals("", item(JSONObject().put("exit", 1).put("out", "Exit code 1")).printed)
        // Another number, or none that the step says: then it is what was printed.
        assertEquals("Exit code 1\nno such file", item(JSONObject().put("exit", 2).put("out", "Exit code 1\nno such file")).printed)
        assertEquals("Exit code 1", item(JSONObject().put("out", "Exit code 1")).printed)
        assertEquals("Exit code 10", item(JSONObject().put("exit", 1).put("out", "Exit code 10")).printed)
    }
}
