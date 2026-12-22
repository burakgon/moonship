package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.base64
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A longer command, written in the keys' place: what stands in its field, what comes to it from elsewhere, and what is kept of it. */
class CommandTest {
    @Test fun aBreakAtTheEndBeginsNoSecondLine() {
        for (words in listOf("", "ls", "ls\n", "ls\r", "ls\r\n", "\n")) assertFalse(words, words.hasSeveralLines())
        for (words in listOf("a\nb", "a\rb", "a\r\nb", "\nls", "ls\n\n", "ls\r\n\r\n", "ls\n\r")) assertTrue(words, words.hasSeveralLines())
        assertEquals(listOf("ls", "ls", "ls", "ls", "ls\n", ""), listOf("ls", "ls\n", "ls\r", "ls\r\n", "ls\n\n", "\n").map(String::withoutLastBreak))
    }

    @Test fun everyBreakIsOneThatIsSeen() {
        assertEquals("a\nb\nc\n\nd", "a\rb\r\nc\r\rd".withPlainBreaks())
        assertEquals("a\n\nb", "a\r\r\nb".withPlainBreaks())
        assertEquals("a\nb", "a\nb".withPlainBreaks())
        val field = TextFieldState("a\rb\r\nc\r", TextRange(5))
        field.edit { plainBreaks() }
        assertEquals("a\nb\nc\n", field.text.toString())
        assertEquals(TextRange(4), field.selection)
        // Of two breaks beside each other none is lost.
        assertEquals("a\n\nb", TextFieldState("a\r\r\nb").also { it.edit { plainBreaks() } }.text.toString())
    }

    @Test fun aPasteTakesTheWayThatIsRightForIt() {
        fun way(text: String, writing: Boolean = false) = PasteWay.of(text, writing)
        // One line goes in however long it is, and its break at the end makes no second one.
        for (line in listOf("ls", "ls\n", "ls\r\n", "a\tb", "x".repeat(300_000))) assertEquals(PasteWay.Line, way(line))
        // What could run by itself, or shows less than it holds, is read first, and so is all that comes to an open field.
        for (text in listOf("ls\npwd", "ls\rpwd", "ls\n\n", "rm \u202Eabc", "ls\u001b")) assertEquals(text, PasteWay.Field, way(text))
        assertEquals(PasteWay.Field, way("ls", writing = true))
        // More than anyone reads through in a field.
        assertEquals(PasteWay.Field, way("ls\n".repeat(5_461)))
        assertEquals(PasteWay.Question, way("ls\n".repeat(5_462)))
        assertEquals(PasteWay.Question, way("x".repeat(16_385), writing = true))
    }

    @Test fun whatComesToTheFieldStandsAfterWhatIsThere() {
        assertEquals("git add .\ngit commit", "git add .".followedBy("git commit"))
        assertEquals("git add .\ngit commit", "git add .\n".followedBy("git commit"))
        assertEquals("git commit", "".followedBy("git commit"))
        assertEquals("git add .", "git add .".followedBy(""))
        assertEquals("open /tmp/a.png", "open".goingOn("/tmp/a.png"))
        assertEquals("open /tmp/a.png", "open ".goingOn("/tmp/a.png"))
        assertEquals("/tmp/a.png", "".goingOn("/tmp/a.png"))
    }

    @Test fun lettersThatWereTypedForTheProgramGoToTheCaretAndKeysToNobody() {
        val field = TextFieldState("git  main", TextRange(4))
        field.typed("push".encodeToByteArray())
        assertEquals("git push main", field.text.toString())
        assertEquals(TextRange(8), field.selection)
        field.typed("ü".encodeToByteArray())
        assertEquals("git pushü main", field.text.toString())
        // Return, Escape, an arrow, a letter with Ctrl, and what is no letter at all.
        for (key in listOf("\r", "\u001b", "\u001b[A", "\u0003", "\u007f")) field.typed(key.encodeToByteArray())
        field.typed(byteArrayOf(0xc3.toByte()))
        field.typed(byteArrayOf())
        assertEquals("git pushü main", field.text.toString())
        // What was chosen gives its place, whichever way it was chosen.
        val chosen = TextFieldState("rm -rf build", TextRange(12, 7))
        chosen.typed("out".encodeToByteArray())
        assertEquals("rm -rf out", chosen.text.toString())
        assertEquals(TextRange(10), chosen.selection)
    }

    @Test fun whatDoesNotShowIsCountedAndTakenOutWithTheCaretInItsPlace() {
        val words = "a\u202Eb\u200E\tc\nd\u2028\u001b"
        assertEquals(4, HiddenCharacters.count(words))
        assertEquals("ab\tc\nd", HiddenCharacters.removed(words))
        for (seen in listOf("", "ls\t-l\n", "küçük ölçü", "a\r\nb", "👩‍👩‍👧", "می‌خواهم")) assertFalse(seen, HiddenCharacters.any(seen))
        val field = TextFieldState(words, TextRange(3))
        field.dropHidden()
        assertEquals("ab\tc\nd", field.text.toString())
        assertEquals(TextRange(2), field.selection)
    }

    @Test fun aDraftKnowsWhetherItsFieldWasOpenAndWhetherSomeOfItWasSent() {
        val pin = "SHA256:" + ByteArray(32) { 4 }.base64().trimEnd('=')
        val profile = Profile("Test", Endpoint("host.example", "guest", 22, listOf(pin)), installation = ByteArray(16) { 3 }.base64(),
            keeper = ByteArray(12).base64())
        val owner = checkNotNull(DraftScope.of(profile, 3, DraftKind.Command))
        fun kept(body: DraftBody) = JSONObject(SavedDraft("a", "launch", owner, 1, body).storage().toString())
        for (body in listOf(DraftBody("make\nmake test"), DraftBody("make", open = false), DraftBody("make", sent = true), DraftBody("make", open = false, sent = true)))
            assertEquals(body, SavedDraft.restored(kept(body)).body)
        // An earlier app said nothing of either: what was written in it waits in the open field.
        val older = kept(DraftBody("make", open = false, sent = true))
        older.remove("open")
        older.remove("sent")
        assertEquals(DraftBody("make"), SavedDraft.restored(older).body)
    }

    @Test fun wordsOnTheirWayAreKnownUntilTheyArrive() {
        val handed = HandedWords()
        assertFalse(handed.waits)
        val words = handed.hand("make").also { it.writes = 1 }
        assertTrue(handed.waits)
        assertEquals("make\nmake test", handed.before("make test"))
        handed.arrived(words)
        assertFalse(handed.waits)
        assertEquals("make test", handed.before("make test"))
    }

    @Test fun aButtonThatOnlyJustCameTakesNoPress() {
        var now = 1_000L
        val button = Settled { now }
        button.stands(Offset(16f, 600f))
        assertFalse(button.now)
        now += 349
        assertFalse(button.now)
        now += 1
        assertTrue(button.now)
        // It is told of its place with every frame.
        button.stands(Offset(16f, 600f))
        assertTrue(button.now)
        button.stands(Offset(16f, 576f))
        assertFalse(button.now)
        now += 350
        assertTrue(button.now)
    }

    @Test fun hiddenCharactersAreToldOnceNothingElseIsInTheWay() {
        fun line(online: Boolean = true, unsent: Boolean = false, over: Boolean = false, stale: Boolean = false, coming: Boolean = false, late: Boolean = true) =
            InTheWay.of(online, unsent, over, stale, coming, late, hidden = true)
        assertEquals(InTheWay.Hidden, line())
        assertEquals(InTheWay.Hidden, line(late = false))
        assertEquals(InTheWay.Hidden, line(stale = true, coming = true, late = false))
        assertEquals(InTheWay.Unsent, line(unsent = true))
        assertEquals(InTheWay.Stale, line(stale = true))
        assertEquals(InTheWay.Coming, line(coming = true))
        assertEquals(InTheWay.Over, line(over = true))
        assertEquals(InTheWay.Away, line(online = false))
    }
}
