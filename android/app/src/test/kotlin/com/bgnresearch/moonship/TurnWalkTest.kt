package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Places
import com.bgnresearch.moonship.bridge.TurnLook
import com.bgnresearch.moonship.bridge.TurnTo
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A conversation without a project on the page of where it goes on: what is chosen beforehand, what each choice says and asks for, and what is in the way. */
class TurnWalkTest {
    private fun walk(one: Boolean = false, steps: Walk.() -> Unit) = Walk(one).steps()

    private fun made(vararg names: String, works: String? = null) = names.map { TurnLook.Own("$USUAL/$it", works = it == works) }
    /** One that was begun in the home folder and works there still. */
    private fun told(vararg own: TurnLook.Own, now: String = HOME, project: TurnLook.Its? = null, loose: List<String> = emptyList(), ends: List<String> = emptyList(), prompt: String = "") =
        TurnLook(can = true, agent = "Claude Code", now = now, own = own.toList(), project = project, loose = loose, ends = ends, prompt = prompt)

    @Test fun theFolderItMadeIsWhereItGoes() = walk {
        assertTrue(turn(told(*made("photo-names").toTypedArray()), pressed = "$USUAL/photo-names"))
        assertEquals(StartKind.New, draft.kind)
        stands("photo-names", "Studio", "~/Developer/photo-names")
        says("Made in this conversation. It becomes a project as it is.")
        button("Turn into Project")
        assertEquals(listOf("✓ photo-names: Made in this conversation", "New Folder: Empty, with Git"), halves())
        assertEquals(TurnTo.Own("$USUAL/photo-names"), turns)
        // Or an empty one, which only wants its name.
        mark()
        page.room(StartRoom.Fresh)
        assertEquals("name", keys)
        says("A new folder, empty, with Git.")
        button("… Name It")
        assertNull(turns)
        assertEquals(listOf("photo-names: Made in this conversation", "✓ New Folder: Empty, with Git"), halves())
        name("photos")
        stands("photos", "Studio", "~/Developer / photos")
        button("Turn into Project")
        assertEquals(TurnTo.New("$USUAL/photos", "photos"), turns)
        // A name that is taken leads to what has it, and moves nothing.
        name("orbit")
        says("That name is taken on Studio.", "Switch to It")
        button("… Change the Name")
        assertNull(turns)
        act("Switch to It")
        assertEquals(StartKind.Project, draft.kind)
        stands("orbit", "Studio", "~/Developer/orbit")
        says("The conversation goes on there.")
        button("Move to It")
        assertEquals(TurnTo.Project(studio.row("orbit").id), turns)
        // And back to the folder it made.
        kind(StartKind.New)
        page.room(StartRoom.Own)
        stands("photo-names", "Studio", "~/Developer/photo-names")
        button("Turn into Project")
    }

    @Test fun aFolderThatWasPressedAndIsGoneIsTold() = walk {
        assertFalse(turn(told(*made("photo-names").toTypedArray()), pressed = "$USUAL/gone"))
        stands("photo-names", "Studio", "~/Developer/photo-names")
        assertFalse(turn(told(), pressed = "$USUAL/gone"))
        button("… Name It")
        // One of several leads to the very one.
        assertTrue(turn(told(*made("one", "two").toTypedArray()), pressed = "$USUAL/two"))
        stands("two", "Studio", "~/Developer/two")
    }

    @Test fun onlyTalkWantsAName() = walk {
        turn(told())
        says("A new folder, empty, with Git.")
        button("… Name It")
        assertEquals(emptyList<String>(), halves())
        // None is made up.
        assertEquals("", name)
        name("walks")
        says("A new folder, empty, with Git.")
        button("Turn into Project")
        assertEquals(TurnTo.New("$USUAL/walks", "walks"), turns)
        // Nothing is cloned from here.
        name("https://github.com/charmbracelet/gum")
        says("That is an address, not a name.")
        button("… Name It")
        // It stays on its computer: what another one has of that name is not spoken of.
        name("lantern")
        says("A new folder, empty, with Git.")
        button("Turn into Project")
        name("!!!")
        says("Name it with a letter or a digit.")
        button("… Name It")
        studio.git = false
        name("walks")
        says("A new folder, empty, without Git: no branches, no checkpoints.")
        button("Turn into Project")
    }

    @Test fun aProjectThereIsTakesItToo() = walk {
        turn(told())
        kind(StartKind.Project)
        button("… Choose a Project")
        assertNull(turns)
        // Only what its own computer has, and nothing to clone.
        val list = StartList(view, "", turns = true)
        assertEquals(listOf("orbit", "atlas", "ferry", "notes"), list.rows.map { it.name })
        assertEquals(setOf(StartGroup.There), list.rows.map { it.group }.toSet())
        assertEquals(listOf("kiln"), StartList(view, "kil", turns = true).rows.map { it.name })
        assertEquals(emptyList<String>(), StartList(view, "lantern", turns = true).rows.map { it.name })
        assertEquals(emptyList<String>(), StartList(view, "https://github.com/charmbracelet/gum", turns = true).rows.map { it.name })
        // A folder becomes one as it is.
        pick(StartList(view, "kil", turns = true).rows.single().thing!!)
        stands("kiln", "Studio", "~/Developer/kiln")
        says("Not in your projects yet. It becomes one as it is.")
        button("Turn into Project")
        assertEquals(emptyList<String>(), halves())
        assertEquals(TurnTo.Own("$USUAL/kiln"), turns)
        // In a project it goes into its folder, or to a branch of its own.
        pick(StartThing.Project("studio", "$USUAL/orbit"))
        says("The conversation goes on there.")
        button("Move to It")
        assertEquals(TurnTo.Project(studio.row("orbit").id), turns)
        page.room(StartRoom.Branch)
        assertEquals(StartRoom.Branch, view.room)
        assertEquals("✓ New Branch: Named after your task, from main", halves().last())
        assertEquals(TurnTo.Branch(studio.row("orbit").id), turns)
    }

    @Test fun whatStaysAndWhatStopsIsSaidBefore() = walk {
        turn(told(loose = listOf("rename_photos.py")))
        says("A new folder, with Git. rename_photos.py stays in ~.")
        turn(told(loose = listOf("rename_photos.py", "test_rename.py")))
        says("A new folder, with Git. rename_photos.py and test_rename.py stay in ~.")
        turn(told(loose = List(5) { "photo-$it.png" }))
        assertTrue(says()!!, says()!!.startsWith("A new folder, with Git. 5 files stay in ~"))
        turn(told(*made("photo-names").toTypedArray(), ends = listOf("npm run dev")))
        says("Made in this conversation. It becomes a project as it is. npm run dev stops with it.")
        turn(told(*made("photo-names").toTypedArray(), ends = listOf("npm run dev", "cargo watch", "make")))
        says("Made in this conversation. It becomes a project as it is. npm run dev and 2 more stop with it.")
        // What nobody can name is told by how many it is.
        turn(told(*made("photo-names").toTypedArray(), ends = listOf("A command it started")))
        says("Made in this conversation. It becomes a project as it is. A command it started stops with it.")
        turn(told(*made("photo-names").toTypedArray(), ends = listOf("3 commands it started")))
        says("Made in this conversation. It becomes a project as it is. 3 commands it started stop with it.")
        // Where its folder stays the same nothing of it is touched.
        turn(told(*made("photo-names", works = "photo-names").toTypedArray(), now = "$USUAL/photo-names", ends = listOf("npm run dev"), prompt = "yarım"))
        says("The conversation works there now. It becomes a project as it is.")
        assertEquals(listOf("✓ photo-names: Where it works now", "New Folder: Empty, with Git"), halves())
        button("Turn into Project")
    }

    @Test fun whatTheComputerSaysOfItIsInThePhonesLanguageToo() {
        val table = EngineWords(File("src/main/res/raw/engine_words.tsv").readText())
        val tells = StartTells(NewTabTest.turkish, Locale.forLanguageTag("tr")) { table.sentences(it) }
        assertEquals("Klonlanamadı: github.com yanıt vermedi.", tells.say(StartSentence.Failed("github.com did not answer.")))
        assertEquals("Ajanı başlıyor.", tells.say(StartSentence.NotNow("Its agent is starting")))
        assertEquals("Kendine ait bir klasörde değil.", tells.say(StartSentence.NotNow("It stands in no folder of its own")))
        val made = tells.say(StartSentence.MadeThere)
        assertEquals("$made Başlattığı bir komut onunla birlikte durur.", tells.say(StartSentence.Ends(StartSentence.MadeThere, listOf("A command it started"))))
        assertEquals("$made Başlattığı 3 komut onunla birlikte durur.", tells.say(StartSentence.Ends(StartSentence.MadeThere, listOf("3 commands it started"))))
        assertEquals("$made npm run dev onunla birlikte durur.", tells.say(StartSentence.Ends(StartSentence.MadeThere, listOf("npm run dev"))))
    }

    @Test fun wordsThatStandUnsentInTheTerminalAreInTheWay() = walk {
        turn(told(*made("photo-names").toTypedArray(), prompt = "yarım"))
        says("There is unsent text in the Terminal’s own prompt.")
        button("… Show Terminal")
        assertNull(turns)
        assertEquals(StartStep.Terminal, press())
        // What is missing comes first.
        page.room(StartRoom.Fresh)
        button("… Name It")
        name("photos")
        button("… Show Terminal")
        // They are sent, or gone: it goes.
        page.turns(told(*made("photo-names").toTypedArray()))
        button("Turn into Project")
        assertEquals(TurnTo.New("$USUAL/photos", "photos"), turns)
    }

    @Test fun ofSeveralTheFirstIsChosen() = walk {
        turn(told(*made("gallery", "photo-names", "scratch").toTypedArray()))
        stands("gallery", "Studio", "~/Developer/gallery")
        assertEquals("✓ gallery: Made in this conversation, 2 more", halves().first())
        page.own("$USUAL/photo-names")
        stands("photo-names", "Studio", "~/Developer/photo-names")
        button("Turn into Project")
        // The one that was chosen is offered beside a new folder, and is there again.
        page.room(StartRoom.Fresh)
        assertEquals("photo-names: Made in this conversation, 2 more", halves().first())
        page.room(StartRoom.Own)
        assertEquals(TurnTo.Own("$USUAL/photo-names"), turns)
        // It is asked anew while the page is there: what was chosen stays, as long as it is there.
        assertTrue(page.turns(told(*made("gallery", "photo-names").toTypedArray())))
        stands("photo-names", "Studio", "~/Developer/photo-names")
        // Gone from there, no other one takes its place under the finger.
        page.turns(told(*made("gallery").toTypedArray()))
        button("… Choose a Folder")
        assertNull(turns)
        assertEquals("gallery: Made in this conversation", halves().first())
        page.room(StartRoom.Own)
        assertEquals(TurnTo.Own("$USUAL/gallery"), turns)
    }

    @Test fun aFolderThatIsAProjectAlreadyLeadsToIt() = walk {
        val atlas = studio.row("atlas")
        turn(told(*made("atlas", works = "atlas").toTypedArray(), now = atlas.root, project = TurnLook.Its(atlas.id, "atlas")))
        assertEquals(StartKind.Project, draft.kind)
        stands("atlas", "Studio", "~/Developer/atlas")
        says("The conversation goes on there.")
        button("Move to It")
        assertEquals(TurnTo.Project(atlas.id), turns)
        // In a work tree of it, that very work.
        val branch = WorkspaceInfo("atlas-tide", "atlas", atlas.root, "tide", "$HOME/.moonship/tide", "tide", emptyList())
        studio.rows += branch
        turn(told(TurnLook.Own(branch.folder, works = true), now = branch.folder, project = TurnLook.Its(atlas.id, "atlas", branch.id)))
        assertEquals(StartKind.Project, draft.kind)
        assertEquals("atlas", view.name)
        assertEquals(TurnTo.Project(atlas.id, branch.id), turns)
        // One that became a project since the page was opened, from another window.
        turn(told(*made("photo-names").toTypedArray()))
        val row = studio.project("photo-names")
        page.turns(told(*made("photo-names").toTypedArray(), project = TurnLook.Its(row.id, "photo-names")))
        assertEquals(StartKind.Project, draft.kind)
        assertEquals(TurnTo.Project(row.id), turns)
    }

    @Test fun whereItWorksCannotBeToldNothingIsChosen() = walk {
        turn(told(*made("photo-names").toTypedArray(), now = ""))
        says(null)
        button("… Choose a Folder")
        assertNull(turns)
        assertEquals(listOf("photo-names: Made in this conversation", "New Folder: Empty, with Git"), halves())
        assertEquals(StartStep.Half, press())
        // A name is one for a new folder.
        name("photos")
        button("Turn into Project")
        assertEquals(TurnTo.New("$USUAL/photos", "photos"), turns)
        name("")
        page.own("$USUAL/photo-names")
        button("Turn into Project")
        assertEquals(TurnTo.Own("$USUAL/photo-names"), turns)
        // Who came by the folder has said it.
        turn(told(*made("photo-names").toTypedArray(), now = ""), pressed = "$USUAL/photo-names")
        button("Turn into Project")
    }

    @Test fun whatBecomesOfItIsSaidForEachPlace() = walk {
        val look = TurnLook(can = true, agent = "Antigravity", now = "$USUAL/here", goes = TurnLook.Goes.Summary,
            own = listOf(TurnLook.Own("$USUAL/here", works = true, goes = TurnLook.Goes.Stays), TurnLook.Own("$USUAL/there", goes = TurnLook.Goes.Summary)))
        turn(look)
        assertEquals(TurnLook.Goes.Stays, view.goes)
        page.own("$USUAL/there")
        assertEquals(TurnLook.Goes.Summary, view.goes)
        page.room(StartRoom.Fresh)
        assertEquals(TurnLook.Goes.Summary, view.goes)
        kind(StartKind.Project)
        pick(StartThing.Project("studio", "$USUAL/orbit"))
        assertEquals(TurnLook.Goes.Summary, view.goes)
        // A project whose folder it works in already: its agent is not touched there.
        turn(look.copy(now = "$USUAL/orbit", own = emptyList()))
        pick(StartThing.Project("studio", "$USUAL/orbit"))
        assertEquals(TurnLook.Goes.Stays, view.goes)
        page.room(StartRoom.Branch)
        assertEquals(TurnLook.Goes.Summary, view.goes)
    }

    @Test fun whatIsInTheWayIsSaidAndGoesByItself() = walk {
        turn(told(*made("photo-names").toTypedArray()).copy(can = false, waits = "Its agent is at work"))
        says("Its agent is at work.")
        assertFalse(view.ready)
        page.turns(told(*made("photo-names").toTypedArray()))
        assertTrue(view.ready)
        // An older one cannot do it.
        studio.begins = false
        says("Studio has an older Moonship.")
        button("… Update It")
        assertNull(turns)
        studio.begins = true
        studio.reached = false
        button("… Connect")
        assertNull(turns)
    }

    @Test fun nothingOfNewWorkIsUsedUp() = walk {
        kind(StartKind.New)
        name("greenhouse")
        words("Yarım kalan")
        val before = page
        turn(told())
        assertEquals("", name)
        assertEquals("", words)
        name("photos")
        page = before
        assertEquals("greenhouse" to "Yarım kalan", name to words)
        again()
        assertEquals("greenhouse" to "Yarım kalan", name to words)
    }

    @Test fun itIsOfferedWhereItCanBeAndSaysForWhatItWaits() {
        fun row(folder: String, general: Boolean = false) = WorkspaceInfo("t", folder.substringAfterLast('/'), folder, "", folder, "", listOf(7), git = false, temp = true, general = general)
        val home = row(HOME, general = true)
        val places = Places(HOME, USUAL, general = listOf(HOME, "$HOME/Downloads"))
        fun offer(row: WorkspaceInfo?, signal: Signal = Signal.Done, shell: String? = null, turns: Boolean = true) = turnOffer(row, turns, signal, shell, places)
        for ((signal, wait) in listOf(Signal.Working to TurnWait.Done, Signal.Waking to TurnWait.Done, Signal.Waiting to TurnWait.Answered, Signal.Done to null, Signal.Asleep to null, Signal.Failed to null))
            assertEquals(signal.name, wait, offer(home, signal)!!.wait)
        assertEquals(TurnWait.Older, offer(home, turns = false)!!.wait)
        // One that has a project, or belongs to another, has no such way.
        assertNull(offer(null))
        // A shell alone only where its folder can be one: as the list has it, and once it went elsewhere where it is now.
        assertNull(offer(home, Signal.None, shell = ""))
        assertNull(offer(home, Signal.None, shell = HOME))
        assertNull(offer(home, Signal.None, shell = USUAL))
        assertNull(offer(home, Signal.None, shell = "$HOME/Downloads"))
        assertNull(offer(home, Signal.None, shell = "/"))
        assertNull(offer(home, Signal.None, shell = "/Users"))
        assertNull(offer(home, Signal.None, shell = "$HOME/walks")!!.wait)
        val walks = row("$HOME/walks")
        assertNull(offer(walks, Signal.None, shell = "")!!.wait)
        assertNull(offer(walks, Signal.None, shell = HOME))
    }

    private companion object {
        const val HOME = "/Users/ada"
        const val USUAL = "$HOME/Developer"
    }
}
