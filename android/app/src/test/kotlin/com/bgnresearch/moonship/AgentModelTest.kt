package com.bgnresearch.moonship

import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Turn
import org.junit.Assert.*
import org.junit.Test

class AgentModelTest {
    private val prompt = Turn("r1", 5, 1, 1, false, true, true, false, 3, "orbit", "", true,
        "Review", "k1", Turn.State.NeedsInput, "Which device?")



    @Test fun frozenUnconfirmedRequestRequiresSameExplicitIntent() {
        val draft = AgentDraft()
        draft.change("Tablet", prompt)
        val message = AgentMessage(3, "orbit", draft.text, task = true, target = 5, replyTo = prompt.id)
        val attempt = draft.prepare(message, false)
        assertFalse(draft.editable)
        draft.change("Other", prompt)
        assertEquals("Tablet", draft.text)
        draft.failed(attempt, refused = false)
        assertTrue(draft.uncertain)
        assertThrows(LinkException::class.java) { draft.prepare(message.copy(task = false), false) }
        assertThrows(LinkException::class.java) { draft.prepare(message, true) }
        assertSame(attempt, draft.prepare(message, false))
        draft.complete(attempt)
        assertFalse(draft.uncertain)
        assertTrue(draft.text.isEmpty() && draft.editable)
        assertNull(draft.replyTo)
        assertFalse(draft.task)
    }

    @Test fun anotherClientRespondingNeverReaddressesTheLocalMessage() {
        val draft = AgentDraft()
        draft.arm(prompt)
        draft.change("Check this", prompt)
        assertFalse(draft.stale(prompt))
        assertTrue(draft.stale(prompt.copy(id = "r2")))
        assertTrue(draft.stale(null))
        draft.arm(null)
        assertTrue(draft.stale(null))
        assertThrows(LinkException::class.java) { draft.append("Do something") }
        draft.readdress(null)
        assertEquals("Check this", draft.text)
        assertFalse(draft.task)
        assertFalse(draft.stale(null))
    }

    @Test fun recallNeverOverwritesAnExistingDraftOrRestoresWritePermission() {
        val draft = AgentDraft()
        val turn = prompt.copy(state = Turn.State.Cancelled)
        draft.recalled = turn
        draft.change("Existing")
        draft.restore(turn)
        assertEquals("Existing", draft.text)
        draft.clear()
        draft.restore(turn)
        assertEquals(prompt.question, draft.text)
        assertNull(draft.recalled)
        assertFalse(draft.task)
    }


    @Test fun tableEscapesRulesAndBoundedFallback() {
        val text = "Title | Status | Duration\n:--|:-:|--:\na\\|b|OK|2\\s\nc|OK|4s"
        val table = answerBlocks(text).single() as AnswerBlock.Table
        assertEquals(AnswerBlock.Align.entries, table.columns)
        assertEquals(listOf("a|b", "OK", "2\\s"), table.cells[1])
        assertEquals(text, table.source)
        val oversized = "a|b\n-|-\n" + "1|2\n".repeat(112)
        assertFalse(answerBlocks(oversized).any { it is AnswerBlock.Table })
        assertEquals(1, answerBlocks("- word\n".repeat(600)).size)
        assertTrue(answerBlocks("a|b\nx|:\n1|2").single() is AnswerBlock.Body)
    }

    @Test fun literalCodeQuotesAndLinksOnlyWithExplicitWebScheme() {
        val list = answerBlocks("# Title\n\n> Hi\n> there\n~~~kt\n# text\n---\n~~~\n***")
        assertEquals(AnswerBlock.Body("Title", 1), list[0])
        assertEquals(AnswerBlock.Body("Hi\nthere", quoted = true), list[1])
        assertEquals(AnswerBlock.Code("kt", "# text\n---"), list[2])
        assertEquals(AnswerBlock.Divider, list[3])
        assertEquals(AnswerBlock.Code("go", "fmt.Println()"), answerBlocks("```go\nfmt.Println()").single())
        val links = answerInline("[Path](file:///etc/empty) [App](custom:test) [Site](https://example.org) [Name](https://a@b.com)")
        assertEquals(listOf("https://example.org"), links.mapNotNull { it.url })
        assertTrue(links.any { it.content.contains("file:///etc") })
        assertEquals(InlineStyle.Bold, answerInline("**word**").single().style)
        assertEquals(InlineStyle.Code, answerInline("`**word**`").single().style)
        assertEquals(1, answerInline("[".repeat(8000)).size)
    }


}
