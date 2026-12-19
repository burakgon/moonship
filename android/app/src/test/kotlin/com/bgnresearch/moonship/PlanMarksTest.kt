package com.bgnresearch.moonship

import com.bgnresearch.moonship.NewTabTest.Companion.english
import com.bgnresearch.moonship.NewTabTest.Companion.turkish
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import java.util.Locale
import java.util.TimeZone
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The marks of 0.27: the ring and its percentage beside a profile, a limit's row with its bar, tick and time, how old a
 * reading is, and a meter's name. */
class PlanMarksTest {
    private val zone = TimeZone.getTimeZone("Europe/Istanbul")
    private val tr = Locale.forLanguageTag("tr")

    private fun reading(kind: String, scope: String, used: Double) = PlanReading.of(
        """{"read":1,"plan":"Max","windows":[{"kind":"$kind","scope":"$scope","used":$used,"resets":null}],"show":0}""")!!

    private fun line(window: PlanWindow, words: Words, now: Long = 1, locale: Locale = Locale.ENGLISH) =
        LimitLine.of(window, now, words, zone, locale)

    /** Every line of 0.25's table of words: the ring's share and ink, and the limit's row in both languages, in the same ink. */
    @Test fun aRingAndALimitsRowSayWhatIsLeftInTheInkOfTheWords() {
        data class Case(val kind: String, val scope: String, val used: Double, val left: Int, val ink: PlanInk, val name: String,
            val words: String, val ad: String, val kelime: String)
        for (case in listOf(
            Case("week", "", 76.0, 24, PlanInk.Waiting, "Week", "24% left", "Haftalık", "%24 kaldı"),
            Case("week", "Fable", 86.0, 14, PlanInk.Waiting, "Fable week", "14% left", "Fable haftalık", "%14 kaldı"),
            Case("five_hours", "", 3.0, 97, PlanInk.Second, "5 hours", "97% left", "5 saatlik", "%97 kaldı"),
            Case("month", "", 40.0, 60, PlanInk.Second, "Month", "60% left", "Aylık", "%60 kaldı"),
            Case("other", "Fable", 40.0, 60, PlanInk.Second, "Fable", "60% left", "Fable", "%60 kaldı"),
            Case("other", "", 40.0, 60, PlanInk.Second, "Plan", "60% left", "Plan", "%60 kaldı"),
            Case("week", "", 100.0, 0, PlanInk.Failed, "Week", "used up", "Haftalık", "bitti"),
            Case("week", "", 75.5, 24, PlanInk.Waiting, "Week", "24% left", "Haftalık", "%24 kaldı"),
            Case("week", "", 75.0, 25, PlanInk.Second, "Week", "25% left", "Haftalık", "%25 kaldı"),
        )) {
            val told = reading(case.kind, case.scope, case.used)
            assertEquals("${case.kind} ${case.used}", PlanLeft.Share(case.left, case.ink), PlanLeft.of(told, AgentProgram.Claude, false, english))
            // The ink of 0.25's words for the same reading.
            assertEquals(case.ink, PlanWords.row(told, english)!!.second)
            val row = line(told.windows[0], english)
            assertEquals(listOf(case.name, case.words), listOf(row.name, row.left))
            assertEquals(case.ink, row.ink)
            assertEquals(case.left / 100f, row.share, 0.0001f)
            val satır = line(told.windows[0], turkish, locale = tr)
            assertEquals(listOf(case.ad, case.kelime), listOf(satır.name, satır.left))
        }
        assertEquals(.24f, PlanLeft.Share(24, PlanInk.Waiting).share!!, 0.0001f)
        assertEquals(0f, PlanLeft.Share(0, PlanInk.Failed).share!!, 0.0001f)
        assertNull(PlanLeft.Asking.share)
    }

    @Test fun aProfileWithAProblemSaysItShortOrNothingAndOneAskedShowsTheTrack() {
        val out = PlanReading.of("""{"read":1,"problem":"signed out","why":""}""")
        assertEquals(PlanLeft.Said("Sign in"), PlanLeft.of(out, AgentProgram.Claude, false, english))
        assertEquals(PlanLeft.Said("Giriş yap"), PlanLeft.of(out, AgentProgram.Antigravity, true, turkish))
        // Pi and OpenCode run on a key of their own; another agent that tells none says nothing.
        val none = PlanReading.of("""{"read":1,"problem":"unsupported","why":""}""")
        assertEquals(PlanLeft.Said("Its own key"), PlanLeft.of(none, AgentProgram.Pi, false, english))
        assertEquals(PlanLeft.Said("Kendi anahtarı"), PlanLeft.of(none, AgentProgram.OpenCode, false, turkish))
        assertEquals(PlanLeft.None, PlanLeft.of(none, AgentProgram.Claude, false, english))
        assertEquals(PlanLeft.None, PlanLeft.of(PlanReading.of("""{"read":1,"problem":"failed","why":"x"}"""), AgentProgram.Claude, false, english))
        // Asked for the first time: the track alone; asked again, the last reading stands.
        assertEquals(PlanLeft.Asking, PlanLeft.of(null, AgentProgram.Claude, true, english))
        assertEquals(PlanLeft.None, PlanLeft.of(null, AgentProgram.Claude, false, english))
        assertEquals(PlanLeft.Share(81, PlanInk.Second), PlanLeft.of(reading("week", "", 19.0), AgentProgram.Claude, true, english))
        // A reading with no window to show: nothing.
        assertEquals(PlanLeft.None, PlanLeft.of(PlanReading.of("""{"read":1,"windows":[]}"""), AgentProgram.Codex, false, english))
        // The sentences where the windows would stand.
        assertEquals("Signed out on this computer. Start it in a Terminal to sign in.", PlanProblem.sentence(out, AgentProgram.Claude, english))
        assertEquals("Pi runs on its own key.", PlanProblem.sentence(none, AgentProgram.Pi, english))
        assertEquals("Pi kendi anahtarıyla çalışır.", PlanProblem.sentence(none, AgentProgram.Pi, turkish))
        assertNull(PlanProblem.sentence(none, AgentProgram.Claude, english))
        assertNull(PlanProblem.sentence(null, AgentProgram.Claude, english))
        assertEquals("Max plan", PlanProblem.heading("Max", english))
        assertEquals("Max planı", PlanProblem.heading("Max", turkish))
        assertEquals("Plan", PlanProblem.heading("", english))
    }

    /** The tick stands where the share left would be at even use: the time left of the window over its length, for five hours
     * and a week alone. */
    @Test fun theTickStandsWhereEvenUseWouldBe() {
        val now = 1_797_577_200L
        fun at(kind: PlanWindow.Kind, resets: Long?) = LimitLine.pace(PlanWindow(kind, "", 10.0, resets, false), now)
        assertEquals(.5f, at(PlanWindow.Kind.FiveHours, now + 9000)!!, 0.0001f)
        assertEquals(.5f, at(PlanWindow.Kind.Week, now + 3 * 86400 + 43200)!!, 0.0001f)
        assertEquals(1f, at(PlanWindow.Kind.Week, now + 7 * 86400)!!, 0.0001f)
        // Past its time, or later than its length: the ends.
        assertEquals(0f, at(PlanWindow.Kind.FiveHours, now - 60)!!, 0.0001f)
        assertEquals(1f, at(PlanWindow.Kind.FiveHours, now + 86400)!!, 0.0001f)
        // No time known, or a length not known: none.
        assertNull(at(PlanWindow.Kind.Week, null))
        assertNull(at(PlanWindow.Kind.Month, now + 3600))
        assertNull(at(PlanWindow.Kind.Other, now + 3600))
    }

    @Test fun aLimitsRowSaysWhenItStartsAnewWithoutAnEnding() {
        // Friday 18 December 2026, 10:00 in Istanbul.
        val now = 1_797_577_200L
        fun row(resets: Long?, words: Words, locale: Locale) = line(PlanWindow(PlanWindow.Kind.Week, "", 19.0, resets, false), words, now, locale).resets
        assertEquals("13:00", row(now + 3 * 3600, english, Locale.ENGLISH))
        assertEquals("13:00", row(now + 3 * 3600, turkish, tr))
        assertEquals("Thu 22:00", row(now + 6 * 86400 + 12 * 3600, english, Locale.ENGLISH))
        assertEquals("Per 22:00", row(now + 6 * 86400 + 12 * 3600, turkish, tr))
        assertEquals("26 Dec", row(now + 8 * 86400 + 11 * 3600, english, Locale.ENGLISH))
        assertEquals("26 Aralık", row(now + 8 * 86400 + 11 * 3600, turkish, tr))
        assertEquals("", row(null, english, Locale.ENGLISH))
        // One clock, as Moonship writes a time of day, whatever hours the phone is set to: the bell's "until 13:00" beside it.
        assertEquals("13:00", LimitLine.of(PlanWindow(PlanWindow.Kind.FiveHours, "", 1.0, now + 3 * 3600, false), now, english, zone,
            Locale.US).resets)
        assertEquals("13:00", timeOfDay((now + 3 * 3600) * 1000, zone))
        assertEquals("00:05", timeOfDay((now + 14 * 3600 + 300) * 1000, zone))
    }

    @Test fun howOldAReadingIsInBothLanguages() {
        for ((age, en, türkçe) in listOf(Triple(0L, "just now", "az önce"), Triple(59L, "just now", "az önce"),
            Triple(60L, "1 min ago", "1 dk önce"), Triple(4 * 60L + 30, "4 min ago", "4 dk önce"), Triple(3 * 3600L, "3 h ago", "3 sa önce"),
            Triple(2 * 86400L, "2 d ago", "2 gün önce"))) {
            assertEquals(en, ReadingAge.words(1000, 1000 + age, english))
            assertEquals(türkçe, ReadingAge.words(1000, 1000 + age, turkish))
        }
        // A computer's clock a little behind the reading: just now.
        assertEquals("just now", ReadingAge.words(1000, 990, english))
    }

    @Test fun aMeterIsCalledShort() {
        fun name(kind: PlanWindow.Kind, scope: String, words: Words) = MeterWords.name(PlanWindow(kind, scope, 1.0, null, false), words)
        assertEquals("5 h", name(PlanWindow.Kind.FiveHours, "", english))
        assertEquals("5 sa", name(PlanWindow.Kind.FiveHours, "", turkish))
        assertEquals("Week", name(PlanWindow.Kind.Week, "", english))
        assertEquals("Haftalık", name(PlanWindow.Kind.Week, "", turkish))
        assertEquals("Opus", name(PlanWindow.Kind.Week, "Opus", english))
        assertEquals("Opus 5 h", name(PlanWindow.Kind.FiveHours, "Opus", english))
        assertEquals("Month", name(PlanWindow.Kind.Month, "", english))
        assertEquals("Limit", name(PlanWindow.Kind.Other, "", english))
        assertEquals("Sınır", name(PlanWindow.Kind.Other, "", turkish))
    }

    @Test fun limitRowsTakeTheirColumnsFromTheWidestAndTheNamesGiveWayFirst() {
        // Room for all: each column as wide as its widest words, the bar the rest.
        assertEquals(LimitColumns(80, 60, 160, 70), LimitColumns.fit(400, names = 80, lefts = 60, times = 70, gap = 10, leastBar = 40, leastTime = 60))
        // The times never narrower than their least, so that a plan without times stands in the same columns.
        assertEquals(60, LimitColumns.fit(400, names = 80, lefts = 60, times = 0, gap = 10, leastBar = 40, leastTime = 60).times)
        // Narrow: the names give way, the bar keeps what it needs.
        assertEquals(LimitColumns(60, 60, 40, 60), LimitColumns.fit(250, names = 120, lefts = 60, times = 60, gap = 10, leastBar = 40, leastTime = 60))
        // Too narrow for any of it: nothing below nothing.
        assertEquals(LimitColumns(0, 60, 0, 60), LimitColumns.fit(100, names = 120, lefts = 60, times = 60, gap = 10, leastBar = 40, leastTime = 60))
    }
}
