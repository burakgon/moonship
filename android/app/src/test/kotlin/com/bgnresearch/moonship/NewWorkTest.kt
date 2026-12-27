package com.bgnresearch.moonship

import com.bgnresearch.moonship.NewTabTest.Companion.english
import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.util.Locale
import java.util.TimeZone
import org.json.JSONObject
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the page of new work opens on, where it goes and what is said of it, by all that was chosen and all that its computer told. */
class NewWorkTest {
    private val claude = AgentProfile("claude", "claude", "Claude Code")
    private val work = AgentProfile("claude@work", "claude", "Claude Code · Work", "Work", fallback = "claude")
    private val codex = AgentProfile("codex", "codex", "Codex")
    private val orbit = WorkspaceInfo("orbit", "orbit", "/w/orbit", "orbit", "/w/orbit", "main", emptyList(), true)
    private val retry = WorkspaceInfo("retry", "orbit", "/w/orbit", "Retry", "/w/trees/retry", "topic", emptyList(), true)
    private val notes = WorkspaceInfo("notes", "notes", "/w/notes", "notes", "/w/notes", "", emptyList(), false)
    private val clock = PlanClock(1_800_000_000, TimeZone.getTimeZone("UTC"), Locale.ENGLISH)

    private fun listing(last: LastStart? = null, named: Boolean = true, rows: List<WorkspaceInfo> = listOf(orbit, retry, notes), profiles: List<AgentProfile>? = listOf(claude, work, codex),
        chats: List<String> = listOf("claude")) = ProjectListing(rows, listOf("claude", "codex"), named, true, listOf("claude", "codex"), chats, false, profiles, last)
    private fun there(listing: ProjectListing = listing(), last: String? = null, chats: Boolean = true, plans: Map<String, PlanReading> = emptyMap(),
        models: Map<String, List<AgentModel>> = emptyMap(), atWork: (String) -> List<Worker> = { emptyList() }, known: Boolean = true, reached: Boolean = true): StartThere {
        fun reading(profile: AgentProfile) = plans[profile.id]
        return StartThere("studio", "Studio", listing, known, reached, chats = chats, last = last, reading = ::reading, models = models, atWork = atWork, standIn = { one ->
            if (reading(one)?.let { PlanStanding.usedUp(it, clock.now) } == null) null
            else listing.profiles?.firstOrNull { it.id == one.fallback }?.let { StandIn(it, "") }
        })
    }
    private fun draft(item: WorkspaceInfo? = orbit) = draftOf().also { if (item != null) it.choose(item, "studio") }
    private fun branches(vararg names: String, changed: Int? = null, main: String? = null) = StartBranches("studio", "orbit", "/w/orbit",
        names.map { BranchBase("0".repeat(64), it, if (it == main) "Default branch" else if (it.startsWith("origin/")) "Remote branch" else "Local branch", "d277d5201") }, changed, BranchNaming())
    private fun usedUp(resets: Long? = clock.now + 3600) = PlanReading("Max", listOf(PlanWindow(PlanWindow.Kind.FiveHours, "", 100.0, resets, true)), 0, read = clock.now)
    private val signedOut = PlanReading(problem = PlanReading.Problem.SignedOut)

    // What it opens on.

    @Test fun itOpensAsTheProjectWasLastStartedElseWithAnAgentThatAnswers() {
        val draft = draft()
        val last = there(listing(LastStart("codex", null)))
        assertEquals("codex", StartNow(last, draft).agent)
        assertFalse(StartNow(last, draft).chat)
        draft.choose("claude@work")
        assertEquals("claude@work" to true, StartNow(last, draft).let { it.agent to it.chat })
        draft.choose("")
        assertEquals("" to false, StartNow(last, draft).let { it.agent to it.chat })
        // Nothing was ever started: the first that is signed in, not a Terminal only.
        assertEquals("claude", StartNow(there(), draft()).agent)
        assertEquals("claude@work", StartNow(there(plans = mapOf("claude" to signedOut)), draft()).agent)
        assertEquals("claude", StartNow(there(plans = mapOf("claude" to signedOut, "claude@work" to signedOut, "codex" to signedOut)), draft()).agent)
        assertEquals("", StartNow(there(listing(profiles = emptyList())), draft()).agent)
        // One that tells no default goes by what this phone started there last.
        assertEquals("codex", StartNow(there(last = "codex"), draft()).agent)
    }

    @Test fun itOpensOnTheDefaultsAndNotOnWhatWasUsedLast() {
        fun row(always: String?, place: LastStart.Place?) = listOf(WorkspaceInfo("orbit", "orbit", "/w/orbit", "orbit", "/w/orbit", "main", emptyList(), true,
            lastStart = LastStart("codex", LastStart.Place.Branch, always, place)), retry, notes)
        fun now(computer: LastStart.Place, always: String? = null, place: LastStart.Place? = null, named: Boolean = true) =
            StartNow(there(listing(LastStart("codex", computer, always = "claude@work"), named, row(always, place)), last = "codex"), draft())
        assertEquals("claude@work" to StartPlace.Folder, now(LastStart.Place.Folder).let { it.agent to it.place })
        assertEquals(StartPlace.Main, now(LastStart.Place.Branch).place)
        // The project's own choice stands over the computer's.
        assertEquals("claude" to StartPlace.Main, now(LastStart.Place.Folder, "claude", LastStart.Place.Branch).let { it.agent to it.place })
        // One that keeps one row for a folder starts a branch.
        assertEquals(StartPlace.Main, now(LastStart.Place.Folder, named = false).place)
    }

    /** An agent somebody starts there meanwhile, on another device, changes neither the agent nor the place in front of the person. */
    @Test fun whatIsStartedElsewhereChangesNothingUnderTheWords() {
        val draft = draft()
        fun started(profile: String) = there(listing(LastStart(profile, null)))
        draft.hold(StartNow(started("codex"), draft))
        // Until something is written the page says what the computer's next list says.
        draft.hold(StartNow(started("claude"), draft))
        assertEquals("claude", StartNow(started("claude"), draft).agent)
        draft.begin("Fix it")
        assertEquals("claude" to true, StartNow(there(listing(LastStart("codex", null)), chats = false), draft).let { it.agent to it.chat })
        // Where nothing was started yet it is the first offered, also once its plan says that it is signed out.
        val first = draft()
        first.hold(StartNow(there(), first))
        first.begin("Fix it")
        assertEquals("claude", StartNow(there(plans = mapOf("claude" to signedOut)), first).agent)
    }

    @Test fun theModelChosenIsOfTheAgentItWasChosenFor() {
        val draft = draft()
        draft.begin("Fix it")
        draft.choose("claude@work", ModelPick("claude-haiku-5-5"))
        val order = StartNow(there(), draft).order()!!
        assertEquals(listOf("--model", "claude-haiku-5-5"), order.choice)
        assertEquals("chat:claude@work", order.program)
        draft.choose("claude@work")
        assertEquals("claude-haiku-5-5", draft.model?.id)
        draft.choose("codex")
        assertNull(draft.model)
        assertEquals("agent:codex" to emptyList<String>(), StartNow(there(), draft).order()!!.let { it.program to it.choice })
    }

    /** Used up, its fallback starts in its place, on the model chosen where both are of one agent. What was chosen stays what was chosen. */
    @Test fun aUsedUpAccountStartsTheOneItNames() {
        val draft = draft()
        draft.begin("Fix it")
        draft.choose("claude@work", ModelPick("claude-haiku-5-5"))
        val now = StartNow(there(plans = mapOf("claude@work" to usedUp())), draft)
        val order = now.order()!!
        assertEquals(listOf("claude", "chat:claude", "claude@work"), listOf(order.agent, order.program, order.ask.agent))
        assertEquals(listOf("--model", "claude-haiku-5-5"), order.choice)
        assertEquals("claude@work", now.agent)
        assertEquals("Work’s plan is used up until 09:00. Claude Code starts instead.", now.spent(english, clock))
        // Without another it starts itself, as it was chosen.
        draft.choose("claude")
        val alone = StartNow(there(plans = mapOf("claude" to usedUp(null))), draft)
        assertEquals("claude", alone.order()!!.agent)
        assertEquals("Claude Code’s plan is used up.", alone.spent(english, clock))
        // Another agent gets no model of this one's, and a Terminal where it cannot chat.
        val other = there(listing(profiles = listOf(claude.copy(fallback = "codex"), codex)), plans = mapOf("claude" to usedUp()))
        draft.choose("claude", ModelPick("claude-haiku-5-5"))
        assertEquals("agent:codex" to emptyList<String>(), StartNow(other, draft).order()!!.let { it.program to it.choice })
    }

    // Where it goes.

    @Test fun theProjectsOwnFolderAndANewBranchAreBothInSight() {
        val words = StartWords(english, Locale.ENGLISH)
        fun halves(there: StartThere, draft: StartDraft, read: StartBranches?) = StartNow(there, draft, read).halves(words).map { Triple(it.title, it.chosen, it.alone) }
        val folder = listing(LastStart("claude", LastStart.Place.Folder, always = "claude"))
        val both = branches("main", "topic", changed = 3)
        assertEquals(listOf(Triple("Project Folder", true, false), Triple("New Branch", false, false)), halves(there(folder), draft(), both))
        val now = StartNow(there(folder), draft(), both).halves(words)
        // Where a sentence has no room for all of it there is a shorter one, which is true too.
        assertEquals(StartHalf.Says.Plain(listOf("On main, with your 3 uncommitted files", "On main")), now[0].says)
        assertEquals("From main, in a folder of its own", (now[1].says as StartHalf.Says.Plain).words)
        // Someone at work there is said before the files.
        assertEquals(StartHalf.Says.Busy("Codex is at work there now"), StartNow(there(folder, atWork = { listOf(Worker("Codex")) }), draft(), both).halves(words)[0].says)
        // Without Git, and before the first commit, there is nothing to choose; a computer that keeps one row for a folder starts a branch.
        assertEquals(listOf(Triple("Project Folder", true, true)), halves(there(folder), draft(notes), null))
        assertEquals(StartPlace.Folder, StartNow(there(folder), draft(), branches()).place)
        assertEquals(listOf(Triple("New Branch", true, true)), halves(there(listing(named = false)), draft(), both))
    }

    @Test fun aRowsOwnFolderIsOnePlaceUntilAnotherIsAskedFor() {
        val words = StartWords(english, Locale.ENGLISH)
        val draft = draft(retry)
        draft.place = StartPlace.Row
        val now = StartNow(there(), draft)
        assertEquals("Retry" to StartHalf.Says.Plain("On topic, in the folder it already has"), now.halves(words).single().let { it.title to it.says })
        assertEquals("retry" to StartPlace.Row, now.order()!!.let { it.source.id to it.place })
        // Back to the two: the work goes in the project's own folder, not in the row's.
        draft.place = StartPlace.Folder
        assertEquals("orbit" to StartPlace.Folder, StartNow(there(), draft).order()!!.let { it.source.id to it.place })
        // The row went meanwhile: nothing goes into another one's folder.
        draft.place = StartPlace.Row
        assertEquals(StartPlace.Main, StartNow(there(listing(rows = listOf(orbit, notes))), draft).place)
    }

    @Test fun aNewBranchNamesTheOneItStartsFromAndIsNamedByTheWords() {
        fun from(read: StartBranches) = StartNow(there(), draft(), read).defaultBase?.name
        assertEquals("origin/main", from(branches("topic", "origin/main", main = "origin/main")))
        assertEquals("main", from(branches("main", "topic")))
        assertNull(from(branches()))
        assertEquals("ms/fix-login", StartNow(there(), draft(), branches("main")).branch("Fix login"))
        assertEquals("ms/fix-login-2", StartNow(there(), draft(), branches("main", "ms/fix-login")).branch("Fix login"))
        assertNull(StartNow(there(), draft(), branches("main")).branch("  "))
    }

    // Whether it can go, and what is said.

    @Test fun whatIsWrittenStaysWithItsProjectAndSaysWhereThatIsGone() {
        val draft = draft(notes)
        draft.begin("Write it down")
        val now = StartNow(there(listing(rows = listOf(orbit))), draft)
        assertTrue(now.gone)
        assertFalse(now.ready)
        assertEquals("notes", now.source?.id)
        assertEquals("notes is no longer on Studio. Choose another project.", now.stays(english))
        // With nothing written it is the first project that is there.
        assertEquals("orbit", StartNow(there(listing(rows = listOf(orbit))), draft(notes)).source?.id)
        // Not reached, it stays as it was told last, and waits.
        assertEquals("notes" to false, StartNow(there(reached = false), draft).let { it.source?.id to it.ready })
    }

    @Test fun aChatBeginsWithWordsAndATerminalNeedsNone() {
        assertFalse(StartNow(there(), draft()).ready)
        val terminal = draft().apply { choose("") }
        assertTrue(StartNow(there(), terminal).ready)
        assertTrue(StartNow(there(), draft().apply { choose("codex") }).ready)
        val folder = there(listing(LastStart("codex", LastStart.Place.Folder, always = "codex")))
        // Without words, in a folder that is there: a tab of it, and no work of its own.
        assertTrue(StartNow(folder, draft()).order()!!.tab)
        assertFalse(StartNow(there(), terminal).order()!!.tab)
        assertFalse(StartNow(folder, draft().apply { begin("Fix it") }).order()!!.tab)
    }

    @Test fun theLineOverTheFieldSaysTheOneThingThatMattersMost() {
        val draft = draft()
        draft.choose("claude@work")
        fun claim(there: StartThere, away: Boolean = false, sent: Boolean = false, slow: Boolean = false, unread: String? = null) =
            StartNow(there, draft).claim(english, clock, away, sent, slow, unread)
        assertNull(claim(there()))
        assertTrue(claim(there(plans = mapOf("claude@work" to signedOut))) is StartClaim.Stays)
        // In a Terminal the agent asks for the sign-in itself.
        draft.chat = false
        assertNull(claim(there(plans = mapOf("claude@work" to signedOut))))
        draft.chat = null
        assertTrue(claim(there(plans = mapOf("claude@work" to usedUp()))) is StartClaim.Spent)
        draft.refused("No room.")
        assertEquals(StartClaim.Failed("No room."), claim(there(plans = mapOf("claude@work" to usedUp()))))
        // Gone with the next change.
        draft.begin("Fix it")
        assertNull(claim(there()))
        val waits = there(known = false)
        assertNull(claim(waits))
        assertEquals(StartClaim.Waits, claim(waits, slow = true))
        assertEquals(StartClaim.Unread("It could not be read."), claim(waits, slow = true, unread = "It could not be read."))
        assertEquals(StartClaim.Sent, claim(waits, sent = true, slow = true))
        assertEquals(StartClaim.Net, claim(waits, away = true, sent = true))
    }

    /** Names after "@" go along with the words, and those that are no files where the work goes now are named. */
    @Test fun aFileThatIsNotWhereTheWorkGoesIsNamed() {
        assertEquals(listOf("src/draw.rs", "notes.md"), namesIn("Look at @src/draw.rs, then at @notes.md. Ask ada@example.com, or @."))
        val draft = draft()
        fun claim(vararg names: String) = StartNow(there(), draft).claim(english, clock, away = false, sent = false, slow = false, unread = null, names = names.toList())
        assertNull(claim())
        assertEquals(StartClaim.Stays("Not there: @src/draw.rs, @notes.md"), claim("src/draw.rs", "notes.md"))
        // Why the last start failed comes first.
        draft.refused("No room.")
        assertEquals(StartClaim.Failed("No room."), claim("src/draw.rs"))
    }

    /** In a folder that is no project each of them is looked for where it would lie, and each of those folders is read once. */
    @Test fun aFolderIsLookedForTheNamedFilesAlone() = runBlocking<Unit> {
        val read = mutableListOf<String>()
        val lies = mapOf<String, Set<String>?>("/home/ada/photos" to setOf("notes.md", "src"), "/home/ada/photos/src" to setOf("a.py"), "/home/ada/photos/old" to emptySet(), "/home/ada/photos/shut" to null)
        val names = listOf("notes.md", "README.md", "src/a.py", "src/b.py", "src/", "old/c.py", "shut/d.py")
        assertEquals(listOf("README.md", "src/b.py", "old/c.py"), lost(names, "/home/ada/photos") { read += it; lies.getValue(it) })
        assertEquals(listOf("/home/ada/photos", "/home/ada/photos/src", "/home/ada/photos/old", "/home/ada/photos/shut"), read)
        // The home folder, by the name it has for a computer that was not asked for it.
        assertEquals(listOf("README.md"), lost(listOf("README.md"), ".") { assertEquals(".", it); setOf("notes.md") })
    }

    /** Codex's commands go without the project's variables in a Terminal: the page says it of the accounts and the project its computer told, where a chat could be
     * chosen, after a plan that is used up. */
    @Test fun thePageSaysThatCodexGoesWithoutTheVariablesInATerminal() {
        val draft = draft()
        draft.choose("codex")
        draft.chat = false
        val chats = listing(chats = listOf("claude", "codex"))
        fun told(from: String?, computer: String = "studio", root: String = "/w/orbit") =
            StartWithheld.of(computer, root, JSONObject("""{"version":1,"branch":"work/{name}","variables":{"KEY":"secret"}${from?.let { ""","withheldFrom":[$it]""" }.orEmpty()}}"""))
        fun claim(there: StartThere = there(chats), told: StartWithheld? = told(""""codex","codex@work"""")) =
            StartNow(there, draft, null, told).claim(english, clock, away = false, sent = false, slow = false, unread = null)
        // Its Codex can be no chat: nothing is said of one.
        assertNull(claim(there()))
        assertEquals(StartClaim.Withheld, claim())
        draft.chat = true
        assertNull(claim())
        draft.chat = false
        // Told an effort, it runs them by itself.
        draft.choose("codex", ModelPick("gpt-6", "high"))
        assertNull(claim())
        draft.choose("codex", ModelPick("gpt-6"))
        assertEquals(StartClaim.Withheld, claim())
        assertTrue(claim(there(chats, plans = mapOf("codex" to usedUp()))) is StartClaim.Spent)
        // Another computer told it, or it is of another project or account, or of nobody; an older computer says nothing of it.
        val codex = """"codex""""
        for (other in listOf(told(codex, computer = "elsewhere"), told(codex, root = "/w/notes"), told(""""codex@work""""), told(""), told(null), null)) assertNull(claim(told = other))
        draft.choose("claude")
        assertNull(claim())
        draft.choose("codex")
        assertEquals(StartClaim.Withheld, claim())
        draft.choose(notes, "studio")
        assertNull(claim())
        // A project without Git has variables as well.
        assertEquals(StartClaim.Withheld, claim(told = told(codex, root = "/w/notes")))
    }

    @Test fun wordsTooLongToStartWithGoAsAChatOrNotAtAll() {
        val draft = draft()
        draft.begin("ş".repeat(9_000))
        assertTrue(draft.long)
        // A chat gets them once it is there.
        assertTrue(StartNow(there(), draft).let { it.ready && it.order()!!.byLine })
        draft.chat = false
        assertFalse(StartNow(there(), draft).ready)
        assertEquals("That is too long for a first message. Shorten it, or start it as a chat.", StartNow(there(), draft).stays(english))
        draft.choose("codex")
        assertEquals("That is too long for a first message. Shorten it.", StartNow(there(), draft).stays(english))
    }
}
