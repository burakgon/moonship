package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.util.Locale
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** New work in a project with several repositories: which get the branch, where it starts in each, and what is said of it. */
class StartRepositoriesTest {
    private val beside = Examples.list(Examples.repositories("lists", "beside"))
    private val folder = Examples.list(Examples.repositories("lists", "inside a folder"))
    private val web = beside.workspaces[0]
    private val fix = beside.workspaces[1]
    private val english = StartWords(NewTabTest.english, Locale.ENGLISH)
    private val turkish = StartWords(NewTabTest.turkish, Locale.forLanguageTag("tr"))

    private fun id(at: Int) = "%032x".format(at)
    private fun there(listing: ProjectListing = beside, atWork: (String) -> List<Worker> = { emptyList() }) = StartThere("studio", "Studio", listing, atWork = atWork)
    private fun draft(item: WorkspaceInfo = web, place: StartPlace? = null, ticks: StartTicks? = null) = draftOf().also {
        it.choose(item, "studio")
        it.place = place
        it.ticks = ticks
    }

    /** The branches as the computer tells them of [source]. */
    private fun read(name: String = "bases", source: WorkspaceInfo = web, change: (JSONObject) -> Unit = {}) = runBlocking {
        StartBranches("studio", source, ProjectDirectory { Reply.Text(Examples.repositories("works", name).also(change).toString()) }.bases(source.id), naming = BranchNaming())
    }

    /** The project with so many more repositories beside its first two, each ready to start from main. */
    private fun many(more: Int, base: (Int) -> String = { "main" }): Pair<ProjectListing, StartBranches> {
        val names = List(more) { "part" + (it + 1) }
        val list = Examples.repositories("lists", "beside").also { list ->
            for (whole in listOfNotNull(list, list.optJSONObject("workspaceCatalog"))) whole.getJSONArray("workspaces").getJSONObject(0).getJSONArray("repositories").let { all ->
                names.forEachIndexed { at, name ->
                    all.put(JSONObject().put("id", id(0x10 + at)).put("name", name).put("at", "../$name").put("folder", "/home/dev/$name").put("source", "/home/dev/$name").put("branch", "main"))
                }
            }
        }
        return Examples.list(list) to read { all ->
            val told = all.getJSONArray("repositories")
            told.remove(2)
            val first = told.getJSONObject(0)
            told.getJSONObject(1).put("from", first.getJSONObject("from")).put("here", first.getJSONObject("from"))
            names.forEachIndexed { at, name ->
                val from = JSONObject(first.getJSONObject("from").toString()).put("name", base(at))
                told.put(JSONObject().put("id", id(0x10 + at)).put("name", name).put("ticked", true).put("from", from).put("here", from))
            }
        }
    }

    private fun halves(now: StartNow, say: StartWords = english) = now.halves(say).associate { it.title to it.says }
    private fun branch(now: StartNow, say: StartWords = english) = halves(now, say).getValue(say.branch)
    private fun ways(now: StartNow, say: StartWords = english) = (branch(now, say) as StartHalf.Says.Plain).ways

    @Test fun theCardSaysWhereItStartsInEachAndSaysLessWhereThatHasNoRoom() {
        val now = StartNow(there(), draft(place = StartPlace.Folder), read())
        assertEquals(listOf("From main in web, develop in server", "From main and develop, in 2 repositories", "From 2 branches, in 2 repositories", "From 2 branches"), ways(now))
        assertEquals(listOf("web main’den, server develop’tan", "main ve develop’tan, 2 depoda", "2 daldan, 2 depoda", "2 daldan"), ways(now, turkish))
        val same = StartNow(there(folder), draft(folder.workspaces[0], StartPlace.Folder), read("bases in a folder", folder.workspaces[0]))
        assertEquals(listOf("From main, in api and web", "From main, in 2 repositories", "From main"), ways(same))
        assertEquals(listOf("main’den, api ve web depolarında", "main’den, 2 depoda", "main’den"), ways(same, turkish))
        // A default branch whose newest commit is on the remote is the same one, and goes by its name.
        val remote = read("bases in a folder", folder.workspaces[0]) { it.getJSONArray("repositories").getJSONObject(1).getJSONObject("from").put("name", "origin/main") }
        assertEquals(ways(same), ways(StartNow(there(folder), draft(folder.workspaces[0], StartPlace.Folder), remote)))
        // One alone, and more than are named.
        val alone = StartNow(there(), draft(place = StartPlace.Folder, ticks = StartTicks(setOf(web.id))), read())
        assertEquals(listOf("From main, in web alone", "From main"), ways(alone))
        assertEquals(listOf("main’den, yalnızca web deposunda", "main’den"), ways(alone, turkish))
        val (listing, all) = many(3)
        assertEquals(listOf("From main, in 5 repositories", "From main"), ways(StartNow(there(listing), draft(place = StartPlace.Folder), all)))
        val (_, two) = many(3) { if (it == 1) "next" else "main" }
        assertEquals(listOf("From main and next, in 5 repositories", "From 2 branches, in 5 repositories", "From 2 branches"),
            ways(StartNow(there(listing), draft(place = StartPlace.Folder), two)))
        val (_, three) = many(3) { "dev$it" }
        assertEquals(listOf("4 daldan, 5 depoda", "4 daldan"), ways(StartNow(there(listing), draft(place = StartPlace.Folder), three), turkish))
    }

    @Test fun theBranchThatIsChosenHasItsNameAndWhatItStartsFromUnderIt() {
        val now = StartNow(there(), draft(), read())
        val each = listOf("main in web, develop in server", "main and develop, in 2 repositories", "2 branches, in 2 repositories", "2 branches")
        assertEquals(StartHalf.Says.Each(each, base = null), branch(now))
        assertEquals("Named after your task, from main in web, develop in server", english.unnamedEach(each)[0])
        assertEquals("from main and develop, in 2 repositories", english.besideEach(each)[1])
        val theirs = (branch(now, turkish) as StartHalf.Says.Each).from
        assertEquals("Adını işinizden alır; web main’den, server develop’tan başlar", turkish.unnamedEach(theirs)[0])
        assertEquals("web main’den, server develop’tan", turkish.besideEach(theirs)[0])
        assertEquals("ms/fix-login", now.branch("Fix login"))
        // One more press opens the repositories, also where each has one branch alone.
        assertTrue(now.halves(english)[1].more)
        assertFalse(StartNow(there(), draft(place = StartPlace.Folder), read()).halves(english)[1].more)
    }

    @Test fun theProjectsOwnFoldersSayWhatEachIsOn() {
        fun folder(now: StartNow, say: StartWords = english) = (halves(now, say).getValue(say.folder) as StartHalf.Says.Plain).ways
        // What is checked out now was told with the branches; the list may still have the one before.
        assertEquals(listOf("On half-done in web, develop in server, in your own files", "In your own files, in 2 repositories"), folder(StartNow(there(), draft(), read())))
        val some = read { it.put("changed", 4) }
        assertEquals(listOf("On half-done in web, develop in server, with your 4 uncommitted files", "In 2 repositories, with your 4 uncommitted files"),
            folder(StartNow(there(), draft(), some)))
        assertEquals(listOf("web half-done’de, server develop’ta, 4 değişen dosyanızla", "2 depoda, 4 değişen dosyanızla"), folder(StartNow(there(), draft(), some), turkish))
        // Before they were read, by the list; and where all are on the same.
        assertEquals("On main in web, develop in server, in your own files", folder(StartNow(there(), draft()))[0])
        val acme = this.folder.workspaces[0]
        assertEquals("On main in api and web, in your own files", folder(StartNow(there(this.folder), draft(acme), read("bases in a folder", acme)))[0])
        assertEquals("api ve web main’de, kendi dosyalarınızda", folder(StartNow(there(this.folder), draft(acme), read("bases in a folder", acme)), turkish)[0])
        // A commit no branch is at, and more than are named.
        val commit = read { it.getJSONArray("repositories").getJSONObject(1).getJSONObject("here").put("name", "HEAD").put("short", "1f13b37c0") }
        assertEquals("On half-done in web, commit 1f13b37c0 in server, in your own files", folder(StartNow(there(), draft(), commit))[0])
        val (listing, all) = many(3)
        assertEquals(listOf("In your own files, in 5 repositories"), folder(StartNow(there(listing), draft(), all)))
        assertEquals(listOf("5 depoda, 4 değişen dosyanızla"), folder(StartNow(there(listing), draft(), all.copy(changed = 4)), turkish))
        // One whose folder is gone is on nothing.
        val inside = Examples.list(Examples.repositories("lists", "inside a repository"))
        assertEquals("On main in app and engine, in your own files", folder(StartNow(there(inside), draft(inside.workspaces[0])))[0])
    }

    @Test fun whoIsAtWorkInOneOfThemIsSaidWithItsName() {
        fun busy(say: StartWords, vararg at: Pair<String, Worker>) = (halves(StartNow(there { folder -> at.filter { it.first == folder }.map { it.second } }, draft(), read()), say)
            .getValue(say.folder) as StartHalf.Says.Busy).words
        val (claude, codex) = Worker("Claude Code") to Worker("Codex", true)
        assertEquals("Claude Code is at work there now", busy(english, "/home/dev/web" to claude))
        assertEquals("Claude Code is at work in server now", busy(english, "/home/dev/server" to claude))
        assertEquals("Claude Code şu an server deposunda çalışıyor", busy(turkish, "/home/dev/server" to claude))
        assertEquals("Codex server deposunda sizi bekliyor", busy(turkish, "/home/dev/server" to codex))
        // Agents start in the first: who is there is said before all else.
        assertEquals("Claude Code and Codex are at work there now", busy(english, "/home/dev/web" to claude, "/home/dev/server" to codex))
        assertEquals("Codex and Pi wait for you in web and server", english.busy(listOf(codex, Worker("Pi", true)), listOf("web", "server")))
        assertEquals("Şu an 4 depoda 3 ajan çalışıyor", turkish.busy(List(3) { claude }, listOf("a", "b", "c", "d")))
    }

    @Test fun theProjectsOwnAlwaysTakesPartAndOneWithoutACommitNever() {
        val several = StartNow(there(), draft(), read()).several!!
        val (own, server, notes) = several.ones
        assertEquals(listOf(true, true, false), several.ones.map { it.ticked })
        assertEquals(listOf(StartSeveral.Fixed.Own, null, StartSeveral.Fixed.Never), several.ones.map(several::fixed))
        assertEquals("Make the first commit there to start branches.", notes.why)
        assertEquals(setOf(web.id), several.turned(server).on)
        assertEquals(setOf(web.id, server.id), several.turned(own).on)
        assertEquals(setOf(web.id, server.id), several.turned(notes).on)
        val without = StartNow(there(), draft(ticks = several.turned(server)), read()).several!!
        assertEquals(listOf("web"), without.taking.map { it.name })
        assertEquals(setOf(web.id, server.id), without.turned(without.ones[1]).on)
        // In a folder without Git there is no such one, but the last tick stays.
        val acme = folder.workspaces[0]
        val listed = read("bases in a folder", acme)
        val both = StartNow(there(folder), draft(acme), listed).several!!
        assertEquals(listOf(null, null), both.ones.map(both::fixed))
        val last = StartNow(there(folder), draft(acme, ticks = both.turned(both.ones[0])), listed).several!!
        assertEquals(listOf(null, StartSeveral.Fixed.Last), last.ones.map(last::fixed))
        assertEquals(last.asked(true), last.asked(true).copy(on = last.turned(last.ones[1]).on))
        // Whatever was kept, it starts somewhere.
        assertEquals(listOf("api"), StartNow(there(folder), draft(acme, ticks = StartTicks(emptySet())), listed).several!!.taking.map { it.name })
    }

    @Test fun aBranchIsChosenForEachAndStaysChosenWhereItsTickIsOff() {
        val several = StartNow(there(), draft(), read()).several!!
        val server = several.ones[1]
        val next = BranchBase("%064x".format(7), "next", "Local branch", "123456789")
        assertTrue(server.starts(BranchBase("%064x".format(3), "develop", "", "")))
        val ticks = several.starting(server, next)
        assertEquals(StartTicks(null, mapOf(server.id to "next")), ticks)
        val chosen = StartNow(there(), draft(ticks = ticks), read()).several!!
        assertEquals("next", chosen.ones[1].from)
        assertTrue(chosen.ones[1].starts(next))
        assertEquals("From main in web, next in server", english.branches(english.starts(chosen.taking))[0])
        // Its tick off and on again: it still starts there. The branch it would start from anyway is no choice.
        val off = chosen.turned(chosen.ones[1])
        assertEquals(mapOf(server.id to "next"), off.from)
        assertEquals(emptyMap<String, String>(), chosen.starting(chosen.ones[1], server.usual!!).from)
        // Where its own folder stands, by the commit where that is on no branch.
        val commit = read { it.getJSONArray("repositories").getJSONObject(1).getJSONObject("here").put("name", "HEAD").put("short", "1f13b37c0") }
        val here = StartNow(there(), draft(ticks = StartTicks(from = mapOf(server.id to HEAD))), commit).several!!
        assertEquals("1f13b37", here.ones[1].from)
        assertEquals(listOf("From main in web, 1f13b37 in server", "From main and 1f13b37, in 2 repositories", "From 2 starting points, in 2 repositories", "From 2 starting points"),
            english.branches(english.starts(here.taking)))
        assertEquals("2 başlangıç noktasından, 2 depoda", turkish.starts(here.taking)[2])
    }

    @Test fun whatIsAskedForSaysWhichOnlyWhereThatIsChosen() {
        fun ticks(now: StartNow) = now.order()!!.let { order -> order.place to order.ask.ticks }
        // The next new branch of the project is made in the same ones, so its own page says which these are.
        assertEquals(StartPlace.Main to StartTicks(setOf(id(1), id(2))), ticks(StartNow(there(), draft(), read())))
        // The page of a work leaves it as the project has it, unless a tick was turned here.
        val from = StartTicks.of(fix, beside)!!
        assertEquals(StartTicks(null, mapOf(id(1) to "ms/fix", id(2) to "ms/fix")), from)
        val listed = read(source = fix)
        assertEquals(StartPlace.Main to from, ticks(StartNow(there(), draft(fix, StartPlace.Main, from), listed)))
        assertEquals(setOf(id(1)), ticks(StartNow(there(), draft(fix, StartPlace.Main, from.copy(on = setOf(id(1)))), listed)).second!!.on)
        // In the project's own folder there is nothing to say of it, and what was chosen is kept.
        val chosen = StartTicks(setOf(id(1)))
        assertEquals(StartPlace.Folder to chosen, ticks(StartNow(there(), draft(place = StartPlace.Folder, ticks = chosen), read())))
    }

    @Test fun aWorkGoesOnFromItsOwnBranchInEach() {
        val several = StartNow(there(), draft(fix, StartPlace.Main, StartTicks.of(fix, beside)), read(source = fix)).several!!
        assertEquals(listOf("ms/fix", "ms/fix"), several.taking.map { it.from })
        // Its branches are asked for where it has them, by the id of its own there; those of one it does not have, of the project's.
        assertEquals(listOf(fix.id, fix.repositories[1].id, id(3)), several.ones.map { it.asks })
        // A work of before there were others has the project's own alone, and a project with one says nothing of this.
        assertEquals(StartTicks(from = mapOf(id(1) to "ms/fix")), StartTicks.of(fix.copy(repositories = emptyList()), beside))
        val one = Examples.list(Examples.repositories("lists", "one"))
        assertNull(StartTicks.of(one.workspaces[0].copy(folder = "/w/trees/fix"), one))
        // Nor does a folder without Git that holds one: its branch says where the next one starts.
        val (acme, sketch) = Examples.folderOfOne()
        assertNull(StartTicks.of(sketch, folder.with(workspaces = listOf(acme, sketch))))
        assertEquals("ms/fix", sketch.on)
        // On no branch it goes on from its commit.
        val off = fix.copy(repositories = fix.repositories.mapIndexed { at, one -> if (at == 0) one else one.copy(branch = "") })
        assertEquals(HEAD, StartTicks.of(off, beside)!!.from[id(2)])
    }

    /** "@" finds what the work will have: each repository it takes, by the way its agent goes there. */
    @Test fun filesAreNamedOfEveryRepositoryTheWorkTakes() {
        fun key(at: Int) = "%064x".format(at)
        val read = read()
        val now = StartNow(there(), draft(), read)
        assertEquals(listOf(StartFiles(id(1), key = key(2)), StartFiles(id(2), "../server", key(3))), now.files)
        // One that gets no branch has no files there.
        val alone = now.several!!.run { turned(ones[1]) }
        assertEquals(listOf(StartFiles(id(1), key = key(2))), StartNow(there(), draft(ticks = alone), read).files)
        // Of a branch that was chosen only the name may be known.
        val elsewhere = StartTicks(from = mapOf(id(1) to "half-done", id(2) to "next"))
        assertEquals(listOf(StartFiles(id(1), key = key(1)), StartFiles(id(2), "../server", branch = "next")), StartNow(there(), draft(ticks = elsewhere), read).files)
        // The project's own folders have all of them, whatever is ticked, as they are.
        assertEquals(listOf(StartFiles(id(1)), StartFiles(id(2), "../server")), StartNow(there(), draft(place = StartPlace.Folder, ticks = alone), read).files)
        val gone = web.copy(repositories = web.repositories.mapIndexed { at, one -> one.copy(missing = at == 1) })
        assertEquals(listOf(StartFiles(id(1))), StartNow(there(beside.with(workspaces = listOf(gone))), draft(gone, StartPlace.Folder), read).files)
        // So has the folder of a work, and one that goes on from it is asked for there.
        val mine = fix.repositories.map { it.id }
        assertEquals(listOf(StartFiles(mine[0]), StartFiles(mine[1], "../server")), StartNow(there(), draft(fix, StartPlace.Row), read(source = fix)).files)
        assertEquals(listOf(StartFiles(mine[0], branch = "ms/fix"), StartFiles(mine[1], "../server", branch = "ms/fix")),
            StartNow(there(), draft(fix, StartPlace.Main, StartTicks.of(fix, beside)), read(source = fix)).files)
        // Not before it is known what it starts from.
        assertNull(StartNow(there(), draft()).files)
    }

    @Test fun inAFolderWithoutGitWhatLiesThereIsNamedToo() {
        fun key(at: Int) = "%064x".format(at)
        val acme = folder.workspaces[0]
        val ids = acme.repositories.map { it.id }
        val read = read("bases in a folder", acme) { all -> ids.forEachIndexed { at, id -> all.getJSONArray("repositories").getJSONObject(at).put("id", id) } }
        assertEquals(listOf(StartFiles(acme.id), StartFiles(ids[0], "api", key(1)), StartFiles(ids[1], "web", key(2))), StartNow(there(folder), draft(acme), read).files)
        assertEquals(listOf(StartFiles(acme.id), StartFiles(ids[0], "api"), StartFiles(ids[1], "web")), StartNow(there(folder), draft(acme, StartPlace.Folder), read).files)
        // One that holds one repository, which no page names.
        val (only, work) = Examples.folderOfOne()
        val listing = folder.with(workspaces = listOf(only, work))
        val one = read("bases in a folder", only) { it.getJSONArray("repositories").remove(0) }
        assertEquals(listOf(StartFiles(only.id), StartFiles(ids[1], "web", key(1))), StartNow(there(listing), draft(only), one).files)
        assertEquals(listOf(StartFiles(only.id), StartFiles(ids[1], "web")), StartNow(there(listing), draft(only, StartPlace.Folder), one).files)
    }

    @Test fun withOneRepositoryItsFilesAreNamedAsTheWorkHasThem() {
        fun key(at: Int) = "%064x".format(at)
        val row = web.copy(repositories = emptyList())
        val (listing, read) = beside.with(workspaces = listOf(row)) to read { it.remove("repositories") }
        fun files(place: StartPlace?) = StartNow(there(listing), draft(row, place), read).files
        assertEquals(listOf(StartFiles(id(1), key = key(2))), files(null))
        assertEquals(listOf(StartFiles(id(1), key = key(1))), files(StartPlace.From("half-done")))
        assertEquals(listOf(StartFiles(id(1))), files(StartPlace.Folder))
        assertNull(files(StartPlace.From("gone")))
    }

    @Test fun aRepositoryThatCannotBeReadKeepsNoOtherFromBeingNamed() = runBlocking {
        val key = "%064x".format(3)
        val asked = ArrayList<List<String>>()
        val studio = ProjectDirectory { request ->
            val words = spoken(request).also { asked += it }
            Reply.Text(when (words.drop(1)) {
                listOf("1") -> "README.md\nsrc/draw.rs\n"
                listOf("2", key) -> "src/draw.rs\nsrc/page.rs\n"
                listOf("4") -> """{"version":1,"bases":[{"key":"$key","name":"next","detail":"Local branch","short":"1"}]}"""
                listOf("4", key) -> "next.md\n"
                else -> throw LinkException(Failure.Remote, "These files cannot be read.")
            })
        }
        val all = listOf(StartFiles("1"), StartFiles("2", "../server", key), StartFiles("3", "../gone"), StartFiles("4", "../docs", branch = "next"), StartFiles("4", "../old", branch = "old"))
        val soon = ArrayList<List<String>>()
        val named = all.named(studio) { soon += it.toList() }
        assertEquals(listOf("src/draw.rs", "../server/src/draw.rs"), named.mentioned("draw"))
        assertEquals(setOf("README.md", "src/draw.rs", "../server/src/draw.rs", "../server/src/page.rs", "../docs/next.md"), named.filterNot { it.endsWith('/') }.toSet())
        // Its own are there before the others.
        assertEquals(listOf(listOf("README.md", "src/draw.rs", "src/")), soon)
        assertTrue(asked.toString(), asked.containsAll(listOf(listOf("files", "1"), listOf("files", "2", key), listOf("files", "4", key))))
        // Without those of the folder its agent starts in there is nothing to say; a computer of before the question names none.
        assertThrows(LinkException::class.java) { runBlocking { listOf(StartFiles("3"), StartFiles("1", "../web")).named(studio) } }
        val older = ProjectDirectory { throw LinkException(Failure.Remote, "Unknown Projects command.") }
        assertTrue(all.named(older).isEmpty())
    }

    @Test fun aProjectThatHadOneRepositoryKeepsWhatWasChosenForIt() {
        val now = StartNow(there(), draft(place = StartPlace.From("half-done")), read())
        assertEquals("From half-done in web, develop in server", english.branches(english.starts(now.several!!.taking))[0])
        assertEquals(StartPlace.Main to mapOf(id(1) to "half-done"), now.order()!!.let { it.place to it.ask.ticks!!.from })
        // What is chosen in the sheet later holds.
        assertEquals("main", StartNow(there(), draft(place = StartPlace.From("half-done"), ticks = StartTicks(from = mapOf(id(1) to "main"))), read()).several!!.ones[0].from)
    }

    @Test fun withoutACommitWhereItHasToStartThereIsOnlyTheFolder() {
        fun none(at: Int): (JSONObject) -> Unit = { all ->
            all.getJSONArray("repositories").getJSONObject(at).run {
                remove("from")
                remove("here")
                put("ticked", false).put("why", "Make the first commit there to start branches.")
            }
        }
        val own = StartNow(there(), draft(), read(change = none(0)))
        assertEquals(StartPlace.Folder, own.place)
        assertEquals("Works in ~/web itself. Make the first commit in web to start branches.", (halves(own).values.single() as StartHalf.Says.Plain).words)
        assertEquals("~/web klasörünün kendisinde çalışır. Dal açmak için web deposunda ilk commit’i yapın.", (halves(own, turkish).values.single() as StartHalf.Says.Plain).words)
        // In a folder without Git one is enough.
        val acme = folder.workspaces[0]
        val one = StartNow(there(folder), draft(acme), read("bases in a folder", acme, none(0)))
        assertEquals(listOf("web"), one.several!!.taking.map { it.name })
        assertEquals(StartSeveral.Fixed.Last, one.several.fixed(one.several.ones[1]))
        assertEquals("web", one.several.first!!.name)
        // None has one: the computer refuses the question itself.
        val nowhere = StartNow(there(folder), draft(acme), StartBranches("studio", acme.id, acme.root, emptyList()))
        assertEquals(StartPlace.Folder, nowhere.place)
        assertTrue((halves(nowhere).values.single() as StartHalf.Says.Plain).words.endsWith("Make the first commit to start branches."))
    }

    @Test fun whatLiesBesideThemGoesAlong() {
        val several = StartNow(there(folder), draft(folder.workspaces[0]), read("bases in a folder", folder.workspaces[0])).several!!
        assertEquals(listOf("README.md", "docs") to listOf("recording.mov"), several.loose to several.large)
        assertEquals(listOf("Files beside the repositories are copied: a change to them stays in this work.", "recording.mov is not copied: it is too large."),
            english.along(true, several.large))
        assertEquals(listOf("a.mov ve b.mov kopyalanmaz: çok büyükler."), turkish.along(false, listOf("a.mov", "b.mov")))
        assertTrue(english.along(false, emptyList()).isEmpty())
    }

    @Test fun withOneRepositoryThePageIsAsItWas() {
        val older = Examples.list(Examples.repositories("lists", "an earlier version"))
        val read = read { it.remove("repositories") }
        for (listing in listOf(older, beside.with(workspaces = listOf(web.copy(repositories = emptyList()))))) {
            val now = StartNow(there(listing), draft(listing.workspaces[0]), read)
            assertNull(now.several)
            assertEquals(StartHalf.Says.Branch("main"), branch(now))
            assertEquals("On half-done, in your own files", (halves(now)["Project Folder"] as StartHalf.Says.Plain).words)
            assertNull(now.order()!!.ask.ticks)
        }
        val acme = Examples.folderOfOne()[0]
        val now = StartNow(there(folder.with(workspaces = listOf(acme))), draft(acme, StartPlace.Folder), null)
        assertEquals("On main, in your own files", (halves(now)["Project Folder"] as StartHalf.Says.Plain).words)
        // One of several that is told alone is one.
        assertNull(StartNow(there(), draft(), read { all -> all.put("repositories", JSONArray().put(all.getJSONArray("repositories").get(0))) }).several)
    }

    /** Another name is tried only where nothing is left of the one that was taken: else what is left would be said nowhere. */
    @Test fun anotherNameIsTriedOnlyWhereNothingWasMade() {
        val one = "server has a branch ms/fix already. Write another name, or untick server."
        assertEquals(List(5) { true }, listOf(one, "$one Nothing was made.", "web has a branch ms/fix already. Write another name. Nothing was made.",
            "That name is already in use here. Choose another workspace name.", "This branch or folder already exists. Choose another name.").map(::nameIsTaken))
        assertEquals(List(3) { false }, listOf("$one The branch ms/fix is still in web.",
            "$one What was made of it is still in /home/dev/Moonship Workspaces/web-0000/fix.", "server: No space left on the disk. Nothing was made.").map(::nameIsTaken))
    }

    @Test fun whatWasChosenIsKeptWithTheWords() {
        val ticks = StartTicks(setOf(id(2), id(1)), mapOf(id(2) to "next"))
        assertEquals(ticks, StartTicks.of(JSONObject(ticks.json().toString())))
        assertEquals(StartTicks(), StartTicks.of(JSONObject(StartTicks().json().toString())))
        assertEquals(StartTicks(), StartTicks.of(JSONObject("""{"on":"web","from":3}""")))
        val draft = draft(ticks = ticks)
        draft.begin("Fix login")
        assertEquals(ticks, draft.ask.ticks)
        // Another project has others.
        draft.choose(folder.workspaces[0].copy(id = "acme"), "studio")
        assertNull(draft.ticks)
    }
}
