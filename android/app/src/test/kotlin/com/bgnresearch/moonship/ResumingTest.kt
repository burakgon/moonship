package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.junit.Assert.*
import org.junit.Test

/** "Resume a Conversation" as the window has it (`app/finder.rs`, `app/window/resuming.rs`), on the phone. */
class ResumingTest {
    private val now = 1_797_000_000_000L
    private val minute = 60_000L

    private fun talk(title: String, agent: String, folder: String, ago: Long, chat: Boolean = agent != "antigravity",
        running: Boolean = false, terminal: Int? = null) = Conversation(agent, title, title, folder, now - ago, chat, running, terminal)

    private val orbit = WorkspaceInfo("o", "orbit", "/w/orbit", "orbit", "/w/orbit", "main", listOf(1))
    private val flaky = WorkspaceInfo("f", "orbit", "/w/orbit", "Flaky test", "/w/.worktrees/flaky", "ms/flaky", listOf(2))
    private val atlas = WorkspaceInfo("a", "Atlas", "/w/atlas", "atlas", "/w/atlas", "main", listOf(3))
    private val listing = ProjectListing(listOf(orbit, flaky, atlas), conversations = true)

    private val told = listOf(
        talk("Flaky bridge test on Linux", "claude", "/w/orbit", 3 * minute),
        talk("Skip idle frames", "claude", "/w/.worktrees/flaky", 20 * minute, terminal = 2),
        talk("Profile the startup", "claude", "/w/atlas/crates/core", 40 * minute, running = true),
        talk("Rename the socket", "codex", "/w/orbit/crates/bridge", 3 * 60 * minute),
        talk("Smaller previews", "antigravity", "/w/atlas", 7 * 24 * 60 * minute),
        talk("Outline the talk", "codex", "/home/someone/notes", 5 * 7 * 24 * 60 * minute),
        // A folder that only begins like the project's is not in it.
        talk("Orbital mechanics", "claude", "/w/orbit-old", 6 * 7 * 24 * 60 * minute),
    )

    private fun titles(rows: List<Conversation>) = rows.map { it.title }

    @Test fun thoseOfTheProjectInFrontComeFirstAndTheRestAfterEachNewestFirst() {
        val shelf = shelf(told, Belongs.of(listing, flaky), "")
        assertEquals(listOf("Flaky bridge test on Linux", "Skip idle frames", "Rename the socket"), titles(shelf.here))
        assertEquals(listOf("Profile the startup", "Smaller previews", "Outline the talk", "Orbital mechanics"), titles(shelf.other))
        assertEquals("its name stands over its own", "orbit", Belongs.of(listing, flaky).front)
        // Without a project in front, one list and no heading.
        val alone = Belongs.of(listing, null)
        val all = shelf(told, alone, "")
        assertEquals(emptyList<String>(), titles(all.here))
        assertEquals(titles(told), titles(all.other))
        assertNull(alone.front)
        // Nothing told, or nothing found.
        assertFalse(all.empty)
        assertTrue(shelf(emptyList(), alone, "").empty)
        assertTrue(shelf(told, Belongs.of(listing, orbit), "socket notes").empty)
    }

    @Test fun aProjectsPageOffersThoseOfItsOwnThatRest() {
        // One that is open has its row in the list, and one that runs elsewhere is not begun twice.
        assertEquals(listOf("Flaky bridge test on Linux", "Rename the socket"), titles(resting(told, listing, orbit)))
        assertEquals(listOf("Smaller previews"), titles(resting(told, listing, atlas)))
        assertEquals(20, resting(List(30) { talk("Talk $it", "claude", "/w/atlas", it * minute) }, listing, atlas).size)
    }

    /** Under the field of a chat in which nothing was said yet stand those of its agent, of where it works. */
    @Test fun anUntouchedChatOffersThoseOfItsAgentInItsFolder() {
        fun offered(agent: AgentProgram?, folder: String, whole: Boolean = true) = titles(instead(told, agent, folder, whole))
        assertEquals(listOf("Flaky bridge test on Linux"), offered(AgentProgram.Claude, "/w/orbit"))
        assertEquals("of a folder in it, too", listOf("Rename the socket"), offered(AgentProgram.Codex, "/w/orbit"))
        assertEquals("a folder of no project is that one alone", emptyList<String>(), offered(AgentProgram.Codex, "/w/orbit", whole = false))
        assertEquals("one that runs elsewhere is not begun twice", emptyList<String>(), offered(AgentProgram.Claude, "/w/atlas"))
        assertEquals("one that is open has its tab", emptyList<String>(), offered(AgentProgram.Claude, "/w/.worktrees/flaky"))
        assertEquals("what goes on in its Terminal alone takes no chat's place", emptyList<String>(), offered(AgentProgram.Antigravity, "/w/atlas"))
        assertEquals(emptyList<String>(), offered(null, "/w/orbit"))
        assertEquals(emptyList<String>(), offered(AgentProgram.Claude, ""))
        assertEquals(6, instead(List(30) { talk("Talk $it", "claude", "/w/atlas", it * minute) }, AgentProgram.Claude, "/w/atlas", true).size)
        // The copy another account has of one that is open is not open.
        val studio = talk("A game studio", "claude", "/w/game", minute, terminal = 61).copy(profile = "claude@work")
        val copy = studio.copy(terminal = null, profile = "claude@home")
        assertEquals(listOf(copy), instead(listOf(studio, copy), AgentProgram.Claude, "/w/game", true))
    }

    @Test fun anotherProjectIsNamedByTheWorkspaceItIsInElseByItsFolder() {
        val belongs = Belongs.of(listing, orbit)
        assertEquals("Atlas", belongs.project("/w/atlas"))
        assertEquals("Atlas", belongs.project("/w/atlas/crates/core"))
        assertEquals("orbit", belongs.project("/w/.worktrees/flaky"))
        assertEquals("notes", belongs.project("/home/someone/notes"))
        assertEquals("orbit-old", belongs.project("/w/orbit-old/"))
        assertTrue(belongs.here("/w/orbit/crates/bridge") && belongs.here("/w/.worktrees/flaky"))
        assertFalse(belongs.here("/w/orbit-old"))
    }

    @Test fun everyWordTypedIsFoundInTitleAgentProjectOrFolderAsTheAppFindsWords() {
        fun found(typed: String, front: WorkspaceInfo? = orbit) = shelf(told, Belongs.of(listing, front), typed).let { titles(it.here + it.other) }
        assertEquals(listOf("Rename the socket", "Outline the talk"), found("codex"))
        assertEquals(listOf("Rename the socket"), found("SOCKET codex"))
        assertEquals(listOf("Profile the startup", "Smaller previews"), found("atlas"))
        assertEquals(listOf("Smaller previews"), found("antigravity atlas"))
        assertEquals(listOf("Outline the talk"), found("notes talk"))
        assertEquals(listOf("Skip idle frames"), found("worktrees idle"))
        assertEquals(emptyList<String>(), found("socket notes"))
        // Turkish ı and i, upper and lower case, alike.
        val turkish = listOf(talk("Seçiciyi yeniden çiz 🎨", "claude", "/w/orbit", minute), talk("Işık ayarı", "codex", "/w/İzmir", minute))
        fun turkishFound(typed: String) = shelf(turkish, Belongs.of(listing, null), typed).other.map { it.title }
        assertEquals(listOf("Seçiciyi yeniden çiz 🎨"), turkishFound("SECICIYI CIZ"))
        assertEquals(listOf("Işık ayarı"), turkishFound("isik izmir"))
        assertEquals(listOf("Işık ayarı"), turkishFound("IŞIK"))
        assertEquals(listOf("Seçiciyi yeniden çiz 🎨"), turkishFound("claude code"))
    }

    @Test fun howLongAgoIsSaidInTheShortestWordsAndAComputerAheadOfThePhoneSaysNow() {
        assertEquals(Ago.Now to 0L, ago(now, now - 59_000))
        assertEquals(Ago.Now to 0L, ago(now, now + 5 * minute))
        assertEquals(Ago.Minutes to 12L, ago(now, now - 12 * minute - 30_000))
        assertEquals(Ago.Hours to 3L, ago(now, now - 3 * 60 * minute - 59 * minute))
        assertEquals(Ago.Days to 2L, ago(now, now - 2 * 24 * 60 * minute))
        assertEquals(Ago.Weeks to 5L, ago(now, now - 5 * 7 * 24 * 60 * minute))
        assertEquals(Ago.Years to 1L, ago(now, now - 366 * 24 * 60 * minute))
    }

    @Test fun aPressGoesToTheTabThatHasItRefusesOneThatRunsElsewhereAndElseResumesItAsTheComputerCan() {
        val shown = setOf(2)
        fun press(row: Conversation, chat: Boolean? = null) = row.press(shown::contains, chat)
        assertEquals(Press.Show(2), press(told[1]))
        // Open in a Terminal the phone does not know yet: the computer answers that Terminal.
        assertEquals(Press.Resume(true), press(told[1].copy(terminal = 9)))
        assertEquals(Press.Elsewhere, press(told[2]))
        assertEquals(Press.Elsewhere, press(told[2], chat = false))
        // As a chat where the computer says it can; in a Terminal where asked, or where it cannot.
        assertEquals(Press.Resume(true), press(told[0]))
        assertEquals(Press.Resume(false), press(told[0], chat = false))
        assertEquals(Press.Resume(false), press(told[4]))
        assertEquals(Press.Resume(false), press(told[4], chat = true))
    }

    /** What a press does already is not offered a second time. */
    @Test fun aLongPressOffersTheTerminalWhereAPressGoesOnAsAChat() {
        assertEquals(listOf(false), told[0].offers)
        assertEquals("it goes on in a Terminal anyway", emptyList<Boolean>(), told[4].offers)
        assertEquals("open", emptyList<Boolean>(), told[1].offers)
        assertEquals("elsewhere", emptyList<Boolean>(), told[2].offers)
    }

    /** One known from what Moonship keeps of its chat has no session of its agent to open in a Terminal. */
    @Test fun aChatKnownFromWhatWasKeptOfItIsOfferedNoTerminalAndIsFoundByItsAgentsName() {
        val gemini = talk("Draw the moon", "gemini", "/w/orbit", minute)
        assertEquals(listOf(false), gemini.offers)
        val kept = gemini.copy(journal = true)
        assertEquals(emptyList<Boolean>(), kept.offers)
        assertEquals(Press.Resume(true), kept.press({ false }))
        val rows = listOf(kept, talk("Draw the sun", "pi", "/w/orbit", minute), talk("Draw a star", "opencode", "/w/orbit", minute))
        fun found(typed: String) = titles(shelf(rows, Belongs.of(listing, orbit), typed).here)
        assertEquals(listOf("Draw the moon"), found("gemini cli"))
        assertEquals(listOf("Draw the sun"), found("draw pi"))
        assertEquals(titles(rows), found("draw"))
    }

    @Test fun aRefusalIsTheComputersSentenceAndALostAnswerAsksToLookFirst() {
        assertEquals(ResumeNote.Said("Its folder is gone: /w/gone"), LinkException(Failure.Remote, "Its folder is gone: /w/gone").refusal())
        assertEquals(ResumeNote.Said("� hidden"), LinkException(Failure.Remote, "\u202e hidden").refusal())
        for (lost in listOf(LinkException(Failure.Timeout), LinkException(Failure.Offline), LinkException(Failure.Remote, ""), IllegalStateException()))
            assertEquals(ResumeNote.Own(R.string.resume_check), lost.refusal())
        assertEquals(ResumeNote.Said(RUNNING), ResumeNote.Said("This conversation is running outside Moonship. Resume it once it has ended there."))
        // What could not be read says so, with the computer's words where it gave them.
        assertEquals(ResumeNote.Own(R.string.resume_unread), LinkException(Failure.Timeout).unread())
        assertEquals(ResumeNote.Said("Update Moonship on this computer."), LinkException(Failure.Remote, "Update Moonship on this computer.").unread())
    }

    @Test fun theListsSearchShowsAFewThatMatchNewestFirst() {
        assertEquals(listOf("Flaky bridge test on Linux", "Skip idle frames", "Profile the startup", "Orbital mechanics"),
            titles(inSearch(told, listing, "claude")))
        assertEquals(emptyList<String>(), titles(inSearch(told, listing, "")))
        assertEquals(listOf("Rename the socket"), titles(inSearch(told, listing, "socket")))
    }
}
