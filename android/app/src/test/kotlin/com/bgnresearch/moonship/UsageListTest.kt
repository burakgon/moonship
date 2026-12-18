package com.bgnresearch.moonship

import com.bgnresearch.moonship.NewTabTest.Companion.english
import com.bgnresearch.moonship.NewTabTest.Companion.turkish
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class UsageListTest {
    private fun week(used: Double, read: Long? = null) =
        PlanReading("Pro", listOf(PlanWindow(PlanWindow.Kind.Week, "", used, 100, false)), show = 0, read = read)

    private val profiles = listOf(
        AgentProfile("claude", "claude", "Claude Code"),
        AgentProfile("claude@two", "claude", "Claude Code · Two", "Two", usageOf = "claude@work"),
        AgentProfile("claude@work", "claude", "Claude Code · Work", "Work"),
        AgentProfile("codex", "codex", "Codex"),
        AgentProfile("agy@two", "agy", "Antigravity · Two", "Two", usageOf = "agy"),
        AgentProfile("agy", "agy", "Antigravity"),
        AgentProfile("pi", "pi", "Pi"),
    )

    /** Plans by reading, as the computer keeps them. */
    private val plans = mapOf(
        "claude" to week(76.0, read = 50),
        "claude@work" to week(19.0, read = 40),
        "codex" to week(100.0, read = 60),
        "agy" to PlanReading(problem = PlanReading.Problem.SignedOut),
        "pi" to PlanReading(problem = PlanReading.Problem.Unsupported),
    )

    @Test fun profilesThatAreOneReadingAreShownOnceByTheProfileTheOthersReadAs() {
        assertEquals(listOf("claude", "claude@work", "codex", "agy", "pi"), UsageList.readings(profiles).map { it.id })
        assertEquals(listOf("claude", "claude@work", "codex"), UsageList.shown(profiles, plans).map { it.id })
    }

    @Test fun theHeadingRingsTheFirstFourReadingsWithWindowsAndNoneWithAProblem() {
        assertEquals(listOf("claude", "claude@work", "codex"), UsageList.rings(profiles, plans).map { it.id })
        val many = (1..6).map { AgentProfile("claude@p$it", "claude", "Claude Code · P$it", "P$it") }
        assertEquals(4, UsageList.rings(many, many.associate { it.id to week(10.0) }).size)
        assertEquals(emptyList<AgentProfile>(), UsageList.rings(profiles, emptyMap()))
    }

    @Test fun theLeftOutSayWhyInOneQuietSentence() {
        assertEquals("Antigravity is not signed in. Pi runs on its own key.", UsageList.leftOut(profiles, plans, english))
        assertEquals("", UsageList.leftOut(profiles.take(4), plans, english))
        assertEquals("Antigravity için giriş yapılmadı.", UsageList.leftOut(profiles.take(6), plans, turkish))
    }

    @Test fun theSheetSaysTheAgeOfTheOldestReadingShown() {
        assertEquals(40L, UsageList.read(UsageList.shown(profiles, plans), plans))
        assertNull(UsageList.read(emptyList(), plans))
    }
}
