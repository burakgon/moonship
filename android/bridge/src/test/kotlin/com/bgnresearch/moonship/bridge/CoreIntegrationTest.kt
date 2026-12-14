package com.bgnresearch.moonship.bridge

import java.io.File
import java.util.concurrent.TimeUnit
import kotlin.coroutines.ContinuationInterceptor
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.channels.Channel as Inbox
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Exercise the real Rust Keeper, Core and bridge serve under an empty HOME.
 * Set MOONSHIP_TEST_BIN to the absolute path of a local build to opt in. */
class CoreIntegrationTest {
    @get:Rule val root = TemporaryFolder()

    private class ProcessPipe(val process: Process) : BytePipe {
        override fun read(target: ByteArray, offset: Int, count: Int) =
            process.inputStream.read(target, offset, count).coerceAtLeast(0)
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            process.outputStream.write(bytes, offset, count)
            process.outputStream.flush()
        }
        override fun close() {
            process.outputStream.close()
            process.destroy()
        }
    }

    private class Host(val binary: String, val home: File, val dispatcher: CoroutineDispatcher) {
        fun start(vararg arguments: String): Process = ProcessBuilder(binary, *arguments).apply {
            directory(home)
            redirectError(ProcessBuilder.Redirect.INHERIT)
            environment().apply {
                clear()
                put("HOME", home.path)
                put("MOONSHIP_RUNTIME_DIR", File(home, "r").path)
                put("MOONSHIP_SETTINGS", File(home, "config/settings").path)
                put("MOONSHIP_RESTORE", File(home, "state").path)
                put("XDG_CONFIG_HOME", File(home, "config").path)
                put("PATH", "/usr/bin:/bin")
                put("SHELL", "/bin/sh")
                put("LANG", "C.UTF-8")
                put("TERM", "xterm-256color")
            }
        }.start()
        suspend fun connect(prior: Greeting? = null): Bridge = Bridge.prepare(
            ProcessPipe(start("bridge", "serve")), prior?.installation, prior?.keeper,
            dispatcher = dispatcher,
        )
    }

    private fun isolated(block: suspend Host.() -> Unit) = runBlocking {
        val binary = System.getenv("MOONSHIP_TEST_BIN").orEmpty()
        assumeTrue(File(binary).isAbsolute && File(binary).canExecute())
        val home = root.newFolder("isolated").canonicalFile
        val host = Host(binary, home, coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        try {
            withTimeout(35_000) { host.block() }
        } finally {
            val shutdown = host.start("shutdown")
            if (!shutdown.waitFor(5, TimeUnit.SECONDS)) shutdown.destroy()
        }
        Unit
    }

    @Test fun attachWriteResizeSplitAndReconnect() = isolated {
        var terminal: Int
        val greeting = connect().use { bridge ->
            val sidebar = Inbox<Reply>(Inbox.UNLIMITED)
            bridge.subscribe(Request.sidebar()) { it.onSuccess(sidebar::trySend) }
            bridge.start()
            assertTrue(bridge.ping() >= 0)
            assertTrue(sidebar.receive() is Reply.Layout)
            val opened = bridge.request(Request.open(listOf("sh", "-c", "stty raw -echo; echo READY; exec cat"), home.path))
            terminal = (opened as Reply.Opened).id
            val screen = Inbox<Reply>(Inbox.UNLIMITED)
            bridge.subscribe(Request.attach(terminal)) { it.onSuccess(screen::trySend) }
            assertTrue(screen.receive() is Reply.Attached)
            val size = GridSize(73, 19, 10, 19, 0xe2e6f2, 0x10121a, 0xa5afff)
            bridge.present(terminal, size, claim = true)
            while (true) {
                val next = screen.receive()
                if (next is Reply.Attached && next.columns == 73 && next.rows == 19) break
            }
            suspend fun waitForText(text: String) {
                while (true) {
                    val result = bridge.request(Request.text(terminal)) as Reply.Text
                    if (text in result.text) return
                    delay(10)
                }
            }
            waitForText("READY")
            assertTrue(bridge.write(terminal, "hello-".encodeToByteArray()))
            assertTrue(bridge.write(terminal, "android".encodeToByteArray()))
            waitForText("hello-android")
            assertFalse(bridge.awaitingInput)
            val found = bridge.request(Request.find(terminal, "android", Position(-1, 0), true)) as Reply.Match
            assertNotNull(found.hit)
            val first = found.hit!!.first
            val copy = bridge.request(Request.copy(terminal, first, first.copy(column = first.column + 6))) as Reply.Text
            assertEquals("android", copy.text)
            assertEquals(Reply.Done, bridge.request(Request.rename(terminal, "Night build")))
            assertEquals(Reply.Done, bridge.request(Request.pin(terminal, true)))
            val neighbor = (bridge.request(Request.beside(terminal, Side.Right)) as Reply.Opened).id
            while (true) {
                val latest = sidebar.receive()
                if (latest is Reply.Layout && latest.sidebar.rows.any { terminal in it.ids && neighbor in it.ids }) break
            }
            bridge.request(Request.close(neighbor, listOf()))
            bridge.greeting
        }
        connect(greeting).use { bridge ->
            bridge.start()
            assertTrue(bridge.ping() >= 0)
            val screen = bridge.request(Request.text(terminal)) as Reply.Text
            assertTrue("hello-android" in screen.text)
            assertEquals(1, Regex("hello-android").findAll(screen.text).count())
            bridge.request(Request.close(terminal, listOf()))
        }
    }

    @Test fun projectsReviewExactStagedBytesHistoryFoldersAndWorktrees() = isolated {
        val repo = TestRepository(File(home, "Notes"))
        val original = "title\n"
        val changed = "new title\n"
        val copy = "newer title\n"
        val file = repo.write("notes.md", original)
        repo.commit("Project starts")
        repo.git("branch", "compare")
        file.writeText(changed)
        repo.commit("Improve title")
        file.writeText(copy)
        connect().use { bridge ->
            bridge.start()
            val opened = bridge.request(Request.open(listOf("cat"), repo.folder.path)) as Reply.Opened
            val origin = Project(opened.id, repo.folder.path, bridge::request)
            val review = origin.review
            val pending = review.list()
            assertEquals("main", pending.branch)
            assertEquals("notes.md", pending.changes.single().path)
            val preview = review.preview(pending, pending.changes.single())
            assertTrue(preview.text.contains("+newer title"))
            file.writeText("concurrent change\n")
            expectIssue(ProjectIssue.Stale) { review.apply(preview) }
            assertFalse(preview.editable)
            assertEquals(changed, repo.git("show", ":notes.md"))
            val current = review.list()
            review.apply(review.preview(current, current.changes.single()))
            assertEquals("concurrent change\n", repo.git("show", ":notes.md"))
            file.writeText(copy)
            val both = review.list()
            assertEquals(2, both.changes.size)
            assertTrue(both.changes.single { it.staged }.path == both.changes.single { !it.staged }.path)
            val staged = review.preview(both, both.changes.single { it.staged })
            review.apply(staged)
            assertEquals(changed, repo.git("show", ":notes.md"))
            assertEquals(copy, file.readText())

            val history = review.history()
            assertEquals(2, history.commits.size)
            val first = review.list(history.commits.last())
            val creation = review.preview(first, first.changes.single())
            assertTrue(first.readOnly && !creation.editable)
            assertTrue(creation.text.contains("+title"))
            val branch = history.branches.first { it.name == "compare" }
            val diff = review.list(branch)
            assertTrue(review.preview(diff, diff.changes.single()).text.contains("+new title"))
            repo.git("branch", "-f", "compare", "HEAD")
            expectIssue(ProjectIssue.Moved) { review.list(branch) }

            val project = origin.workspaces()
            assertEquals("main", project.workspaces.single().branch)
            assertEquals(project.workspaces.single(), project.owner(repo.folder.path + "/src"))
            assertNull(project.owner(repo.folder.path + "x"))
            val homes = origin.folders()
            assertTrue(homes.rows.any { it.name == "Notes" && it.project })
            val folder = origin.folders(homes.location.inside("Notes"))
            assertEquals(repo.folder.path, folder.path)
            val another = origin.open(folder) as WorkspaceResult.Opened
            assertNotEquals(opened.id, another.id)
            val result = origin.create(project, project.bases.first(), "android-kit")
            assertTrue(result is WorkspaceResult.Opened || result is WorkspaceResult.Created)
            val updated = origin.workspaces()
            val tree = updated.workspaces.single { it.branch == "ms/android-kit" }
            assertTrue(tree.path.startsWith(home.path + "/Moonship Workspaces/"))
            assertEquals(changed, File(tree.path, "notes.md").readText())
            assertEquals("main", repo.git("branch", "--show-current").trim())
            assertEquals(copy, file.readText())
            assertTrue(updated.conflict("android-kit"))
            expectIssue(ProjectIssue.Conflict) { origin.create(updated, updated.bases.first(), "android-kit") }
            assertTrue(origin.open(updated, tree) is WorkspaceResult.Opened)
            repo.write("later", "commit\n")
            repo.commit("Change the starting point")
            expectIssue(ProjectIssue.Changed) { origin.create(updated, updated.bases.first(), "expired-base") }
            assertFalse(File(updated.destination, "expired-base").exists())
            expectIssue(ProjectIssue.FolderChanged) { Project(opened.id, home.path, bridge::request).review.list() }
        }
    }
}
