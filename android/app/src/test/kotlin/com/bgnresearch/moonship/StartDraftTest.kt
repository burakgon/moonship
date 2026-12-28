package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import java.io.IOException
import java.nio.file.Files
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** Where nothing is written, chosen or picked yet. */
internal fun draftOf(folder: File = File("/nowhere")) = StartDraft("one", folder, CoroutineScope(Dispatchers.Unconfined))

/** What is written for new work is never lost: not as its page is left, not as the app is closed, and not where nobody told what came of a start. */
class StartDraftTest {
    private val folder = Files.createTempDirectory("new-work").toFile()
    private val shelf = object : StartShelf {
        override var rows: String? = null
        override var kinds: String? = null
        override suspend fun settle() {}
    }
    private val orbit = WorkspaceInfo("orbit", "orbit", "/w/orbit", "orbit", "/w/orbit", "main", emptyList(), true)
    private val retry = WorkspaceInfo("retry", "orbit", "/w/orbit", "Retry", "/w/trees/retry", "topic", emptyList(), true)
    private val notes = WorkspaceInfo("notes", "notes", "/w/notes", "notes", "/w/notes", "", emptyList(), false)

    @After fun clean() { folder.deleteRecursively() }

    private fun open() = StartDrafts(shelf, folder, CoroutineScope(Dispatchers.Unconfined))
    private fun picture(draft: StartDraft, name: String): ChatFile {
        val file = File(draft.folder.apply { mkdirs() }, name).apply { writeText("picture") }
        return ChatFile(name, "image/png", file.length(), file)
    }
    private fun StartDraft.add(name: String) = picture(this, name).also { file -> take(name, {}) { file } }
    private fun order(draft: StartDraft, source: WorkspaceInfo = orbit) =
        StartOrder(source, draft.ask.copy(computer = "studio", source = source), "claude", true, StartPlace.Main, true)

    @Test fun allOfItIsThereTheNextTimeTheAppOpens() {
        val before = open()
        val draft = before.begin()
        draft.choose(retry, "studio")
        draft.begin("Fix the flicker")
        draft.choose("claude@work", ModelPick("claude-haiku-5-5", "low"))
        draft.chat = false
        draft.place = StartPlace.From("topic")
        draft.ticks = StartTicks(setOf("web"), mapOf("server" to "topic"))
        draft.add("a.png")
        val gone = draft.add("b.png")
        before.keep()
        gone.file.delete()

        val drafts = open()
        val again = drafts.waiting("studio", "/w/orbit")!!
        assertEquals("Fix the flicker", again.words)
        assertEquals(listOf("claude@work", ModelPick("claude-haiku-5-5", "low"), false, StartPlace.From("topic")), listOf(again.agent, again.model, again.chat, again.place))
        assertEquals(draft.ticks, again.ticks)
        assertEquals("retry" to "retry", again.source?.id to again.row?.id)
        assertEquals(listOf("a.png"), again.files.map { it.name })
        // One that is not on the device any more is said, until the words are gone.
        assertEquals(listOf("b.png"), again.missing)
        assertNull(drafts.waiting("studio", "/w/notes"))
        assertNull(drafts.waiting("home"))
        assertSame(again, drafts.waiting())
    }

    @Test fun eachProjectKeepsItsOwnWordsAndTheLastOnesComeFirst() {
        val drafts = open()
        val one = drafts.begin().apply { choose(orbit, "studio"); begin("Fix it") }
        val other = drafts.begin().apply { choose(notes, "studio"); begin("Write it down") }
        drafts.left(one)
        assertSame(one, drafts.waiting())
        assertSame(other, drafts.waiting("studio", "/w/notes"))
        // Left with nothing in it nothing stays of it: what was chosen and not started is gone with the page.
        val empty = drafts.begin().apply { choose(orbit, "studio"); choose("codex") }
        drafts.left(empty)
        assertNull(drafts.byId(empty.id))
        assertSame(one, drafts.waiting("studio", "/w/orbit"))
    }

    @Test fun anotherProjectForgetsThePlaceAndKeepsTheWords() {
        val draft = open().begin()
        draft.choose(orbit, "studio")
        draft.begin("Fix it")
        draft.place = StartPlace.From("topic")
        // A second look at the two places leaves the branch that was chosen.
        draft.choose(folder = true)
        draft.choose(folder = false)
        assertEquals(StartPlace.From("topic"), draft.place)
        draft.choose(notes, "studio")
        assertNull(draft.place)
        assertEquals("Fix it", draft.words)
        draft.choose(folder = false)
        assertEquals(StartPlace.Main, draft.place)
    }

    @Test fun aFileStillReadGoesWithTheWordsItWasPickedFor() {
        val draft = open().begin()
        val read = CompletableDeferred<ChatFile>()
        var failed = 0
        draft.take("a.png", { failed++ }) { read.await() }
        draft.take("b.png", { failed++ }) { throw IOException() }
        // It holds the start back, and no other words get it.
        assertEquals(1 to 1, draft.reading.size to failed)
        assertFalse(draft.empty)
        read.complete(picture(draft, "a.png"))
        assertEquals(0 to listOf("a.png"), draft.reading.size to draft.files.map { it.name })
    }

    @Test fun theFilesOfWordsThatAreGoneGoWithThem() {
        val drafts = open()
        val sent = drafts.begin().apply { begin("Fix it"); add("a.png") }
        val away = drafts.begin().apply { begin("Not this"); add("b.png") }
        drafts.end(sent)
        assertFalse(sent.folder.exists())
        // Taken away by the person it can come back, until the app runs anew.
        drafts.drop(away)
        assertNull(drafts.byId(away.id))
        assertTrue(away.files.single().file.isFile)
        drafts.again(away)
        assertSame(away, drafts.waiting())
        drafts.drop(away)
        open()
        assertFalse(away.folder.exists())
    }

    // A start on its way.

    @Test fun aStartTheAppWasClosedOverIsNeitherLostNorSentTwice() {
        fun closed(change: Starting.() -> Unit): StartDraft {
            val drafts = open()
            val draft = drafts.begin().apply { choose(orbit, "studio"); begin("Fix it") }
            draft.start = Starting(draft, order(draft), setOf("orbit")).apply(change)
            drafts.keep()
            return open().byId(draft.id)!!
        }
        // Nobody was asked for it yet: words like any others.
        val before = closed {}
        assertNull(before.start)
        assertEquals("Fix it", before.words)
        // Asked for, and no answer: it may have started.
        val open = closed { asks("Fix it") }
        assertTrue(open.start!!.unsure && open.start!!.waits)
        assertNull(open.start!!.failure)
        assertEquals("Fix it" to setOf("orbit"), open.start!!.called to open.start!!.before)
        // Refused: why stays with the words.
        val refused = closed { asks("Fix it"); failure = "No room." }
        assertEquals("No room.", refused.problem)
        refused.begin("")
        assertFalse(refused.start!!.unsure)
        assertFalse(refused.start!!.waits)
    }

    @Test fun whatAStartMadeIsKnownByItsProjectItsNameAndThatItIsNew() {
        val draft = draftOf().apply { choose(orbit, "studio"); begin("Fix it") }
        var now = 1_000L
        val start = Starting(draft, order(draft), setOf("orbit", "old")) { now }
        fun listing(vararg rows: WorkspaceInfo) = ProjectListing(listOf(orbit, *rows))
        fun row(id: String, name: String, root: String = "/w/orbit", vararg terminals: Int) = WorkspaceInfo(id, "orbit", root, name, "/w/trees/$id", "ms/$id", terminals.toList())
        assertNull(start.listed(listing(row("new", "Fix it", terminals = intArrayOf(7)))))
        start.asks("Fix it")
        start.unsure = true
        start.failure = "No answer."
        assertTrue(start.waits)
        assertEquals(Starting.Fate.Came(7), start.fate(listing(row("new", "fix IT", terminals = intArrayOf(7)))))
        // One that was there before, another project's, or another name is no answer.
        for (other in listOf(row("old", "Fix it", terminals = intArrayOf(7)), row("new", "Fix it", "/w/notes", 7), row("new", "Fix it 2", terminals = intArrayOf(7))))
            assertEquals(Starting.Fate.Open, start.fate(listing(other)))
        // It is there and its Terminal is not told yet; and what the list does not have for so long did not start.
        now += Starting.LONGEST + 1
        assertEquals(Starting.Fate.Open, start.fate(listing(row("new", "Fix it"))))
        assertEquals(Starting.Fate.Never, start.fate(listing()))
        assertFalse(start.waits)
    }

    /** One in the project's own folder has no row before a Terminal of it is known: until then "Starting…" stands there. */
    @Test fun aStartHasItsRowUntilTheListHasOneForWhatItMade() {
        val draft = draftOf().apply { choose(orbit, "studio"); begin("Fix it") }
        fun row(folder: String, vararg terminals: Int) = ProjectListing(listOf(orbit, WorkspaceInfo("new", "orbit", "/w/orbit", "Fix it", folder, "main", terminals.toList())))
        val (own, branch) = "/w/orbit" to "/w/trees/new"
        val start = Starting(draft, order(draft), setOf("orbit")).apply { asks("Fix it") }
        fun stands(listing: ProjectListing, vararg known: Int) = start.stands(listing) { it in known }
        assertEquals(listOf(false, false, false, true), listOf(stands(ProjectListing(listOf(orbit))), stands(row(own)), stands(row(own, 7)), stands(row(own, 7), 7)))
        assertEquals(listOf(true, true), listOf(stands(row(branch)), stands(row(branch, 7))))
        // Its computer answered which Terminal it is.
        start.made = 7
        assertEquals(listOf(false, false, false, true), listOf(stands(row(own)), stands(row(own, 7)), stands(row(own, 7, 8), 8), stands(row(own, 7), 7)))
        assertTrue(stands(row(branch, 7)))
    }

    @Test fun aNameIsOneStartsUntilTheListHasItOrNothingCanComeOfItAnyMore() {
        val drafts = open()
        fun start(words: String): Starting {
            val draft = drafts.begin().apply { choose(orbit, "studio"); begin(words) }
            return Starting(draft, order(draft)).also { draft.start = it }
        }
        val first = start("Fix it").apply { asks("Fix it") }
        val second = start("Fix it")
        assertEquals(setOf("fix it"), drafts.named("studio", "/w/orbit", second))
        assertEquals(emptySet<String>(), drafts.named("studio", "/w/orbit", first))
        assertEquals(emptySet<String>(), drafts.named("studio", "/w/notes", second))
        // Given up it may still come up under it; the list then has it.
        drafts.holds(first)
        drafts.end(first.draft)
        assertEquals(setOf("fix it"), drafts.named("studio", "/w/orbit", second))
        drafts.listed("studio", ProjectListing(listOf(orbit, retry.copy(name = "Fix it"))))
        assertEquals(emptySet<String>(), drafts.named("studio", "/w/orbit", second))
    }

    @Test fun wordsSentOnceMoreAreKnownAsTheSame() {
        val draft = draftOf(folder).apply { choose(orbit, "studio"); begin("Fix it") }
        draft.start = Starting(draft, order(draft))
        draft.sent(draft.start!!.order.ask)
        assertTrue(draft.unchanged)
        draft.choose("codex")
        assertFalse(draft.unchanged)
        assertNotNull(draft.start)
    }

    @Test fun theWordsOfTheAppOfBeforeAreThere() {
        val draft = open().begin()
        draft.begin("Fix it")
        draft.begin("Something else")
        assertEquals("Fix it", draft.words)
    }
}
