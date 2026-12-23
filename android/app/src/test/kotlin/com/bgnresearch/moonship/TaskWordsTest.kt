package com.bgnresearch.moonship

import java.io.File
import java.time.LocalDateTime
import java.time.ZoneOffset
import java.util.Locale
import javax.xml.parsers.DocumentBuilderFactory
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.w3c.dom.Element

/** What a scheduled task and its runs say, in the app's own words and in both of its languages: when it runs, how it stands, and what became of a run. */
class TaskWordsTest {
    /** Tuesday 22 December 2026, 01:30 on a computer three hours ahead of UTC: Monday still in London. */
    private val clock = TaskClock(at(2026, 12, 22, 1, 30), 3 * 3600)

    private fun at(year: Int, month: Int, day: Int, hour: Int, minute: Int) = LocalDateTime.of(year, month, day, hour, minute).toEpochSecond(ZoneOffset.ofHours(3))

    private fun json(words: String) = JSONObject(words)
    /** What both languages say. */
    private fun says(words: TaskTold.() -> String?) = english.words() to turkish.words()

    @Test fun aTimeIsSaidAsTheComputersClockReadsIt() {
        fun time(year: Int, month: Int, day: Int, hour: Int, minute: Int) = at(year, month, day, hour, minute).let { time -> says { moment(time, clock) } }
        assertEquals("Today at 09:00" to "Bugün 09:00", time(2026, 12, 22, 9, 0))
        assertEquals("Tomorrow at 00:05" to "Yarın 00:05", time(2026, 12, 23, 0, 5))
        assertEquals("Yesterday at 23:30" to "Dün 23:30", time(2026, 12, 21, 23, 30))
        // Within a week its day is enough, before and after.
        assertEquals("Monday at 14:05" to "Pazartesi 14:05", time(2026, 12, 28, 14, 5))
        assertEquals("Wednesday at 09:00" to "Çarşamba 09:00", time(2026, 12, 16, 9, 0))
        assertEquals("Thursday 31 December at 09:00" to "31 Aralık Perşembe 09:00", time(2026, 12, 31, 9, 0))
        assertEquals("4 January 2027 at 09:00" to "4 Ocak 2027 09:00", time(2027, 1, 4, 9, 0))
    }

    /** Its clock can be put forward or back before a run comes. What it says itself is right then, and what is known here is how it stands now. */
    @Test fun aTimeBehindAChangeOfTheClockKeepsItsHour() {
        // 09:00 as the computer says it, where this clock would read 10:00.
        assertEquals("Monday 29 March at 09:00", english.moment(at(2027, 3, 29, 10, 0), TaskClock(at(2027, 3, 1, 12, 0), 3 * 3600), "On 29 March at 09:00 (in 28 days)"))
        // Over midnight, both ways.
        assertEquals("Monday 29 March at 00:30", english.moment(at(2027, 3, 28, 23, 30), TaskClock(at(2027, 3, 1, 12, 0), 3 * 3600), "On 29 March at 00:30"))
        assertEquals("Sunday 28 March at 23:30", english.moment(at(2027, 3, 29, 0, 30), TaskClock(at(2027, 3, 1, 12, 0), 3 * 3600), "On 28 March at 23:30"))
        // No clock is changed by so much, and words without an hour say nothing of it.
        assertEquals("Today at 09:00", english.moment(at(2026, 12, 22, 9, 0), clock, "Today at 17:00"))
        assertEquals("Today at 09:00", english.moment(at(2026, 12, 22, 9, 0), clock, "in 7 hours"))
        assertEquals("Today at 09:00", english.moment(at(2026, 12, 22, 9, 0), clock, "at 99:99"))
    }

    /** Whose clock the times are of, where it shows another hour than this phone's. */
    @Test fun anotherClockIsNamed() {
        fun zones(computer: Int, phone: Int) = says { apart(TaskClock(0, computer), "Studio", TaskClock(0, phone)) }
        assertEquals(null to null, zones(3600, 3600))
        assertEquals("On Studio’s clock, 4 hours ahead of this phone’s." to "Zamanlar Studio bilgisayarının saatine göre; bu telefondan 4 saat ileride.", zones(4 * 3600, 0))
        assertEquals("On Studio’s clock, 1 hour 30 minutes behind this phone’s." to "Zamanlar Studio bilgisayarının saatine göre; bu telefondan 1 saat 30 dakika geride.",
            zones(0, 5400))
        assertEquals("On Studio’s clock, 45 minutes behind this phone’s.", zones(-2700, 0).first)
    }

    /** How often a task runs is the computer's own sentence in English, and in Turkish made of the same parts. */
    @Test fun whenATaskRunsIsSaidInBothLanguages() {
        fun schedule(words: String, shape: String) = says { often(json("""{"whenWords":"$words","shape":{$shape}}"""), clock) }
        assertEquals("Every 90 minutes" to "Her 90 dakika", schedule("Every 90 minutes", """"kind":"every","every":"90m""""))
        assertEquals("Every hour" to "Her saat", schedule("Every hour", """"kind":"every","every":"1h""""))
        assertEquals("Every 6 hours" to "Her 6 saat", schedule("Every 6 hours", """"kind":"every","every":"6h""""))
        assertEquals("Every 2 days" to "Her 2 gün", schedule("Every 2 days", """"kind":"every","every":"48h""""))
        assertEquals("Every day at 09:00" to "Her gün 09:00", schedule("Every day at 09:00", """"kind":"daily","at":"09:00""""))
        assertEquals("Weekdays at 09:00" to "Hafta içi 09:00", schedule("Weekdays at 09:00", """"kind":"weekdays","at":"09:00""""))
        // Bit 0 is Sunday and bit 6 Saturday; a week begins with Monday.
        assertEquals("Mondays at 08:00" to "Pazartesi günleri 08:00", schedule("Mondays at 08:00", """"kind":"weekly","days":2,"at":"08:00""""))
        assertEquals("Pazartesi, Çarşamba ve Pazar 08:00", schedule("", """"kind":"weekly","days":11,"at":"08:00"""").second)
        assertEquals("Hafta sonu 08:00", schedule("Weekends at 08:00", """"kind":"weekly","days":65,"at":"08:00"""").second)
        assertEquals("Hafta içi 08:00", schedule("Weekdays at 08:00", """"kind":"weekly","days":62,"at":"08:00"""").second)
        assertEquals("Monthly on the 1st at 08:00" to "Her ayın 1. günü 08:00", schedule("Monthly on the 1st at 08:00", """"kind":"monthly","day":1,"at":"08:00""""))
        assertEquals("Her ayın 31. günü 08:00, o gün yoksa ayın son günü", schedule("", """"kind":"monthly","day":31,"at":"08:00"""").second)
        assertEquals("Cron satırına göre: 0 9 * * 1-5", schedule("As the cron line 0 9 * * 1-5 says", """"kind":"cron","cron":"0 9 * * 1-5"""").second)
        // A form says it before a computer has.
        assertEquals("Mondays and Fridays at 08:00", schedule("", """"kind":"weekly","days":34,"at":"08:00"""").first)
        assertEquals("Monthly on the 22nd at 08:00", schedule("", """"kind":"monthly","day":22,"at":"08:00"""").first)
        assertEquals("Monthly on the 13th at 08:00", schedule("", """"kind":"monthly","day":13,"at":"08:00"""").first)
        // What a later Moonship may do says itself.
        assertEquals("At each full moon" to "At each full moon", schedule("At each full moon", """"kind":"moon""""))
    }

    /** What runs once is said by its day, and that is nearer with each day that goes. */
    @Test fun whatRunsOnceIsSaidByItsDay() {
        fun once(date: String, time: String) = says { often(json("""{"whenWords":"Once, then","shape":{"kind":"once","date":"$date","at":"$time"}}"""), clock) }
        assertEquals("Once, today at 09:30" to "Bugün 09:30, bir kez", once("2026-12-22", "09:30"))
        assertEquals("Once, tomorrow at 09:30" to "Yarın 09:30, bir kez", once("2026-12-23", "09:30"))
        assertEquals("Once, on Friday at 09:30" to "Cuma 09:30, bir kez", once("2026-12-25", "09:30"))
        assertEquals("Once, on 4 January 2027 at 09:30" to "4 Ocak 2027 09:30, bir kez", once("2027-01-04", "09:30"))
        // Without its day, by the time of its run; without both, in the computer's words.
        val bare = json("""{"whenWords":"Once, then","next":${at(2026, 12, 23, 7, 0)},"shape":{"kind":"once"}}""")
        assertEquals("Once, tomorrow at 07:00", english.often(bare, clock))
        assertEquals("Once, then", english.often(json("""{"whenWords":"Once, then","shape":{"kind":"once"}}"""), clock))
    }

    /** The line under a task's name says what is true of it now. */
    @Test fun theSecondLineSaysWhatIsTrueNow() {
        val shape = """"whenWords":"Every day at 09:00","shape":{"kind":"daily","at":"09:00"}"""
        fun line(rest: String, on: Boolean = true) = says { stands(json("{$rest,$shape}"), on, clock) }
        val daily = "Every day at 09:00" to "Her gün 09:00"
        assertEquals(daily, line(""""on":true,"next":1797919200"""))
        assertEquals("Running now" to "Şimdi çalışıyor", line(""""on":true,"next":1797919200,"running":true"""))
        assertEquals("Waiting for you" to "Yanıtınızı bekliyor", line(""""on":true,"running":true,"last":{"run":"r1","end":"asking"}"""))
        // On, and no run is to come: its time is over.
        assertEquals("No more runs" to "Başka çalıştırma yok", line(""""on":true"""))
        // Off, when it would run stands there; and switched on a moment ago, before the computer has said when it runs next.
        assertEquals(daily, line(""""on":false""", on = false))
        assertEquals(daily, line(""""on":false""", on = true))
    }

    @Test fun whenItRunsNextIsSaidWithItsDay() {
        assertEquals("Today at 09:00" to "Bugün 09:00", says { next(json("""{"next":${at(2026, 12, 22, 9, 0)},"nextWords":"Today at 09:00 (in 7 hours)"}"""), clock) })
        assertEquals("No more runs" to "Başka çalıştırma yok", says { next(json("{}"), clock) })
        // A run that was missed never began: when it was to is said.
        assertEquals("Yesterday at 09:00", english.began(json("""{"slot":${at(2026, 12, 21, 9, 0)},"end":"missed","when":"Yesterday at 09:00"}"""), clock))
        assertEquals("Yesterday at 09:02", english.began(json("""{"slot":${at(2026, 12, 21, 9, 0)},"began":${at(2026, 12, 21, 9, 2)},"end":"done"}"""), clock))
        assertEquals("At noon", english.began(json("""{"when":"At noon"}"""), clock))
    }

    /** How a run ended is said beside its time only where it did not run its time. */
    @Test fun howLongARunTookStandsWhereItWorked() {
        fun ran(end: String, seconds: Long, rest: String = "") = says { took(json("""{"began":1000,"ended":${1000 + seconds},"end":"$end"$rest}""")) }
        assertEquals("12 s" to "12 sn", ran("done", 12))
        assertEquals("4 m 12 s" to "4 dk 12 sn", ran("failed", 252))
        assertEquals("5 m" to "5 dk", ran("stopped", 300))
        assertEquals("1 h 5 m" to "1 sa 5 dk", ran("quiet", 3900))
        assertEquals("Running" to "Çalışıyor", ran("running", 0))
        assertEquals("Waiting for you" to "Yanıtınızı bekliyor", ran("asking", 90))
        assertEquals("Missed ×3" to "Kaçırıldı ×3", ran("missed", 0, ""","count":3"""))
        assertEquals("Skipped" to "Atlandı", ran("skipped", 0, ""","count":1"""))
    }

    /** What else there is to say of a run: how it came to run, why it ended so, what it changed, and what its conversation had. */
    @Test fun whatThereIsToSayOfARun() {
        assertEquals("" to "", says { about(json("""{"how":"clock","end":"done"}""")) })
        assertEquals("Run Now · 2 files changed" to "Şimdi Çalıştır · 2 dosya değişti", says { about(json("""{"how":"now","end":"done","files":2}""")) })
        assertEquals("Caught up · 1 file changed" to "Telafi edildi · 1 dosya değişti", says { about(json("""{"how":"late","end":"done","files":1}""")) })
        // A mode is called as the form calls it.
        assertEquals("Ran with Ask Before Edits, Opus 5.5" to "Düzenlemeden Önce Sor, Opus 5.5 ile çalıştı", says { about(json("""{"end":"done","met":"Ask Before Edits, Opus 5.5"}""")) })
        // The reason of a check can have more than a line, and the limit of a plan is the engine's word.
        assertEquals("Its check ended with 2: first second", english.about(json("""{"end":"skipped","why":"Its check ended with 2: first\n  second\n"}""")))
        assertEquals("Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00." to
            "Ajanı sınırına ulaştı (5 saatlik sınır); bu bir başarısızlık değil: 14:00 olunca devam eder.",
            says { about(json("""{"end":"stopped","why":"Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00."}""")) })
    }

    /** The line of a run is what its agent said last. */
    @Test fun aRunSaysItsAgentsLastWords() {
        assertEquals("All green. Nothing to fix.", english.answer(json("""{"answer":"**All green.**\n\nNothing to fix."}""")))
        assertEquals("", english.answer(json("{}")))
        assertEquals("the lines of a table are no words", "Slower by 2 ms. The rest is as it was.",
            english.answer(json("""{"answer":"Slower by 2 ms.\n\n| Bench | Today |\n|---|---|\n| open | 14 ms |\n\nThe rest is as it was."}""")))
    }

    @Test fun howLongARunMayWorkAndWhatAnotherMeets() {
        assertEquals("No Limit" to "Sınır Yok", says { limit(0) })
        assertEquals("1 Hour" to "1 Saat", says { limit(60) })
        assertEquals("2 Hours" to "2 Saat", says { limit(120) })
        assertEquals("45 Minutes" to "45 Dakika", says { limit(45) })
        assertEquals("Skip This Run" to "Bu Seferi Atla", says { overlap("skip") })
        assertEquals("Run It After" to "Ardından Çalıştır", says { overlap("queue") })
        assertEquals("Stop the Last Run" to "Öncekini Durdur", says { overlap("stop") })
    }

    /** The parts of a schedule as a computer tells them. */
    @Test fun thePartsOfASchedule() {
        assertEquals(listOf(30L, 120L, null, null, null, null), listOf("30m", "2h", "", "h", "0m", "5 days").map(::everyMinutes))
        assertEquals(listOf(1, 3, 0), weekDays(0b0001011))
        assertEquals(emptyList<Int>(), weekDays(0))
        assertEquals("a program in Terminal 3", madeBy("Terminal 3"))
        assertEquals("a program in Terminal 3", madeBy("A program in Terminal 3"))
        assertEquals("Codex in Terminal 3", madeBy("Codex in Terminal 3"))
        assertEquals(1L, clock.days(at(2026, 12, 23, 0, 0)))
        assertEquals(-1L, clock.days(at(2026, 12, 21, 23, 59)))
    }

    /** The app's own words in one language, as its tables have them: a word that one does not have is the first one's. */
    private class Table(private val locale: Locale, vararg folders: String) {
        private val single = mutableMapOf<String, String>()
        private val many = mutableMapOf<String, Map<String, String>>()
        private val lists = mutableMapOf<String, List<String>>()

        init {
            for (file in folders.flatMap { File("src/main/res/$it").listFiles().orEmpty().toList() }.filter { it.name.endsWith(".xml") }) {
                val document = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
                fun each(tag: String, take: (String, Element) -> Unit) = document.getElementsByTagName(tag).let { found ->
                    for (i in 0 until found.length) (found.item(i) as Element).let { take(it.getAttribute("name"), it) }
                }
                fun Element.items() = getElementsByTagName("item").let { found -> (0 until found.length).map { found.item(it) as Element } }
                each("string") { name, node -> single[name] = node.said() }
                each("plurals") { name, node -> many[name] = node.items().associate { it.getAttribute("quantity") to it.said() } }
                each("string-array") { name, node -> lists[name] = node.items().map { it.said() } }
            }
        }

        private fun Element.said() = textContent.replace("\\'", "'").replace("\\\"", "\"")
        private fun Class<*>.called(id: Int) = fields.first { it.getInt(null) == id }.name

        fun told(say: (String) -> String, sentences: (String) -> String) = TaskTold(
            { id, values -> String.format(locale, single.getValue(R.string::class.java.called(id)), *values) },
            { id, n -> many.getValue(R.plurals::class.java.called(id)).let { String.format(locale, it[if (n == 1) "one" else "other"]!!, n) } },
            lists.getValue("task_days"), locale, say, sentences)
    }

    private companion object {
        val engine = EngineWords(File("src/main/res/raw/engine_words.tsv").readText())
        val english = Table(Locale.ENGLISH, "values").told({ it }, { it })
        val turkish = Table(Locale.forLanguageTag("tr"), "values", "values-tr").told(engine::say, engine::sentences)
    }
}
