package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.nio.file.attribute.PosixFilePermissions
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.random.Random

class FilesTest {
    private inline fun failure(expected: Failure, block: () -> Unit) {
        try {
            block()
            fail("Expected $expected")
        } catch (error: LinkException) {
            assertEquals(expected, error.failure)
        }
    }

    @Test fun rejectControlDirectionalAndTraversalNames() {
        for (bad in listOf("", "\u0000", "\r", "\n", ".", "..", "a/b", "a\u202ee", "a\u2068", "\ud800",
            "A".repeat(240), "ß".repeat(120))) assertFalse(Shell.validName(bad))
        assertTrue(Shell.validName("🌙 klasör 'dosya'"))
        assertEquals("'/a'\\''b $(uname)'", Shell.pathForPaste("/a'b $(uname)"))
        failure(Failure.Invalid) { Shell.pathForPaste("/foo\nrm") }
    }

    @Test fun shortReadsAndOutOfOrderRemainContiguousAndBounded() {
        val bytes = Random(42).nextBytes(2_738_463)
        for (seed in 0..7) {
            val random = Random(seed)
            val window = ReadWindow(bytes.size + seed * 90_000L)
            val pending = mutableListOf<ReadWindow.Span>()
            val output = ByteArrayOutputStream()
            while (true) {
                while (true) pending.add(window.next(pending.size) ?: break)
                assertTrue(pending.size <= if (window.received < 256 * 1024) 8 else 32)
                if (pending.isEmpty()) break
                val span = pending.removeAt(if (seed == 0) pending.lastIndex else random.nextInt(pending.size))
                val start = span.offset.toInt()
                val size = if (random.nextBoolean()) span.count else random.nextInt(1, span.count + 1)
                val payload = if (start >= bytes.size) null else bytes.copyOfRange(start, minOf(start + size, bytes.size))
                window.accept(span, payload, output)
            }
            window.finish()
            assertArrayEquals(bytes, output.toByteArray())
        }
    }

    @Test fun refusesExtraBytesInconsistentEofAndEmptyData() {
        val out = ByteArrayOutputStream()
        val zero = ReadWindow(0)
        failure(Failure.Overflow) { zero.accept(zero.next(0)!!, byteArrayOf(1), out) }
        val window = ReadWindow(96000)
        val first = window.next(0)!!
        val next = window.next(1)!!
        failure(Failure.Invalid) { window.accept(first, byteArrayOf(), out) }
        window.accept(next, byteArrayOf(1), out)
        failure(Failure.FileChanged) { window.accept(first, null, out) }
        failure(Failure.FileChanged) { window.finish() }
        failure(Failure.Overflow) { ReadWindow(Long.MAX_VALUE) }
    }

    @Test fun cancellationClosesBlockingRead() = runBlocking {
        val started = CompletableDeferred<Unit>()
        val released = CountDownLatch(1)
        val files = RemoteFiles("test") {
            object : BytePipe {
                override fun read(target: ByteArray, offset: Int, count: Int): Int {
                    started.complete(Unit)
                    assertTrue(released.await(5, TimeUnit.SECONDS))
                    return 0
                }
                override fun write(bytes: ByteArray, offset: Int, count: Int) {}
                override fun close() = released.countDown()
            }
        }
        val task = launch(Dispatchers.Default) { files.list() }
        withTimeout(2_000) {
            started.await()
            task.cancelAndJoin()
        }
        assertEquals(0, released.count)
    }

    private class LocalSftp(binary: File, home: File) : BytePipe {
        private val process = ProcessBuilder(binary.absolutePath, "-d", home.absolutePath).apply {
            directory(home)
            environment().clear()
            environment()["HOME"] = home.absolutePath
        }.start()

        override fun read(target: ByteArray, offset: Int, count: Int) =
            process.inputStream.read(target, offset, count).coerceAtLeast(0)

        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            process.outputStream.write(bytes, offset, count)
            process.outputStream.flush()
        }

        override fun close() {
            if (process.isAlive) {
                process.destroy()
                if (!process.waitFor(2, TimeUnit.SECONDS)) process.destroyForcibly()
            }
        }
    }

    private fun testServer(test: suspend (RemoteFiles, File) -> Unit) = runBlocking {
        val program = listOf("/usr/lib/ssh/sftp-server", "/usr/lib/openssh/sftp-server", "/usr/libexec/sftp-server")
            .map(::File).firstOrNull { it.canExecute() }
        assumeTrue("OpenSSH sftp-server required", program != null)
        val home = Files.createTempDirectory("moonship-sftp").toFile().canonicalFile
        try {
            test(RemoteFiles("ourAccount") { LocalSftp(program!!, home) }, home)
        } finally {
            home.deleteRecursively()
        }
    }

    @Test fun transferPipelineAndExclusiveCreateAgainstOpenSSH() = testServer { files, root ->
        assertEquals(root.path, files.list().path)
        val dir = files.makeFolder(root.path, "Klasör")
        assertTrue(files.list().files.single().directory)
        val source = Random(999).nextBytes(2_500_750)
        val progress = mutableListOf<Long>()
        val name = "Merhaba '🌛.txt"
        val path = files.upload(source.inputStream(), source.size.toLong(), name, dir) { progress.add(it) }
        assertEquals(source.size.toLong(), progress.last())
        assertTrue(progress.size >= 8)
        assertArrayEquals(source, File(path).readBytes())
        val file = files.list(dir).files.single()
        assertEquals(path, file.path)
        assertTrue(file.regular)
        assertEquals(source.size.toLong(), file.size)
        val out = ByteArrayOutputStream()
        files.download(file, out)
        assertArrayEquals(source, out.toByteArray())
        assertArrayEquals(source, files.preview(file))
        failure(Failure.Overflow) { files.preview(file, source.lastIndex) }
        failure(Failure.Overflow) { files.revision(path) }
        failure(Failure.Conflict) { files.upload("x".toByteArray(), name, dir) }
        failure(Failure.FileChanged) { files.upload("x".byteInputStream(), 3, "short", dir) }
        assertArrayEquals(source, File(path).readBytes())
        assertEquals(listOf(name), File(dir).list()!!.toList())
        val uploaded = files.upload(byteArrayOf(), "empty")
        assertTrue(uploaded.startsWith("$root/.moonship-uploads/"))
        assertEquals(0L, File(uploaded).length())
        assertTrue(files.revision(uploaded).bytes().isEmpty())
    }

    @Test fun atomicSavePreservesModeAndRejectsSameSizeSameTimeConflict() = testServer { files, root ->
        val file = File(root, "edit.ts")
        file.writeText("first")
        val perms = PosixFilePermissions.fromString("rwxr-x---")
        Files.setPosixFilePermissions(file.toPath(), perms)
        val rev = files.revision(file.path)
        rev.bytes().fill(8)
        assertEquals("first", rev.bytes().decodeToString())
        val time = file.lastModified()
        file.writeText("other")
        assertTrue(file.setLastModified(time))
        failure(Failure.FileChanged) { files.replace(rev, "updated".toByteArray()) }
        assertEquals("other", file.readText())
        assertEquals(listOf(file.name), root.list()!!.toList())
        val current = files.revision(file.path)
        assertNotEquals(current.digest, rev.digest)
        val foreign = RemoteFiles("notOurAccount") { throw AssertionError() }
        failure(Failure.Identity) { foreign.replace(current, "no".toByteArray()) }
        files.replace(current, "updated".toByteArray())
        assertEquals("updated", file.readText())
        assertEquals(perms, Files.getPosixFilePermissions(file.toPath()))
        Files.setPosixFilePermissions(file.toPath(), PosixFilePermissions.fromString("r--r-----"))
        failure(Failure.Denied) { files.replace(files.revision(file.path), byteArrayOf()) }
    }

    @Test fun refuseRedirectedStagingAndSymlinks() = testServer { files, root ->
        val file = File(root, "regular").also { it.writeText("hello") }
        val link = File(root, "link")
        Files.createSymbolicLink(link.toPath(), file.toPath())
        failure(Failure.CannotRead) { files.revision(link.path) }
        val info = files.list().files.single { it.link }
        failure(Failure.CannotRead) { files.preview(info) }
        Files.createSymbolicLink(File(root, ".moonship-uploads").toPath(), root.toPath())
        failure(Failure.Denied) { files.upload(byteArrayOf(1), "no") }
        assertEquals(3, root.list()!!.size)
    }
}
