package com.bgnresearch.moonship.bridge

import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ProjectDocumentsTest {
    private val greeting = Greeting("installation", "keeper")
    private val key = ByteArray(32) { 0x21 }
    private val version = ByteArray(32) { 0x40 }
    private val folder = "/work/src"
    private val file = "dir/başlık"
    private val original = "Merhaba\n"

    private fun frame(fill: Writer.() -> Unit): Reply.Project = Reply.Project(Writer().apply(fill).data())

    private fun listing(
        paths: List<String> = listOf(file),
        root: String = "/work",
        git: Boolean = true,
        project: ByteArray = key,
    ) = frame {
        byte(1)
        string(root)
        blob(project)
        flag(git)
        int(paths.size)
        paths.forEach { string(it) }
    }

    private fun document(
        name: String = file, text: String = original, revision: ByteArray = version, flags: Int = 3,
    ) = frame {
        byte(2)
        string(name)
        blob(revision)
        int(flags)
        string(text)
    }

    private fun failure(code: Int, trailing: Boolean = false) = frame {
        tag(0, code)
        if (trailing) byte(1)
    }

    private fun api(send: suspend (Request) -> Reply) = Project(73, folder, send).documents(greeting)
    private suspend fun expected(issue: DocumentIssue, run: suspend () -> Any) {
        val error = runCatching { run() }.exceptionOrNull()
        assertEquals(issue, (error as? DocumentException)?.issue)
    }

    @Test fun commandIncludesFolderHashProjectNameRevisionAndEntireUtf8Draft() = runBlocking {
        var step = 0
        val changed = "\t🪐 İkinci sürüm\n"
        val api = api { request ->
            assertEquals(40_000, request.timeout)
            assertTrue(request.blocksRecovery && request.blocksUpgrade)
            val reader = Reader(request.frame)
            assertEquals(request.frame.size - 4, reader.int())
            assertEquals(47, reader.byte())
            assertEquals(73, reader.id())
            assertArrayEquals(folder.encodeToByteArray().sha256(), reader.blob())
            assertEquals(step, reader.int())
            if (step > 0) {
                assertEquals(ProjectDocuments.MAX_TEXT + 8192, request.projectLimit)
                assertArrayEquals(key, reader.blob())
                assertEquals(file, reader.string())
            } else assertEquals(8 * MIB + 400_000 + 8192, request.projectLimit)
            if (step == 2) {
                assertArrayEquals(version, reader.blob())
                assertEquals(changed, reader.string())
            }
            reader.finish()
            when (step++) {
                0 -> listing()
                1 -> document()
                else -> document(text = changed, revision = key)
            }
        }
        val catalog = api.catalog()
        val open = api.open(catalog, file)
        assertTrue(open.matches(catalog) && open.crlf && open.editable)
        assertEquals(original, open.text)
        val saved = api.save(open, changed)
        assertEquals(changed, saved.text)
        assertNotEquals(open.revision, saved.revision)
        assertEquals(3, step)
    }

    @Test fun filenamesAreSortedInUtf8AndHiddenFilesAreFiltered() = runBlocking {
        val names = listOf(".env.example", ".github/workflows/verify.yml", ".gitignore", "File", "a/İ", "e\u0301", "é", "\uE000", "🪐")
        val result = api { listing(names) }.catalog()
        assertEquals(names, result.paths)
        for (name in names) assertTrue(name in result)
        assertFalse("E\u0301" in result)
        for (path in listOf(".env", ".git/config", "secrets/.env", "dir/..", "/x", "a/", "a//b",
                "\u202e.txt", "x\u2069", "\u0000", "\u009f", "a\t", "x".repeat(4097))) {
            expected(DocumentIssue.Update) { api { listing(listOf(path)) }.catalog() }
        }
        for (bad in listOf(
            listing(listOf("a", "a")), listing(listOf("z", "a")), listing(listOf("a", "")),
            listing(listOf(".github"), folder, git = false), listing(root = folder, git = false),
            listing(root = "/wo"), listing(root = "/work/../work"), listing(root = "work"),
            listing(root = "/work\u0000"), listing(root = "/work/\n"), listing(project = key.copyOf(31)),
            listing(project = key.copyOf(33)), document(),
            frame { byte(1); string("/"); blob(key); flag(true); int(100001) },
            frame { byte(1); string("/"); blob(key); flag(true); int(1); blob(byteArrayOf(-128)) },
        )) expected(DocumentIssue.Update) { api { bad }.catalog() }
        val flat = api { listing(listOf("visible"), folder, git = false) }.catalog()
        assertFalse(flat.git)
        assertEquals(listOf("visible"), flat.paths)
    }

    @Test fun catalogMayExceedSixMiBWithoutRaisingLimitsForReviewOrWorkspaces() = runBlocking {
        val paths = List(2_030) { it.toString().padStart(6, '0') + "x".repeat(3100) }
        val large = listing(paths)
        assertTrue(large.data.size > 6 * MIB)
        assertEquals(paths, api { large }.catalog().paths)
        assertEquals(6 * MIB, Request.command(45).projectLimit)
        assertEquals(6 * MIB, Request.command(46).projectLimit)
        assertNull(Request.sidebar().projectLimit)
    }

    @Test fun changingTargetsInvalidNamesProtectedFilesAndUnsafeEditsNeverRequestASave() = runBlocking {
        val index = api { listing() }.catalog()
        val readonly = api { document(flags = 2) }.open(index, file)
        val source = api { document() }.open(index, file)
        var sent = 0
        val never: suspend (Request) -> Reply = { sent++; document() }
        val same = api(never)
        for (foreign in listOf(greeting.copy(keeper = "new"), greeting.copy(installation = "another"))) {
            val other = Project(73, folder, never).documents(foreign)
            expected(DocumentIssue.Changed) { other.open(index, file) }
            expected(DocumentIssue.Changed) { other.check(source) }
            expected(DocumentIssue.Changed) { other.save(source, "edit") }
        }
        for (other in listOf(Project(74, folder, never).documents(greeting), Project(73, "/work", never).documents(greeting))) {
            expected(DocumentIssue.Changed) { other.open(index, file) }
            expected(DocumentIssue.Changed) { other.save(source, "new") }
        }
        expected(DocumentIssue.Changed) { same.open(index, "dir/Başlık") }
        expected(DocumentIssue.Protected) { same.save(readonly, "edit") }
        for (unsafe in listOf("\r", "\r\n", "\u0000", "\u001b", "\ud800", "\udfff", "\u0081")) {
            expected(DocumentIssue.Unsupported) { same.save(source, unsafe) }
        }
        expected(DocumentIssue.Large) { same.save(source, "ü".repeat(262_145)) }
        expected(DocumentIssue.Large) { same.save(source, "\n".repeat(262_145)) }
        assertNull(ProjectDocuments.check("\n".repeat(262_144), crlf = true))
        assertNull(ProjectDocuments.check("ü".repeat(262_144), crlf = false))
        assertEquals(0, sent)
    }

    @Test fun ambiguousSaveNeverLooksSuccessfulOrRetriesAndCancellationPropagates() = runBlocking {
        val catalog = api { listing() }.catalog()
        val file = api { document() }.open(catalog, file)
        val changed = "new"
        for (reply in listOf(
            Reply.Done, failure(0, true), failure(12), failure(-1), listing(), document(),
            document("other", changed), document(text = changed, revision = byteArrayOf()),
            document(text = changed, flags = 4),
            Reply.Project(document(text = changed).data + 0.toByte()),
            Reply.Project(byteArrayOf()), Reply.Project(byteArrayOf(0, 1)),
        )) {
            var count = 0
            expected(DocumentIssue.Unknown) { api { count++; reply }.save(file, changed) }
            assertEquals(1, count)
        }
        for (failure in listOf(IOException(), LinkException(Failure.Ended), LinkException(Failure.Timeout))) {
            var count = 0
            expected(DocumentIssue.Unknown) { api { count++; throw failure }.save(file, changed) }
            assertEquals(1, count)
        }
        val cancelled = runCatching { api { throw CancellationException() }.save(file, changed) }.exceptionOrNull()
        assertTrue(cancelled is CancellationException)
        assertEquals(original, file.text)
    }

    @Test fun allKnownFailuresAreDistinctAndInvalidDocumentsAreRejected() = runBlocking {
        val index = api { listing() }.catalog()
        val source = api { document() }.open(index, file)
        for ((code, reason) in DocumentIssue.entries.withIndex()) {
            expected(reason) { api { failure(code) }.catalog() }
            expected(reason) { api { failure(code) }.save(source, "updated") }
        }
        for (bad in listOf(
            listing(), document(name = "dir/someone-else"), document(revision = key.copyOf(33)),
            document(text = "A\u0000B"), document(text = "\r\n"), document(flags = 8),
            document(text = "a".repeat(ProjectDocuments.MAX_TEXT + 1)),
            frame { byte(2); string(file); blob(key); int(1); blob(byteArrayOf(-1)) },
        )) expected(DocumentIssue.Update) { api { bad }.open(index, file) }
    }
}
