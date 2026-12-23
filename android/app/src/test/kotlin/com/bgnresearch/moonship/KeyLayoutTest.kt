package com.bgnresearch.moonship

import com.bgnresearch.moonship.terminal.TerminalKey
import org.junit.Assert.*
import org.junit.Test

class KeyLayoutTest {
    @Test fun catalogHasUniqueIdentifiersAndAcceptsOnlyDefinedKeys() {
        val ids = BarKey.all.map { it.id }
        assertEquals(ids.distinct(), ids)
        assertTrue(ids.none { ',' in it || ':' in it || ' ' in it })
        assertEquals((21..55).toList(), BarKey.all.filter { it.family == KeyFamily.Functions }.map { it.code })
        assertEquals(('a'..'z').joinToString(""),
            BarKey.all.filter { it.family == KeyFamily.Control }.joinToString("") { it.text })
        assertTrue(BarKey.find("key-4")!!.repeats)
        assertFalse(BarKey.find("key-2")!!.repeats)
        assertFalse(BarKey.find("ctrl-C")!!.repeats)
        assertTrue(BarKey.find("mod-4")!!.switch)
        assertFalse(BarKey.find("ctrl-C")!!.switch)
        val all = KeyLayout(ids.take(15), ids.drop(15))
        assertEquals(all, KeyLayout.decode(all.encode()))
        // Repeat speeds, symbols and a manual keyboard left in 0.17: a saved choice gives way to the default.
        val older = KeyLayout(ids.take(15), ids.drop(15), 240, 90, 180, symbols = true).encode()
        assertEquals(all, KeyLayout.decode(older))
        assertEquals(all, KeyLayout.decode(older.removeSuffix("false") + "true"))
        assertEquals(KeyLayout(), KeyLayout.decode(null))
        assertEquals(KeyLayout(), KeyLayout().safe())
    }

    @Test fun onlyWhatMovesOrDeletesGoesOnWhileItIsHeld() {
        // Backspace and Delete, the four arrows, the two pages. A held Esc was a row of them, and the second is another command to an agent.
        assertEquals(setOf("key-4", "key-6", "key-7", "key-8", "key-9", "key-10", "key-11", "key-12"),
            BarKey.all.filter { it.repeats }.map { it.id }.toSet())
    }

    @Test fun corruptedSettingsCannotInjectCommandsOrLeaveEitherSideEmpty() {
        assertEquals(KeyLayout(), KeyLayout.decode("a".repeat(5000)))
        assertEquals(KeyLayout(), KeyLayout.decode("key-1:key-1:330:70:70:false:false"))
        assertEquals(KeyLayout(), KeyLayout.decode("key-1:ctrl-\n:330:70:70:X:X"))
        val bar = KeyLayout.decode("key-1,key-999,key-1:ctrl-C,key-1,bad,key-4:5:900:4:true:true")
        assertEquals(listOf("key-1"), bar.left)
        assertEquals(listOf("ctrl-C", "key-4"), bar.right)
        assertEquals(330, bar.delay)
        assertEquals(70L, bar.interval(TerminalKey.RIGHT))
        assertEquals(70L, bar.interval(TerminalKey.UP))
        assertFalse(bar.canToggle("key-1"))
        assertSame(bar, bar.toggle(false, "key-1"))
        assertSame(bar, bar.toggle(true, "key-1"))
        assertSame(bar, bar.toggle(false, "\u001b[2J"))
        assertEquals(bar, KeyLayout.decode(bar.encode()))
    }

    @Test fun movingAcrossHingeRevealsOnDestinationAndPreservesPreferences() {
        val bar = KeyLayout(horizontal = 160, symbols = true)
        val left = bar.toggle(true, "ctrl-D")
        assertEquals("ctrl-D", left.revealAfter(bar))
        assertFalse("ctrl-D" in left.right)
        assertEquals("ctrl-D", left.left.last())
        assertNull(left.copy(delay = 400).revealAfter(left))
        val reordered = left.move(true, "ctrl-D", 0)
        assertEquals("ctrl-D", reordered.left.first())
        assertEquals(bar.left, reordered.left.drop(1))
        assertSame(reordered, reordered.move(true, "ctrl-D", -1))
        assertSame(reordered, reordered.move(false, "ctrl-D", 0))
        assertFalse("ctrl-D" in reordered.toggle(true, "ctrl-D").left)
        assertEquals(bar, reordered.restore())
        assertEquals("key-1", bar.revealAfter(reordered))
    }

    @Test fun modifierDoubleTapIsSpecificToOneKeyAndAnInputEpoch() {
        val latch = ModifierLatch()
        assertEquals(4 to 0, latch.toggle(4, 0, 0, 0))
        assertEquals(4 to 4, latch.toggle(4, 4, 0, 309))
        assertEquals(6 to 4, latch.toggle(2, 4, 4, 400))
        assertEquals(2 to 0, latch.toggle(4, 6, 4, 500))
        assertEquals(0 to 0, latch.toggle(2, 2, 0, 550))
        assertEquals(1 to 0, latch.toggle(1, 0, 0, 800))
        assertEquals(0 to 0, latch.toggle(1, 1, 0, 1110))
        assertEquals(1 to 0, latch.toggle(1, 0, 0, 1200))
        assertEquals(0 to 0, ModifierLatch().toggle(1, 1, 0, 1300))
    }
}
