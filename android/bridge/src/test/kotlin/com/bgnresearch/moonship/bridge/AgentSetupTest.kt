package com.bgnresearch.moonship.bridge

import java.nio.file.Files
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class AgentSetupTest {
    private val chosen = AgentProgram.Codex
    private val dry = "Nothing was changed: --dry-run tells what would be."
    private val plan = "codex\tskill\tto create\t/cache/project ' file\ncodex\thook\tto add\t/tmp/hook\n$dry\n"

    @Test fun statusChecksDuplicatesFoundFlagsAndDeclaredHookSupport() {
        val input = AgentProgram.entries.joinToString("\n") {
            "${it.command}\tfound\tskill\tcurrent\t/home/skill\n" +
                "${it.command}\tfound\thook\t${if (it.hook) "missing" else "unsupported"}\t-"
        }
        val parsed = AgentSetup.decodeStatus(input.toByteArray())
        assertEquals(4, parsed.size)
        assertEquals(2, parsed.count { it.hook == SetupState.Unsupported })
        for (bad in listOf(input + "\n" + input, input.replaceFirst("found", "not found"),
            input.replaceFirst("missing", "unsupported"), input.replaceFirst("current", "unknown"),
            input.substringBefore("pi\t"), input + "\u202E")) {
            assertThrows(LinkException::class.java) { AgentSetup.decodeStatus(bad.toByteArray()) }
        }
    }

    @Test fun setupUsesOnlyTypedParametersAndNeverReplaysEvenAfterTimeout() {
        val calls = mutableListOf<String>()
        val tool = AgentSetup { command ->
            calls.add(command)
            if (command.endsWith("--dry-run")) plan.toByteArray() else throw LinkException(Failure.Timeout)
        }
        val result = runBlocking { tool.preview(chosen, SetupAction.Setup) }
        var sent = false
        assertThrows(LinkException::class.java) { runBlocking { result.apply({ true }) { sent = true } } }
        assertTrue(sent)
        assertThrows(LinkException::class.java) { runBlocking { result.apply({ true }) } }
        assertEquals(3, calls.size)
        assertEquals(calls[0], calls[1])
        assertTrue(calls[0].endsWith(" skill setup --agent codex --dry-run"))
        assertTrue(calls[2].endsWith(" skill setup --agent codex"))
        assertFalse(calls.any { "/cache/project" in it || "/tmp/hook" in it || "--force" in it })
    }

    @Test fun previewRequiresMatchingProgramActionPathsAndTransport() {
        for (bad in listOf(plan.trim().removeSuffix(dry), plan.replace("codex", "pi"),
            plan.replace("to create", "to remove"), plan.replace("hook", "skill"), plan.replace("/tmp", "/tmp\u2069"))) {
            assertThrows(LinkException::class.java) {
                AgentSetup.decodePlan(bad.toByteArray(), chosen, SetupAction.Setup)
            }
        }
        for (changed in listOf(true, false)) {
            var count = 0
            val tool = AgentSetup {
                assertTrue(it.endsWith("--dry-run"))
                count++
                (if (count > 1 && changed) plan.replace("project", "second") else plan).toByteArray()
            }
            val preview = runBlocking { tool.preview(chosen, SetupAction.Setup) }
            val error = assertThrows(LinkException::class.java) {
                runBlocking { preview.apply({ changed || count == 1 }) { fail("unexpected write") } }
            }
            assertEquals(if (changed) Failure.Conflict else Failure.Offline, error.failure)
            assertEquals(2, count)
        }
    }

    @Test fun desktopSetupChangesOnlyTheDisposableHomeAndRemovesTheReviewedFiles() {
        val binary = System.getenv("MOONSHIP_TEST_BIN")
        assumeTrue(!binary.isNullOrBlank())
        val root = Files.createTempDirectory("setup-").toFile()
        try {
            val directory = root.absolutePath
            val tool = AgentSetup { command ->
                val args = command.substringAfterLast(" moonship ").split(' ')
                require(args.first() == "skill" && "--force" !in args)
                val process = ProcessBuilder(listOf(binary!!) + args).directory(root).apply {
                    environment().clear()
                    environment().putAll(mapOf("HOME" to directory, "PATH" to "/usr/bin:/bin", "LANG" to "C.UTF-8",
                        "MOONSHIP_RUNTIME_DIR" to "$directory/runtime", "MOONSHIP_SETTINGS" to "$directory/settings",
                        "MOONSHIP_RESTORE" to "$directory/state", "XDG_CONFIG_HOME" to "$directory/config"))
                }.start()
                val data = process.inputStream.readBytes()
                assertEquals(0, process.waitFor())
                data
            }
            runBlocking {
                for (program in AgentProgram.entries) {
                    val status = tool.status().single { it.program == program }
                    assertEquals(SetupState.Missing, status.skill)
                    val add = tool.preview(program, SetupAction.Setup)
                    assertTrue(add.modifies)
                    assertTrue(add.steps.all { it.path.startsWith("$directory/") })
                    assertEquals(status, tool.status().single { it.program == program })
                    add.apply({ true })
                    assertEquals(SetupState.Current, tool.status().single { it.program == program }.skill)
                    assertFalse(tool.preview(program, SetupAction.Setup).modifies)
                    tool.preview(program, SetupAction.Remove).apply({ true })
                    assertEquals(SetupState.Missing, tool.status().single { it.program == program }.skill)
                }
            }
        } finally { root.deleteRecursively() }
    }
}
