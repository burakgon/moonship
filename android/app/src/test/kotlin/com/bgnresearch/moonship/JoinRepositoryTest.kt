package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Sleep
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** One more of its project's repositories for a piece of work: which are offered, and what is said to those whose agent already runs there. */
class JoinRepositoryTest {
    @Test fun aWorkIsOfferedWhatItsProjectHasBesideItsOwn() {
        val list = Examples.list(Examples.repositories("lists", "beside"))
        val (project, work) = list.workspaces
        assertTrue(list.lacking(work).isEmpty())
        assertTrue(list.lacking(project).isEmpty())
        // By where each comes from: in the work they have other ids. One that is told alone is not told at all, and is the project's own.
        assertEquals(listOf("server"), list.lacking(work.copy(repositories = work.repositories.take(1))).map { it.name })
        assertEquals(listOf(project.repositories[1]), list.lacking(work.copy(repositories = emptyList())))
        val folder = Examples.list(Examples.repositories("lists", "inside a folder"))
        assertEquals(listOf("api"), folder.lacking(folder.workspaces[1].let { it.copy(repositories = it.repositories.drop(1)) }).map { it.name })
        // One whose folder is gone cannot join, and nothing can on a computer that keeps one repository for each project.
        val inside = Examples.list(Examples.repositories("lists", "inside a repository"))
        val app = inside.workspaces[0]
        assertEquals(listOf("engine"), inside.lacking(app.copy(id = "w", folder = "/w/trees/fix/app", repositories = emptyList())).map { it.name })
        val older = Examples.list(Examples.repositories("lists", "an earlier version"))
        assertTrue(older.lacking(older.workspaces[0].copy(id = "w", folder = "/w/trees/fix")).isEmpty())
        // The project's own row left the list: what it has is not known.
        assertTrue(list.with(workspaces = listOf(work)).lacking(work.copy(repositories = work.repositories.take(1))).isEmpty())
    }

    @Test fun theWayToItIsSaidAsAnAgentTypesIt() {
        assertEquals("../server", wayTo("/w/fix/server", "/w/fix/web"))
        assertEquals("server", wayTo("/w/fix/server", "/w/fix/"))
        assertEquals("../../b/server", wayTo("/w/b/server", "/w/fix/web"))
        assertEquals("engine", wayTo("/w/fix/app/engine", "/w/fix/app"))
    }

    /** One asleep lacks the folder too, and one that ended lacks nothing. */
    @Test fun anAgentAsleepCountsAsOneAwake() {
        val claude = Facts(1, app = "claude-code", sleep = Sleep.Asleep)
        assertEquals(listOf("claude", "claude", "claude"), listOf(claude, claude.copy(sleep = Sleep.NotWoken), claude.copy(sleep = Sleep.Can)).map { it.agent })
        assertNull(claude.copy(exitStatus = 0).agent)
        // One that never tells how it goes is known by its program.
        assertEquals("kimi", Facts(1, program = "/usr/bin/kimi").agent)
        assertNull(Facts(1, program = "zsh").agent)
    }

    @Test fun whatGivesItToAnAgentInATerminalIsSaidAsThatAgentTakesIt() {
        fun gives(vararg agents: String, way: String = "../server") = listOf(NewTabTest.english, NewTabTest.turkish).map { it.gives(agents.toList(), way) }
        assertEquals(listOf("Start Claude Code again to give it the folder.", "Klasörü vermek için Claude Code ajanını yeniden başlatın."), gives("claude"))
        for ((agent, name) in listOf("antigravity" to "Antigravity", "codex" to "Codex", "pi" to "Pi", "gemini" to "Gemini CLI", "qwen" to "Qwen Code"))
            assertEquals("Start $name again to give it the folder.", gives(agent)[0])
        assertEquals(listOf("Tell Kimi where it is: ../server.", "Kimi ajanına yerini söyleyin: ../server."), gives("kimi"))
        for ((agent, name) in listOf("opencode" to "OpenCode", "auggie" to "Auggie", "cline" to "Cline", "droid" to "Droid"))
            assertEquals("Tell $name where it is: ../server.", gives(agent)[0])
        assertEquals(listOf("Start its agents again to give them the folder.", "Klasörü vermek için ajanlarını yeniden başlatın."), gives("claude", "codex"))
        assertEquals(listOf("Tell its agents where it is: ../server.", "Ajanlarına yerini söyleyin: ../server."), gives("opencode", "kimi"))
        // Of both kinds each is said what gives it to that one.
        assertEquals(listOf("Tell Kimi where it is: ../server. Start Claude Code again to give it the folder.",
            "Kimi ajanına yerini söyleyin: ../server. Klasörü vermek için Claude Code ajanını yeniden başlatın."), gives("claude", "kimi"))
        assertEquals(listOf("Tell OpenCode and Kimi where it is: ../server. Start its other agents again to give them the folder.",
            "OpenCode ve Kimi ajanlarına yerini söyleyin: ../server. Klasörü vermek için diğer ajanlarını yeniden başlatın."), gives("claude", "opencode", "codex", "kimi"))
        // None runs there, and one that has it in its own folder needs nothing.
        for (nothing in listOf(gives(), gives("claude", way = "server"), gives("claude", "kimi", way = "vendor/server"))) nothing.forEach(::assertNull)
    }
}
