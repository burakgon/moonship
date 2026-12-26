package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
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

    private fun options(profile: AgentProfile, chat: Boolean = false, chosen: ModelPick? = null, models: Boolean = true) =
        AgentStarts.options(profile, chat, chosen ?: AgentStarts.own(profile, models), models)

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

    /** Arguments are the profile's (0.27): a start asked first says none, whatever the profile has, as a chat or not. */
    @Test fun aStartAskedFirstSendsNoArguments() {
        assertEquals(listOf("agent:claude@work", "--model", "haiku", "--effort", "low"), options(work, chosen = ModelPick("haiku", "low")))
        assertEquals(listOf("chat:claude@work"), options(work, chat = true))
        assertEquals(listOf("agent:claude@work", "--model", ""), options(work, chosen = ModelPick()))
        for (chat in listOf(true, false)) for (profile in listOf(claude, work, agyWork, codex, pi))
            assertEquals(false, "--arguments" in options(profile, chat))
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
            AgentStarts.options(agyWork, false, AgentStarts.pick(list, ModelPick(), "flash", AgentProgram.Antigravity), true))
    }

    /** What a profile starts with: its model and effort, the model as its id until the models list names it, and nothing where it names
     * none. */
    @Test fun whatAProfileStartsWithIsSaidByItsNames() {
        assertEquals("opus · High", AgentStarts.startsWith(work, null))
        assertEquals("Opus · High", AgentStarts.startsWith(work, models))
        assertEquals("gpt-5 · Low", AgentStarts.startsWith(codex, models))
        assertEquals("", AgentStarts.startsWith(claude, models))
        assertEquals("", AgentStarts.startsWith(pi, models))
    }

    /** The menus of "Starts with": Default first, then the agent's models and one it does not have; the efforts of the model
     * chosen, none where it has none, and no Model row for an agent with no models and a profile that names none. */
    @Test fun startsWithOffersDefaultFirstAndTheEffortsOfTheModelChosen() {
        val choices = ProfileChoices(work, models, "Default")
        assertEquals(listOf("", "opus", "haiku", "sonnet"), choices.modelItems(ModelPick("opus", "high")).map { it.id })
        assertEquals("Default", choices.modelItems(ModelPick())[0].title)
        assertEquals(listOf("", "low", "high", "xhigh"), choices.effortItems(ModelPick("opus", "high")).map { it.id })
        assertEquals(listOf("High", "Opus", "Default"), listOf(choices.effortItems(ModelPick("opus"))[2].title, choices.modelValue(ModelPick("opus")),
            choices.effortValue(ModelPick("opus"))))
        // No efforts for a model without them, nor for Default.
        assertEquals(emptyList<MenuChoice>(), choices.effortItems(ModelPick("sonnet")))
        assertEquals(emptyList<MenuChoice>(), choices.effortItems(ModelPick()))
        // A model the agent does not list, as its id.
        assertEquals(listOf("", "opus", "haiku", "sonnet", "gone"), ProfileChoices(work.copy(model = "gone"), models, "Default")
            .modelItems(ModelPick("gone")).map { it.id })
        assertEquals("gone", choices.modelValue(ModelPick("gone")))
        // Until the list is here the agent is taken to have models; an empty list and no model of its own: no Model row.
        assertEquals(true, ProfileChoices(pi, null, "Default").showsModel)
        assertEquals(false, ProfileChoices(pi, emptyList(), "Default").showsModel)
        assertEquals(true, ProfileChoices(pi.copy(model = "openai/gpt-5"), emptyList(), "Default").showsModel)
        // Another model takes its effort by 0.25's rule.
        assertEquals(ModelPick("haiku", "low"), choices.choosing("haiku", ModelPick("opus", "low")))
    }

    /** What a form opens with where the computer is one of before defaults: the project's last profile and place where that profile is still
     * there, else the computer's, else as before. "" is a Terminal only, and always there. */
    @Test fun ofAComputerOfBeforeAFormOpensWithWhatWasStartedThereLast() {
        fun row(folder: String, root: String, last: LastStart?) = WorkspaceInfo(folder, "p", root, "p", folder, "", emptyList(), lastStart = last)
        val rows = listOf(row("/p", "/p", LastStart("claude@work", LastStart.Place.Branch)), row("/p/.worktrees/x", "/p", null),
            row("/q", "/q", LastStart("claude@gone", LastStart.Place.Folder)), row("/r", "/r", LastStart("", LastStart.Place.Folder)),
            row("/s", "/s", null))
        val listing = ProjectListing(rows, profiles = listOf(claude, work, codex), lastStart = LastStart("codex"))
        assertEquals(LastStarted("claude@work", LastStart.Place.Branch), LastStarted.of(listing, "/p"))
        // A profile that is gone: the computer's, the place still the project's.
        assertEquals(LastStarted("codex", LastStart.Place.Folder), LastStarted.of(listing, "/q"))
        assertEquals(LastStarted("", LastStart.Place.Folder), LastStarted.of(listing, "/r"))
        assertEquals(LastStarted("codex"), LastStarted.of(listing, "/s"))
        assertEquals(LastStarted("codex"), LastStarted.of(listing, null))
        // The computer's own gone too, or a computer that notes no starts: as before.
        assertEquals(LastStarted(), LastStarted.of(ProjectListing(rows, profiles = listOf(claude), lastStart = LastStart("codex")), "/s"))
        assertEquals(LastStarted(), LastStarted.of(ProjectListing(rows, profiles = null, lastStart = LastStart("codex")), "/p"))
    }

    private fun row(root: String, last: LastStart? = null) = WorkspaceInfo(root, "p", root, "p", root, "", emptyList(), lastStart = last)

    /** A computer that tells its default: the project's own, else the computer's, else the first that is offered, and never what was only used
     * last. */
    @Test fun theDefaultLeadsWhateverWasUsedLast() {
        val rows = listOf(row("/a", LastStart("codex", LastStart.Place.Folder, always = "claude@work")), row("/b", LastStart("codex", LastStart.Place.Branch)),
            row("/c", LastStart("codex", always = "claude@gone")), row("/d", LastStart("codex", always = "")))
        fun of(root: String?, profiles: List<AgentProfile> = listOf(claude, work, codex), always: String = "claude") =
            LastStarted.of(ProjectListing(rows, profiles = profiles, lastStart = LastStart("codex", always = always)), root)
        assertEquals(LastStarted("claude@work", LastStart.Place.Folder), of("/a"))
        assertEquals(LastStarted("claude", LastStart.Place.Branch), of("/b"))
        // One that went, or that nothing offers: the next.
        assertEquals("claude", of("/c").profile)
        assertEquals("claude@work", of("/c", listOf(claude.copy(hidden = true), work, codex)).profile)
        assertEquals(null, of("/c", emptyList()).profile)
        // A Terminal only, of the project or of the computer.
        assertEquals("", of("/d").profile)
        assertEquals("claude", of(null).profile)
        assertEquals("", of("/b", always = "").profile)
    }

    /** Where work goes: what a person set for the project, else what the computer says, and never where the last one went. */
    @Test fun thePlaceIsADefaultToo() {
        val (branch, folder) = listOf(LastStart.Place.Branch, LastStart.Place.Folder)
        val rows = listOf(row("/a", LastStart("codex", branch)), row("/b", LastStart(place = branch, alwaysPlace = branch)),
            row("/c", LastStart(place = folder, alwaysPlace = folder)), row("/d"))
        fun of(place: LastStart.Place) = listOf("/a", "/b", "/c", "/d", null)
            .map { LastStarted.of(ProjectListing(rows, profiles = listOf(claude), lastStart = LastStart(place = place, always = "claude")), it).place }
        assertEquals(listOf(folder, branch, folder, folder, folder), of(folder))
        assertEquals(listOf(branch, branch, folder, branch, branch), of(branch))
    }

    /** Where an account's plan is used up the one starts that it names: with what was chosen of the model where both are of one agent, and as a
     * chat where its own agent can be one. */
    @Test fun whoStartsInAUsedUpAccountsPlaceIsStartedWithWhatWasChosen() {
        val personal = AgentProfile("claude@personal", "claude", "Claude Code · Personal", "Personal", model = "sonnet")
        fun of(instead: AgentProfile?, chosen: ModelPick? = null, chat: Boolean = true) =
            AgentStarts.options(work, instead, chat, chosen, { it == AgentProgram.Claude }, { it.program != AgentProgram.Pi })
        assertEquals(listOf("chat:claude@work"), of(null))
        assertEquals(listOf("chat:claude@work", "--model", "haiku"), of(null, ModelPick("haiku")))
        // Its own model, not the used-up one's.
        assertEquals(listOf("chat:claude@personal"), of(personal))
        assertEquals(listOf("agent:claude@personal"), of(personal, chat = false))
        assertEquals(listOf("chat:claude@personal", "--model", "haiku", "--effort", "low"), of(personal, ModelPick("haiku", "low")))
        // Another agent has other models, and no chat here.
        assertEquals(listOf("agent:codex"), of(codex, ModelPick("haiku", "low")))
        assertEquals(listOf("agent:pi"), of(pi))
    }

    /** What the new session says of it, once. */
    @Test fun whoStartedInItsPlaceIsSaidWithBothNames() {
        val now = 1797508800L
        fun clock(language: String) = PlanClock(now, TimeZone.getTimeZone("Europe/Istanbul"), Locale.forLanguageTag(language))
        val personal = AgentProfile("claude@personal", "claude", "Claude Code · Personal", "Personal")
        assertEquals("Work’s plan is used up until 17:40: started with Personal.", standInSaid(work, personal, now + 9600, english, clock("en")))
        assertEquals("Work hesabının planı doldu; 17:40 olunca yenilenir. Personal ile başladı.", standInSaid(work, personal, now + 9600, turkish, clock("tr")))
        // Of two agents each is called in whole; and nobody may say when it starts anew.
        assertEquals("Claude Code · Work’s plan is used up: started with Codex.", standInSaid(work, codex, 0, english, clock("en")))
        assertEquals("Claude Code · Work hesabının planı doldu. Codex ile başladı.", standInSaid(work, codex, 0, turkish, clock("tr")))
    }

    /** New work kept its own choice, for each computer: a Terminal chosen there goes on where "+" was never asked. */
    @Test fun chatOrTerminalIsOneChoice() {
        assertNull(oneForm(emptyMap()))
        assertNull(oneForm(mapOf("starts-chats.a" to true, "keep-keyboard" to false)))
        assertEquals(false, oneForm(mapOf("starts-chats.a" to true, "starts-chats.b" to false)))
        // What "+" was told stands over it.
        assertNull(oneForm(mapOf("starts-chats.b" to false, "new-tab-chat" to true)))
        assertNull(oneForm(mapOf("starts-chats.b" to false, "new-tab-chat" to false)))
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
        fun at(seconds: Long, locale: Locale) = ResetWords.at(seconds, now, zone, locale)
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
                for (tag in listOf("string", "item")) {
                    val nodes = document.getElementsByTagName(tag)
                    for (i in 0 until nodes.length) {
                        val node = nodes.item(i)
                        // Of what is counted, "name.one" and "name.other".
                        val name = if (tag == "string") node.attributes.getNamedItem("name").nodeValue
                            else (node.parentNode.attributes.getNamedItem("name") ?: continue).nodeValue + "." + (node.attributes.getNamedItem("quantity") ?: continue).nodeValue
                        found[name] = node.textContent.replace("\\'", "'").replace("\\\"", "\"")
                    }
                }
            }
            return found
        }

        private fun resolver(folder: String, locale: Locale): Words {
            val strings = table(folder)
            return { id, values ->
                val name = R.string::class.java.fields.firstOrNull { it.getInt(null) == id }?.name
                    ?: (R.plurals::class.java.fields.first { it.getInt(null) == id }.name + if (values[0] == 1) ".one" else ".other")
                String.format(locale, strings.getValue(name), *values)
            }
        }

        val english = resolver("values", Locale.ENGLISH)
        val turkish = resolver("values-tr", Locale.forLanguageTag("tr"))
    }
}
