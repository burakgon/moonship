package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Test

/** An approval never hides what it asks for: control characters, line breaks and bidirectional marks show as what they are. */
class VisibleTextTest {
    @Test fun onlyTheLineBreaksOfWhatIsGivenHaveASign() {
        fun card(more: String) = ChatItem(org.json.JSONObject("""{"id":"i1","kind":"ask","of":"allow"$more}"""))
        assertEquals("set -e␊\ncp a b", given(card(""), "set -e\ncp a b"))
        // Read from the agent's screen: the breaks are the screen's.
        assertEquals("set -e\ncp a b", given(card(""","drawn":true"""), "set -e\ncp a b"))
        assertEquals("{\n \"a\": 1\n}", given(card(""), "{\n \"a\": 1\n}"))
    }

    @Test fun aRightToLeftOverrideShowsAsItsCodeAndNoLongerTurnsTheText() {
        assertEquals("echo ‹U+202E›cod.exe", visible("echo ‮cod.exe", breaks = true))
        assertEquals("a‹U+2066›b‹U+2069›‹U+200F›‹U+061C›‹U+200B›‹U+FEFF›", visible("a⁦b⁩‏؜​﻿", breaks = true))
    }

    @Test fun lineBreaksAndControlCharactersShowAsTheirPictures() {
        assertEquals("set -e␊\ncp a b", visible("set -e\ncp a b", breaks = true))
        assertEquals("set -e\ncp a b", visible("set -e\ncp a b", breaks = false))
        assertEquals("printf '␉%s␍'␛[0m␀␡‹U+0085›", visible("printf '\t%s\r'\u001b[0m\u0000\u007f\u0085", breaks = true))
        assertEquals("cargo bench -- --save-baseline İçerik", visible("cargo bench -- --save-baseline İçerik", breaks = true))
    }
}
