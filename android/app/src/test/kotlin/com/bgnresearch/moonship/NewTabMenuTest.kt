package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import com.bgnresearch.moonship.kit.MenuRow
import com.bgnresearch.moonship.kit.MenuRows
import java.util.Locale
import java.util.TimeZone
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The menu at a session's "+" and the sheet that asks first, without their pictures: who can be opened and in which order, what stands
 * under each, where the keys of a keyboard begin, and what a plan has left. */
class NewTabMenuTest {
    private val english = NewTabTest.english
    private val turkish = NewTabTest.turkish
    private val claude = AgentProfile("claude", "claude", "Claude Code")
    private val work = AgentProfile("claude@work", "claude", "Claude Code · Work", "Work")
    private val codex = AgentProfile("codex", "codex", "Codex")

    private val did = mutableListOf<String>()
    private fun menu(can: NewTabOffers, words: Words = english) = MenuRows(words).apply { newTabRows(can, { did += it.tag }) { did += it.name } }
    private fun tags(rows: MenuRows) = rows.groups.map { group -> group.rows.map(MenuRow::tag) }
    private fun first(rows: MenuRows) = rows.groups.flatMap { it.rows }.filter(MenuRow::first).map(MenuRow::tag)
    private fun offer(profile: AgentProfile, note: String? = null) = AgentOffer(profile.program, profile, note)

    @Test fun everyAccountStandsOnTopThenATerminalAndTheBrowserThenWhatAsksFirst() {
        val rows = menu(NewTabOffers(listOf(offer(claude, "Week 76% left"), offer(work, "Work · Used up until 17:40 → Codex"), offer(codex)), "claude@work", resumes = true))
        assertEquals(listOf(
            listOf("new-tab-profile-claude", "new-tab-profile-claude@work", "new-tab-profile-codex"),
            listOf("launch-shell", "launch-browser"),
            listOf("new-tab-with-options", "launch-resume"),
        ), tags(rows))
        // The agent by its name, the account and how its plan stands under it.
        val agents = rows.groups.first().rows
        assertEquals(listOf("Claude Code", "Claude Code", "Codex"), agents.map(MenuRow::words))
        assertEquals(listOf("Week 76% left", "Work · Used up until 17:40 → Codex", null), agents.map(MenuRow::note))
        assertTrue("each has its maker's mark", agents.all { it.mark != null })
        assertEquals(listOf("Terminal", "Browser", "Open with Options…", "Resume a Conversation…"), rows.groups.drop(1).flatMap { it.rows }.map(MenuRow::words))
        // A press opens it, whatever stands under it.
        for (row in rows.groups.flatMap { it.rows }) row.run()
        assertEquals(listOf("new-tab-profile-claude", "new-tab-profile-claude@work", "new-tab-profile-codex", "Terminal", "Browser", "Options", "Resume"), did)
        assertEquals(listOf("Terminal", "Tarayıcı", "Seçeneklerle Aç…", "Konuşmayı Sürdür…"),
            menu(NewTabOffers(listOf(offer(claude)), resumes = true), turkish).groups.drop(1).flatMap { it.rows }.map(MenuRow::words))
    }

    @Test fun aComputerOffersOnlyWhatItHas() {
        assertEquals("no agent", listOf(listOf("launch-shell", "launch-browser")), tags(menu(NewTabOffers())))
        assertEquals("no agent, with conversations of before", listOf(listOf("launch-shell", "launch-browser"), listOf("launch-resume")),
            tags(menu(NewTabOffers(resumes = true))))
        assertEquals("simulators and emulators, where it has any", listOf("launch-shell", "launch-browser", "launch-devices"), tags(menu(NewTabOffers(devices = true))).single())
        // One of before profiles knows its agents by their programs, and tells nothing of accounts and plans.
        val earlier = menu(NewTabOffers(listOf(AgentOffer(AgentProgram.Claude), AgentOffer(AgentProgram.Codex))))
        assertEquals(listOf(listOf("new-tab-agent-claude", "new-tab-agent-codex"), listOf("launch-shell", "launch-browser"), listOf("new-tab-with-options")), tags(earlier))
        assertEquals(listOf(null, null), earlier.groups.first().rows.map(MenuRow::note))
    }

    @Test fun aKeyboardBeginsAtWhatTheProjectWasLastStartedWith() {
        val agents = listOf(offer(claude), offer(work))
        assertEquals(listOf("new-tab-profile-claude@work"), first(menu(NewTabOffers(agents, "claude@work"))))
        assertEquals("a Terminal only", listOf("launch-shell"), first(menu(NewTabOffers(agents, ""))))
        // Nothing noted, or one that is not offered any more: the menu's own first row, as in every other.
        assertEquals(emptyList<String>(), first(menu(NewTabOffers(agents, null))))
        assertEquals(emptyList<String>(), first(menu(NewTabOffers(agents, "codex"))))
        assertEquals(emptyList<String>(), first(menu(NewTabOffers(listOf(AgentOffer(AgentProgram.Claude)), null))))
    }

    @Test fun theAccountAndItsPlanStandInOneLine() {
        assertEquals("Work · Week 24% left", offerNote("Work", "Week 24% left"))
        assertEquals("Week 24% left", offerNote("", "Week 24% left"))
        assertEquals("Work", offerNote("Work", null))
        assertNull(offerNote("", null))
    }

    // Thursday 17 December 2026, 15:00 in Istanbul.
    private val now = 1797508800L
    private fun clock(language: String) = PlanClock(now, TimeZone.getTimeZone("Europe/Istanbul"), Locale.forLanguageTag(language))
    private fun window(used: Double, resets: Long? = null, scope: String = "", kind: PlanWindow.Kind = PlanWindow.Kind.Week) = PlanWindow(kind, scope, used, resets, false)
    private fun reading(vararg windows: PlanWindow, show: Int? = 0) = PlanReading(windows = windows.toList(), show = show)
    private fun en(reading: PlanReading?, instead: String? = null) = PlanStanding.words(reading, instead, english, clock("en"))
    private fun tr(reading: PlanReading?, instead: String? = null) = PlanStanding.words(reading, instead, turkish, clock("tr"))

    @Test fun aPlansStandingIsSaidInAFewWordsInBothLanguages() {
        assertNull(en(null))
        assertEquals("Not signed in", en(PlanReading(problem = PlanReading.Problem.SignedOut)))
        assertEquals("Giriş yapılmadı", tr(PlanReading(problem = PlanReading.Problem.SignedOut)))
        assertNull("one that tells no limits", en(PlanReading(problem = PlanReading.Problem.Unsupported)))
        assertEquals("Week 24% left", en(reading(window(76.0))))
        assertEquals("Haftalık %24 kaldı", tr(reading(window(76.0))))
        // Used up: until when, by the clock alone, and who starts in its place.
        val evening = now + 2 * 3600 + 40 * 60
        assertEquals("Used up until 17:40", en(reading(window(100.0, evening))))
        assertEquals("17:40 olana kadar dolu", tr(reading(window(100.0, evening))))
        assertEquals("Used up until Sat 00:00 → Personal", en(reading(window(100.0, 1797627600L)), "Personal"))
        assertEquals("Cmt 00:00 olana kadar dolu → Personal", tr(reading(window(100.0, 1797627600L)), "Personal"))
        assertEquals("Used up → Codex", en(reading(window(100.0)), "Codex"))
        assertEquals("Doldu", tr(reading(window(100.0))))
        // Who would start in its place says nothing while it is not used up.
        assertEquals("Week 24% left", en(reading(window(76.0)), "Personal"))
    }

    @Test fun aPlanIsUsedUpWhereAWindowThatCountsIsEmptyUntilTheLastOfThemStartsAnew() {
        val soon = now + 600
        val later = now + 86_400
        assertNull(PlanStanding.usedUp(reading(window(99.0, later)), now))
        assertEquals(later, PlanStanding.usedUp(reading(window(100.0, later)), now))
        assertEquals("nobody says when", 0L, PlanStanding.usedUp(reading(window(100.0)), now))
        assertEquals("the last of two", later, PlanStanding.usedUp(reading(window(100.0, later), window(100.0, soon, kind = PlanWindow.Kind.FiveHours)), now))
        assertEquals("one that is not shown counts too, where it is for everything", soon,
            PlanStanding.usedUp(reading(window(40.0, later), window(100.0, soon, kind = PlanWindow.Kind.FiveHours)), now))
        // One of another model holds this profile's starts back only where it is the one that is shown for it.
        assertNull(PlanStanding.usedUp(reading(window(40.0, later), window(100.0, later, scope = "Fable")), now))
        assertEquals(later, PlanStanding.usedUp(reading(window(40.0, later), window(100.0, later, scope = "Fable"), show = 1), now))
        // It has started anew since it was read.
        assertNull(PlanStanding.usedUp(reading(window(100.0, now - 1)), now))
        assertNull(PlanStanding.usedUp(PlanReading(problem = PlanReading.Problem.SignedOut), now))
    }

    @Test fun theSheetSaysWhenAWindowStartsAnewOnlyWhereLittleIsLeftOfIt() {
        val evening = now + 2 * 3600 + 40 * 60
        assertEquals("62% left", windowLeft(window(38.0, evening), english, clock("en")))
        assertEquals("%62 kaldı", windowLeft(window(38.0, evening), turkish, clock("tr")))
        assertEquals("10% left · resets 17:40", windowLeft(window(90.0, evening), english, clock("en")))
        assertEquals("%10 kaldı · 17:40'ta sıfırlanır", windowLeft(window(90.0, evening), turkish, clock("tr")))
        assertEquals("used up · resets 17:40", windowLeft(window(100.0, evening), english, clock("en")))
        assertEquals("used up", windowLeft(window(100.0), english, clock("en")))
    }

    @Test fun aTabWithOptionsIsForTheOneThatWasChosenElseTheLastElseTheFirst() {
        val hidden = codex.copy(hidden = true)
        val all = listOf(claude, work, hidden)
        fun ids(chosen: String?) = tabAgents(all, emptyList(), chosen).map(TabAgent::id)
        assertEquals("one that is put away is not offered", listOf("claude", "claude@work"), ids(null))
        assertEquals("but stays while it is the chosen one", listOf("claude", "claude@work", "codex"), ids("codex"))
        val agents = tabAgents(all, emptyList(), null)
        assertEquals("claude@work", agents.shown("claude@work", "claude")?.id)
        assertEquals("claude@work", agents.shown(null, "claude@work")?.id)
        assertEquals("one that went", "claude@work", agents.shown("claude@gone", "claude@work")?.id)
        assertEquals("a Terminal only was started last", "claude", agents.shown(null, "")?.id)
        assertEquals("claude", agents.shown(null, null)?.id)
        assertNull(emptyList<TabAgent>().shown("claude", "claude"))
        // On a computer of before profiles the program is all there is to name.
        val earlier = tabAgents(null, listOf(AgentProgram.Claude, AgentProgram.Antigravity), null)
        assertEquals(listOf("claude", "agy"), earlier.map(TabAgent::id))
        assertEquals(listOf("Claude Code", "Antigravity"), earlier.map(TabAgent::title))
        assertTrue(earlier.all { it.profile == null })
    }
}
