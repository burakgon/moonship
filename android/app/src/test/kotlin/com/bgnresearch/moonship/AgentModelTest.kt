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

    @Test fun aProjectMentionOnlyReplacesTheCurrentTokenInTheReviewedDraft() {
        val draft = AgentDraft()
        for (normal in listOf("email@example.com", "user@@channel", "name@here", "@a ", "@file\n")) {
            draft.change(normal)
            assertNull(draft.mention())
        }
        draft.clear()
        val value = "Review @view before merging"
        draft.change(value, prompt)
        draft.input.edit { selection = TextRange(12) }
        val token = checkNotNull(draft.mention())
        assertEquals("view", token.query)
        val path = "/home/deniz/Views/Elif's notes.kt"
        assertEquals(R.string.target_changed, draft.insert(token, path, prompt.copy(id = "r2")))
        assertEquals(R.string.target_changed, draft.insert(token, "$path\nnew", prompt))
        assertEquals(R.string.target_changed, draft.insert(token, "Views/Other.kt", prompt))
        assertEquals(value, draft.text)
        draft.input.edit { selection = TextRange(7) }
        assertEquals(R.string.target_changed, draft.insert(token, path, prompt))
        draft.input.edit { selection = TextRange(12) }
        assertNull(draft.insert(token, path, prompt))
        val quoted = FileReference(path).quoted
        assertEquals("Review $quoted before merging", draft.text)
        assertEquals(TextRange(7 + quoted.length), draft.input.selection)
        assertEquals(listOf(path), draft.references.items.map { it.path })
        assertEquals(prompt.id, draft.replyTo)
        assertFalse(draft.task)
    }

    @Test fun questionDraftScopeSeparatesAccountsHostsAndKeepersEvenWhenIdsRepeat() {
        val key = MailKey("profile", "account", "keeper", prompt.terminal, prompt.id)
        val all = listOf(key, key.copy(host = "other"), key.copy(account = "other"),
            key.copy(keeper = null), key.copy(keeper = "other"), key.copy(terminal = 7), key.copy(receipt = "r2"))
        assertEquals(all.size, all.distinct().size)
        assertFalse(key.toString().contains("account"))
        assertFalse(key.toString().contains("keeper"))
        val answer = AgentMessage(prompt.parent, "orbit", "Café", task = true, target = prompt.terminal,
            replyTo = prompt.id)
        val attempt = answer.attempt(null)
        assertSame(attempt, answer.attempt(attempt))
        assertNotEquals(attempt.key, answer.copy(body = "Cafe\u0301").attempt(attempt).key)
        assertNotEquals(attempt.key, answer.copy(task = false).attempt(attempt).key)
        assertNotEquals(attempt.key, answer.copy(replyTo = "r2").attempt(attempt).key)
    }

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

    @Test fun interactiveQuestionsTakePriorityOverWorkingButNotAnAuthOrPermissionPrompt() {
        val facts = Facts(1, status = "working", openAsyncQuestions = 2)
        assertEquals(ActivityGroup.Waiting, activityGroup(facts, true))
        assertEquals(ActivityGroup.Offline, activityGroup(facts, false))
        assertEquals(R.string.needs_input, facts.labelResource)
        assertEquals(R.string.needs_auth, facts.copy(status = "blocked", kind = "auth").labelResource)
        assertEquals(R.string.needs_approval, facts.copy(status = "blocked", kind = "permission").labelResource)
        assertEquals(ActivityGroup.Waiting, activityGroup(Facts(5, status = "working"), true, prompt))
        assertNull(activityGroup(facts.copy(exitStatus = 1), true))
        assertTrue(prompt.order() < prompt.copy(state = Turn.State.Running).order())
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

    @Test fun quotesAreLiteralMultilineAndRespectCombinedUtf8Limit() {
        assertEquals("old\n\n> ```\n> hi\n> \n> bye\n\nWhy?", answerQuote("```\nhi\n\nbye", " Why? ", "old"))
        assertNull(answerQuote(" ", "x", ""))
        assertNull(answerQuote("hi", "😉".repeat(4096), ""))
        assertNull(answerQuote("hi", "x", "1234".repeat(4096)))
    }

    @Test fun searchIncludesBothSidesAndRetainsStableTurnIds() {
        val items = listOf(
            ConversationItem("1", "Tablets?", "No"),
            ConversationItem("2", "Now", "😀".repeat(75) + "tablet"),
        )
        val rows = searchConversation(items, "  Tablet ")
        assertEquals(listOf("2", "1"), rows.map { it.item.id })
        val hit = rows.first()
        assertEquals("tablet", hit.excerpt.substring(hit.index, hit.index + hit.count))
        assertTrue(hit.excerpt.first().isHighSurrogate())
        assertTrue(searchConversation(items, "absent").isEmpty())
    }
}
