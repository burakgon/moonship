package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ProjectDirectoryTest {
    private val listing = """
        {"version":1,"workspaces":[
          {"id":"one","project":"Işık","root":"/work/Işık","name":"main","folder":"/work/Işık",
           "branch":"main","stage":"doing","terminals":[7,14],"issue":""},
          {"id":"two","project":"Işık","root":"/work/Işık","name":"docs","folder":"/work/docs",
           "branch":"docs","stage":"review","terminals":[],"issue":"team/isik#42"},
          {"id":"three","project":"Işık","root":"/other/Işık","name":"Işık","folder":"/other/Işık",
           "branch":"","stage":"todo","terminals":[9],"issue":""}
        ],"bots":[],"agents":["orbit"]}
    """.trimIndent()

    @Test fun aSharedFolderStillHasTwoIndependentWorkspaces() = runBlocking {
        val response = listing.replace("/work/docs", "/work/Işık").replace("\"stage\":\"review\"",
            "\"shared\":true,\"deletable\":true")
            .replace("\"bots\":[]", "\"workspaceTasks\":true,\"taskAgents\":[\"claude\"],\"sharedWorkspaces\":true")
        val snapshot = ProjectDirectory { Reply.Text(response) }.list()!!
        assertTrue(snapshot.sharedWorkspaces && snapshot.workspaceTasks)
        assertEquals(listOf("claude"), snapshot.taskAgents)
        assertTrue(snapshot.workspaces[1].shared && snapshot.workspaces[1].deletable)
        assertEquals("one", snapshot.workspace(14)?.id)
    }

    /** CONTRACT §2, starting one: Chat only for what `chatAgents` names, nothing where the field is missing. */
    @Test fun aComputerNamesTheAgentsItCanHoldAChatWith() = runBlocking {
        val tasks = "\"workspaceTasks\":true,\"taskAgents\":[\"claude\",\"agy\"]"
        val chats = listing.replace("\"bots\":[]", "$tasks,\"chatAgents\":[\"claude\",\"antigravity\"]")
        assertEquals(listOf("claude", "antigravity"), ProjectDirectory { Reply.Text(chats) }.list()!!.chatAgents)
        assertEquals(emptyList<String>(), ProjectDirectory { Reply.Text(listing.replace("\"bots\":[]", tasks)) }.list()!!.chatAgents)
        assertEquals("chat:claude", AgentProgram.Claude.chat)
        assertEquals("chat:antigravity", AgentProgram.Antigravity.chat)
        assertThrows(LinkException::class.java) {
            runBlocking { ProjectDirectory { Reply.Text(listing.replace("\"bots\":[]", "$tasks,\"chatAgents\":[\"no way\"]")) }.list() }
        }
        Unit
    }

    /** 0.29: the colour and the mark a project chose stand on each of its rows; one this phone does not know is left unread. */
    @Test fun aProjectsChosenColourAndMarkAreReadAndOneUnknownLeavesItsOwn() = runBlocking {
        val chosen = listing
            .replace("\"stage\":\"doing\"", "\"color\":\"teal\",\"mark\":\"🚀\"")
            .replace("\"stage\":\"review\"", "\"color\":\"mauve\",\"mark\":\"ABC\"")
            .replace("\"stage\":\"todo\"", "\"color\":7,\"mark\":\"Or\"")
        val rows = ProjectDirectory { Reply.Text(chosen) }.list()!!.workspaces
        assertEquals(listOf(3, null, null), rows.map { it.color })
        assertEquals(listOf("🚀", "", "Or"), rows.map { it.mark })
        assertEquals(listOf("one", "two", "three"), rows.map { it.id })
    }

    @Test fun anOldComputerCanSendRetiredValuesWithoutHidingAnyWorkspace() = runBlocking {
        val client = ProjectDirectory { Reply.Text(listing.replace("review", "archived").replace("team/isik#42", "old")) }
        assertEquals(listOf("one", "two", "three"), client.list()!!.workspaces.map { it.id })
    }

    @Test fun olderKeeperBehindACurrentBridgeReportsTheUpdateWithoutRetrying() = runBlocking {
        var attempts = 0
        val client = ProjectDirectory {
            attempts++
            throw LinkException(Failure.Remote, "Check the connection and update Moonship on this computer to use Projects.")
        }
        assertNull(client.list())
        assertEquals(1, attempts)
        assertEquals(Failure.Remote, (runCatching { client.open("one") }.exceptionOrNull() as LinkException).failure)
        assertEquals(2, attempts)
    }

    @Test fun projectsShareARootEvenWhenAWorkspaceIsClosedAndKeepSameNamedFoldersDistinct() = runBlocking {
        val client = ProjectDirectory {
            assertArrayEquals(byteArrayOf(13, 0, 0, 0, 56, 1, 0, 0, 0, 4, 0, 0, 0, 108, 105, 115, 116), it.frame)
            Reply.Text(listing)
        }
        val directory = checkNotNull(client.list())
        assertEquals(listOf("/work/Işık", "/other/Işık"), directory.projects.keys.toList())
        val docs = directory.projects.getValue("/work/Işık").last()
        assertTrue(docs.terminals.isEmpty())
        assertEquals("main", directory.workspace(14)?.branch)
        assertEquals("/other/Işık", directory.workspace(9)?.folder)
        assertNull(directory.workspace(8))
    }

    @Test fun malformedGitFlagsCannotTurnAPlainFolderIntoASourceForANewBranch() = runBlocking {
        val changed = listing.replace("\"branch\":\"\"", "\"branch\":\"\",\"git\":\"true\"")
        val error = runCatching { ProjectDirectory { Reply.Text(changed) }.list() }.exceptionOrNull() as? LinkException
        assertEquals(Failure.Invalid, error?.failure)
    }

    @Test fun detachedCheckoutsSupportNewBranchesWhileOlderComputersUseTheirBranchAndRoot() = runBlocking {
        val detached = listing.replace("\"branch\":\"\"", "\"branch\":\"\",\"git\":true")
        val current = checkNotNull(ProjectDirectory { Reply.Text(detached) }.list())
        assertTrue(current.workspace(9)!!.git)
        val old = checkNotNull(ProjectDirectory { Reply.Text(listing) }.list())
        assertTrue(old.workspace(7)!!.git)
        assertFalse(old.workspace(9)!!.git)
    }
}
