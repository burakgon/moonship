package com.bgnresearch.moonship.bridge

import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

internal suspend inline fun expectIssue(reason: ProjectIssue, body: suspend () -> Unit) {
    try {
        body()
        fail("Expected $reason")
    } catch (error: ProjectException) {
        assertEquals(reason, error.reason)
    }
}

/** Disposable Git fixture with a local config and no external remotes. */
internal class TestRepository(val folder: File) {
    init {
        assumeTrue(File("/usr/bin/git").canExecute())
        check(folder.mkdir())
        git("init", "-q", "--initial-branch=main")
        git("config", "user.name", "Test")
        git("config", "user.email", "test@example.invalid")
        git("config", "commit.gpgsign", "false")
    }

    fun write(name: String, text: String) = File(folder, name).also { it.writeText(text) }

    fun commit(message: String) {
        git("add", "--all")
        git("commit", "-qm", message)
    }

    private fun command(vararg args: String, input: ByteArray = byteArrayOf()): ByteArray {
        val process = ProcessBuilder(*args).apply {
            directory(folder)
            redirectError(ProcessBuilder.Redirect.INHERIT)
            environment().clear()
            environment().putAll(mapOf(
                "HOME" to checkNotNull(folder.parentFile).path, "PATH" to "/usr/bin:/bin", "GIT_CONFIG_GLOBAL" to "/dev/null",
                "GIT_CONFIG_NOSYSTEM" to "1", "GIT_TERMINAL_PROMPT" to "0", "LC_ALL" to "C",
            ))
        }.start()
        process.outputStream.use { it.write(input) }
        val result = process.inputStream.readBytes()
        if (process.waitFor() != 0) throw LinkException(Failure.Remote)
        return result
    }

    fun git(vararg arguments: String) = command("/usr/bin/git", *arguments).decodeToString()

    fun shell() = ShellReview(folder.path) { cmd, input, limit ->
        command("/bin/sh", "-c", cmd, input = input).also { require(it.size <= limit) }
    }
}

class ProjectTest {
    @get:Rule val root = TemporaryFolder()

    @Test fun fullProjectDirectoryIsARecoverableWorkspaceFailure() = runBlocking {
        val client = Project(12, "/repo") { Reply.Project(Writer().apply { tag(0); int(19) }.data()) }
        expectIssue(ProjectIssue.Full) { client.workspaces() }
    }

    @Test fun slugKeepsUnicodeAndAsciiCaseIndependentOfLocale() {
        assertEquals("i-İstanbul-güzel-Ⅵ-三", WorkspaceProject.slug(" I / İstanbul! güzel Ⅵ..三 !"))
        assertEquals("", WorkspaceProject.slug(" ..._~ 🌙 "))
        assertEquals("α".repeat(32), WorkspaceProject.slug("α".repeat(72)))
        assertEquals("a".repeat(62), WorkspaceProject.slug("A".repeat(62) + " ₺ç"))
        assertEquals("a".repeat(62) + "-z", WorkspaceProject.slug("A".repeat(62) + "  z"))
    }

    @Test fun workspaceAndReviewRejectMalformedAndUnboundReplies() = runBlocking {
        var calls = 0
        val client = Project(12, "/repo") { req ->
            calls++
            val wire = Reader(req.frame.copyOfRange(4, req.frame.size))
            assertEquals(req.tag, wire.byte())
            assertEquals(12, wire.id())
            assertArrayEquals("/repo".toByteArray().sha256(), wire.blob())
            val result = Writer()
            if (req.tag == 46) {
                result.tag(4)
                result.blob(ByteArray(32))
                result.string("/home")
                result.int(0)
                result.int(1)
                result.string("../other")
                result.flag(false)
            } else {
                result.tag(1)
                result.string("/repo")
                result.string("main")
                result.int(1)
                result.string("../untrusted")
                result.string("")
                result.flag(false)
                result.int('M'.code)
            }
            Reply.Project(result.data())
        }
        assertTrue(runCatching { client.folders(WorkspaceLocation().inside("/etc")) }.exceptionOrNull() is LinkException)
        assertEquals(0, calls)
        assertTrue(runCatching { client.folders() }.exceptionOrNull() is LinkException)
        assertTrue(runCatching { client.review.list() }.exceptionOrNull() is LinkException)
        assertEquals(2, calls)
    }

    @Test fun rejectsAlteredPatchDigestAndReplayedApprovals() = runBlocking {
        var calls = 0
        var wrong = true
        fun Writer.row() {
            string("note.md")
            string("")
            flag(false)
            int('M'.code)
        }
        val text = "diff --git a/note.md b/note.md\n@@ -1 +1 @@\n-red\n+blue\n"
        val review = Project(1, "/home") { request ->
            calls++
            val bytes = Writer().apply {
                when (request.frame.size) {
                    45 -> {
                        tag(1)
                        string("/home")
                        string("main")
                        int(1)
                        row()
                    }
                    81 -> {
                        tag(2)
                        row()
                        string(text)
                        blob(patchDigest("/home", wrong, text))
                    }
                    117 -> throw LinkException(Failure.Timeout)
                    else -> error("unexpected request")
                }
            }.data()
            Reply.Project(bytes)
        }.review
        val repo = review.list()
        val file = repo.changes.single()
        assertTrue(runCatching { review.preview(repo, file) }.exceptionOrNull() is LinkException)
        wrong = false
        val change = review.preview(repo, file)
        expectIssue(ProjectIssue.Unconfirmed) { review.apply(change) }
        assertTrue(runCatching { review.apply(change) }.exceptionOrNull() is LinkException)
        assertEquals(4, calls)
    }

    @Test fun standaloneSSHUsesLiteralPathsAndNeverStagesNewerBytes() = runBlocking {
        val repo = TestRepository(File(root.root, "Quoted folder 'test'"))
        val file = repo.write("note.txt", "before\n")
        repo.commit("Begin")
        file.writeText("edit\n")
        val label = "Ü's file [2].txt"
        repo.write(label, "new\n")
        val review = repo.shell()
        val pending = review.list()
        assertEquals(2, pending.changes.size)
        val pendingAdd = review.preview(pending, pending.changes.single { it.untracked })
        assertTrue(pendingAdd.text.contains("+new\n"))
        review.apply(pendingAdd)
        assertEquals("new\n", repo.git("show", ":$label"))
        val patch = review.preview(pending, pending.changes.single { !it.untracked })
        file.writeText("late\n")
        expectIssue(ProjectIssue.Stale) { review.apply(patch) }
        assertEquals("before\n", repo.git("show", ":note.txt"))
        val staged = review.list()
        review.apply(review.preview(staged, staged.changes.single { it.staged }))
        assertEquals(2, review.list().changes.count { !it.staged })
        assertEquals("late\n", file.readText())
        File(repo.folder, "binary.dat").writeBytes(byteArrayOf(0, 1, 2))
        val binary = review.list()
        expectIssue(ProjectIssue.Unsupported) { review.preview(binary, binary.changes.single { it.path == "binary.dat" }) }
    }

    @Test fun renameAndConflictKeepIndexAndWorkingSourceSeparate() {
        val client = ShellReview(".") { _, _, _ -> error("no transport") }
        val result = client.parse("/root", "## main\u0000RM after\u0000before\u0000UU conflict\u0000".toByteArray())
        assertEquals("before", result.changes.single { it.staged }.from)
        assertNull(result.changes.single { it.status == 'M' }.from)
        assertFalse(result.changes.single { it.status == 'U' }.staged)
    }
}
