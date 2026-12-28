package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.Directory
import com.bgnresearch.moonship.bridge.FoundFolder
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.LeftBehind
import com.bgnresearch.moonship.bridge.Looked
import com.bgnresearch.moonship.bridge.RemoteFile
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The page of new work from one thing to the next, as a person moves about on it: what it says and what its button does at each of them, and that nothing of what was written
 * is lost on the way. */
class StartWalkTest {
    private fun walk(one: Boolean = false, steps: Walk.() -> Unit) = Walk(one).steps()

    @Test fun theThreeKindsAndWhatGoesAlong() = walk {
        assertEquals(StartKind.Project, draft.kind)
        stands("orbit", "Studio", "~/Developer/orbit")
        button("Start")
        assertEquals("words", keys)
        words("Aramayı hızlandır")
        kind(StartKind.New)
        assertEquals("Aramayı hızlandır", words)
        assertEquals("name", keys)
        button("… Name It")
        name("hava-durumu")
        assertEquals(StartTile.Soon("hava-durumu"), view.tile)
        stands("hava-durumu", "Studio", "~/Developer / hava-durumu")
        button("Create & Start")
        // Return goes on to the words, and makes nothing.
        page.nameDone()
        assertEquals("words", keys)
        assertNull(began)
        computer(bench)
        stands("hava-durumu", "workbench", "~/Developer / hava-durumu")
        assertEquals("Aramayı hızlandır", words)
        kind(StartKind.Project)
        stands("orbit", "Studio", "~/Developer/orbit")
        kind(StartKind.New)
        stands("hava-durumu", "workbench", "~/Developer / hava-durumu")
        press()
        assertEquals("/home/ada/Developer/hava-durumu" to "Aramayı hızlandır", began!!.begin!!.let { it.folder to it.start!!.words })
        assertEquals("hava-durumu", bench.front!!.project)
        // New work is in it again, and its name is used up.
        new()
        stands("hava-durumu", "workbench", "~/Developer/hava-durumu")
        kind(StartKind.New)
        assertEquals("", name)
        kind(StartKind.None)
        stands("workbench", "workbench", "/home/ada")
        says("Nothing is added to your projects.")
        button("Start")
        page.loose("/home/ada/Downloads")
        stands("workbench", "workbench", "~/Downloads")
        says("Nothing is added to your projects.")
        words("Klasörü düzenle")
        press()
        assertEquals("/home/ada/Downloads" to null, began!!.let { it.loose to it.begin })
        new()
        assertEquals(StartKind.None, draft.kind)
        stands("workbench", "workbench", "~/Downloads")
    }

    /** What is started from a page that stays leaves it empty, for the same place and agent. */
    @Test fun aPageThatStaysTakesMoreWorkForTheSamePlaceAndAgent() = walk {
        words("Aramayı hızlandır")
        page.draft.choose("codex")
        page.draft.place = StartPlace.Folder
        val before = draft
        fun sends() = Starting(draft, page.now.order()!!, emptySet()).also {
            draft.sent(it.order.ask)
            draft.start = it
            page.sent = it
            page.went(it)
        }
        // Usually the page waits for what it began.
        assertFalse(sends().stays)
        assertTrue(page.draft === before && page.sent != null)
        page.remains = true
        val start = sends()
        assertTrue(start.stays)
        assertTrue(page.draft !== before && page.sent == null && draft.empty)
        assertEquals(listOf(before.computer, before.source?.id, "codex", StartPlace.Folder), listOf(draft.computer, draft.source?.id, draft.agent, draft.place))
        assertEquals("Aramayı hızlandır", start.draft.words)
        assertFalse(page.remains)
    }

    @Test fun aProjectsFolderIsStartedAsThatProject() = walk {
        kind(StartKind.None)
        page.loose("/Users/ada/Developer/atlas")
        says("That is atlas.")
        button("… Switch to It")
        words("Bak")
        // One press leads to it, with the words, and starts nothing.
        assertNull(press())
        assertNull(began)
        stands("atlas", "Studio", "~/Developer/atlas")
        assertEquals("Bak", words)
        button("Start")
    }

    // A new project.

    @Test fun theButtonOfANewProjectSaysWhatIsMissing() = walk {
        kind(StartKind.New)
        button("… Name It")
        words("Önce iş")
        mark()
        assertNull(press())
        assertEquals("name", keys)
        assertEquals("Önce iş", words)
        name("sera")
        words("")
        button("Create")
        words("x")
        button("Create & Start")
        words("")
        press()
        // Made: the page stands on it, and nothing runs.
        assertNull(began)
        stands("sera", "Studio", "~/Developer/sera")
        says("Made just now, empty, with Git.")
        button("Start")
        // As a chat it begins with words.
        assertFalse(view.ready)
    }

    /** A phone is none of the computers itself: a new project, and work in none, begin on the one that was last written on, or on that whose "+" led here. */
    @Test fun aNewProjectBeginsOnTheComputerLastWrittenOn() {
        fun Walk.times() {
            studio.written = 900
            bench.written = 950
            // One that cannot be reached is not proposed.
            laptop.written = 990
            laptop.reached = false
        }
        walk {
            times()
            stands("orbit", "Studio", "~/Developer/orbit")
            kind(StartKind.New)
            name("lamp")
            stands("lamp", "workbench", "~/Developer / lamp")
            kind(StartKind.None)
            stands("workbench", "workbench", "/home/ada")
            // The one that was chosen stays with its kind, and the other keeps its own.
            computer(studio)
            stands("Studio", "Studio", "/Users/ada")
            kind(StartKind.New)
            stands("lamp", "workbench", "~/Developer / lamp")
            kind(StartKind.None)
            stands("Studio", "Studio", "/Users/ada")
        }
        walk {
            times()
            row("atlas")
            page.opened = studio.id
            kind(StartKind.New)
            name("lamp")
            stands("lamp", "Studio", "~/Developer / lamp")
        }
    }

    @Test fun whereNothingIsInFrontItIsTheProjectLastWrittenIn() = walk {
        studio.front = null
        studio.wrote[studio.row("ferry").root] = 2_000
        new()
        stands("ferry", "Studio", "~/Developer/ferry")
        // One that was put away is proposed last of all.
        studio.rows.replaceAll { if (it.project == "ferry") it.copy(archived = true) else it }
        new()
        stands("orbit", "Studio", "~/Developer/orbit")
    }

    @Test fun withoutTheAgentAProjectCanStillBeMade() = walk {
        page.agent("codex")
        mini.profiles = mini.profiles.take(1)
        kind(StartKind.New)
        computer(mini)
        name("sera")
        button("Create")
        assertTrue(view.now.lacks)
        words("Yap")
        button("… Choose an Agent…")
        assertEquals(StartStep.Agent, press())
        assertNull(began)
        page.agent("")
        button("Create & Start")
    }

    @Test fun aTakenNameNeverStartsInTheOldProject() = walk {
        kind(StartKind.New)
        name("kiln")
        says("That name is taken on Studio.", "Switch to It")
        button("… Change the Name")
        words("Küçük bir site yap")
        repeat(3) { assertNull(press()) }
        assertEquals(StartKind.New, draft.kind)
        assertNull(began)
        words("")
        mark()
        page.nameDone()
        assertEquals("stay", keys)
        assertEquals(StartKind.New, draft.kind)
        act("Switch to It")
        stands("kiln", "Studio", "~/Developer/kiln")
        says("Not in your projects yet.")
        button("Add")
        words("Bak")
        button("Add & Start")
        press()
        assertEquals(BeginOrder.Kind.Add to "/Users/ada/Developer/kiln", began!!.begin!!.let { it.kind to it.folder })
        assertTrue(studio.rows.any { it.project == "kiln" })
    }

    @Test fun aNameOfAProjectLeadsThereAndOneElsewhereIsOnlySaid() {
        walk {
            kind(StartKind.New)
            name("Orbit")
            says("That name is taken on Studio.", "Switch to It")
            button("… Change the Name")
            act("Switch to It")
            stands("orbit", "Studio", "~/Developer/orbit")
            assertNull(draft.aim)
        }
        walk {
            kind(StartKind.New)
            name("lantern")
            says("workbench has one of that name.", "Switch to It", "Clone It to Studio")
            button("Create")
            act("Switch to It")
            stands("lantern", "workbench", "~/Developer/lantern")
        }
        walk {
            kind(StartKind.New)
            name("lantern")
            act("Clone It to Studio")
            stands("lantern", "Studio", "~/Developer / lantern")
            button("Clone")
            says(".env stays on workbench.", "It Is There Already…")
        }
        walk {
            kind(StartKind.New)
            computer(bench)
            name("notes")
            // One that was never published cannot be cloned.
            says("Studio has one of that name.", "Switch to It")
        }
    }

    @Test fun aNameIsANameAndGoesAlongToTheRepositories() = walk {
        kind(StartKind.New)
        name("kite")
        says("A new folder, empty, with Git.")
        button("Create")
        assertEquals(listOf("kite", "kite-docs"), list("kite", StartIn.Clone).rows.map { it.name })
        choose("kite", StartIn.Clone)
        says("From ada/kite")
        button("Clone")
        // The new one is as it was.
        kind(StartKind.New)
        assertEquals("kite", name)
    }

    @Test fun theFolderIsSpelledPlainlyAndTheNameStaysAsTyped() = walk {
        kind(StartKind.New)
        for ((typed, folder) in listOf("Güneş Işığı" to "gunes-isigi", "Погода" to "погода", "Hava Durumu" to "hava-durumu")) {
            name(typed)
            assertEquals("~/Developer / $folder", where())
            button("Create")
        }
        name("!!!")
        says("Name it with a letter or a digit.")
        button("… Name It")
        name("Hava Durumu")
        press()
        assertEquals("Hava Durumu", studio.row("Hava Durumu").project)
    }

    @Test fun theWholePathCanBeWritten() = walk {
        kind(StartKind.New)
        name("sera")
        assertTrue(page.path("~/is/sera-web"))
        assertEquals("~/is / sera-web", where())
        kind(StartKind.Project)
        choose("ferry")
        kind(StartKind.New)
        assertEquals("~/is / sera-web" to "sera", where() to name)
        words("Kur")
        press()
        assertEquals("/Users/ada/is/sera-web" to "sera", began!!.begin!!.let { it.folder to it.title })
        // What is no path is none.
        new()
        kind(StartKind.New)
        assertFalse(page.path("sera"))
        assertTrue(page.path("/srv/deneme"))
        assertEquals("deneme" to "/srv / deneme", name to where())
        // With a stroke at its end it only says where.
        assertTrue(page.path("~/is/"))
        assertEquals("deneme" to "~/is / deneme", name to where())
    }

    @Test fun withoutGitItIsAPlainFolder() = walk {
        studio.git = false
        studio.install = "xcode-select --install"
        kind(StartKind.New)
        name("defter")
        says("A new folder, empty, without Git: no branches, no checkpoints.", "Install Git…")
        // Where nobody knows the line that does it, it is not offered; and a clone is tried again once it is there.
        studio.install = ""
        says("A new folder, empty, without Git: no branches, no checkpoints.")
        choose("github.com/example/ember", StartIn.Clone)
        button("… Try Again")
        studio.install = "xcode-select --install"
        button("… Install Git…")
        kind(StartKind.New)
        button("Create")
        press()
        says("Made just now, empty, without Git.")
        assertEquals(listOf("Project Folder"), view.now.halves(StartWords(NewTabTest.english, java.util.Locale.ENGLISH)).map { it.title })
    }

    // The list.

    @Test fun theListHasTheProjectsOfAllComputersByWhenOneLastWroteThere() = walk {
        assertEquals(listOf("lantern", "orbit", "atlas", "ferry", "notes", "arena", "harbor", "harbor-hq", "harbor-docs"), list().rows.map { it.name })
        assertEquals(listOf("workbench", null), list().rows.take(2).map { it.computer })
        assertEquals("orbit", list().rows.single { it.chosen }.name)
        assertEquals(listOf(StartWay.Open, StartWay.Clone), list().ways)
        assertEquals(listOf("harbor", "harbor-hq", "harbor-docs"), list("harbor").rows.map { it.name })
        choose("harbor", name = "harbor-hq")
        stands("harbor-hq", "laptop", "~/Developer/harbor-hq")
        // Nothing is made by itself of what is not found.
        val none = list("yepyeni")
        assertTrue(none.nothing)
        assertEquals(listOf(StartWay.Named, StartWay.Open, StartWay.Clone), none.ways)
        page.named("yepyeni")
        assertEquals(StartKind.New to "yepyeni", draft.kind to name)
        assertNull(began)
    }

    @Test fun lettersFindFoldersAndWhatIsOnlyOnGitHub() = walk {
        assertEquals(listOf(StartGroup.Folders), list("kiln").rows.map { it.group })
        assertEquals(listOf("kite" to StartGroup.Hub, "kite-docs" to StartGroup.Hub), list("kite").rows.map { it.name to it.group })
        // What is on another computer says so.
        assertEquals(StartSide.Also("workbench", 0), list("lantern").rows.single { it.group == StartGroup.Hub }.side)
        assertEquals(StartSide.Private, list("glider").rows.single().side)
        choose("kite")
        says("From ada/kite")
        button("Clone")
        assertFalse(studio.rows.any { it.project == "kite" })
        // To clone there are only repositories.
        assertEquals(listOf("lantern", "arena", "kite", "kite-docs", "glider"), list(within = StartIn.Clone).rows.map { it.name })
        // One that is away is named: it was not asked.
        bench.reached = false
        assertEquals(listOf("workbench"), list("soundkeeper").silent)
    }

    @Test fun twoOfOneNameAreToldApartByTheirFolders() = walk {
        studio.project("orbit", at = "/Users/ada/is/orbit")
        assertEquals(listOf(StartSide.Plain("~/Developer"), StartSide.Plain("~/is")), list("orbit").rows.filter { it.group == null }.map { it.side })
        bench.project("orbit")
        assertEquals(listOf("Studio", "Studio", "workbench"), list("orbit").rows.filter { it.group == null }.map { it.computer })
    }

    @Test fun aFolderIsChosenAndTheButtonAddsIt() = walk {
        assertEquals(listOf("Studio", "workbench", "laptop", "mini"), list(within = StartIn.Which).rows.map { it.name })
        page.folder("studio", "/Users/ada/Developer/clips")
        stands("clips", "Studio", "~/Developer/clips")
        button("Add")
        assertFalse(studio.rows.any { it.project == "clips" })
        press()
        assertNull(began)
        assertTrue(studio.rows.any { it.project == "clips" })
        says("In your projects now.")
        // One that is a project already is that project.
        page.folder("bench", "/home/ada/Developer/arena")
        stands("arena", "workbench", "~/Developer/arena")
        assertNull(draft.aim)
    }

    @Test fun aFolderThatIsGoneIsLookedFor() = walk {
        studio.rows[1] = studio.rows[1].copy(gone = true)
        choose("atlas")
        says("Its folder is not there any more.")
        button("… Find It…")
        assertEquals(StartStep.Find, press())
    }

    // Repositories and their addresses.

    @Test fun withoutAnAccountAnAddressWillDo() = walk {
        for (one in computers) {
            one.repositories = null
            one.github = ""
        }
        val list = list(within = StartIn.Clone)
        assertEquals(emptyList<String>(), list.rows.map { it.name })
        assertEquals(listOf(StartWay.SignIn, StartWay.All), list.ways)
        assertEquals("gum", list("charm/gum", StartIn.Clone).rows.single().name)
    }

    @Test fun anAddressWhereANameGoesIsCloned() = walk {
        kind(StartKind.New)
        name("https://github.com/charm/gum")
        says("That is a repository’s address.")
        assertEquals("", where())
        button("… Clone It…")
        page.nameDone()
        stands("gum", "Studio", "~/Developer / gum")
        says("From charm/gum")
        button("Clone")
        assertEquals("https://github.com/charm/gum", (draft.aim as StartAim.Repository).typed)
        kind(StartKind.New)
        assertEquals("", name)
        // Of something else on a server no project can be made.
        name("https://example.com")
        says("That is an address, not a name.")
        button("… Name It")
    }

    @Test fun aLinkIsAboutItsBranchOrItsPullRequest() = walk {
        choose("https://github.com/charm/gum/tree/fix/login")
        says("From charm/gum, on fix/login")
        assertEquals(StartRoom.Folder, view.room)
        choose("https://github.com/charm/gum/pull/812")
        says("From charm/gum, pull request #812")
        assertEquals(StartRoom.Branch, view.room)
        choose("git@git.example.com:ada/gum.git")
        says("From git.example.com/ada/gum")
    }

    @Test fun anotherOneOfTheSameNameGoesIntoAFolderOfItsOwner() = walk {
        choose("https://github.com/charm/heart")
        stands("heart", "Studio", "~/Developer/charm / heart")
        says("From charm/heart")
        button("Clone")
        // Nor is a namesake taken for it elsewhere.
        choose("https://github.com/charm/lantern")
        assertEquals(listOf(StartMeans.NotThereClone), means(bench))
        computer(bench)
        stands("lantern", "workbench", "~/Developer/charm / lantern")
        says("From charm/lantern")
    }

    @Test fun theVerySameOneIsGoneTo() = walk {
        choose("github.com/Ada/Orbit")
        says("You have it on Studio.")
        button("… Switch to It")
        assertNull(press())
        stands("orbit", "Studio", "~/Developer/orbit")
        assertNull(draft.aim)
        // Another folder that is named makes a second copy.
        choose("github.com/ada/orbit")
        assertTrue(page.path("~/is/orbit"))
        says("From ada/orbit")
        button("Clone")
    }

    @Test fun anEmptyOneAndOneThatCannotBeReadPromiseNoBranch() {
        walk {
            stands["github.com/ada/kite"] = Looked(Looked.State.Empty)
            choose("kite")
            says("From ada/kite. Nothing is in it yet.")
            assertEquals(emptyList<StartRoom>() to StartRoom.Folder, view.rooms to view.room)
            button("Clone")
        }
        walk {
            stands["bench:github.com/ada/kite"] = Looked(Looked.State.Refused, sign = Looked.Sign.GitHub)
            choose("kite")
            computer(bench)
            says("workbench can’t read ada/kite.")
            button("… Sign In There…")
            assertTrue(view.whole)
            assertEquals(StartStep.SignIn, press())
        }
        walk {
            stands["git.example.com/ada/gum"] = Looked(Looked.State.Refused)
            choose("git@git.example.com:ada/gum.git")
            button("… Try Again")
        }
    }

    // A clone on its way.

    @Test fun cloneAloneStaysOnThePageAndWordsCanFollow() = walk {
        choose("kite")
        press()
        assertNull(began)
        says("Cloning…", "Stop")
        assertEquals(43, view.says.percent)
        assertEquals(listOf(StartRoom.Folder, StartRoom.Branch), view.rooms)
        button("Start")
        assertFalse(view.ready)
        words("Testleri çalıştır")
        assertTrue(view.ready)
        act("Stop")
        stands("kite", "Studio", "~/Developer / kite")
        assertEquals("Testleri çalıştır", words)
        button("Clone & Start")
        press()
        assertEquals("Testleri çalıştır", began!!.begin!!.start!!.words)
        // Until it is there it has that one start.
        new()
        choose("kite")
        says("kite is still being cloned.")
        button("… Go to It")
        assertEquals(StartStep.GoTo, press())
    }

    @Test fun wordsForACloneThatGoesOnAlreadyAreItsStart() = walk {
        choose("https://github.com/charm/gum/tree/fix/login")
        press()
        words("A’yı incele")
        press()
        val order = began!!.begin!!
        assertEquals(listOf(BeginOrder.Kind.Clone, "/Users/ada/Developer/gum", "fix/login", "A’yı incele"), listOf(order.kind, order.folder, order.branch, order.start!!.words))
        assertEquals("one clone, with its words", listOf(true), studio.coming.map { it.words })
        new()
        choose("https://github.com/ada/kite")
        fails()
        stands("gum", "Studio", "~/Developer / gum")
        says("From charm/gum, on fix/login")
        assertEquals("A’yı incele", words)
        button("Clone & Start")
    }

    /** What is written on the page of a clone is for what comes of it, also where that page is not in front by then. */
    @Test fun wordsLeftOnThePageOfACloneAreOnThatOfItsProject() = walk {
        choose("https://github.com/charm/gum/tree/fix/login")
        press()
        words("A’yı incele")
        row("atlas")
        assertEquals("", words)
        arrives()
        stands("atlas", "Studio", "~/Developer/atlas")
        row("gum")
        stands("gum", "Studio", "~/Developer/gum")
        assertEquals("with what its address was about", listOf("A’yı incele", "fix/login"), listOf(words, draft.about?.branch))
        // Also those that were written where its page was opened by its address once more.
        choose("https://github.com/charm/dune")
        press()
        new()
        choose("https://github.com/charm/dune/tree/topic")
        words("C’yi incele")
        row("atlas")
        arrives()
        row("dune")
        assertEquals("C’yi incele", words)
        // The same for a folder that became a project by other hands.
        choose("kiln")
        words("B’yi incele")
        row("atlas")
        studio.project("kiln", "github.com/ada/kiln")
        drafts.listed(studio.id, studio.there().listing)
        row("kiln")
        assertEquals("B’yi incele", words)
    }

    @Test fun wordsLeftOnThePageOfACloneAreThereAgainWhereItDoesNotCome() = walk {
        choose("https://github.com/charm/gum")
        press()
        words("A’yı incele")
        row("atlas")
        words("Kıyıyı çiz")
        // Its row in the list is pressed.
        fails(why = "github.com did not answer.")
        stands("gum", "Studio", "~/Developer / gum")
        assertEquals("A’yı incele", words)
        row("atlas")
        assertEquals("Kıyıyı çiz", words)
    }

    @Test fun whatFailedComesBackWithAllThatWasWrittenAndWhy() = walk {
        choose("https://github.com/charm/gum/pull/812")
        words("Testleri çalıştır")
        page.agent("claude")
        press()
        studio.said["c1"]!! += listOf("Yalnız oku, değiştirme", "yarım kal")
        new()
        kind(StartKind.New)
        name("sera")
        words("Domates")
        fails(why = "github.com did not answer.", detail = "fatal: unable to access")
        stands("gum", "Studio", "~/Developer / gum")
        says("Couldn’t clone it: github.com did not answer.", "Details")
        assertTrue(view.says.bad)
        assertEquals("Testleri çalıştır\n\nYalnız oku, değiştirme\n\nyarım kal", words)
        assertEquals(StartRoom.Branch, view.room)
        assertEquals("claude", draft.agent)
        // What was begun meanwhile is left alone.
        words("")
        kind(StartKind.New)
        assertEquals("sera" to "Domates", name to words)
    }

    @Test fun onceItIsThereThePageIsOnItWithWhatItsAddressWasAbout() {
        walk {
            choose("kite")
            press()
            arrives()
            stands("kite", "Studio", "~/Developer/kite")
            says("Cloned just now.")
            button("Start")
            assertNull(draft.aim)
        }
        for ((address, about) in listOf("https://github.com/charm/gum/tree/fix/login" to StartAbout("fix/login"), "https://github.com/charm/gum/pull/812" to StartAbout("", 812))) walk {
            choose(address)
            press()
            arrives()
            assertEquals(about, draft.about)
        }
        // Someone who went on to something else meanwhile is not pulled away.
        walk {
            choose("kite")
            press()
            choose("atlas")
            arrives()
            stands("atlas", "Studio", "~/Developer/atlas")
        }
    }

    // Which computer.

    @Test fun theMenuSaysWhatAStartMeansOnEachComputer() = walk {
        laptop.reached = false
        assertEquals(listOf(StartMeans.There("/Users/ada/Developer/orbit")), means(studio))
        assertEquals(listOf(StartMeans.NotThereClone), means(bench))
        assertEquals(listOf(StartMeans.Off), means(laptop))
        computer(bench)
        stands("orbit", "workbench", "~/Developer / orbit")
        says("2 commits, 5 changed files and .env stay on Studio.", "It Is There Already…")
        button("Clone")
        words("Derle")
        press()
        val from = began!!.begin!!.from!!
        assertEquals(Triple("Studio", "/Users/ada/Developer/orbit", listOf(".env")), Triple(from.computer, from.root, from.secrets.map { it.path }))
        // It may be there all the same, in an unusual place.
        new()
        choose("orbit", name = "orbit")
        page.folder("bench", "/home/ada/kod/orbit")
        stands("orbit", "workbench", "~/kod/orbit")
        button("Add")
    }

    @Test fun aForkIsAnotherRepository() = walk {
        bench.folders += com.bgnresearch.moonship.bridge.FoundFolder("/home/ada/Developer/gum", "github.com/ada/gum", listOf("github.com/charm/gum"))
        choose("https://github.com/charm/gum")
        assertEquals(listOf(StartMeans.There("/home/ada/Developer/gum", "ada/gum"), StartMeans.NotThereClone), means(bench))
        computer(bench, clone = true)
        stands("gum", "workbench", "~/Developer/charm / gum")
        choose("https://github.com/charm/gum")
        computer(bench)
        stands("gum", "workbench", "~/Developer/gum")
        button("Add")
    }

    @Test fun onAComputerThatIsOffItStaysThereAndSaysSo() = walk {
        bench.reached = false
        choose("arena")
        stands("arena", "workbench", "~/Developer/arena")
        says("Not connected.")
        assertTrue(view.says.bad)
        button("… Connect")
        // It was chosen: its computer is reached without a word more.
        assertTrue(page.reaches)
        assertEquals(StartStep.Connect, press())
        bench.trying = true
        says("Connecting… Nothing is sent yet.")
        assertNull(press())
        bench.trying = false
        computer(studio)
        says("workbench is not connected. What was not pushed from there will be missing.")
        button("Clone")
        // On this phone no more it has no name to say that by.
        forget(bench)
        says("From ada/arena")
        button("Clone")
    }

    @Test fun aProjectOfAComputerThatAnswersReachesNothing() = walk {
        choose("arena")
        assertFalse(page.reaches)
        bench.reached = false
        bench.trying = true
        choose("harbor")
        assertFalse(page.reaches)
    }

    @Test fun oneWithoutAnAddressHasAWayOnAndNoDeadEnd() = walk {
        kind(StartKind.New)
        name("sera")
        press()
        assertEquals(listOf(StartMeans.NotThere), means(bench))
        computer(bench)
        stands("sera", "workbench", "")
        says("Not found there, and it has no address to clone from.", "Publish It…")
        button("… Find Folder…")
        assertEquals(StartStep.FindFolder, press())
        studio.reached = false
        says("Studio is not connected, and sera has no address to clone from.")
        forget(studio)
        says("Not found there, and it has no address to clone from.")
        button("… Find Folder…")
        computers.add(0, studio)
        studio.reached = true
        computer(studio)
        stands("sera", "Studio", "~/Developer/sera")
        assertNull(draft.aim)
    }

    @Test fun anOlderMoonshipIsUpdatedFirst() = walk {
        bench.begins = false
        kind(StartKind.New)
        computer(bench)
        name("sera")
        says("workbench has an older Moonship.")
        button("… Update It")
        assertEquals(StartStep.Update, press())
        // A project of its list starts there as it always did, and so does a Terminal in any folder.
        choose("arena")
        button("Start")
        kind(StartKind.None)
        computer(bench)
        button("… Update It")
        page.agent("")
        button("Start")
        bench.begins = true
        page.agent("claude")
        button("Start")
    }

    @Test fun eachKindGoesBackToItsOwnComputer() = walk {
        kind(StartKind.New)
        computer(bench)
        name("sera")
        assertTrue(list("sera", StartIn.Clone).nothing)
        choose("kite", StartIn.Clone)
        stands("kite", "workbench", "~/Developer / kite")
        kind(StartKind.None)
        computer(mini)
        kind(StartKind.Project)
        stands("kite", "workbench", "~/Developer / kite")
        kind(StartKind.None)
        stands("mini", "mini", "/Users/ada")
        kind(StartKind.New)
        assertEquals("sera" to "workbench", name to view.there!!.name)
    }

    // What is written and not sent.

    @Test fun anotherRowBeginsWithItsOwnWords() = walk {
        words("Yarım iş")
        row("atlas")
        assertEquals("" to "atlas", words to view.name)
        row("orbit")
        assertEquals("Yarım iş", words)
        choose("ferry")
        assertEquals("Yarım iş" to "ferry", words to view.name)
        // What was left for one place is not written over by what comes there.
        row("atlas")
        words("B")
        choose("ferry")
        assertEquals("B", words)
        row("atlas")
        row("ferry")
        assertEquals("Yarım iş\n\nB", words)
    }

    @Test fun aNewProjectKeepsItsNameAndItsWords() = walk {
        kind(StartKind.New)
        name("bulut")
        words("Uzun bir iş")
        row("atlas")
        assertEquals("", words)
        kind(StartKind.New)
        assertEquals("bulut" to "Uzun bir iş", name to words)
        // Also when the app was closed over it.
        again()
        assertEquals(StartKind.New, draft.kind)
        assertEquals("bulut" to "Uzun bir iş", name to words)
        words("")
        again()
        assertEquals(StartKind.Project, draft.kind)
        kind(StartKind.New)
        assertEquals("bulut", name)
    }

    @Test fun anAddressKeepsItsWordsItsBranchAndItsComputer() = walk {
        choose("https://github.com/charm/gum/tree/fix/login")
        computer(bench)
        words("Girişi düzelt")
        row("orbit")
        choose("https://github.com/charm/gum")
        assertEquals("another branch is another draft", "", words)
        choose("https://github.com/charm/gum/tree/fix/login")
        assertEquals("Girişi düzelt" to "workbench", words to view.there!!.name)
    }

    @Test fun workWithoutAProjectKeepsItsFolderWithItsWords() = walk {
        kind(StartKind.None)
        page.loose("/Users/ada/Downloads")
        words("Bak")
        press()
        new()
        stands("Studio", "Studio", "~/Downloads")
        words("Eskileri arşivle")
        row("orbit")
        loose()
        assertEquals("Eskileri arşivle" to "~/Downloads", words to where())
        press()
        // Then the row's own begins in the home folder.
        loose()
        stands("Studio", "Studio", "/Users/ada")
    }

    /** Behind `/tree/` stands a branch and maybe a folder in it: which part is the branch only the computer can tell, that looks there. */
    @Test fun anAddressOfAFolderLeadsToTheBranchThatHoldsIt() = walk {
        fun ordered(place: StartRoom = StartRoom.Branch): String { page.room(place); words("Bak"); return view.order("phone")!!.begin!!.branch }
        choose("https://github.com/charm/gum/tree/dev/docs")
        says("From charm/gum, on dev/docs")
        assertEquals("as long as nobody looked it goes as it was said", "dev/docs", ordered())
        stands["github.com/charm/gum"] = Looked(Looked.State.Open, main = "main", branch = "dev")
        says("From charm/gum, on dev")
        assertEquals(listOf("Project Folder: On dev", "✓ New Branch: Named after your task, from dev"), halves())
        assertEquals("dev", ordered())
        assertEquals("dev", ordered(StartRoom.Folder))
        // What is not there is said, and the work goes on from the usual one.
        stands["github.com/charm/gum"] = Looked(Looked.State.Open, "It has no branch dev/docs.", main = "main")
        says("It has no branch dev/docs.")
        assertEquals(listOf("✓ Project Folder: On main", "New Branch: From main, in a folder of its own"), halves())
        assertEquals("", ordered())
        new()
        choose("https://github.com/charm/gum/pull/812")
        stands["github.com/charm/gum"] = Looked(Looked.State.Open, "It has no pull request #812 that can be fetched.", main = "main")
        says("It has no pull request #812 that can be fetched.")
        assertEquals(null, view.order("phone")?.begin?.pull)
    }

    @Test fun inAProjectItIsTheBranchToo() = walk {
        fun base(name: String, detail: String) = BranchBase(name.padEnd(64, '0'), name, detail, "d277d5201")
        // Its folder stands on that branch: there is nothing to choose.
        choose("https://github.com/ada/orbit/tree/main/examples")
        press()
        assertEquals(null to StartPlace.Folder, draft.about to view.now.place)
        // One that the project has is where the new branch goes on from, also where nobody looked at the address before.
        choose("https://github.com/ada/orbit/tree/fix/login/src")
        press()
        val source = draft.source!!
        page.branches = StartBranches(studio.id, source.id, source.root, listOf(base("main", "Default branch"), base("fix/login", "Local branch"), base("origin/topic", "Remote branch")))
        assertEquals(StartPlace.From("fix/login"), view.now.place)
        words("Bak")
        assertNull("nothing is to be fetched for it", view.order("phone")!!.begin)
        // One that only its remote had is fetched, by its own name.
        draft.about = StartAbout("topic/docs")
        assertEquals("topic", view.order("phone")!!.begin!!.branch)
        // And of one that it does not have only what the computer found is fetched.
        stands["github.com/ada/orbit"] = Looked(Looked.State.Open, main = "main", branch = "dev")
        choose("https://github.com/ada/orbit/tree/dev/docs")
        press()
        assertEquals(StartAbout("dev"), draft.about)
        assertEquals("dev", view.order("phone")!!.begin!!.branch)
    }

    @Test fun aBranchOfOneThatIsThereGoesAlongAndNotToAnother() = walk {
        choose("https://github.com/ada/orbit/tree/fix/login")
        says("You have it on Studio.")
        button("… Switch to It")
        press()
        stands("orbit", "Studio", "~/Developer/orbit")
        assertEquals(StartAbout("fix/login") to StartPlace.Main, draft.about to view.now.place)
        words("Bak")
        // The computer fetches that branch first: it has none of it yet.
        press()
        val order = began!!.begin!!
        assertEquals(listOf(BeginOrder.Kind.Clone, "/Users/ada/Developer/orbit", "fix/login", LastStart.Place.Branch), listOf(order.kind, order.folder, order.branch, order.place))
        new()
        choose("https://github.com/ada/orbit/pull/812")
        press()
        assertEquals(812, draft.about?.pull)
        choose("atlas")
        assertEquals(null to StartPlace.Folder, draft.about to view.now.place)
        // Where the folder stands on that very branch there is nothing to choose.
        studio.rows[0] = studio.rows[0].copy(branch = "topic")
        choose("https://github.com/ada/orbit/tree/topic")
        press()
        assertEquals(null to StartPlace.Folder, draft.about to view.now.place)
    }

    @Test fun aNewProjectNeverStartsInABranch() = walk {
        draft.place = StartPlace.Main
        kind(StartKind.New)
        name("sera")
        words("Yap")
        press()
        assertEquals(LastStart.Place.Folder, began!!.begin!!.place)
    }

    // One computer, and the first day.

    @Test fun oneComputerIsNotNamedInWhatIsSaid() = walk(one = true) {
        kind(StartKind.New)
        name("orbit")
        says("That name is taken.", "Switch to It")
        choose("github.com/ada/orbit")
        says("You have it already.")
    }

    @Test fun theFirstDayAsksForAProjectAndOffersWhatIsThere() {
        walk(one = true) {
            studio.rows.clear()
            studio.front = null
            new()
            assertEquals(StartKind.Project, draft.kind)
            button("… Choose a Project")
            assertEquals(StartStep.Choose, press())
            // What agents worked in stands in the list before anything is typed.
            assertEquals(listOf("kiln", "heart", "clips"), list().rows.map { it.name })
            assertEquals(listOf(StartWay.Open, StartWay.Clone), list().ways)
            page.pick(list().rows.first().thing!!)
            button("Add")
        }
        walk(one = true) {
            studio.rows.clear()
            studio.folders.clear()
            studio.front = null
            new()
            says("Nothing found on Studio yet.")
            assertEquals(listOf(StartWay.New, StartWay.Open, StartWay.Clone), list().ways)
            mark()
            kind(StartKind.New)
            assertEquals("name", keys)
        }
    }

    /** The computer tells of every folder beside the projects: only those that agents worked in are offered before anybody looks for one. */
    @Test fun theFirstDayOffersTheFoldersThatAgentsWorkedIn() {
        fun Walk.bare(vararg all: MadeUp) {
            for (one in all) {
                one.rows.clear()
                one.front = null
            }
            new()
        }
        fun Walk.worked() = view.worked()?.let { (on, rows) -> on.name to rows.map { it.name } }
        walk(one = true) {
            bare(studio)
            assertEquals("Studio" to listOf("kiln", "heart"), worked())
            studio.folders.removeAll { it.agents.isNotEmpty() }
            assertNull(worked())
            says("Nothing found on Studio yet.")
        }
        walk {
            bare(studio, bench, laptop, mini)
            bench.folders += FoundFolder("/home/ada/Developer/reef", "github.com/ada/reef", agents = listOf("codex"), last = 70)
            assertEquals("Studio" to listOf("kiln", "heart"), worked())
            // Of another one by its name, where this one has none.
            studio.folders.removeAll { it.agents.isNotEmpty() }
            assertEquals("workbench" to listOf("reef"), worked())
            page.pick(view.worked()!!.second.single().thing!!)
            stands("reef", "workbench", "~/Developer/reef")
        }
    }

    /** What a computer tells late joins below: the row under the finger stays, and Return takes the one that was first. */
    @Test fun noRowOfTheListMovesAsAnswersComeIn() = walk {
        val stands = StartStands()
        fun rows(find: String = "") = stands.rows(list(find)).map { it.name }
        bench.reached = false
        val late = bench.rows.toList()
        bench.rows.clear()
        assertEquals(listOf("orbit", "atlas", "ferry", "notes", "harbor-hq", "harbor-docs"), rows())
        bench.rows += late
        bench.reached = true
        // Something was written in the last of them meanwhile, too.
        studio.wrote[studio.row("notes").root] = 5_000
        assertEquals(listOf("orbit", "atlas", "ferry", "notes", "harbor-hq", "harbor-docs", "lantern", "arena", "harbor"), rows())
        // Other letters are another list, and opened anew it is in its order.
        assertEquals("harbor", rows("harbor").first())
        assertEquals("notes", rows().first())
        // What is there no more goes, and moves nothing else about.
        studio.rows.removeAll { it.project == "orbit" }
        assertEquals(listOf("notes", "lantern", "atlas"), rows().take(3))
        // A folder found before the project of a slower computer stays over that.
        laptop.reached = false
        val slow = laptop.rows.toList()
        laptop.rows.clear()
        studio.folders += FoundFolder("/Users/ada/Developer/harbor-old", git = false)
        assertEquals(listOf("harbor", "harbor-old"), rows("harbor"))
        laptop.rows += slow
        laptop.reached = true
        assertEquals(listOf("harbor", "harbor-old", "harbor-hq", "harbor-docs"), rows("harbor"))
    }

    @Test fun aFileThatLiesOnOneComputerIsMissedOnAnother() = walk {
        choose("https://github.com/charm/gum")
        draft.back(draft.ask.copy(there = listOf("/Users/ada/.local/share/moonship/begin/a/photo.jpg")))
        assertFalse(draft.empty)
        computer(bench)
        assertEquals(emptyList<String>() to listOf("photo.jpg"), draft.there to draft.missing)
    }

    // Where it goes.

    @Test fun eachWayToBeginHasItsPlaces() = walk {
        assertEquals(listOf("✓ Project Folder: On main, in your own files", "New Branch: From main, in a folder of its own"), halves())
        page.room(StartRoom.Branch)
        assertEquals(listOf("Project Folder: On main, in your own files", "✓ New Branch: a branch from main"), halves())
        kind(StartKind.New)
        assertEquals(emptyList<String>(), halves())
        kind(StartKind.None)
        assertEquals(listOf("✓ Home Folder: Your own files. Changes can’t be taken back", "Another Folder…: ~/Developer, Downloads or any other"), halves())
        // The other half asks which: the one with one's projects first.
        assertEquals(listOf("/Users/ada/Developer", "/Users/ada/Downloads", "/Users/ada/Desktop"), view.general())
        page.loose("/Users/ada/Downloads")
        assertEquals(listOf("Home Folder: Your own files. Changes can’t be taken back", "✓ Downloads: ~/Downloads"), halves())
        page.loose("/Users/ada/Scans")
        assertEquals("/Users/ada/Scans", view.general().last())
        page.loose("/Users/ada/Downloads")
        page.room(StartRoom.Home)
        assertEquals("/Users/ada", where())
        kind(StartKind.Project)
        choose("kiln")
        assertEquals(listOf("✓ Project Folder: In your own files", "New Branch: In a folder of its own"), halves())
        choose("clips")
        assertEquals(listOf("Project Folder: In your own files. Without Git there are no branches."), halves())
        // A repository says from where its branch comes as far as that is known.
        choose("github.com/example/ember", StartIn.Clone)
        assertEquals(listOf("✓ Project Folder: On its default branch", "New Branch: From its default branch, in a folder of its own"), halves())
        page.room(StartRoom.Branch)
        assertEquals(listOf("Project Folder: On its default branch", "✓ New Branch: Named after your task, from its default branch"), halves())
        stands["github.com/example/ember"] = Looked(Looked.State.Open, main = "trunk")
        assertEquals(listOf("Project Folder: On trunk", "✓ New Branch: Named after your task, from trunk"), halves())
        choose("https://github.com/example/ember/pull/812", StartIn.Clone)
        assertTrue(halves().last(), halves().last().endsWith("from pull request #812") || halves().last().startsWith("New Branch: From pull request #812"))
        stands["github.com/example/hollow"] = Looked(Looked.State.Empty)
        choose("github.com/example/hollow", StartIn.Clone)
        assertEquals(listOf("Project Folder: It is empty, so there is no branch to start from."), halves())
    }

    /** What was chosen on a computer that is on this phone no more is on no other one: a name and an address go along, a folder does not. */
    @Test fun aComputerThatWasTakenOffLeavesNoFolderBehind() = walk {
        kind(StartKind.New)
        computer(mini)
        name("defter")
        page.put("/Users/ada/is")
        words("Boş bir defter")
        kind(StartKind.Project)
        choose("https://github.com/example/ember")
        computer(mini)
        page.put("/Users/ada/is")
        kind(StartKind.None)
        computer(mini)
        page.loose("/Users/ada/Downloads")
        forget(mini)
        says("The computer Downloads was on is no longer here. Choose another folder.")
        button("… Change the Folder…")
        assertNull(view.order("Pixel"))
        page.room(StartRoom.Home)
        stands("Studio", "Studio", "/Users/ada")
        says("Nothing is added to your projects.")
        kind(StartKind.New)
        stands("defter", "Studio", "~/Developer / defter")
        kind(StartKind.Project)
        stands("ember", "Studio", "~/Developer / ember")
        assertEquals("Boş bir defter", words)
    }

    // A computer's folders.

    @Test fun aPathIsWrittenWholeOrFromTheHomeFolder() {
        assertEquals("/Users/ada/is", StartFolders.typed(" ~/is/ ", "/Users/ada"))
        assertEquals("/Users/ada", StartFolders.typed("~", "/Users/ada"))
        assertEquals("/srv/www", StartFolders.typed("/srv/www", null))
        assertEquals("/", StartFolders.typed("/", "/Users/ada"))
        for (none in listOf("", "is", "~is", "./is")) assertNull(none, StartFolders.typed(none, "/Users/ada"))
        // Before its computer has told where that is, it goes there as it stands.
        assertEquals("~/is", StartFolders.typed("~/is/", null))
    }

    @Test fun theFoldersOfOneAreThoseThatCanBeOpened() {
        fun file(name: String, directory: Boolean = false, link: Boolean = false) =
            RemoteFile("/Users/ada/$name", null, null, if (directory) 0x4000 else if (link) 0xa000 else 0x8000, null, null)
        val read = Directory("/Users/ada", listOf(file("notes", true), file(".ssh", true), file("Çizim", true), file("a.txt"), file("Developer", true), file("work", link = true)))
        fun names(find: String = "") = StartFolders.of(read, find, java.text.Collator.getInstance(java.util.Locale.forLanguageTag("tr"))).map { it.name }
        assertEquals(listOf("Çizim", "Developer", "notes", "work"), names())
        assertEquals(listOf("Developer"), names("dev"))
        assertEquals(emptyList<String>(), names("ssh"))
    }

    @Test fun notEveryFolderIsAProject() {
        val home = "/Users/ada"
        assertEquals(listOf(true, true, true, true, true), StartUse.entries.map { fits(it, "$home/is", home) })
        // The whole disk is only where a folder goes, and the home folder is no repository.
        assertEquals(listOf(StartUse.Parent), StartUse.entries.filter { fits(it, "/", home) })
        assertEquals(listOf(StartUse.Open, StartUse.Loose, StartUse.Parent), StartUse.entries.filter { fits(it, home, home) })
    }

    /** Whoever waits for a clone in its chat has its page again where it does not come, whatever goes first, its Terminal or its row; and nobody has it who went elsewhere or stopped it. */
    @Test fun whoWaitsForACloneThatDoesNotComeHasItsPageAgain() {
        fun clone(state: Coming.State = Coming.State.Cloning, stopped: Boolean = false) = Coming("c1", "k", "/h/p/gum", "gum", "github.com/charmbracelet/gum", 7.takeIf { state != Coming.State.Failed }, state, stopped = stopped)
        val failed = clone(Coming.State.Failed)
        fun waits() = StandsAt().apply { assertNull(sees(7, setOf(1, 7), listOf(clone()))) }
        assertEquals(failed, waits().sees(7, setOf(1, 7), listOf(failed)))
        waits().run {
            // Its Terminal goes first, and another one is in front by itself.
            assertNull(sees(1, setOf(1), listOf(clone())))
            assertEquals(failed, sees(1, setOf(1), listOf(failed)))
            assertNull("once", sees(1, setOf(1), listOf(failed)))
        }
        waits().run {
            assertNull("they went elsewhere", sees(1, setOf(1, 7), listOf(clone())))
            assertNull(sees(1, setOf(1), listOf(failed)))
        }
        waits().run {
            assertNull("it is there", sees(7, setOf(1, 7), emptyList()))
            assertNull(sees(null, setOf(1), listOf(failed)))
        }
        assertNull("somebody stopped it, and has it", waits().sees(null, setOf(1), listOf(clone(Coming.State.Failed, stopped = true))))
        assertNull("nobody waits for it", StandsAt().sees(1, setOf(1), listOf(failed)))
    }
}
