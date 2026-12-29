package com.bgnresearch.moonship.bridge

import com.bgnresearch.moonship.bridge.UpdateEntry.Kind
import com.bgnresearch.moonship.bridge.UpdateEntry.State
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a computer tells of versions and of the updates it keeps, and what it is asked for them. */
class UpdatesTest {
    private val book = """[{"id":3,"kind":"moonship","profile":"moonship","title":"Moonship","from":"0.46.0","to":"0.47.0","state":"done","window":"waits"},
        {"id":4,"kind":"update","profile":"codex@work","title":"Codex","from":"0.178.0","to":"0.179.0","state":"waits","at_work":2,"profiles":["codex@work","codex"]},
        {"id":5,"kind":"dance","profile":"pi","state":"dreams"},{"kind":"update","state":"runs"}]"""

    @Test fun whatAComputerCanIsReadBesideItsProfiles() {
        assertEquals(UpdateAbility(versions = true, agents = true), UpdateAbility.answer("""{"profiles":[],"agentVersions":true,"agentUpdates":true}"""))
        assertEquals(UpdateAbility(true, true, true), UpdateAbility.answer("""{"agentVersions":true,"agentUpdates":true,"moonshipUpdates":true}"""))
        // One of before names none of it. What does not read says nothing of what it can.
        assertEquals(UpdateAbility(), UpdateAbility.answer("""{"profiles":[],"moonshipUpdates":"yes"}"""))
        assertNull(UpdateAbility.answer("moonship profiles"))
    }

    @Test fun aVersionIsReadAndOneTheComputerCannotBringItselfHasItsCommand() {
        val behind = VersionReading.of("""{"profile":"codex","program":"/usr/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind","method":"npm",
            "command":"npm install -g @openai/codex@latest","runs":true,"beside":true}""")!!
        assertTrue(behind.updatable && behind.beside)
        assertEquals("0.178.0" to "0.179.0", behind.installed to behind.newest)
        val own = VersionReading.of("""{"installed":"1.2","newest":"1.3","state":"behind","command":"sudo pacman -Syu codex","runs":false,"said":"Its folder belongs\n to another user."}""")!!
        assertFalse(own.updatable)
        assertEquals("sudo pacman -Syu codex" to "Its folder belongs to another user.", own.command to own.said)
        // A state of a later version is one that could not be told, and a command in which something cannot be seen is none.
        assertEquals(VersionReading(command = ""), VersionReading.of("""{"state":"dreams","command":"rm\u202e -rf"}"""))
        assertNull(VersionReading.of("[]"))
    }

    @Test fun theBookIsReadAndWhatALaterVersionNamesGoesOnAsAnUpdate() {
        val (moonship, codex, pi) = UpdateEntry.book(book)
        assertEquals(UpdateEntry(3, Kind.Moonship, listOf("moonship"), "Moonship", "0.46.0", "0.47.0", state = State.Done, windowWaits = true), moonship)
        assertEquals(UpdateEntry(4, Kind.Update, listOf("codex@work", "codex"), "Codex", "0.178.0", "0.179.0", state = State.Waits, atWork = 2), codex)
        assertEquals(UpdateEntry(5, Kind.Update, listOf("pi"), "pi", state = State.Runs), pi)
        assertEquals(3, UpdateEntry.book(book).size)
        assertTrue(UpdateEntry.book("").isEmpty() && UpdateEntry.book("{}").isEmpty() && UpdateEntry.book("[{").isEmpty())
        // One that a computer began by itself says so, and when it was over.
        val itself = UpdateEntry.book("""[{"id":9,"kind":"update","profile":"pi","state":"done","to":"0.59.0","by_itself":true,"at":1798200300}]""").single()
        assertEquals(Triple(true, 1_798_200_300L, true), Triple(itself.byItself, itself.at, itself.stays))
        assertEquals(Triple(false, 0L, false), Triple(moonship.byItself, moonship.at, moonship.stays))
    }

    /** What a computer does of itself comes with its list of projects, and so does how its agents are set up. */
    private fun listing(more: String) = runBlocking { ProjectDirectory { Reply.Text("""{"version":1,"workspaces":[],"bots":[],"agents":[]$more}""") }.list()!! }

    @Test fun whatAComputerDoesOfItselfIsReadAndOneSwitchSetsBoth() = runBlocking {
        val install = ByItself.How.Install
        val told = listing(""","byItself":{"moonship":"install","agents":"check"}""")
        assertEquals(ByItself(install, ByItself.How.Check), told.byItself)
        assertFalse(told.byItself!!.on)
        assertTrue(told.byItself.brings(moonship = true) && !told.byItself.brings(moonship = false))
        assertEquals(told.byItself, told.with(workspaces = emptyList()).byItself)
        // One of before does nothing of itself, and words of a later one are none that a switch could stand for.
        assertNull(listing("").byItself)
        assertNull(listing(""","byItself":{"moonship":"install","agents":"nightly"}""").byItself)

        val asked = mutableListOf<List<String>>()
        var answer = """{"moonship":"install","agents":"install"}"""
        val book = UpdateBook { request -> asked += words(request.frame, 131); Reply.Text(answer) }
        assertTrue(book.byItself(true).on)
        answer = """{"moonship":"check","agents":"check"}"""
        assertEquals(ByItself.of(false), book.byItself(false))
        assertEquals(listOf("moonship install", "agents install", "moonship check", "agents check"), asked.map { it.drop(1).joinToString(" ") })
        assertEquals(setOf("by-itself"), asked.map { it.first() }.toSet())
        // One that does nothing of itself answers with nothing.
        answer = ""
        assertThrows(LinkException::class.java) { runBlocking { book.byItself(true) } }
        Unit
    }

    @Test fun whatMoonshipGivesToAgentsIsReadAndPutWhereItLacks() = runBlocking {
        fun told(said: String, vararg rows: String) = """{"later":false,$said"profiles":[${rows.joinToString()}]}"""
        fun row(id: String, state: String, more: String = "") = """{"id":"$id","state":"$state"$more}"""
        val mixed = told("", row("claude", "set"), row("codex", "cannot", ""","why":"it is not valid JSON""""), row("codex@work", "never"), row("pi", "dreams"), row("", "set"))
        val setup = listing(""","agentSetup":$mixed""").setup!!
        // One that stands in a way only a later Moonship knows is left out.
        assertEquals(listOf("claude" to AgentSetup.State.Set, "codex" to AgentSetup.State.Cannot, "codex@work" to AgentSetup.State.Never), setup.rows.map { it.id to it.state })
        assertEquals(null to "it is not valid JSON", setup.said to setup.rows[1].why)
        assertNull(listing("").setup)

        // One yes for all of them; and once that was said, each that lacks it.
        assertEquals(listOf(listOf("yes", "later")), setup.wishes)
        assertEquals(listOf(listOf("yes", "later")), setup.copy(said = false).wishes)
        assertEquals(listOf(listOf("put", "codex"), listOf("put", "codex@work")), setup.copy(said = true).wishes)
        assertTrue(AgentSetup(listOf(AgentSetup.Row("claude", AgentSetup.State.Changed), AgentSetup.Row("codex", AgentSetup.State.Asks))).wishes.isEmpty())
        val asked = mutableListOf<List<String>>()
        val done = told(""""said":"yes",""", row("claude", "set"), row("codex", "asks"))
        val then = setup.copy(said = true).put { request ->
            asked += words(request.frame, 132)
            // It waits there for whatever else sets up the agents, and holds up no other way to the computer.
            assertTrue(request.timeout > 20_000L && !request.blocksRecovery)
            Reply.Text("""{"agentSetup":$done,"files":[]}""")
        }
        assertEquals(listOf(listOf("put", "codex"), listOf("put", "codex@work")), asked)
        assertEquals(true to listOf("codex"), then.said to then.ids(AgentSetup.State.Asks))
        assertThrows(LinkException::class.java) { runBlocking { setup.put { Reply.Text("") } } }
        Unit
    }

    /** A Moonship serves what is a person's alone to the end that says it judges those requests, and to `bridge serve` alone is it said. */
    @Test fun theCommandOfABridgeSaysThatThisPhoneJudgesWhatIsAPersonsAlone() {
        assertTrue(Desktop.BRIDGE, Desktop.BRIDGE.startsWith("exec /usr/bin/env MOONSHIP_BRIDGE_GATES=5 /bin/sh -c 'for p in ") && Desktop.BRIDGE.endsWith("' moonship bridge serve"))
        for (other in listOf(Desktop.BROWSER, Desktop.SKILL, Desktop.command("network phone"))) assertTrue(other, other.startsWith("exec /bin/sh -c 'for p in ") && "GATES" !in other)
        assertEquals(Desktop.command("bridge serve").removePrefix("exec "), Desktop.BRIDGE.removePrefix("exec /usr/bin/env MOONSHIP_BRIDGE_GATES=5 "))
    }

    /** They stand at the very end of the list's answer, behind the Helpers that a chat shows and the agents asleep, each part closed by the awake flag. */
    @Test fun theUpdatesComeAtTheEndOfTheListAndWhateverIsWrongWithThemLeavesTheList() {
        val frame = Writer().apply { tag(13, 2, 0, 1, 0, 2, 0, 0, 0, 0); long(7); long(0); int(0); int(0) }.data()
        // The ages and the clock, no profiles, the flag; no workspaces, marks, muted or looked at; the bell, no plans and the flag.
        val list = frame + Writer().apply { int(1); int(1); long(5000); long(5060); int(0); int(1); int(0); int(0); int(0); int(0); long(31); int(4); int(0); int(1) }.data()
        val helpers = Writer().apply { int(1); int(2); string("5f2c9d1e"); int(1) }.data()
        val asleep = Writer().apply { int(1); int(1); long(4000); int(1) }.data()
        val updates = Writer().apply { string(book); int(1) }.data()
        fun read(bytes: ByteArray) = (Reply.decode(bytes) as Reply.Layout).sidebar
        val told = read(list + helpers + asleep + updates)
        assertEquals(listOf(3L, 4L, 5L), told.updates.map { it.id })
        assertEquals(31L to 4, told.list!!.notices to told.list!!.unread)
        // It is kept as the clock of this phone tells the ages.
        assertEquals(3, told.byClock(8660).updates.size)
        val none = Writer().apply { int(0); int(1) }.data()
        assertEquals(3, read(list + none + none + updates).updates.size)
        // From a computer that has none, and from each of before.
        for (bytes in listOf(list, list + helpers, list + helpers + asleep, frame)) assertTrue(read(bytes).updates.isEmpty())
        // Cut short or rubbish: the list stands as it was told.
        for (bytes in listOf(list + helpers + asleep + updates.copyOf(40), list + Writer().apply { int(900); int(1) }.data(), list + none + none + Writer().apply { string("[]]"); int(1) }.data())) {
            assertTrue(read(bytes).updates.isEmpty())
            assertEquals(read(list), read(bytes))
        }
    }

    @Test fun whatIsAskedSaysWhatEachUpdateIsOf() = runBlocking {
        val asked = mutableListOf<List<String>>()
        val updates = UpdateBook { request -> asked += words(request.frame, 131); if (asked.last().first() == "show") Reply.Opened(12) else Reply.Text(book) }
        val codex = AgentProfile("codex", "codex")
        val thing = UpdateThing(listOf(codex, AgentProfile("codex@work", "codex", "Codex · Work")), VersionReading("/usr/bin/codex", "0.178.0", "0.179.0", VersionReading.State.Behind,
            runs = true, beside = true))
        assertEquals(3, updates.start(listOf(UpdateOrder.moonship("0.46.0", "0.47.0"), UpdateOrder.moonship("0.45.0", "0.47.0", "Studio", "studio.local"), thing.order)).size)
        updates.now(4); updates.away(3)
        assertEquals(12, updates.show(4))
        assertEquals(listOf(listOf("now", "4"), listOf("away", "3"), listOf("show", "4")), asked.drop(1))
        val (own, led, agent) = asked.first().drop(1).map { JSONObject(it).toMap() }
        assertEquals("start", asked.first().first())
        assertEquals(mapOf("kind" to "moonship", "profile" to "moonship", "title" to "Moonship", "from" to "0.46.0", "to" to "0.47.0"), own)
        assertEquals(mapOf("kind" to "moonship", "profile" to "moonship", "title" to "Studio", "from" to "0.45.0", "to" to "0.47.0", "on" to "studio.local"), led)
        assertEquals(mapOf("kind" to "update", "profile" to "codex", "profiles" to listOf("codex", "codex@work"), "title" to "Codex", "from" to "0.178.0", "to" to "0.179.0",
            "beside" to true), agent)
        val version = Request.versions("claude@work", fresh = true)
        with(Reader(version.frame.copyOfRange(4, version.frame.size))) { assertEquals(listOf(65, "claude@work", true, 0), listOf(byte(), string(), flag(), remaining)) }
        // Its answer takes its time, and holds up no other way to the computer.
        assertTrue(version.timeout > 20_000L && !version.blocksRecovery && !Request.updates("list").blocksRecovery)
    }

    private fun reading(program: String, state: VersionReading.State, runs: Boolean = true) = VersionReading(program, "1.0", "1.1", state, runs = runs)

    @Test fun twoProfilesOfOneProgramAreOneThingWithTheUpdateThatNamesEitherOfThem() {
        val profiles = listOf(AgentProfile("claude", "claude"), AgentProfile("codex", "codex"), AgentProfile("codex@work", "codex", "Codex · Work", "Work"), AgentProfile("pi", "pi"),
            AgentProfile("opencode", "opencode"))
        val readings = mapOf("claude" to reading("/a/claude", VersionReading.State.Current), "codex" to reading("/a/codex", VersionReading.State.Behind),
            "codex@work" to reading("/a/codex", VersionReading.State.Behind), "pi" to VersionReading(state = VersionReading.State.Missing))
        val waits = UpdateEntry(7, profiles = listOf("codex@work"), title = "Codex", state = State.Waits, atWork = 1)
        val things = UpdateThing.agents(profiles, readings, listOf(waits, UpdateEntry(3, Kind.Moonship, listOf("moonship")), UpdateEntry(9, Kind.Install, listOf("pi"))))
        // What is not installed there is not listed, nor what was told nothing of.
        assertEquals(listOf("Claude Code", "Codex"), things.map { it.title })
        assertEquals(listOf(null, waits), things.map { it.entry })
        // One that goes on has its place before the versions are read, and also where its agent is in the list no more.
        assertEquals(listOf("codex@work" to "Codex · Work"), UpdateThing.agents(profiles, emptyMap(), listOf(waits)).map { it.id to it.title })
        assertEquals(listOf("entry/7" to "Codex"), UpdateThing.agents(emptyList(), emptyMap(), listOf(waits)).map { it.id to it.title })
        assertTrue(UpdateThing.agents(emptyList(), emptyMap(), listOf(waits.copy(state = State.Done))).isEmpty())
    }

    @Test fun whatIsBehindComesFirstAndMoonshipBeforeTheAgents() {
        val claude = listOf(AgentProfile("claude", "claude"))
        val moonship = UpdateThing(emptyList(), reading("", VersionReading.State.Current))
        val current = UpdateThing(claude, reading("a", VersionReading.State.Current))
        val behind = UpdateThing(listOf(AgentProfile("pi", "pi")), reading("b", VersionReading.State.Behind))
        assertEquals(listOf(behind, moonship, current), UpdateThing.inOrder(listOf(moonship, current, behind)))
        assertEquals(listOf(moonship.copy(reading = behind.reading), behind, current), UpdateThing.inOrder(listOf(current, behind, moonship.copy(reading = behind.reading))))
        // Under way it is still behind; done it is not, whatever was read before; and one that did not go through can be begun again.
        fun with(state: State, reading: VersionReading = behind.reading) = behind.copy(reading = reading, entry = UpdateEntry(1, state = state))
        assertEquals(listOf(true, true, false, true, true), listOf(State.Waits, State.Asks, State.Done, State.Failed, State.Cut).map { with(it).behind })
        assertEquals(listOf(false, false, false, true, true), listOf(State.Waits, State.Asks, State.Done, State.Failed, State.Cut).map { with(it).startable })
        // What failed is old news once the version is there all the same.
        with(State.Failed, current.reading).let { assertTrue(!it.behind && !it.stands && it.told == null) }
        assertEquals(1L, with(State.Done, current.reading).told?.id)
        assertFalse(behind.copy(reading = reading("b", VersionReading.State.Behind, runs = false)).startable)
    }

    @Test fun whatAComputerBringsByItselfNeedsNobody() {
        val codex = UpdateThing(listOf(AgentProfile("codex", "codex")), reading("b", VersionReading.State.Behind))
        val (both, told) = ByItself.of(true) to ByItself.of(false)
        // Behind: counted where a person has to bring it, be it that the computer cannot.
        assertEquals(listOf(true, true, false), listOf(null, told, both).map(codex::needs))
        assertFalse(codex.needs(ByItself(ByItself.How.Check, ByItself.How.Install)))
        assertTrue(UpdateThing(emptyList(), codex.reading).needs(ByItself(ByItself.How.Check, ByItself.How.Install)))
        assertTrue(codex.copy(reading = reading("b", VersionReading.State.Behind, runs = false)).needs(both))
        assertFalse(codex.copy(reading = reading("b", VersionReading.State.Current)).needs(null))
        // Its update: what asks, and what did not go through. One that began by itself is given up where it asks, and no person is waited for.
        fun with(state: State, itself: Boolean = false, minutes: Int = 3) = codex.copy(entry = UpdateEntry(1, state = state, byItself = itself, minutes = minutes, to = "1.1"))
        assertEquals(listOf(false, false, false, true, true, false, true, true), State.entries.map { with(it).needs(both) })
        assertEquals(listOf(false, false, false, false, false, false, true, true), State.entries.map { with(it, itself = true).needs(both) })
        // One that this phone looks after is slow, which is no question.
        assertFalse(with(State.Quiet, minutes = 0).needs(null))

        // What came by itself is told among what is up to date, and there is nothing to put away, until a newer one is out.
        val came = with(State.Done, itself = true).copy(reading = VersionReading("b", "1.1", "1.1", VersionReading.State.Current))
        assertEquals(listOf(1L, null, false, false, false), listOf(came.came?.id, came.told, came.stands, came.behind, came.startable))
        val newer = came.copy(reading = VersionReading("b", "1.1", "1.2", VersionReading.State.Behind, runs = true))
        assertEquals(listOf(null, null, true, true, true), listOf(newer.came, newer.told, newer.stands, newer.behind, newer.startable))
        // Where the version of before is still what was read it is done all the same; and once another came by a person's hand it says nothing.
        with(State.Done, itself = true).let { assertTrue(!it.stands && !it.startable && !it.needs(told)) }
        assertNull(came.copy(reading = VersionReading("b", "1.3", "1.3", VersionReading.State.Current)).came)
        assertEquals(listOf(newer, came), UpdateThing.inOrder(listOf(came, newer)))
    }

    private fun JSONObject.toMap(): Map<String, Any> = keys().asSequence().associateWith { key -> get(key).let { if (it is org.json.JSONArray) List(it.length(), it::get) else it } }

    private fun words(frame: ByteArray, tag: Int) = with(Reader(frame.copyOfRange(4, frame.size))) {
        assertEquals(tag, byte())
        List(int()) { blob().decodeToString() }
    }
}
