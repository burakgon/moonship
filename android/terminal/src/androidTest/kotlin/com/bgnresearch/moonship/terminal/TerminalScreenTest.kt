package com.bgnresearch.moonship.terminal

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalScreenTest {
    private fun TerminalScreen.write(value: String) = feed(value.encodeToByteArray())

    @Test fun splitUtf8FrameOwnsWholeClustersAndColors() = onMain {
        TerminalScreen(30, 5, first = 4_000_000_000).use { s ->
            val source = "\u001b[1;38;2;1;2;3mHi好👩‍🔧!e\u0301"
            for (b in source.encodeToByteArray()) s.feed(byteArrayOf(b))
            assertEquals(TerminalPosition(4_000_000_000, 8), s.cursor)
            val f = s.frame
            assertEquals(0x02010203, f.runs[TerminalFrame.FG])
            assertEquals(1, f.runs[TerminalFrame.FLAGS] and 1)
            assertEquals(2, f.runs[TerminalFrame.RUN + TerminalFrame.WIDTH])
            assertEquals(4, f.runs[TerminalFrame.RUN * 2 + TerminalFrame.COL])
            assertEquals(4, f.cellAt(0, 5))
            val offset = f.runs[TerminalFrame.RUN * 2]
            val length = f.runs[TerminalFrame.RUN * 2 + 1]
            assertEquals("👩‍🔧", f.chars.concatToString(offset, offset + length))
            assertEquals("Hi好👩‍🔧!e\u0301", s.copy(0, 7, 0, 0))
            assertTrue(s.transcript.contains("👩‍🔧"))
            assertEquals("👩‍🔧", f.chars.concatToString(offset, offset + length))
            s.write("\u001b[?2026h")
            assertTrue(s.synchronizedOutput)
            s.write("\u001b[?2026l")
            assertFalse(s.synchronizedOutput)
        }
    }

    @Test fun modesControlKeysPasteMouseAndRawResponses() = onMain {
        TerminalScreen(80, 24).use { s ->
            assertArrayEquals(byteArrayOf(3), s.key(0, 4, "c"))
            assertEquals("\u001b[A", s.key(9).decodeToString())
            assertTrue(s.key(9, action = 2).isEmpty())
            assertEquals("a\rb\rc", s.paste("a\r\nb\nc").decodeToString())
            s.write("\u001b[?2004h\u001b[?1h\u001b[?1002h\u001b[?1006h")
            assertTrue(s.bracketedPaste)
            assertEquals("\u001bOA", s.key(9, action = 1).decodeToString())
            assertEquals("\u001b[200~go\n\u001b[201~", s.paste("go\u001b\n").decodeToString())
            assertTrue(s.tracksMouse)
            assertEquals("\u001b[<0;3;2M", s.mouse(0, 2, 1).decodeToString())
            assertEquals("\u001b[<0;3;2m", s.mouse(1, 2, 1).decodeToString())
            assertEquals("\u001b[<32;3;2M", s.mouse(2, 2, 1).decodeToString())
            s.write("\u001b[?1016h")
            assertEquals("\u001b[<64;41;23M", s.mouse(3, 2, 1, 40, 22).decodeToString())
            val offer = s.write("\u001b[3;4H\u001b[6n\u001b]52;c;SGVsbG8=\u0007")
            assertEquals("\u001b[3;4R", offer.replies.decodeToString())
            assertEquals("Hello", offer.clipboard)
            s.write("\u001b[?1049h")
            assertNull(s.clipboard)
            assertTrue(s.replies.isEmpty())
            assertTrue(s.alternate)
            assertEquals("Hello", offer.clipboard)
            s.reset(16)
            assertFalse(s.alternate)
            assertFalse(s.bracketedPaste)
            assertFalse(s.tracksMouse)
            assertEquals(16L, s.first)
        }
    }

    @Test fun retainsNumberedHistoryAndPromptMarks() = onMain {
        TerminalScreen(18, 4, first = 1_500_000).use { s ->
            s.write("numbered\r\n".repeat(3000))
            assertEquals(1_502_997L, s.first)
            assertEquals(s.first - 2048, s.start)
            val page = s.viewport(s.start)
            TerminalScreen(18, 4, s.start, page, TerminalHistory.NONE).use {
                assertTrue(it.text.startsWith("numbered"))
                assertEquals(s.start, it.first)
            }
            s.clearHistory()
            assertEquals(s.first, s.start)
            s.reset(99)
            s.write("\u001b]133;A\u0007one\r\nout\r\n\u001b]133;A\u0007two")
            assertEquals(99L, s.prompt(101, false))
            assertEquals(101L, s.prompt(99, true))
            TerminalScreen(18, 5, 99).use { next ->
                next.restorePrompts(s)
                assertEquals(99L, next.prompt(100, false))
                next.clearPrompts()
                assertNull(next.prompt(100, false))
            }
            s.resize(12, 3)
            assertEquals(12, s.frame.columns)
            assertEquals(3, s.frame.rows)
        }
    }

    @Test fun osc8AndWrappedLinksUseNeighboringPages() = onMain {
        TerminalScreen(24, 2).use { s ->
            s.write("\u001b]8;;https://example.org/a\u001b\\東京\u001b]8;;\u001b\\")
            assertEquals("https://example.org/a", s.link(0, 1, s, s))
            assertNull(s.link(1, 0))
            assertNull(s.link(-1, 0))
        }
        TerminalScreen(12, 2, 20).use { older ->
            TerminalScreen(12, 2, 22).use { newer ->
                older.write("x\r\nhttps://exam")
                newer.write("ple.org/path")
                assertEquals("https://example.org/path", older.link(1, 4, newer = newer))
                assertEquals("https://example.org/path", newer.link(0, 1, older = older))
            }
        }
    }

    @Test fun copyShapesMotionAndSpriteBufferLimits() = onMain {
        TerminalScreen(12, 2, history = TerminalHistory.FULL).use { s ->
            s.write("東京\r\nabc\r\ndef")
            val a = TerminalPosition(0, 0)
            assertEquals(TerminalPosition(0, 2), s.motion(a, 2).position)
            assertEquals("東京", s.copyText(a, TerminalPosition(0, 3)))
            assertEquals("ab\nde", s.copyText(TerminalPosition(2, 1), TerminalPosition(1, 0), 2))
            assertTrue(s.copyText(a, TerminalPosition(1, 0), 1).contains("東京\nabc"))
            val pixels = ByteArray(11 * 23)
            assertTrue(NativeTerminal.sprite(0x2588, 11, 23, 1, pixels))
            assertTrue(pixels.all { it.toInt() == -1 })
            assertFalse(NativeTerminal.sprite(0x2588, 12, 23, 1, pixels))
        }
    }

    @Test fun slicedSearchCanBeCancelledAndCannotEscapeItsViewer() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val done = CountDownLatch(1)
        lateinit var screen: TerminalScreen
        var hit: TerminalMatch? = null
        var cancelled = false
        onMain {
            screen = TerminalScreen(12, 3, history = TerminalHistory.FULL)
            screen.write("0123456789İstanbul\r\n東京\r\nİstanbul\r\nlast")
            screen.find("last") { cancelled = true }.close()
            screen.find("istanbul") {
                hit = it
                done.countDown()
            }
        }
        try {
            assertTrue(done.await(5, TimeUnit.SECONDS))
            assertThrows(IllegalStateException::class.java) { screen.text }
            assertThrows(IllegalStateException::class.java) { screen.close() }
            onMain {
                val match = requireNotNull(hit)
                assertEquals(2, match.total)
                assertEquals("İstanbul", screen.copyText(match.first, match.last))
                screen.find("last") { cancelled = true }
                screen.reset()
                screen.find("last") { cancelled = true }
                screen.close()
            }
        } finally {
            onMain {
                screen.close()
                screen.close()
                assertThrows(IllegalStateException::class.java) { screen.feed(byteArrayOf()) }
            }
        }
        instrumentation.waitForIdleSync()
        assertFalse(cancelled)
    }

    /** Several can come in one piece, and all but the last were gone from the grid before anybody looked. */
    @Test fun everyFrameOfAProgramIsToldWhileTheGridHasIt() = onMain {
        TerminalScreen(24, 3, history = TerminalHistory.FULL).use { screen ->
            var changes = 0
            val observer = ScreenObserver { _, _ -> changes++ }
            screen.observe(observer, enabled = true)
            val seen = mutableListOf<String>()
            screen.onFrame = { seen += screen.text.lines().first() }
            fun frame(text: String) = "\u001b[?2026h\u001b[H$text\u001b[K\u001b[5n\u001b[?2026l"
            val output = screen.feed((frame("one") + frame("two") + frame("three").dropLast(3)).encodeToByteArray())
            assertEquals(listOf("one", "two"), seen)
            assertEquals("\u001b[0n".repeat(3), output.replies.decodeToString())
            assertEquals("told once of the whole piece", 1, changes)
            screen.feed("26l".encodeToByteArray())
            assertEquals(listOf("one", "two", "three"), seen)
            screen.onFrame = null
            screen.feed(frame("four").encodeToByteArray())
            assertEquals(3, seen.size)
            assertEquals("four", screen.text.lines().first())
            screen.observe(observer, enabled = false)
        }
    }
}
