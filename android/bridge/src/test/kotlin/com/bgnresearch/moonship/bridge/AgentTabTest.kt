package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class AgentTabTest {
    private val sample = AgentTab(17, "/ışık/🛫/work", AgentProgram.Claude)

    @Test fun exactWireFormatNoArgumentsOrEnvironment() {
        for ((program, name) in AgentProgram.entries.zip(listOf("claude", "codex", "opencode", "pi"))) {
            for (mode in 0..7) {
                if (program == AgentProgram.OpenCode && mode and 2 != 0) continue
                val tab = sample.copy(program = program, browser = mode and 1 != 0, questions = mode and 2 != 0,
                    gitReview = mode and 4 != 0)
                val attempt = tab.attempt()
                val frame = attempt.request.frame
                val reader = Reader(frame)
                assertEquals(frame.size - 4, reader.int())
                assertEquals(54, reader.byte())
                assertEquals(17, reader.int())
                assertEquals("/ışık/🛫/work", reader.string())
                assertEquals(name, reader.string())
                assertEquals(mode, reader.int())
                val key = reader.string()
                reader.finish()
                assertTrue(key.matches(Regex("[0-9a-f]{32}")))
                assertNotEquals(key, tab.attempt().key)
                assertFalse(attempt.toString().contains(key))
                assertFalse(sample.toString().contains("work"))
            }
        }
    }

    @Test fun anAgentIsKnownByWhatItTellsOfItself() {
        // Typed in a shell, opened by name, and a chat, whose program is Moonship's.
        for ((app, program) in listOf("claude-code" to "zsh", "" to "/opt/bin/claude", "claude" to "moonship"))
            assertEquals(AgentProgram.Claude, AgentProgram.told(app, program))
        assertEquals(AgentProgram.Antigravity, AgentProgram.told("antigravity", "moonship"))
        assertNull(AgentProgram.told("", "zsh"))
        // Also one that this app opens as a chat alone, by a computer's name for it.
        for ((app, program, name) in listOf(Triple("claude-code", "zsh", "claude"), Triple("", "/opt/bin/agy", "antigravity"), Triple("kimi", "zsh", "kimi"),
            Triple("", "/opt/bin/droid", "droid"), Triple("", "zsh", null))) assertEquals(name, AgentProgram.running(app, program))
    }

    @Test fun aTabIsCalledByItsConversationWhicheverAgentItIsWith() {
        val told = Facts(7, program = "zsh", app = "claude-code", title = "Fix the resize race", name = "Race")
        assertEquals("Race", told.label)
        assertEquals("Fix the resize race", told.copy(name = "").label)
        // Before it is about anything: its agent, in a shell, opened by name or as a chat.
        for ((app, program, label) in listOf(Triple("claude-code", "zsh", "Claude Code"), Triple("", "codex", "Codex"),
            Triple("antigravity", "zsh", "Antigravity"), Triple("", "/opt/bin/agy", "Antigravity"),
            Triple("claude", "moonship", "Claude Code"), Triple("", "moonship", "Chat"), Triple("", "zsh", "zsh"),
            Triple("vim", "zsh", "vim"), Triple("", "", "Terminal 7")))
            assertEquals(label, Facts(7, program = program, app = app).label)
    }

    @Test fun aTabWhereAgentsTalkIsCalledByTheAgentAsked() {
        // Never with what its composer does next, as in the window.
        val asked = Facts(4, conversation = true)
        for (end in listOf("Ask", "Task", "Reply", "Reply to Task"))
            assertEquals("codex @4", asked.copy(title = "codex @4 · $end").label)
        assertEquals("Fix the resize race", asked.copy(title = "Fix the resize race").label)
        // A name somebody gave it, and a title of a program, stay whole.
        assertEquals("Second look · Ask", asked.copy(name = "Second look · Ask", title = "codex @4 · Ask").label)
        assertEquals("vim · Task", Facts(4, title = "vim · Task").label)
    }

    @Test fun rejectInvalidFolderProviderGrantsAndReceipt() {
        assertTrue(sample.copy(folder = "/" + "€".repeat(5461)).valid)
        for (tab in listOf(
            sample.copy(parent = 0), sample.copy(parent = -1), sample.copy(folder = "not/absolute"),
            sample.copy(folder = "/p\n"), sample.copy(folder = "/x\u0000"), sample.copy(folder = "/\uD834"),
            sample.copy(folder = "/" + "€".repeat(5461) + "z"),
            sample.copy(program = AgentProgram.OpenCode, questions = true),
        )) assertThrows(LinkException::class.java) { tab.attempt() }
        for (key in listOf("0".repeat(31), "0".repeat(33), "A".repeat(32), "g".repeat(32))) {
            assertThrows(LinkException::class.java) { TabAttempt(sample, key) }
        }
    }

    @Test fun requireSeparateLiveReceiptAndSendExactlyOnce() = runBlocking {
        val attempt = sample.attempt()
        assertEquals(18, attempt.open { Reply.Opened(18) })
        for (reply in listOf(Reply.Opened(0), Reply.Opened(17), Reply.Done)) {
            val problem = runCatching { attempt.open { reply } }.exceptionOrNull() as LinkException
            assertEquals(Failure.Invalid, problem.failure)
        }
        assertFalse(sample.gitReview)
        val review = sample.copy(gitReview = true).attempt()
        var calls = 0
        val unsupported = runCatching { review.open {
            assertSame(review.request, it)
            calls++
            throw LinkException(Failure.Remote, "malformed request")
        } }.exceptionOrNull() as LinkException
        assertEquals(Failure.Unsupported, unsupported.failure)
        assertEquals(1, calls)
    }
}
