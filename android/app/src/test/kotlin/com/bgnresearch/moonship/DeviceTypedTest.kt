package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What this phone's keyboard writes, as a device that has only keys is told it. */
class DeviceTypedTest {
    /** A device: it takes keys and letters as a text field there does. */
    private class There {
        var text = ""
        var at = 0
        val typed = DeviceTyped({ says(it) }, ::strikes)
        /** How many keys were pressed since this was asked last. */
        var keys = 0

        fun says(what: String) {
            text = text.substring(0, at) + what + text.substring(at)
            at += what.length
        }

        private fun strikes(key: Int) {
            keys++
            fun step(by: Int): Int {
                var to = at + by
                while (!DeviceTyped.parts(text, to)) to += by
                return to
            }
            when (key) {
                DeviceKey.LEFT -> if (at > 0) at = step(-1)
                DeviceKey.RIGHT -> if (at < text.length) at = step(1)
                DeviceKey.DELETE -> if (at > 0) step(-1).let { text = text.removeRange(it, at); at = it }
                DeviceKey.DELETE_AFTER -> if (at < text.length) text = text.removeRange(at, step(1))
                DeviceKey.RETURN -> says("\n")
                DeviceKey.TAB -> says("\t")
                else -> error("no key $key")
            }
        }

        fun has(text: String, at: Int = text.length) {
            assertEquals(text, this.text)
            assertEquals(at, this.at)
        }
    }

    @Test fun aWordIsThereAsItIsWritten() = with(There()) {
        for (one in listOf("h", "he", "hel", "help")) typed.becomes(one)
        has("help")
        assertEquals("letters alone", 0, keys)
        typed.becomes("hel")
        has("hel")
        assertEquals("one Backspace", 1, keys)
    }

    @Test fun aSuggestionTakesThePlaceOfTheWordAfterItWasDone() = with(There()) {
        says("Dear ")
        typed.becomes("hey")
        typed.becomes("they ")
        has("Dear they ")
        typed.becomes("they are")
        // The keyboard changes a word further ahead: only what is another way there is written anew.
        keys = 0
        typed.becomes("There are", 9)
        has("Dear There are")
    }

    @Test fun theCursorGoesAlongAndNothingIsWrittenTwice() = with(There()) {
        typed.becomes("one three")
        typed.becomes("one three", 4)
        has("one three", 4)
        keys = 0
        typed.becomes("one two three", 8)
        has("one two three", 8)
        assertEquals("nothing had to be taken away", 0, keys)
        typed.becomes("one two three")
        has("one two three")
    }

    @Test fun aPictureIsOneSignForItsKeys() = with(There()) {
        val family = "\uD83D\uDC68\u200D\uD83D\uDC69\u200D\uD83D\uDC67"
        val heart = "\u2764\uFE0F"
        val flags = "\uD83C\uDDF9\uD83C\uDDF7\uD83C\uDDE9\uD83C\uDDEA"
        typed.becomes("a$family$heart")
        typed.becomes("a$family")
        has("a$family")
        assertEquals("one Backspace takes the whole heart", 1, keys)
        keys = 0
        typed.becomes("a")
        has("a")
        assertEquals("and one the family", 1, keys)
        typed.becomes("a$flags")
        keys = 0
        typed.becomes("a$flags", 1 + flags.length / 2)
        has("a$flags", 1 + flags.length / 2)
        assertEquals("two letters are one flag", 1, keys)
        // Half of it is the same: it is written anew whole all the same.
        typed.becomes("a$flags")
        typed.becomes("a\uD83C\uDDF9\uD83C\uDDF7")
        has("a\uD83C\uDDF9\uD83C\uDDF7")
        typed.becomes("a\uD83D\uDC4D")
        typed.becomes("a\uD83D\uDC4D\uD83C\uDFFD")
        has("a\uD83D\uDC4D\uD83C\uDFFD")
    }

    @Test fun whatStandsBesideItIsTakenThereAlone() = with(There()) {
        says("before after")
        repeat(6) { at-- }
        has("before after", 6)
        typed.becomes("mid")
        typed.takesMore(2, 3)
        has("befomidter", 7)
        assertEquals("mid", typed.text)
        assertEquals(3, typed.at)
        typed.becomes("mild", 4)
        has("befomildter", 8)
    }

    @Test fun aNewLineAndATabAreKeys() = with(There()) {
        typed.becomes("one\ntwo\t")
        has("one\ntwo\t")
        assertEquals(2, keys)
    }

    @Test fun whatWasForgottenIsLeftAlone() = with(There()) {
        typed.becomes("one two")
        typed.drops(4)
        assertEquals("two", typed.text)
        typed.becomes("ten")
        has("one ten")
        typed.forgets()
        typed.becomes("!")
        has("one ten!")
    }

    @Test fun aSignEndsWhereAnotherBegins() {
        assertTrue(DeviceTyped.parts("ab", 1))
        assertFalse(DeviceTyped.parts("\uD83D\uDE00", 1))
        assertFalse("a figure in its key", DeviceTyped.parts("1\uFE0F\u20E3", 2))
        assertEquals(2, DeviceTyped.signs("a\uD83D\uDE00", 0, 3))
        assertEquals(0, DeviceTyped.signs("abc", 2, 2))
    }

    @Test fun aKeyIsKnownByWhatItSays() {
        assertEquals(DeviceKey.PASTES, DeviceKey.letter('v'.code))
        assertEquals("the same key with Shift", DeviceKey.letter('v'.code), DeviceKey.letter('V'.code))
        assertEquals(30, DeviceKey.letter('1'.code))
        assertEquals(39, DeviceKey.letter('0'.code))
        assertEquals("a Turkish keyboard's own i", DeviceKey.letter('i'.code), DeviceKey.letter('ı'.code))
        assertNull(DeviceKey.letter('ğ'.code))
    }
}
