package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import java.io.File
import java.util.Locale
import java.util.TimeZone
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The sheet of "+" (0.25): the words a start sends, and what a plan has left in English and Turkish. */
class NewTabTest {
    private val claude = AgentProfile("claude", "claude", "Claude Code")
    private val work = AgentProfile("claude@work", "claude", "Claude Code · Work", "Work", "--chrome", "opus", "high")
    private val agyWork = AgentProfile("agy@work", "agy", "Antigravity · Work", "Work")
    private val codex = AgentProfile("codex", "codex", "Codex", model = "gpt-5", effort = "low")
    private val pi = AgentProfile("pi", "pi", "Pi", effort = "high")

    @Test fun aPressInTheListStartsTheProfileAsTheControlSays() {
        assertEquals(listOf("chat:antigravity@work"), AgentStarts.press(agyWork, chat = true, canChat = true))
        assertEquals(listOf("agent:agy@work"), AgentStarts.press(agyWork, chat = false, canChat = true))
        assertEquals(listOf("chat:claude@work"), AgentStarts.press(work, chat = true, canChat = true))
        assertEquals(listOf("chat:claude"), AgentStarts.press(claude, chat = true, canChat = true))
        assertEquals(listOf("agent:claude"), AgentStarts.press(claude, chat = false, canChat = true))
        // An agent that cannot be a chat on that computer opens in a Terminal whatever the control says.
        assertEquals(listOf("agent:agy@work"), AgentStarts.press(agyWork, chat = true, canChat = false))
        // A computer of before profiles: as 0.24 started it.
        assertEquals(listOf("chat:antigravity"), AgentStarts.earlier(AgentProgram.Antigravity, chat = true, canChat = true))
        assertEquals(listOf("agy"), AgentStarts.earlier(AgentProgram.Antigravity, chat = true, canChat = false))
        assertEquals(listOf("claude"), AgentStarts.earlier(AgentProgram.Claude, chat = false, canChat = true))
    }

    private val models = listOf(AgentModel("opus", "Opus", "high", listOf("low", "high", "xhigh")), AgentModel("haiku", "Haiku", "", listOf("low")),
        AgentModel("sonnet", "Sonnet", "", emptyList()))

    private fun options(profile: AgentProfile, chat: Boolean = false, chosen: ModelPick? = null, models: Boolean = true, arguments: String = "") =
        AgentStarts.options(profile, chat, chosen ?: AgentStarts.own(profile, models), models, arguments)

    @Test fun theOptionsSayOnlyWhatWasChanged() {
        // Unchanged: the profile's own model and effort are used.
        assertEquals(listOf("agent:claude@work"), options(work))
        assertEquals(listOf("chat:claude@work"), options(work, chat = true))
        // Another model: both, or the model alone where the effort is Default.
        assertEquals(listOf("agent:claude@work", "--model", "haiku", "--effort", "low"), options(work, chosen = ModelPick("haiku", "low")))
        assertEquals(listOf("agent:claude@work", "--model", "haiku"), options(work, chosen = ModelPick("haiku")))
        // Only the effort changed: both still.
        assertEquals(listOf("agent:claude@work", "--model", "opus", "--effort", "xhigh"), options(work, chosen = ModelPick("opus", "xhigh")))
        assertEquals(listOf("agent:claude@work", "--model", "opus"), options(work, chosen = ModelPick("opus")))
        // Back to the agent's own choice where the profile names a model: an empty model, no effort.
        assertEquals(listOf("agent:claude@work", "--model", ""), options(work, chosen = ModelPick()))
        assertEquals(listOf("chat:claude@work", "--model", ""), options(work, chat = true, chosen = ModelPick()))
        // Default where the profile names none says nothing.
        assertEquals(listOf("agent:claude"), options(claude, chosen = ModelPick()))
        // An effort alone only for an agent without models.
        assertEquals(listOf("agent:pi", "--effort", "low"), options(pi, chosen = ModelPick("", "low"), models = false))
        assertEquals(listOf("agent:pi"), options(pi, models = false))
        // An effort without a model is forgotten where the agent has models: it begins at Default.
        assertEquals(ModelPick(), AgentStarts.own(pi, models = true))
        assertEquals(listOf("agent:codex", "--model", "gpt-5"), options(codex, chosen = ModelPick("gpt-5")))
    }

    @Test fun argumentsGoAsTheOneLineTypedAndAChatTakesThemOnlyWithClaudeCode() {
        assertEquals(listOf("agent:claude@work", "--arguments", "--add-dir '/a b'"), options(work, arguments = "  --add-dir '/a b' "))
        assertEquals(listOf("agent:claude@work", "--model", "haiku", "--effort", "low", "--arguments", "--resume x"),
            options(work, chosen = ModelPick("haiku", "low"), arguments = "--resume x"))
        assertEquals(listOf("chat:claude@work", "--arguments", "--chrome"), options(work, chat = true, arguments = "--chrome"))
        assertEquals(listOf("chat:codex"), options(codex, chat = true, arguments = "--search"))
        assertEquals(listOf("agent:codex", "--arguments", "--search"), options(codex, arguments = "--search"))
        assertEquals(listOf("agent:claude@work"), options(work, arguments = "   "))
        // Back to Default with arguments: both said, and the computer refuses beside it.
        assertEquals(listOf("agent:claude@work", "--model", "", "--arguments", "--resume x"),
            options(work, chosen = ModelPick(), arguments = "--resume x"))
    }

    @Test fun theEffortGoesWithTheModelAsWhereAWorkspaceIsMade() {
        assertEquals(ModelPick("haiku", "low"), AgentStarts.pick(models, ModelPick("opus", "low"), "haiku"))
        assertEquals(ModelPick("haiku"), AgentStarts.pick(models, ModelPick("opus", "high"), "haiku"))
        assertEquals(ModelPick("sonnet"), AgentStarts.pick(models, ModelPick("opus", "high"), "sonnet"))
        assertEquals(ModelPick(), AgentStarts.pick(models, ModelPick("opus", "high"), ""))
        assertEquals(ModelPick("gone"), AgentStarts.pick(models, ModelPick("opus", "high"), "gone"))
        // Every agent but Antigravity begins the Effort menu with Default.
        assertEquals(true, AgentStarts.effortDefault(AgentProgram.Claude, models[0]))
        assertEquals(true, AgentStarts.effortDefault(AgentProgram.Codex, models[0]))
    }

    /** Antigravity names a level of each model as a model of its own (as the window's options): one level is always said. */
    @Test fun antigravityAlwaysSaysALevelOfAModelThatHasLevels() {
        val flash = AgentModel("flash", "Gemini Flash", "", listOf("low", "high"))
        val pro = AgentModel("pro", "Gemini Pro", "high", listOf("low", "high"))
        val plain = AgentModel("plain", "Plain", "", emptyList())
        val list = listOf(flash, pro, plain)
        // No Default in its Effort menu for a model that has levels; where the model has none, nothing to choose.
        assertEquals(false, AgentStarts.effortDefault(AgentProgram.Antigravity, pro))
        assertEquals(true, AgentStarts.effortDefault(AgentProgram.Antigravity, plain))
        assertEquals(true, AgentStarts.effortDefault(AgentProgram.Antigravity, null))
        // A model chosen takes the level already chosen where it has it, else its own level, else its first.
        assertEquals(ModelPick("pro", "low"), AgentStarts.pick(list, ModelPick("flash", "low"), "pro", AgentProgram.Antigravity))
        assertEquals(ModelPick("pro", "high"), AgentStarts.pick(list, ModelPick(), "pro", AgentProgram.Antigravity))
        assertEquals(ModelPick("flash", "low"), AgentStarts.pick(list, ModelPick("pro", "xhigh"), "flash", AgentProgram.Antigravity))
        assertEquals(ModelPick("plain"), AgentStarts.pick(list, ModelPick("pro", "high"), "plain", AgentProgram.Antigravity))
        assertEquals(ModelPick(), AgentStarts.pick(list, ModelPick("pro", "high"), "", AgentProgram.Antigravity))
        // Any other agent: Default where the level chosen is not the model's.
        assertEquals(ModelPick("flash"), AgentStarts.pick(list, ModelPick(), "flash", AgentProgram.Codex))
        // Said as chosen: both words.
        assertEquals(listOf("agent:agy@work", "--model", "flash", "--effort", "low"),
            AgentStarts.options(agyWork, false, AgentStarts.pick(list, ModelPick(), "flash", AgentProgram.Antigravity), true, ""))
    }

    /** A row's second line: there for an agent whose plan is asked or a profile that names a model; the model as its id
     * until the models list names it. */
    @Test fun aRowHasASecondLineWhereItsPlanIsAskedOrItNamesAModel() {
        assertEquals(true, AgentStarts.secondLine(claude))
        assertEquals(true, AgentStarts.secondLine(agyWork))
        assertEquals(true, AgentStarts.secondLine(AgentProfile("codex", "codex", "Codex")))
        assertEquals(false, AgentStarts.secondLine(pi))
        assertEquals(false, AgentStarts.secondLine(AgentProfile("opencode", "opencode", "OpenCode")))
        assertEquals(true, AgentStarts.secondLine(AgentProfile("pi@fast", "pi", "Pi · Fast", model = "openai/gpt-5")))
        assertEquals("opus · High", AgentStarts.startsWith(work, null))
        assertEquals("Opus · High", AgentStarts.startsWith(work, models))
        assertEquals("gpt-5 · Low", AgentStarts.startsWith(codex, models))
        assertEquals("", AgentStarts.startsWith(claude, models))
        assertEquals("", AgentStarts.startsWith(pi, models))
    }

    private fun week(used: Double, scope: String = "", kind: PlanWindow.Kind = PlanWindow.Kind.Week, resets: Long? = null) =
        PlanWindow(kind, scope, used, resets, false)

    private fun row(window: PlanWindow, words: Words) = PlanWords.row(PlanReading(windows = listOf(window), show = 0), words)

    @Test fun whatAPlanHasLeftReadsAsTheTableSaysInBothLanguages() {
        for ((words, table) in listOf(english to listOf("Week 24% left", "Fable week 14% left", "5 hours 97% left", "Month 60% left",
            "Fable 60% left", "Plan 60% left", "Week used up", "signed out"),
            turkish to listOf("Haftalık %24 kaldı", "Fable haftalık %14 kaldı", "5 saatlik %97 kaldı", "Aylık %60 kaldı",
                "Fable %60 kaldı", "Plan %60 kaldı", "Haftalık bitti", "oturum kapalı"))) {
            assertEquals(table[0] to PlanInk.Waiting, row(week(76.0), words))
            assertEquals(table[1] to PlanInk.Waiting, row(week(86.0, "Fable"), words))
            assertEquals(table[2] to PlanInk.Second, row(week(3.0, kind = PlanWindow.Kind.FiveHours), words))
            assertEquals(table[3] to PlanInk.Second, row(week(40.0, kind = PlanWindow.Kind.Month), words))
            assertEquals(table[4] to PlanInk.Second, row(week(40.0, "Fable", PlanWindow.Kind.Other), words))
            assertEquals(table[5] to PlanInk.Second, row(week(40.0, kind = PlanWindow.Kind.Other), words))
            assertEquals(table[6] to PlanInk.Failed, row(week(100.0), words))
            assertEquals(table[7] to PlanInk.Third, PlanWords.row(PlanReading(problem = PlanReading.Problem.SignedOut), words))
        }
        // 25 left is the second ink, 24.5 left is 24 and the waiting ink.
        assertEquals(PlanInk.Second, row(week(75.0), english)!!.second)
        assertEquals("Week 24% left" to PlanInk.Waiting, row(week(75.5), english))
        // Another problem, no reading, or no window to show: nothing.
        assertNull(PlanWords.row(PlanReading(problem = PlanReading.Problem.Other), english))
        assertNull(PlanWords.row(null, english))
        assertNull(PlanWords.row(PlanReading(windows = listOf(week(10.0))), english))
    }

    @Test fun theOptionsSayEachWindowWithWhenItStartsAnew() {
        // Thursday 17 December 2026, 15:00 in Istanbul; the window starts anew on Saturday at midnight there.
        val zone = TimeZone.getTimeZone("Europe/Istanbul")
        val now = 1797508800_000L
        val saturday = 1797627600L
        fun at(seconds: Long, locale: Locale) = ResetWords.at(seconds, now, zone, locale, hours24 = true)
        assertEquals("Sat 00:00", at(saturday, Locale.ENGLISH))
        assertEquals("Cmt 00:00'da", at(saturday, Locale.forLanguageTag("tr")))
        // Today's as the time alone; a later one as its date.
        assertEquals("21:30", at(now / 1000 + 6 * 3600 + 1800, Locale.ENGLISH))
        assertEquals("21:30'da", at(now / 1000 + 6 * 3600 + 1800, Locale.forLanguageTag("tr")))
        assertEquals("15:40'ta", at(now / 1000 + 2400, Locale.forLanguageTag("tr")))
        assertEquals("26 Dec", at(now / 1000 + 9 * 86400, Locale.ENGLISH))
        assertEquals("26 Aralık'ta", at(now / 1000 + 9 * 86400, Locale.forLanguageTag("tr")))
        val resets = { seconds: Long -> at(seconds, Locale.ENGLISH) }
        val trResets = { seconds: Long -> at(seconds, Locale.forLanguageTag("tr")) }
        assertEquals("24% left · resets Sat 00:00", PlanWords.left(week(76.0, resets = saturday), english, resets))
        assertEquals("%24 kaldı · Cmt 00:00'da sıfırlanır", PlanWords.left(week(76.0, resets = saturday), turkish, trResets))
        assertEquals("used up · resets Sat 00:00", PlanWords.left(week(100.0, resets = saturday), english, resets))
        assertEquals("bitti · Cmt 00:00'da sıfırlanır", PlanWords.left(week(100.0, resets = saturday), turkish, trResets))
        assertEquals("97% left", PlanWords.left(week(3.0), english, resets))
        assertEquals("used up", PlanWords.left(week(100.0), english, resets))
        assertEquals(listOf("Week", "Fable week", "5 hours"), listOf(week(1.0), week(1.0, "Fable"), week(1.0, kind = PlanWindow.Kind.FiveHours))
            .map { PlanWords.name(it, english) })
        assertEquals(listOf("Haftalık", "Fable haftalık", "5 saatlik"), listOf(week(1.0), week(1.0, "Fable"), week(1.0, kind = PlanWindow.Kind.FiveHours))
            .map { PlanWords.name(it, turkish) })
    }

    @Test fun aTerminalOfAnotherProfileIsCalledByItsTitle() {
        assertEquals(mapOf(3 to "Claude Code · Work", 4 to "home"),
            profileTitles(mapOf(3 to "claude@work", 4 to "codex@home"), listOf(claude, work)))
        assertEquals(mapOf(4 to "home"), profileTitles(mapOf(4 to "codex@home"), null))
        assertEquals("XHigh", effortName("xhigh"))
        assertEquals("High", effortName("high"))
    }

    companion object {
        private fun table(folder: String): Map<String, String> {
            val found = mutableMapOf<String, String>()
            for (file in File("src/main/res/$folder").listFiles().orEmpty().filter { it.name.endsWith(".xml") }) {
                val document = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
                val nodes = document.getElementsByTagName("string")
                for (i in 0 until nodes.length) {
                    val node = nodes.item(i)
                    found[node.attributes.getNamedItem("name").nodeValue] = node.textContent.replace("\\'", "'").replace("\\\"", "\"")
                }
            }
            return found
        }

        private fun resolver(folder: String, locale: Locale): Words {
            val strings = table(folder)
            return { id, values ->
                val name = R.string::class.java.fields.first { it.getInt(null) == id }.name
                String.format(locale, strings.getValue(name), *values)
            }
        }

        val english = resolver("values", Locale.ENGLISH)
        val turkish = resolver("values-tr", Locale.forLanguageTag("tr"))
    }
}
