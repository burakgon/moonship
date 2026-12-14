package com.bgnresearch.moonship

import androidx.compose.ui.text.TextRange
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ProjectBufferTest {
    @Test fun lineCoordinatesIgnoreSoftWrappingAndExcludeAnUntouchedNextLine() {
        val text = "İçerik 🪐\n" + "abc".repeat(500) + "\nthird\n"
        val code = ProjectBuffer(text, 2)
        assertEquals(4, code.lines.count)
        assertEquals(2..2, code.span)
        assertEquals("abc".repeat(500), code.excerpt("src/a.kt").content)
        code.select(TextRange(code.lines.start(3), 0))
        assertEquals(1..2, code.span)
        assertEquals("src/a.kt:1-2", code.excerpt("src/a.kt").reference)
        code.selectLines(3, 2)
        assertEquals("abc".repeat(500) + "\nthird", code.excerpt("a").content)
        code.goto(100)
        assertEquals(4..4, code.span)
        assertEquals("", code.excerpt("a").content)
    }

    @Test fun sourceQuoteUsesExactSelectedTextAndReservesRoomForTheQuestion() {
        val code = ProjectBuffer("a\n  one\n\n  two\nlast")
        code.selectLines(2, 4)
        val lines = code.excerpt("Sources/Orb.kt")
        assertEquals("Source · Sources/Orb.kt:2-4\n>   one\n> \n>   two\n\n", lines.quote("Source", ""))
        assertEquals("prior\n\nTaslak · Sources/Orb.kt:2-4\n>   one\n> \n>   two\n\n", lines.quote("Taslak", "prior"))
        code.select(TextRange(4, 7))
        assertEquals("one", code.excerpt("a").content)
        assertNull(CodeExcerpt("a:4", " \n ").quote("Source", ""))
        assertNull(CodeExcerpt("a:4", "👋".repeat(4_000)).quote("Source", ""))
        assertNull(CodeExcerpt("a:4", "x").quote("Source", "Ü".repeat(8_000)))
        assertNull(CodeExcerpt("a:4", "\uD800").quote("Source", ""))
    }

    @Test fun changesCanBeUndoneAfterMovingTheCursorOrLeavingTheView() {
        val code = ProjectBuffer("alpha\nİstanbul\nbeta")
        code.selectLines(2, 2)
        val selection = code.selection
        assertTrue(code.replace("new\n🌓"))
        assertEquals("alpha\nnew\n🌓\nbeta", code.body)
        assertTrue(code.canUndo)
        code.goto(1)
        code.undo()
        assertTrue(code.canRedo)
        assertEquals("alpha\nİstanbul\nbeta", code.body)
        assertEquals(selection, code.selection)
        code.undo(redo = true)
        assertEquals("alpha\nnew\n🌓\nbeta", code.body)
        code.undo()
        assertTrue(code.replace("other"))
        assertFalse(code.canRedo)
        assertFalse(code.replace("a".repeat(524_289)))
        assertEquals("alpha\nother\nbeta", code.body)
    }

    @Test fun findRetainsOriginalTurkishCasingAndDecomposedMarks() = runBlocking {
        val code = ProjectBuffer("é\n🪐\ne\u0301\nIşık\nİÇERİK")
        val matches = CodeMatches.find(code.body, "e", false)
        assertEquals(3, matches.count)
        code.select(matches[0])
        assertEquals("é", code.excerpt("x").content)
        code.select(matches[matches.next(code.selection)!!])
        assertEquals("e\u0301", code.excerpt("x").content)
        assertEquals(3..3, code.span)
        assertEquals(0, matches.next(code.selection, true))
        code.select(matches[0])
        assertEquals(2, matches.next(code.selection, true))
        val raw = CodeMatches.find(code.body, "isIk", false)
        assertEquals(1, raw.count)
        code.select(raw[0])
        assertEquals("Işık", code.excerpt("x").content)
        assertEquals(0, CodeMatches.find(code.body, "isik", true).count)
        assertEquals(1, CodeMatches.find(code.body, "icerik", false).count)
        assertEquals(1, CodeMatches.find(code.body, "🪐", true).count)
        assertNull(CodeMatches.find(code.body, "", false).next(code.selection))
    }
}
