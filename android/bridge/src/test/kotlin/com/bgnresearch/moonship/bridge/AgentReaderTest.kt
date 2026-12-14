package com.bgnresearch.moonship.bridge

import java.io.File
import java.nio.file.Files
import org.junit.Assert.*
import org.junit.Test

class AgentReaderTest {
    private val key = "3".repeat(64)
    private val id = "83118f20-dd6f-41e1-8729-cda0cee33333"
    private val row = """{"id":"$key","project":"Atlas","title":"Layout","modified":1797011000}"""
    private val snapshot = """{"key":"$key","session":"$id","folder":"/home/Atlas","partial":false,
        "messages":[{"role":"user","text":"test"}]}"""
    private val chat = SavedChat.decodeList("[$row]".toByteArray(), AgentProgram.Codex).single()

    @Test fun opaqueSessionIdentityAndFolderMustMatchTheReviewedProjection() {
        for (bad in listOf("[$row,$row]", "[$row]".replace("Atlas", "..\u2067"), "[$row]".replace(key, "name"),
            "[$row]".replace("1797011000", "\"1797011000\""))) {
            assertThrows(LinkException::class.java) { SavedChat.decodeList(bad.toByteArray(), AgentProgram.Codex) }
        }
        for (bad in listOf(snapshot.replace(key, "0".repeat(64)), snapshot.replace(id, "sh -c false"),
            snapshot.replace("/home/", "/home/../"), snapshot.replace("Atlas", "Other"),
            snapshot.replace("user", "tool"), snapshot.replace("test", "x".repeat(32_769)),
            snapshot.replace("false", "\"false\""), snapshot.replace("/home", "relative"))) {
            assertThrows(LinkException::class.java) { chat.decode(bad.toByteArray()) }
        }
        val transcript = chat.decode(snapshot.toByteArray())
        val verify = """["$key","$id","/home/Atlas"]"""
        assertThrows(LinkException::class.java) { chat.verified(transcript, verify.replace("Atlas", "Other").toByteArray()) }
        assertArrayEquals(Request.open(listOf("codex", "resume", id), "/home/Atlas").frame,
            chat.verified(transcript, verify.toByteArray()).frame)
        assertThrows(LinkException::class.java) {
            SavedChat.command(AgentProgram.Pi, "bad-id", SavedChat.Action.Follow)
        }
    }

    @Test fun numericReportRejectsNegativeCountsOversizedCachesAndInvalidQuotas() {
        val sample = """{"samples":[{"time":1797011000,"input":8,"cached":6,"output":22}],
            "windows":[{"time":1797011000,"minutes":300,"percent":3.2,"reset":null}]}"""
        assertEquals(30L, UsageReport.decode(sample.toByteArray()).samples.single().total)
        for (bad in listOf(sample.replace(":6", ":9"), sample.replace(":22", ":-22"), sample.replace("3.2", "103.4"),
            sample.replace(":300", ":0"), sample.replace(":8", ":8.5"), sample.replace("null", "100"))) {
            assertThrows(LinkException::class.java) { UsageReport.decode(bad.toByteArray()) }
        }
        assertThrows(LinkException::class.java) { UsageReport.command(AgentProgram.OpenCode) }
    }

    @Test fun frameLimitAppliesAcrossArbitrarilySplitReadsAndStopsAtCompleteRows() {
        fun input(value: String, chunk: Int): TranscriptStream {
            val stream = value.byteInputStream()
            return TranscriptStream(object : BytePipe {
                override fun read(target: ByteArray, offset: Int, count: Int) =
                    maxOf(0, stream.read(target, offset, minOf(count, chunk)))
                override fun write(bytes: ByteArray, offset: Int, count: Int) = error("no writes")
                override fun close() = stream.close()
            })
        }
        for (chunk in listOf(1, 7, 65_536)) {
            val stream = input("🪐\nnext\n", chunk)
            assertEquals("🪐", stream.next()!!.utf8Strict())
            assertEquals("next", stream.next()!!.utf8Strict())
            assertNull(stream.next())
        }
        assertThrows(LinkException::class.java) { input("unterminated", 8).next() }
        val error = assertThrows(LinkException::class.java) { input("x".repeat(524_289) + "\n", 8000).next() }
        assertEquals(Failure.Overflow, error.failure)
    }

    private fun fixture(legacy: Boolean, test: (File, (String) -> ByteArray) -> Unit) {
        val home = Files.createTempDirectory("agents-").toFile()
        try {
            File(home, ".moonship-android-fixture").createNewFile()
            val script = File("../tools/agent-history.py").canonicalFile
            val seed = ProcessBuilder("python3", "-I", "-S", script.path, home.path, if (legacy) "legacy" else "v2").start()
            assertEquals(0, seed.waitFor())
            test(home) { command ->
                val process = ProcessBuilder("/bin/sh", "-c", command).directory(home).apply {
                    environment().clear()
                    environment().putAll(mapOf("HOME" to home.path, "PATH" to "/usr/local/bin:/usr/bin:/bin", "LANG" to "C.UTF-8"))
                }.start()
                process.outputStream.close()
                val bytes = process.inputStream.readBytes()
                assertEquals(0, process.waitFor())
                assertFalse("OMIT_THIS_PRIVATE_DIAGNOSTIC" in bytes.utf8Strict())
                bytes
            }
        } finally { home.deleteRecursively() }
    }

    @Test fun sharedReadersFilterDiagnosticsToolCallsAndInactiveBranchesForEveryProvider() {
        for (legacy in listOf(false, true)) fixture(legacy) { _, run ->
            val programs = if (legacy) listOf(AgentProgram.OpenCode) else AgentProgram.entries
            for (program in programs) {
                val list = run(SavedChat.command(program, "", SavedChat.Action.List))
                val item = SavedChat.decodeList(list, program).single()
                assertEquals("Review the night layout", item.title)
                val read = item.decode(run(SavedChat.command(program, item.key, SavedChat.Action.Read)))
                assertEquals("/home/guest/Atlas", read.folder)
                assertFalse(read.partial)
                assertEquals(listOf(MessageRole.User, MessageRole.Assistant), read.messages.map { it.role })
                val verification = run(SavedChat.command(program, item.key, SavedChat.Action.Verify))
                val request = item.verified(read, verification)
                assertArrayEquals(Request.open(program.resume(read.session), read.folder).frame, request.frame)
            }
        }
    }

    @Test fun usageProjectionNeverReturnsMessagesNamesOrSessionIdentifiers() = fixture(false) { _, run ->
        for (program in listOf(AgentProgram.Codex, AgentProgram.Claude)) {
            val bytes = run(UsageReport.command(program))
            for (secret in listOf("Atlas", "layout", "Review", "user", ".jsonl", "Approved", "session", id)) {
                assertFalse(secret in bytes.utf8Strict())
            }
            val report = UsageReport.decode(bytes)
            if (program == AgentProgram.Claude) {
                assertEquals(1_042L, report.samples.single().input)
                assertTrue(report.windows.isEmpty())
            } else {
                assertEquals(12, report.samples.size)
                assertEquals(3_140L, report.samples.last().input)
                assertEquals(listOf(17.5, 53.2), report.windows.map { it.percent })
            }
        }
    }
}
