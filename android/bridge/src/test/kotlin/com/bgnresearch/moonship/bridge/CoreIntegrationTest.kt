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
    // macOS's per-user temp directory can exceed sockaddr_un's 104-byte limit
    // once the Core appends its socket name. Keep each test's own private HOME.
    @get:Rule val root = TemporaryFolder(File("/tmp").takeIf { System.getProperty("os.name") == "Mac OS X" })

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
                put("PATH", "${home.path}/bin:/usr/bin:/bin")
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

    @Test fun checkingForProjectsOnAnOlderComputerLeavesItsTerminalUsable() = isolated {
        connect().use { bridge ->
            bridge.start()
            val id = (bridge.request(Request.open(listOf("cat"), home.path)) as Reply.Opened).id
            val listing = ProjectDirectory(bridge::request).list()
            if (listing != null) assertEquals(home.path, listing.workspace(id)?.folder)
            assertTrue(bridge.write(id, "same-terminal\n".encodeToByteArray()))
            while ("same-terminal" !in (bridge.request(Request.text(id)) as Reply.Text).text) delay(10)
            bridge.request(Request.close(id, emptyList()))
        }
    }

    @Test fun reopenAPlainProjectAfterItsLastTerminalCloses() = isolated {
        val folder = File(home, "Işık notes")
        assertTrue(folder.mkdir())
        connect().use { bridge ->
            bridge.start()
            val projects = ProjectDirectory(bridge::request)
            assumeTrue("The companion host predates Projects", projects.list() != null)
            val note = projects.add(folder.path).workspaces.single()
            assertEquals(folder.path, note.folder)
            assertTrue(note.terminals.isEmpty())
            val first = projects.open(note.id)
            bridge.request(Request.close(first, emptyList()))
            while (projects.list()!!.workspaces.single().terminals.isNotEmpty()) delay(10)
            val next = projects.open(note.id)
            assertNotEquals(first, next)
            assertEquals(note.id, projects.list()!!.workspace(next)?.id)
            bridge.request(Request.close(next, emptyList()))
        }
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

    private fun Host.installLocalProvider() {
        File(home, ".moonship-android-fixture").createNewFile()
        val provider = File(home, "config/moonship/agents/orbit")
        assertTrue(checkNotNull(provider.parentFile).mkdirs())
        File("../tools/agent-fixture.sh").copyTo(provider)
        assertTrue(provider.setExecutable(true, true))
    }

    @Test fun interactiveTabGrantsReceiptsAndExactWorkingDirectory() = isolated {
        installLocalProvider()
        val bin = File(home, "bin")
        assertTrue(bin.mkdir())
        for (program in AgentProgram.entries) {
            val file = File("../tools/agent-fixture.sh").copyTo(File(bin, program.command))
            assertTrue(file.setExecutable(true, true))
        }
        val project = File(home, "ışık work")
        assertTrue(project.mkdir())
        connect().use { bridge ->
            val sidebar = Inbox<Reply>(Inbox.UNLIMITED)
            bridge.subscribe(Request.sidebar()) { it.onSuccess(sidebar::trySend) }
            bridge.start()
            suspend fun waitForText(id: Int, wanted: String) {
                withTimeout(4000) {
                    while (true) {
                        val text = (bridge.request(Request.text(id)) as Reply.Text).text
                        if (wanted in text) break
                        delay(15)
                    }
                }
            }
            val source = listOf("sh", "-c", "echo READY; exec cat")
            val parent = (bridge.request(Request.open(source, project.path)) as Reply.Opened).id
            while (true) {
                val info = (sidebar.receive() as? Reply.Info)?.facts ?: continue
                if (info.id == parent && info.folder == project.path) break
            }
            // The Sidebar can publish the requested folder before the child
            // enters it. Agent tabs also check the live process's directory.
            waitForText(parent, "READY")
            val first = AgentTab(parent, project.path, AgentProgram.Codex, browser = true, questions = true)
            val expected = System.getenv("MOONSHIP_TEST_TABS")?.toBooleanStrictOrNull()
            val supported = runCatching { first.attempt().open(bridge::request) }
            if (expected != null) {
                val error = supported.exceptionOrNull() as? LinkException
                assertEquals("Interactive tab (${error?.failure}, ${error?.detail})", expected, supported.isSuccess)
            }
            if (supported.isFailure) {
                val error = supported.exceptionOrNull() as LinkException
                assertTrue("Agent tab failed (${error.failure}, ${error.detail})",
                    error.failure in setOf(Failure.Unsupported, Failure.Ended))
                assertTrue(bridge.ping() >= 0)
                return@use
            }
            waitForText(supported.getOrThrow(), "Interactive codex B1 Q1 R0")
            val gitExpected = System.getenv("MOONSHIP_TEST_REVIEW")?.toBooleanStrictOrNull()
            val review = first.copy(gitReview = true).attempt()
            val granted = runCatching { review.open(bridge::request) }
            if (gitExpected != null) assertEquals(gitExpected, granted.isSuccess)
            if (granted.isSuccess) {
                val id = granted.getOrThrow()
                waitForText(id, "Interactive codex B1 Q1 R1")
                val changed = TabAttempt(first, review.key)
                val reused = runCatching { changed.open(bridge::request) }.exceptionOrNull() as LinkException
                assertEquals(Failure.Remote, reused.failure)
                bridge.request(Request.close(id, emptyList()))
            } else {
                val error = (granted.exceptionOrNull() as LinkException).failure
                assertTrue(error in setOf(Failure.Unsupported, Failure.Ended))
                assertTrue(bridge.ping() >= 0)
            }
            for (program in AgentProgram.entries.filter { it.tab }) {
                val questions = program != AgentProgram.OpenCode
                val tab = first.copy(program = program, browser = false, questions = questions, gitReview = granted.isSuccess)
                val attempt = tab.attempt()
                val id = attempt.open(bridge::request)
                waitForText(id, "Interactive ${program.command} B0 Q${if (questions) 1 else 0} R${if (tab.gitReview) 1 else 0}")
                assertEquals(id, attempt.open(bridge::request))
                val changedGrants = TabAttempt(tab.copy(browser = true), attempt.key)
                val failure = runCatching { changedGrants.open(bridge::request) }.exceptionOrNull() as LinkException
                assertEquals(Failure.Remote, failure.failure)
                bridge.request(Request.close(id, emptyList()))
                assertTrue(runCatching { attempt.open(bridge::request) }.isFailure)
            }
            val wrong = first.copy(folder = home.path).attempt()
            val failure = runCatching { wrong.open(bridge::request) }.exceptionOrNull() as LinkException
            assertEquals(Failure.Remote, failure.failure)
            assertTrue(bridge.ping() >= 0)
        }
    }

    @Test fun askOnceQueueRecallPauseClarifyAndCollectAcrossBridgeVersions() = isolated {
        installLocalProvider()
        connect().use { bridge ->
            val sidebar = Inbox<Reply>(Inbox.UNLIMITED)
            bridge.subscribe(Request.sidebar()) { it.onSuccess(sidebar::trySend) }
            bridge.start()
            val service = Consultations(bridge::request)
            val modern = service.overview() != null
            System.getenv("MOONSHIP_TEST_OVERVIEW")?.toBooleanStrictOrNull()?.let { assertEquals(it, modern) }
            val parent = (bridge.request(Request.open(listOf("cat"), home.path)) as Reply.Opened).id
            assertTrue(installedAgents((bridge.request(Request.programs()) as Reply.Text).text).contains("orbit"))
            val question = AgentMessage(parent, "orbit", "Hold to review", task = true, tab = modern).attempt(null)
            val first = service.send(question, modern)
            val helper = first.terminal
            assertEquals(1, first.number)
            assertTrue(first.pending && first.unread && !first.isUser)
            assertEquals(first.id, service.send(question, modern).id)
            if (modern) {
                while (true) {
                    val next = sidebar.receive()
                    if (next is Reply.Layout && next.sidebar.inboxRevision != 0L) {
                        assertTrue(helper in next.sidebar.ordered)
                        assertNull(next.sidebar.parents[helper])
                        break
                    }
                }
                val preview = service.overview()!!.single()
                assertEquals(first.id, preview.id)
                assertEquals("", preview.key)
                assertEquals(home.canonicalPath, preview.folder)
                assertEquals(first.id, service.detail(preview).id)
            }
            suspend fun follow(text: String): Turn {
                val latest = service.history(first.id, helper).last()
                val note = AgentMessage(parent, "orbit", text, target = helper, after = latest.id)
                return service.send(note.attempt(null), modern).also { assertTrue(it.isUser) }
            }
            suspend fun waitFor(id: String, state: Turn.State): Turn {
                while (true) {
                    val turn = service.history(id, helper).first { it.id == id }
                    if (turn.state == state) return turn
                    if (!turn.open) fail("Unexpected terminal state ${turn.state}")
                    delay(20)
                }
            }
            val supportsFollowUp = modern && System.getenv("MOONSHIP_TEST_FOLLOW_UP") != "false"
            val second = if (supportsFollowUp) {
                val queued = follow("Deferred question")
                assertTrue(queued.queued)
                val recalled = service.cancel(follow("Recall me"))
                assertFalse(recalled.ran)
                assertEquals("Recall me", recalled.question)
                queued
            } else {
                assertTrue(runCatching { follow("Unsupported") }.exceptionOrNull() is LinkException)
                assertEquals(listOf(first.id), service.history(first.id, helper).map { it.id })
                null
            }
            File(home, "release").createNewFile()
            val waiting = waitFor(first.id, Turn.State.NeedsInput)
            assertTrue("Which platform" in waiting.answer)
            assertTrue(service.inbox(parent).any { it.id == first.id })
            val paused = second?.let { waitFor(it.id, Turn.State.Paused) }
            val response = AgentMessage(parent, "orbit", "Tablet", task = true, target = helper, replyTo = waiting.id)
            val sent = service.send(response.attempt(null), modern, waiting)
            assertEquals(modern, sent.isUser)
            assertTrue(sent.unread)
            assertNotEquals(first.id, sent.id)
            waitFor(first.id, Turn.State.Clarified)
            val result = waitFor(sent.id, Turn.State.Answered)
            assertTrue("12 checks" in result.answer && "assign" in result.answer)
            assertTrue(service.inbox(parent).any { it.id == result.id })
            val late = runCatching { service.send(response.copy(body = "Too late").attempt(null), modern) }
            assertEquals(Failure.Remote, (late.exceptionOrNull() as LinkException).failure)
            service.collect(result)
            assertFalse(service.inbox(parent).any { it.id == result.id })
            if (paused != null) {
                service.resume(paused)
                assertTrue("28 parsing" in waitFor(paused.id, Turn.State.Answered).answer)
                val running = follow("Wait to stop")
                service.cancel(running)
                waitFor(running.id, Turn.State.Cancelled)
            }
            val direct = service.start(
                AgentMessage(parent, "orbit", "Open a conversation", tab = modern).attempt(null), modern,
            )
            assertNotEquals(helper, direct)
            assertTrue((bridge.request(Request.text(parent)) as Reply.Text).text.isBlank())
        }
    }

    @Test fun dismissOnlyReviewedQuestionRevisionWithoutWritingToTerminal() = isolated {
        connect().use { bridge ->
            val sidebar = Inbox<Reply>(Inbox.UNLIMITED)
            bridge.subscribe(Request.sidebar()) { it.onSuccess(sidebar::trySend) }
            bridge.start()
            val service = Consultations(bridge::request)
            if (service.overview() == null) {
                // A closed optional substream on 0.10 must leave the link usable.
                assertTrue(bridge.ping() >= 0)
                return@use
            }
            val script = """
                printf '\033]7501;state=working:app=pi\007'
                "${'$'}MOONSHIP_EXE" signal open f1 2
                read -r _
                "${'$'}MOONSHIP_EXE" signal resolve f1 1
                exec cat
            """.trimIndent()
            val id = (bridge.request(Request.open(listOf("sh", "-c", script), home.path)) as Reply.Opened).id
            suspend fun questions(n: Int): Facts {
                while (true) {
                    val next = sidebar.receive()
                    if (next is Reply.Info && next.facts.id == id && next.facts.openAsyncQuestions == n) {
                        return next.facts
                    }
                }
            }
            val first = questions(2)
            assertEquals("working", first.status)
            assertTrue(first.needsAttention)
            bridge.write(id, byteArrayOf(10))
            val latest = questions(1)
            assertNotEquals(first.questionRevision, latest.questionRevision)
            assertTrue(runCatching { service.dismiss(first) }.exceptionOrNull() is LinkException)
            service.dismiss(latest)
            assertFalse(questions(0).needsAttention)
            assertTrue((bridge.request(Request.text(id)) as Reply.Text).text.isBlank())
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

    @Test fun documentsBindEveryOperationToTheTerminalCheckoutAndSavedBytes() = isolated {
        val repo = TestRepository(File(home, "Örnek proje"))
        val sub = File(repo.folder, "src")
        assertTrue(sub.mkdir())
        val file = repo.write("src/başlık.md", "\uFEFForbit\r\nlaunch\r\n")
        repo.write(".gitignore", "ignored\n")
        repo.commit("Baseline")
        repo.write(".env", "hidden")
        repo.write("ignored", "ignored")
        repo.write("binary", "A\u0000B")
        repo.write("mixed", "A\r\nB\n")
        repo.write("large", "y".repeat(ProjectDocuments.MAX_TEXT + 1))
        java.nio.file.Files.createSymbolicLink(File(repo.folder, "alias").toPath(), file.toPath())
        connect().use { bridge ->
            val events = Inbox<Reply>(Inbox.UNLIMITED)
            bridge.subscribe(Request.sidebar()) { it.onSuccess(events::trySend) }
            bridge.start()
            val id = (bridge.request(Request.open(listOf("cat"), sub.path)) as Reply.Opened).id
            while (true) {
                val info = (events.receive() as? Reply.Info)?.facts ?: continue
                if (info.id == id && info.folder == sub.path) break
            }
            val api = Project(id, sub.path, bridge::request).documents(bridge.greeting)
            val listing = runCatching { api.catalog() }
            val expected = System.getenv("MOONSHIP_TEST_DOCS")?.toBooleanStrictOrNull()
            if (expected != null) assertEquals(expected, listing.isSuccess)
            if (listing.isFailure) {
                assertEquals(DocumentIssue.Update, (listing.exceptionOrNull() as DocumentException).issue)
                assertTrue(bridge.ping() >= 0)
                assertTrue(bridge.write(id, "old-host\n".encodeToByteArray()))
                while ("old-host" !in (bridge.request(Request.text(id)) as Reply.Text).text) delay(10)
                bridge.request(Request.close(id, emptyList()))
                return@use
            }
            suspend fun expect(reason: DocumentIssue, attempt: suspend () -> Unit) {
                val error = runCatching { attempt() }.exceptionOrNull()
                assertEquals(reason, (error as? DocumentException)?.issue)
            }
            val swapped = Project(id, sub.path, bridge::request)
                .documents(bridge.greeting.copy(keeper = "replaced"))
            expect(DocumentIssue.Changed) { swapped.catalog() }
            val index = listing.getOrThrow()
            assertTrue(index.git)
            assertEquals(repo.folder.path, index.root)
            assertEquals(listOf(".gitignore", "alias", "binary", "large", "mixed", "src/başlık.md"), index.paths)
            expect(DocumentIssue.Changed) { Project(id, home.path, bridge::request).documents(bridge.greeting).catalog() }
            expect(DocumentIssue.Changed) { api.open(index, ".env") }
            expect(DocumentIssue.Changed) { api.open(index, "../other") }
            expect(DocumentIssue.Unsupported) { api.open(index, "binary") }
            expect(DocumentIssue.Unsupported) { api.open(index, "alias") }
            expect(DocumentIssue.Large) { api.open(index, "large") }
            expect(DocumentIssue.Mixed) { api.open(index, "mixed") }
            val old = api.open(index, "src/başlık.md")
            assertTrue(old.editable && old.crlf && old.matches(index))
            assertEquals("orbit\nlaunch\n", old.text)
            val bytes = "◐\n".repeat(88_000)
            val saved = api.save(old, bytes)
            assertEquals(bytes, saved.text)
            assertNotEquals(old.revision, saved.revision)
            assertEquals("\uFEFF" + bytes.replace("\n", "\r\n"), file.readText())
            expect(DocumentIssue.Conflict) { api.save(old, "older") }
            val unrelated = repo.write("other", "separate change")
            repo.git("add", unrelated.name)
            repo.git("commit", "-qm", "Advance same checkout")
            val latest = api.save(saved, "new\n")
            assertEquals("\uFEFFnew\r\n", file.readText())
            repo.git("switch", "-qc", "other")
            expect(DocumentIssue.Changed) { api.open(index, old.path) }
            expect(DocumentIssue.Changed) { api.save(latest, "wrong checkout") }
            assertNotEquals(index.project, api.catalog().project)
            assertEquals("\uFEFFnew\r\n", file.readText())
            repo.git("switch", "-q", "main")
            var attempts = 0
            val lost = Project(id, sub.path) { request ->
                attempts++
                bridge.request(request)
                throw LinkException(Failure.Ended)
            }.documents(bridge.greeting)
            val current = api.open(api.catalog(), old.path)
            expect(DocumentIssue.Unknown) { lost.save(current, "lost reply\n") }
            assertEquals(1, attempts)
            assertEquals("lost reply\n", api.check(current).text)
            assertTrue(bridge.ping() >= 0)
            assertTrue(bridge.write(id, "same-terminal\n".encodeToByteArray()))
            while ("same-terminal" !in (bridge.request(Request.text(id)) as Reply.Text).text) delay(10)
            bridge.request(Request.close(id, emptyList()))
        }
    }
}
