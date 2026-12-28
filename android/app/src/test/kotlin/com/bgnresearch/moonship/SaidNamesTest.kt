package com.bgnresearch.moonship

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.LinkAnnotation
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

/** What a sent message calls by its name, as its bubble shows it. */
class SaidNamesTest {
    private val talk = Reached("Mend the parser", agent = "claude", session = "3f2a9c1e")
    private val there = Reached("Row heights", on = "workbench", agent = "codex", session = "b7")
    private val words = "Read ${talk.words} and ${there.words}, then ask ${Reached("Codex", agent = "codex").words}."

    @Test fun `a sent message has the names alone, and marking takes what one sees`() {
        val shown = "Read “Mend the parser” and “Row heights”, then ask “Codex”."
        assertEquals(shown, namesAlone(words))
        val item = toldItem(JSONObject().put("id", "i1").put("kind", "user").put("text", words))
        assertEquals(shown, item.ownWords)
        assertEquals(listOf(shown), ChatPiece.of(ChatRow.Said(item)).map { it.words })
        assertEquals("the message itself is what was sent", words, item.text)
        val plain = "Read “this” (moonship is a name) and nothing else"
        assertSame(plain, namesAlone(plain))
    }

    @Test fun `a press on a conversation leads there, what else has a name is words`() {
        val pressed = ArrayList<Reached>()
        val text = namesToPress(words, Color.Blue) { one -> if (one.session == null) null else ({ pressed += one }) }
        assertEquals(namesAlone(words), text.text)
        val links = text.getLinkAnnotations(0, text.length)
        assertEquals(listOf("“Mend the parser”", "“Row heights”"), links.map { text.text.substring(it.start, it.end) })
        for (link in links) (link.item as LinkAnnotation.Clickable).linkInteractionListener!!.onClick(link.item)
        assertEquals(listOf(talk, there), pressed)
    }
}
