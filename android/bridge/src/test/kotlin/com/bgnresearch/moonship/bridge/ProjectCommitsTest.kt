package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ProjectCommitsTest {
    private val greeting = Greeting("test", "keeper")
    private val folder = "/work/Dünya"
    private val token = ByteArray(32) { (it + 37).toByte() }
    private fun frame(write: Writer.() -> Unit) = Reply.Project(Writer().apply(write).data())
    private fun preview() = frame {
        tag(1)
        blob(token)
        string("ms/résumé")
        string("985bccc32")
        int(3)
        int(2)
        string("Tests/Orbit.swift")
        string("Docs/İçerik.md")
    }

    @Test fun commitsOnlyTheReviewedSnapshotAndExplicitMessageOnTheCapturedTerminal() = runBlocking {
        var calls = 0
        val message = "Belgeyi güncelle\n\nİçerik ve testler"
        val api = Project(33, folder) { request ->
            assertEquals(MIB, request.projectLimit)
            assertEquals(greeting, request.projectGreeting)
            assertTrue(request.blocksRecovery && request.blocksUpgrade)
            val reader = Reader(request.frame)
            assertEquals(request.frame.size - 4, reader.int())
            assertEquals(57, reader.byte())
            assertEquals(33, reader.id())
            assertArrayEquals(folder.encodeToByteArray().sha256(), reader.blob())
            assertEquals(calls, reader.int())
            if (calls++ == 0) {
                reader.finish()
                preview()
            } else {
                assertArrayEquals(token, reader.blob())
                assertEquals(message, reader.string())
                reader.finish()
                frame { tag(2); string("a9cd45120") }
            }
        }.commits(greeting)
        val snapshot = api.preview()
        assertEquals(1, calls)
        assertEquals("ms/résumé", snapshot.branch)
        assertEquals("985bccc32", snapshot.head)
        assertTrue(snapshot.hooks && snapshot.signing)
        assertEquals(listOf("Tests/Orbit.swift", "Docs/İçerik.md"), snapshot.paths)
        assertEquals("a9cd45120", api.confirm(snapshot, message))
        assertEquals(2, calls)
    }

    private suspend fun expect(issue: CommitIssue, action: suspend () -> Unit) {
        val error = runCatching { action() }.exceptionOrNull()
        assertEquals(issue, (error as? CommitException)?.issue)
    }

    @Test fun rejectsMalformedSnapshotsAndReportsAnOlderCompanionWithoutAWrite() = runBlocking {
        val bad = listOf(
            frame { tag(1); blob(token); string(""); string(""); int(0); int(1); string("Tests") },
            frame { tag(1); blob(token); string("main"); string(""); int(0); int(0) },
            frame { tag(1); blob(token); string("main"); string(""); int(4); int(1); string("file") },
            frame { tag(1); blob(token); string("main"); string(""); int(0); int(1); string("../escape") },
            frame { tag(1); blob(token); string("main"); string(""); int(0); int(2); string("x"); string("x") },
            frame { tag(1); blob(token); string("main"); string(""); int(0); int(1); string("a\u202Etxt") },
            Reply.Project(ByteArray(MIB + 1)),
        )
        for (frame in bad) expect(CommitIssue.Unavailable) {
            Project(33, folder) { frame }.commits(greeting).preview()
        }
        var requests = 0
        val legacy = Project(33, folder) { requests++; throw LinkException(Failure.Ended) }.commits(greeting)
        expect(CommitIssue.Update) { legacy.preview() }
        assertEquals(1, requests)
    }

    @Test fun neverReplaysAnUnconfirmedWriteOrRebindsAPreview() = runBlocking {
        var sent = 0
        val commits = Project(7, folder) {
            when (++sent) {
                1 -> preview()
                else -> throw LinkException(Failure.Ended)
            }
        }.commits(greeting)
        val snapshot = commits.preview()
        val other = Project(7, folder) { fail("Different connection"); preview() }.commits(greeting)
        expect(CommitIssue.Changed) { other.confirm(snapshot, "Approve") }
        for (text in listOf("", " \n", "bad\u0000input", "\uD870", "İ".repeat(4097)))
            expect(CommitIssue.Message) { commits.confirm(snapshot, text) }
        assertEquals(1, sent)
        expect(CommitIssue.Unknown) { commits.confirm(snapshot, "İ".repeat(4096)) }
        expect(CommitIssue.Changed) { commits.confirm(snapshot, "Approve") }
        assertEquals(2, sent)
    }

    @Test fun aRejectedCommitUsesOnlyTheKnownCodeAndRequiresANewPreview() = runBlocking {
        val issues = listOf(CommitIssue.Changed, CommitIssue.Unavailable, CommitIssue.Message, CommitIssue.Unknown, CommitIssue.Busy)
        for ((i, issue) in issues.withIndex()) {
            var sent = 0
            val commits = Project(7, folder) {
                if (sent++ == 0) preview() else frame { tag(0, i + 1); string("do not show raw errors") }
            }.commits(greeting)
            val preview = commits.preview()
            expect(issue) { commits.confirm(preview, "Review") }
            expect(CommitIssue.Changed) { commits.confirm(preview, "Review") }
            assertEquals(2, sent)
        }
    }
}
