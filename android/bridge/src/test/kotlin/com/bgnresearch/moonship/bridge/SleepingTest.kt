package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a computer tells of agents asleep, and what it is asked. */
class SleepingTest {
    private fun facts(code: Int, status: String = "idle", kind: String = "", ended: Boolean = false, message: String = "") = (Reply.decode(Writer().apply {
        tag(14, 7)
        string("Fix the login"); string("claude"); flag(ended); int(code)
        string(status); string(kind); string("claude-code"); string(message); long(9)
        flag(false); string("/project"); string("")
    }.data()) as Reply.Info).facts

    @Test fun howAnAgentStandsWithSleepIsReadWhereAProgramThatRunsHasNoExitStatus() {
        val asleep = facts(2, "done", "The login is fixed.", message = "Asleep · Press Return to wake it")
        assertEquals(Sleep.Asleep, asleep.sleep)
        assertEquals("The login is fixed.", asleep.sleepSays)
        assertEquals("", asleep.kind)
        assertNull(asleep.exitStatus)
        // An answer nobody has read rings on.
        assertTrue(asleep.needsAttention)
        assertEquals(listOf(Sleep.Can, Sleep.Asleep, Sleep.Waking, Sleep.NotWoken, Sleep.NotNow), (1..5).map { facts(it).sleep })
        assertEquals(listOf(false, true, true, true, false), (1..5).map { facts(it).sleep.off })
        assertEquals("Its folder is no longer there.", facts(4, "error", "Its folder is no longer there.").sleepSays)
    }

    @Test fun aQuestionKeepsItsKindAndSaysItselfWhyItsAgentCannotSleep() {
        val asks = facts(5, "blocked", "permission")
        assertEquals("permission", asks.kind)
        assertEquals(Sleep.NotNow, asks.sleep)
        assertEquals("Asks You", asks.sleepSays)
    }

    @Test fun aComputerThatPutsNoneToSleepAndAnEndedProgramReadAsBefore() {
        val before = facts(0, "blocked", "permission")
        assertEquals(Sleep.None, before.sleep)
        assertEquals("permission", before.kind)
        assertEquals("", before.sleepSays)
        val ended = facts(2, "", "", ended = true)
        assertEquals(Sleep.None, ended.sleep)
        assertEquals(2, ended.exitStatus)
    }

    /** What stands in the place of the kind is no kind either where a later computer tells a state this phone has no word for. */
    @Test fun aStateOfALaterComputerIsNoneAndNoKind() {
        val later = facts(9, "working", "Dreams of electric sheep")
        assertEquals(Sleep.None, later.sleep)
        assertEquals("", later.kind)
    }

    @Test fun whatCameOfASleepIsReadForEachAgent() = runBlocking {
        var asked = byteArrayOf()
        val told = ProjectDirectory {
            asked = it.frame
            Reply.Text("""{"slept":[{"id":7,"freed":671088640}],"asks":[{"id":9,"lost":[{"kind":"typed","names":[]},
                {"kind":"runs","names":["npm"],"count":1},{"kind":"runs","names":[],"count":2},{"kind":"words","names":["--beta","x"]},
                {"kind":"moon","names":[]}]}],"stays":[{"id":11,"why":"Working"}]}""")
        }.sleep(listOf(7, 9, 11))
        assertEquals("sleep\u00007,9,11", words(asked))
        assertEquals(mapOf(7 to 671_088_640L), told.slept)
        // One it cannot name is left out, and the agent stays awake all the same.
        assertEquals(mapOf(9 to listOf(Lost(Lost.Kind.Typed), Lost(Lost.Kind.Runs, listOf("npm"), 1), Lost(Lost.Kind.Runs, count = 2),
            Lost(Lost.Kind.Words, listOf("--beta", "x")))), told.asks)
        assertEquals(mapOf(11 to "Working"), told.stays)
    }

    @Test fun whatThePersonWasToldOfIsSaidWithTheRequest() = runBlocking {
        var asked = byteArrayOf()
        ProjectDirectory { asked = it.frame; Reply.Text("""{"slept":[],"asks":[],"stays":[]}""") }.sleep(listOf(9), setOf(Lost.Kind.Unseen, Lost.Kind.Typed))
        assertEquals("sleep\u00009\u0000knowing\u0000typed,unseen", words(asked))
        ProjectDirectory { asked = it.frame; Reply.Text("""{"waking":[7,9]}""") }.wake(listOf(7, 9))
        assertEquals("wake\u00007,9", words(asked))
        assertThrows(LinkException::class.java) { runBlocking { ProjectDirectory { error("Nothing is asked for nobody.") }.wake(emptyList()) } }
        Unit
    }

    /** The computer keeps the conversation of each first and answers within two and a half minutes, however many they are; no request
     * of it is sent twice by itself. */
    @Test fun aSleepHasTheTimeItsAgentsNeed() {
        val sleep = Request.projects(arrayOf("sleep", "7"))
        assertTrue(sleep.timeout > 150_000L)
        assertEquals(20_000L, Request.projects(arrayOf("wake", "7")).timeout)
        assertTrue(sleep.blocksRecovery)
        assertFalse(Request.projects(arrayOf("list")).blocksRecovery)
    }

    /** The words of a request, one after another. */
    private fun words(frame: ByteArray) = with(Reader(frame.copyOfRange(4, frame.size))) {
        assertEquals(56, byte())
        List(int()) { blob().decodeToString() }.joinToString("\u0000")
    }
}
