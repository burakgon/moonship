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

    @Test fun workspaceCatalogEnvelopeUnwrapsSharedRowsAndCapabilities() = runBlocking {
        val wrapped = """
            {"version":1,"workspaces":[
              {"id":"s1","project":"sam","root":"/Users/sam","name":"sam","folder":"/Users/sam","git":false,"branch":"","terminals":[1,2]}
            ],"agents":["claude"],"workspaceCatalog":{"version":1,"workspaces":[
              {"id":"s1","project":"sam","root":"/Users/sam","name":"Session 1","folder":"/Users/sam","git":false,"branch":"","terminals":[1],"shared":true,"session":true},
              {"id":"s2","project":"sam","root":"/Users/sam","name":"Session 2","folder":"/Users/sam","git":false,"branch":"","terminals":[2],"shared":true,"additional":true,"session":true}
            ],"agents":["claude"],"sharedWorkspaces":true,"workspaceTasks":true,"taskAgents":["claude"],"chatAgents":["claude"],"sessions":true}}
        """.trimIndent()
        val snapshot = checkNotNull(ProjectDirectory { Reply.Text(wrapped) }.list())
        assertTrue(snapshot.sharedWorkspaces && snapshot.workspaceTasks && snapshot.sessions)
        assertEquals(listOf("claude"), snapshot.chatAgents)
        assertEquals(listOf("s1", "s2"), snapshot.workspaces.map { it.id })
        assertTrue(snapshot.workspaces[0].session && !snapshot.workspaces[0].additional)
        assertTrue(snapshot.workspaces[1].session && snapshot.workspaces[1].additional)
        assertEquals("s1", snapshot.workspace(1)?.id)
        assertEquals("s2", snapshot.workspace(2)?.id)

        val nested = wrapped.replace("\"sessions\":true}}", "\"sessions\":true,\"workspaceCatalog\":{}}}")
        assertEquals(Failure.Invalid, (runCatching { ProjectDirectory { Reply.Text(nested) }.list() }.exceptionOrNull() as? LinkException)?.failure)
    }

    @Test fun openAndSessionForwardCwdOnlyWhenProvidedAndValid() = runBlocking {
        fun decodeArgs(frame: ByteArray): List<String> {
            val buf = java.nio.ByteBuffer.wrap(frame).order(java.nio.ByteOrder.LITTLE_ENDIAN)
            buf.int // frame length
            buf.get() // tag 56
            val count = buf.int
            return List(count) {
                val len = buf.int
                val bytes = ByteArray(len)
                buf.get(bytes)
                String(bytes, Charsets.UTF_8)
            }
        }
        val sent = mutableListOf<List<String>>()
        val client = ProjectDirectory {
            sent += decodeArgs(it.frame)
            Reply.Text("""{"version":1,"terminal":5}""")
        }
        assertEquals(5, client.open("w1", "/Users/sam/Downloads"))
        assertEquals(5, client.open("w1", "relative"))
        assertEquals(5, client.session("/tmp"))
        assertEquals(5, client.session(null))
        assertEquals(
            listOf(
                listOf("open", "w1", "--cwd", "/Users/sam/Downloads"),
                listOf("open", "w1"),
                listOf("session", "--cwd", "/tmp"),
                listOf("session"),
            ),
            sent,
        )
    }
}
