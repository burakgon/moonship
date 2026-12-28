package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.delete
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextRange
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FieldPiecesTest {
    private val field = TextFieldState("")
    private val talk = Reached("Mend the parser", null, "claude", "3f2a")
    private val pieces = FieldPieces(field).also {
        it.names = PieceNames(NamedFiles.of(listOf("src/feed.rs", "src/app/feed.rs", "src/feed", "my notes.md")), "/w/orbit", mapOf("/review" to false, "/tidy" to true), listOf("[photo.jpg]"))
    }

    /** What a person's hand does to the field. */
    private fun hand(change: TextFieldBuffer.() -> Unit) = field.edit {
        change()
        with(InputTransformation { pieces.hold(this) }) { transformInput() }
    }
    private fun types(words: String) = words.forEach { letter -> hand { replace(selection.min, selection.max, letter.toString()); selection = TextRange(selection.max) } }
    private fun back() = hand { val at = selection.max; delete(at - 1, at); selection = TextRange(at - 1) }
    private fun puts(words: String, caret: Int = words.length) {
        field.edit { replace(0, length, words); selection = TextRange(caret) }
        pieces.put(words)
    }
    private val shown get() = pieces.shown().map { it.piece.name }
    private val text get() = field.text.toString()

    @Test fun `a name that is typed is one thing once a blank stands behind it, and stays it`() {
        types("Look at @src/feed.rs")
        assertEquals("it may go on", emptyList<String>(), shown)
        types(",")
        assertEquals(emptyList<String>(), shown)
        types(" ")
        assertEquals(listOf("feed.rs"), shown)
        back()
        assertEquals("its comma stands behind it", listOf("feed.rs"), shown)
        back()
        assertEquals(listOf("feed.rs"), shown)
        assertTrue("nothing more is looked for behind it", pieces.stands(text, field.selection.start, 3))
        assertTrue("nor at its sign", pieces.stands(text, 3, 8))
        assertFalse(pieces.stands(text, 3, 0))
        types("x")
        assertEquals("letters again", emptyList<String>(), shown)
        assertEquals("Look at @src/feed.rsx", text)
    }

    @Test fun `a name the caret has left is one thing too`() {
        types("@src/feed.rs")
        hand { selection = TextRange(0) }
        assertEquals(listOf("feed.rs"), shown)
        // It is so with the caret right before it, and gone through as one.
        hand { selection = TextRange(3) }
        assertEquals(TextRange(12), field.selection)
        hand { selection = TextRange(11) }
        assertEquals(TextRange(0), field.selection)
        hand { selection = TextRange(12) }
        assertEquals("what was one stays it with the caret behind it", listOf("feed.rs"), shown)
    }

    @Test fun `one backspace takes all of it, and nothing beside it`() {
        puts("See @src/feed.rs and ${talk.words} now")
        assertEquals(listOf("feed.rs", "Mend the parser"), shown)
        hand { selection = TextRange(16) }
        back()
        assertEquals("See  and ${talk.words} now", text)
        assertEquals(TextRange(4), field.selection)
        val end = text.length - 4
        hand { selection = TextRange(end) }
        back()
        assertEquals("See  and  now", text)
        assertEquals(TextRange(9), field.selection)
        back()
        assertEquals("See  and now", text)
    }

    @Test fun `delete, and a keyboard that takes away a word of it, take all of it`() {
        puts("See @src/feed.rs now", 4)
        hand { delete(4, 5) }
        assertEquals("See  now", text)
        puts("See @src/feed.rs now")
        hand { delete(13, 16); selection = TextRange(13) }
        assertEquals("See  now", text)
        assertEquals(TextRange(4), field.selection)
        // What is chosen over a part of two of them takes both.
        puts("/tidy @\"my notes.md\" and @src/feed.rs now")
        assertEquals(listOf("/tidy", "my notes.md", "feed.rs"), shown)
        hand { delete(10, 30); selection = TextRange(10) }
        assertEquals("/tidy  now", text)
        // Whole ones go as they are.
        puts("/tidy @src/feed.rs now")
        hand { delete(0, 18) }
        assertEquals(" now", text)
    }

    @Test fun `what is chosen holds whole ones`() {
        puts("See @src/feed.rs now")
        hand { selection = TextRange(0, 10) }
        assertEquals(TextRange(0, 16), field.selection)
        hand { selection = TextRange(20, 10) }
        assertEquals(TextRange(20, 4), field.selection)
    }

    @Test fun `typing beside one changes nothing of it`() {
        puts("@src/feed.rs now")
        hand { replace(16, 16, "!") }
        hand { replace(0, 0, "See ") ; selection = TextRange(4) }
        assertEquals("See @src/feed.rs now!", text)
        assertEquals(listOf("feed.rs"), shown)
        hand { replace(4, 16, "it") }
        assertEquals("See it now!", text)
    }

    @Test fun `they are drawn by their names, and copied as they are written`() {
        puts("See @src/feed.rs, /tidy and ${talk.words}")
        val drawn = pieces.drawn()
        assertFalse(drawn, "src/" in drawn || "moonship" in drawn)
        assertTrue(drawn, "feed.rs" in drawn && "Mend\u00A0the\u00A0parser" in drawn && "/\u2060tidy" in drawn)
        assertEquals(text, pieces.written(drawn))
        val first = pieces.shown().first()
        assertEquals("one that is copied alone", "@src/feed.rs", pieces.written(drawn.substring(first.from, first.to)))
        // What is drawn is the same as what is measured.
        val out = TextFieldState(text)
        out.edit { with(pieces.draws { Color.Red }) { transformOutput() } }
        assertEquals(drawn, out.text.toString())
        assertEquals("nothing to turn back", "feed.rs", pieces.written("feed.rs"))
    }

    @Test fun `two that are called the same are copied as what each is`() {
        puts("@\"my notes.md\" ")
        val quoted = pieces.drawn()
        // The same file, by its whole path.
        pieces.names = PieceNames(NamedFiles.of(listOf("notes.md", "/x/notes.md")), "", emptyMap(), emptyList())
        puts("@notes.md ")
        val one = pieces.drawn()
        puts("@./notes.md ")
        val other = pieces.drawn()
        assertEquals("@notes.md ", pieces.written(one))
        assertEquals("@./notes.md ", pieces.written(other))
        assertEquals("@\"my notes.md\" ", pieces.written(quoted))
        assertEquals("@notes.md @./notes.md ", pieces.written(one + other))
    }

    @Test fun `a long name is cut in its middle`() {
        val long = "a_file_with_a_name_that_goes_on_and_on_and_on.rs"
        pieces.names = PieceNames(NamedFiles.of(listOf(long)), "", emptyMap(), emptyList())
        puts("@$long ")
        val drawn = pieces.drawn()
        assertTrue(drawn, drawn.length < 42 && "…" in drawn && "on.rs" in drawn)
        assertEquals("@$long ", pieces.written(drawn))
    }

    @Test fun `words that are put there are whole at once`() {
        puts("Look at @src/feed.rs")
        assertEquals(listOf("feed.rs"), shown)
        types("x")
        assertEquals(emptyList<String>(), shown)
    }
}
