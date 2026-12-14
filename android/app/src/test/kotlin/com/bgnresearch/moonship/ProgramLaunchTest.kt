package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.LinkException
import org.junit.Assert.*
import org.junit.Test

class ProgramLaunchTest {
    private val blank = ProgramLaunch("", "/work", helper = true, installed = false)

    @Test fun workingFolderNeverBecomesPartOfTheShellCommand() {
        assertTrue(blank.valid)
        assertTrue(blank.arguments.isEmpty())
        val script = "printf '%s\\n' 'ş'\nexec /bin/sh"
        val value = blank.copy(command = script, folder = "/Work/Alan 'One' $(ignored)")
        assertTrue(value.valid)
        assertEquals(listOf("/bin/sh", "-lc", script), value.arguments)
        assertFalse(value.toString().contains(script))
        assertFalse(value.toString().contains("Alan"))
        assertEquals(listOf("codex"), value.copy(command = "codex", installed = true).arguments)
        assertFalse(value.copy(helper = false).arguments.contains(value.folder))
    }

    @Test fun invalidCommandsAndRelativeFoldersNeverReachTheTransport() {
        assertTrue(blank.copy(command = "ş".repeat(32768)).valid)
        assertTrue(blank.copy(folder = "").valid)
        for (text in listOf(" ", "\u0000", "\r", "bad\uD83D", "ş".repeat(32769))) {
            val value = blank.copy(command = text)
            assertFalse(value.valid)
            assertThrows(LinkException::class.java) { value.request(7) }
        }
        for (folder in listOf("workspace", "~/", "./", "/bad\n", "/bad\uDE30", "/" + "ş".repeat(2048))) {
            val value = blank.copy(folder = folder)
            assertFalse(value.valid)
            assertThrows(LinkException::class.java) { value.request(7) }
        }
    }
}
