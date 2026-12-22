package com.bgnresearch.moonship.terminal

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** What the app keeps for itself while something is written under the screen, and what goes to the program all the same. */
@RunWith(AndroidJUnit4::class)
class KeptInputTest {
    private class Keeps : Events() {
        var keeps = true
        override fun keepsTaps() = keeps
    }

    @Test fun aTapIsTheAppsAloneWhileItKeepsThem() = onMain {
        val events = Keeps()
        TerminalScreen(12, 3, initial = "\u001b[?1000h\u001b[?1006h".encodeToByteArray()).use { screen ->
            val view = terminalView(screen, events)
            view.tapAt(20f, 12f)
            assertEquals(1, events.activated)
            assertTrue(events.writes.isEmpty())
            events.keeps = false
            view.tapAt(20f, 12f)
            assertEquals(1, events.activated)
            assertEquals(1, events.writes.size)
        }
    }

    @Test fun aTapReachesTheAppFromTheHistoryOnlyWhileItKeepsThem() = onMain {
        val events = Keeps()
        TerminalScreen(12, 3, history = TerminalHistory.FULL).use { screen ->
            screen.feed((1..40).joinToString("\r\n") { "line $it" }.encodeToByteArray())
            val view = terminalView(screen, events)
            view.scrollRows(-20)
            assertTrue(view.readingHistory)
            view.tapAt(20f, 12f)
            assertEquals(1, events.activated)
            assertTrue(view.readingHistory)
            events.keeps = false
            view.tapAt(20f, 12f)
            assertEquals(1, events.activated)
        }
    }

    @Test fun noKeyboardIsOfferedForTheProgramMeanwhile() = onMain {
        val events = Keeps()
        TerminalScreen(12, 3).use { screen ->
            val view = terminalView(screen, events)
            fun offered() = view.createAccessibilityNodeInfo().actionList.any { it.id == R.id.terminal_show_keyboard }
            assertFalse(offered())
            events.keeps = false
            assertTrue(offered())
        }
    }

    @Test fun returnAloneIsSentWithoutAnEmptyPaste() = onMain {
        val events = Events()
        TerminalScreen(12, 3, initial = "\u001b[?2004h".encodeToByteArray()).use { screen ->
            val view = terminalView(screen, events)
            assertFalse(view.paste(""))
            assertTrue(view.paste("", enter = true))
            assertEquals(listOf("\r"), events.writes)
        }
    }
}
