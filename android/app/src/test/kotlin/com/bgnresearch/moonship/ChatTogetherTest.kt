package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Several agents that were given one task, side by side. */
class ChatTogetherTest {
    @Test fun theirNamesAreToldApartByWhatFollowsTheCommonOne() {
        assertEquals("Login fix" to listOf("Claude", "Codex"), toldApart(listOf("Login fix · Claude", "Login fix · Codex")))
        assertEquals("a name with a dot of its own", "Hava · durumu" to listOf("Claude", "Pi"), toldApart(listOf("Hava · durumu · Claude", "Hava · durumu · Pi")))
        assertNull("one of them was renamed", toldApart(listOf("Login fix · Claude", "My own")).first)
        assertEquals(listOf("Login fix · Claude", "My own"), toldApart(listOf("Login fix · Claude", "My own")).second)
        assertEquals(null to emptyList<String>(), toldApart(emptyList()))
    }

    @Test fun oneThatAsksIsSaidBeforeOneThatWorks() {
        assertEquals(AbreastAt.Rests, AbreastAt.of(emptyList()))
        assertEquals(AbreastAt.Works, AbreastAt.of(listOf(Facts(1, status = "idle"), Facts(2, status = "working"))))
        assertEquals(AbreastAt.Asks, AbreastAt.of(listOf(Facts(1, status = "working"), Facts(2, status = "blocked"))))
    }

    @Test fun anAnswerIsItsWordsAloneThere() {
        assertEquals("Done Both tests pass. one two", plainWords("## Done\n\nBoth **tests** pass.\n\n- one\n- `two`\n\n```\ncode\n```"))
        assertEquals("only code is what it is", "``` x ```", plainWords("```\nx\n```"))
    }
}
