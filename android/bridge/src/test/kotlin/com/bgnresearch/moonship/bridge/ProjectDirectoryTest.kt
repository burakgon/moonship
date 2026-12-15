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

    private fun botListing(revision: String?): String {
        val optional = revision?.let { ",\"revision\":\"$it\"" }.orEmpty()
        return listing.replace("\"bots\":[]", """
            "bots":[{"id":"scout","workspace":"one","name":"Scout","agent":"orbit","instructions":"Read the notes.",
             "minutes":0,"next":0,"terminal":0,"status":""$optional}]
        """.trimIndent())
    }

    @Test fun runningABotUsesTheRevisionOfTheSelectedSnapshot() = runBlocking {
        val initial = ProjectDirectory { Reply.Text(botListing("first")) }
        val bot = checkNotNull(initial.list()).bots.single()
        val current = ProjectDirectory {
            assertArrayEquals(Request.projects(arrayOf("bot-run", "scout", "Which folder?", "first")).frame, it.frame)
            Reply.Text("""{"version":1,"terminal":7}""")
        }
        assertEquals(7, current.runBot(bot, "Which folder?"))
    }

    @Test fun absentBotRevisionsAreCompatibleButMalformedRevisionsAreRejected() = runBlocking {
        val initial = ProjectDirectory { Reply.Text(botListing(null)) }
        val bot = checkNotNull(initial.list()).bots.single()
        val legacy = ProjectDirectory {
            assertArrayEquals(Request.projects(arrayOf("bot-run", "scout", "")).frame, it.frame)
            Reply.Text("""{"version":1,"terminal":7}""")
        }
        assertEquals(7, legacy.runBot(bot, ""))
        for (token in listOf("", "ç", "x".repeat(129))) {
            val invalid = ProjectDirectory { Reply.Text(botListing(token)) }
            val error = runCatching { invalid.list() }.exceptionOrNull() as? LinkException
            assertEquals(Failure.Invalid, error?.failure)
        }
    }

    @Test fun diagnosticsOmitBotInstructionsHistoryAndTurnReceipts() {
        val profile = BotProfile("Scout", "local", "private instructions")
        val bot = SavedBot("id", "one", profile, BotSchedule.Manual, 0, 1, BotStatus.Waiting,
            "private receipt", "private revision")
        val reply = BotMessage(BotMessage.Role.Assistant, "private history")
        assertFalse("private" in "$profile $bot $reply")
    }

    @Test fun editingABotConfirmsTheOriginalRevisionEvenWhenInstructionsChange() = runBlocking {
        val source = ProjectDirectory { Reply.Text(botListing("original")) }
        val bot = checkNotNull(source.list()).bots.single()
        val editor = ProjectDirectory {
            val expected = arrayOf("bot-edit", "scout", "Scout", "orbit", "Review the change.", "original")
            assertArrayEquals(Request.projects(expected).frame, it.frame)
            Reply.Text(botListing("updated"))
        }
        val updated = editor.editBot(bot, bot.profile.copy(instructions = "Review the change."))
        assertEquals("updated", updated.bots.single().revision)
    }

    @Test fun aRejectedScheduleIsNeverRetriedWithAnotherRevision() = runBlocking {
        val source = ProjectDirectory { Reply.Text(botListing("confirmed")) }
        val bot = checkNotNull(source.list()).bots.single()
        val sent = mutableListOf<ByteArray>()
        val client = ProjectDirectory {
            sent.add(it.frame)
            throw LinkException(Failure.Remote, "This bot has changed.")
        }
        val problem = runCatching { client.schedule(bot, BotSchedule.Daily) }.exceptionOrNull() as? LinkException
        assertEquals(Failure.Remote, problem?.failure)
        val expected = arrayOf("bot-schedule", "scout", "1440", "confirmed")
        assertArrayEquals(Request.projects(expected).frame, sent.single())
    }

    @Test fun deletingABotRequiresTheRevisionShownAtConfirmation() = runBlocking {
        val source = ProjectDirectory { Reply.Text(botListing("approved")) }
        val bot = checkNotNull(source.list()).bots.single()
        val client = ProjectDirectory {
            assertArrayEquals(Request.projects(arrayOf("bot-remove", "scout", "approved")).frame, it.frame)
            Reply.Text(listing)
        }
        assertTrue(client.removeBot(bot).bots.isEmpty())
    }

    @Test fun invalidWorkspaceLinksNeverBecomeBoardLabelsOrIssueTargets() = runBlocking {
        for (reference in listOf("team/isik#01", "team/isik#2147483648", "team/..#4", "team/isik#5#6", "bad link")) {
            val client = ProjectDirectory { Reply.Text(listing.replace("team/isik#42", reference)) }
            val failure = runCatching { client.list() }.exceptionOrNull() as? LinkException
            assertEquals(reference, Failure.Invalid, failure?.failure)
        }
    }

    @Test fun taskLinksMustMatchTheVerifiedRepositoryKindAndNumber() = runBlocking {
        val canonical = "https://github.com/team/isik/pull/8"
        fun client(url: String) = ProjectDirectory {
            Reply.Text("""{"version":1,"repo":"team/isik","items":[{"kind":"pr",
                "number":8,"title":"Docs","state":"draft","author":"Ada","url":"$url"}]}""")
        }
        val pull = client(canonical).github("two").items.single()
        assertEquals(canonical, pull.url)
        for (url in listOf(canonical + "/files", canonical.replace("/pull/", "/issues/"),
            canonical.replace("/team/", "/other/"), canonical.dropLast(1) + "9",
            canonical.replace("https", "http"), canonical.replace("github.com", "github.com.example.invalid"))) {
            val failure = runCatching { client(url).github("two") }.exceptionOrNull() as? LinkException
            assertEquals(url, Failure.Invalid, failure?.failure)
        }
        // A pull request is read-only even when the caller attempts an issue action.
        val writer = ProjectDirectory { error("Unexpected write") }
        val result = runCatching { writer.changeConfirmedIssue("two", pull) }.exceptionOrNull() as? LinkException
        assertEquals(Failure.Invalid, result?.failure)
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
        assertEquals(WorkspaceStage.Review, docs.stage)
        assertTrue(docs.terminals.isEmpty())
        assertEquals("team/isik#42", docs.issue)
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
