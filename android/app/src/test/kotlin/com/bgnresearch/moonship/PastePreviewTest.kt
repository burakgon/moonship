package com.bgnresearch.moonship

import org.junit.Assert.*
import org.junit.Test

class PastePreviewTest {
    @Test fun aBareCarriageReturnAndACrlfEachShowOneLineBreak() {
        assertEquals("a\nb\nc\n\nd\n", PastePreview("a\rb\r\nc\r\rd\n")[0])
    }

    @Test fun controlAndDirectionCharactersAreVisibleBesideTheTextTheyWouldAffect() {
        assertEquals("a⟨U+0009⟩b⟨U+001B⟩⟨U+0085⟩\n🌙⟨U+202E⟩ls⟨U+2069⟩⟨U+200F⟩⟨U+061C⟩ğ",
            PastePreview("a\tb\u001b\u0085\n🌙\u202els\u2069\u200f\u061cğ")[0])
    }

    @Test fun aFullCommandDraftNeverNeedsOneGiantTextMeasurement() {
        val draft = "echo noop\n".repeat(104_856) + "printf 'FINISH!'"
        assertEquals(1_048_576, draft.length)
        val preview = PastePreview(draft)
        assertTrue((0 until preview.size).all { preview[it].length <= 512 })
        assertEquals(draft, (0 until preview.size).joinToString("\n") { preview[it] })
    }

    @Test fun consecutiveBlankLinesAreBoundedAndWideCharactersStayTogetherAcrossBlocks() {
        val blank = PastePreview("\r\n".repeat(512))
        assertTrue((0 until blank.size).all { blank[it].length <= 16 })
        assertEquals("\n".repeat(512), (0 until blank.size).joinToString("\n") { blank[it] })
        val wide = ("a".repeat(319) + "🌙").repeat(20)
        val preview = PastePreview(wide)
        assertTrue((0 until preview.size).none { preview[it].last().isHighSurrogate() })
        assertEquals(wide, (0 until preview.size).joinToString("") { preview[it] })
    }
}
