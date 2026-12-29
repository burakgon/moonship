package com.bgnresearch.moonship

import com.bgnresearch.moonship.NewTabTest.Companion.english
import com.bgnresearch.moonship.NewTabTest.Companion.turkish
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A chat's foot: the one thing over its field, what the round button does, where the pill's controls stand, what "/" and "@" may mean, what
 * waits at the conversation's end, and what is said of who answers. */
class ChatFootTest {
    private fun over(net: Boolean = false, suggestions: Boolean = false, card: Boolean = false, ways: Boolean = false) = Over.of(net, suggestions, card, ways)

    @Test fun onlyOneThingStandsOverTheFieldTheMostPressingFirst() {
        assertEquals(Over.Net, over(net = true, suggestions = true, card = true, ways = true))
        assertEquals(Over.Suggestions, over(suggestions = true, card = true, ways = true))
        assertEquals(Over.Card, over(card = true, ways = true))
        assertEquals(Over.Ways, over(ways = true))
        assertEquals(Over.Nothing, over())
    }

    private val works = Saying(working = true, steers = true, queues = true, stops = true)

    @Test fun stopStandsInTheFieldOnlyWhileTheAgentWorks() {
        assertEquals(Act.Send, Saying(stops = true).act(Over.Nothing))
        assertEquals(Act.Send, Saying(stops = true, empty = false).act(Over.Nothing))
        assertEquals(Act.Stop, works.act(Over.Nothing))
        // Words have their two ways over the field, and Stop stays.
        val written = works.copy(empty = false)
        assertTrue(written.ways)
        assertEquals(Act.Stop, written.act(Over.Ways))
        // Where something else stands there, the button is the words' only way.
        assertEquals(Act.Send, written.act(Over.Card))
        assertEquals(Act.Send, written.act(Over.Net))
        // A chat that cannot be stopped from here has no Stop.
        assertEquals(Act.Send, works.copy(stops = false).act(Over.Nothing))
    }

    @Test fun whatAnAgentReadsAtItsNextStepGoesNowAndTheRestWaits() {
        val written = works.copy(empty = false)
        assertTrue(written.now && written.both)
        // One that reads nothing into its turn has one way, the queue: that stands over the field too, by its name, and Stop keeps its place.
        val waits = written.copy(steers = false)
        assertFalse(waits.now || waits.both)
        assertTrue(waits.ways)
        assertEquals(Act.Stop, waits.act(Over.Ways))
        // Where the keyboard leaves no room over the field, the button is that way.
        assertEquals(Act.Queue, waits.act(Over.Nothing))
        // Under a card a message of its own waits; the card's no goes at once.
        assertFalse(written.copy(asks = true).now)
        assertEquals(Act.Queue, written.copy(asks = true).act(Over.Card))
        val no = written.copy(asks = true, instead = true)
        assertTrue(no.now)
        assertFalse(no.ways)
        assertEquals(Act.Send, no.act(Over.Card))
        // An agent of before the queue: said now, and in no other way.
        assertTrue(written.copy(queues = false).let { it.ways && it.now && !it.both })
    }

    @Test fun aCommandOfMoonshipsRunsAtOnceAndTheAgentsOwnIsATurnOfItsOwn() {
        val written = works.copy(empty = false)
        for (runs in listOf(written.copy(runs = true), written.copy(runs = true, asks = true), written.copy(runs = true, steers = false))) {
            assertTrue(runs.now)
            assertFalse("there is one way to run it", runs.both)
            assertEquals(Act.Stop, runs.act(Over.Ways))
            assertEquals(Act.Send, runs.act(Over.Nothing))
        }
        for (own in listOf(written.copy(command = true), written.copy(command = true, asks = true))) {
            assertFalse("never read into the turn that runs", own.now)
            assertFalse(own.both)
            assertEquals(Act.Stop, own.act(Over.Ways))
            assertEquals(Act.Queue, own.act(Over.Nothing))
        }
        // While nothing runs it begins its turn now.
        assertTrue(Saying(empty = false, command = true).now)
    }

    @Test fun aCommandIsKnownByTheWordTheFieldBeginsWith() {
        val commands = listOf(JSONObject().put("name", "/bench"), JSONObject().put("name", "review"))
        for (text in listOf("/bench", " /bench the idle one", "/bench\nthe idle one", "/review it"))
            assertTrue(text, Slash.agents(text, commands))
        for (text in listOf("", "/", "bench", "Run /bench", "/benches", "/etc/hosts stays"))
            assertFalse(text, Slash.agents(text, commands))
        assertFalse(Slash.agents("/bench", emptyList()))
        // It has not told yet which it has.
        for (text in listOf("/bench", " /bench the idle one", "/etc/hosts stays")) assertTrue(text, Slash.agents(text, null))
        for (text in listOf("", "bench", "Run /bench")) assertFalse(text, Slash.agents(text, null))
        val state = state(JSONObject())
        assertEquals("the idle one" to "/todos", Slash.typed("/todos\nthe idle one", "claude", state)?.let { it.second to it.first.name })
        assertNull(Slash.typed("/compact", "claude", state))
    }

    @Test fun aWaitingMessageThatIsChangedGoesBackOrStaysAsItWas() {
        for (saying in listOf(Saying(changing = true), Saying(changing = true, empty = false), works.copy(changing = true), works.copy(changing = true, empty = false)))
            assertTrue(saying.ways)
        assertEquals("both ways are over the field", Act.None, Saying(changing = true, empty = false).act(Over.Ways))
        assertEquals(Act.Stop, works.copy(changing = true, empty = false).act(Over.Ways))
        // With the computer away the pair has no room: the button puts it back.
        assertEquals(Act.Queue, Saying(changing = true, empty = false).act(Over.Net))
    }

    @Test fun anEmptyFieldSaysTheLongestOfItsHintsThatIsWholeThere() {
        val widths = listOf(250, 140)
        assertEquals(listOf(0, 0, 1, 1), listOf(400, 250, 249, 140).map { hintIn(widths, it) })
        assertEquals("the last of them is made to fit", 1, hintIn(widths, 90))
    }

    @Test fun aSlashBeginsACommandAndAnAtAFile() {
        assertEquals(Sought(false, 0, 4, "/pla"), sought("/pla", 4))
        assertEquals(Sought(false, 0, 5, "/plan"), sought("/plan split it", 3))
        // Behind the command its words are written.
        assertNull(sought("/plan split it", 9))
        assertEquals("one stands within the words too", Sought(false, 2, 7, "/plan", within = true), sought("a /plan", 7))
        assertEquals(Sought(false, 5, 6, "/", within = true), sought("then\n/", 6))
        for ((words, caret) in listOf("a /plan" to 5, "a /plan" to 2, "see /usr/lo" to 11, "and/or" to 6, "a / b" to 5)) assertNull(words, sought(words, caret))
        assertNull("in front of it nothing is typed", sought("/plan", 0))
        assertEquals(Sought(true, 0, 1, ""), sought("@", 1))
        assertEquals(Sought(true, 8, 13, "Orb"), sought("Look at @Orbi!", 12)?.copy(to = 13))
        assertEquals(14, sought("Look at @Orbi! too", 12)?.to)
        // In the middle of a word it is an address.
        assertNull(sought("ada@orbit", 9))
        assertNull(sought("@Orbit then", 11))
        assertNull(sought("", 0))
        assertNull(sought("@a", 0))
    }

    /** A ":" that begins a word asks for a skill once a letter follows: a face, a time and what goes on behind the caret are none. */
    @Test fun aColonBeginsTheNameOfASkill() {
        for ((words, name) in listOf("Do :ti" to ":ti", ":ti" to ":ti", "Do\n:orbit:pl" to ":orbit:pl", "Do :" to null, "Well :)" to null, "a:ti" to null, "at 12:30" to null, "::ti" to null, "Do :ti " to null))
            assertEquals(words, name?.let { Sought(false, words.length - it.length, words.length, it, skill = true) }, sought(words, words.length))
        assertNull("it goes on behind the caret", sought("Do :tidy", 6))
        val commands = listOf("""{"name":"/tidy-up","about":"Tidies","from":"you","path":"/s/tidy.md"}""", """{"name":"orbit:tide","about":"Long words","short":"Tide","from":"plugin orbit","path":"/p/tide.md"}""",
            """{"name":"/tie","about":"Built in"}""", """{"name":"/tint","from":"project"}""", """{"name":"/untidy","from":"project","path":"/w/untidy.md"}""").map(::JSONObject)
        assertEquals("one of a file alone, and by its name before a part of it", listOf(Triple(":tidy-up", "Tidies", "/s/tidy.md"), Triple(":orbit:tide", "Tide", "/p/tide.md")), Slash.skills(commands, ":ti"))
        assertEquals(listOf(":tidy-up"), Slash.skills(commands, ":tidy").map { it.first })
    }

    @Test fun whatIsCalledSoComesFirstThenNamesThatBeginSoThenThoseThatHoldItThenWhatLiesInSuchAFolder() {
        val files = NamedFiles.of(listOf("app/Main.kt", "app/MainAction.kt", "docs/domain.md", "main/readme.md", "app/Row.kt"))
        assertEquals(listOf("app/Main.kt", "main/", "app/MainAction.kt", "docs/domain.md", "main/readme.md"), files.mentioned("main"))
        assertEquals(listOf("app/", "app/Row.kt", "app/Main.kt", "app/MainAction.kt"), files.mentioned("app/"))
        assertEquals("the shortest way first", listOf("app/Row.kt", "app/Main.kt"), files.mentioned("", most = 2))
        assertEquals(listOf("app/Main.kt"), files.mentioned("main", most = 1))
        assertEquals("its letters in their order", listOf("app/MainAction.kt"), files.mentioned("mact"))
        assertEquals(listOf("app/MainAction.kt"), files.mentioned("a/mact"))
        assertEquals(listOf("app/Row.kt"), files.mentioned("app/row.kt"))
        // What was used lately is first among those as near, and what is no more there is not offered.
        assertEquals(listOf("app/MainAction.kt", "docs/domain.md", "app/Row.kt"), files.mentioned("", listOf("app/MainAction.kt", "gone.kt", "docs/domain.md", "app/MainAction.kt"), 3))
        assertEquals("app/Main.kt", files.mentioned("main", listOf("app/MainAction.kt")).first())
        assertEquals(12, NamedFiles.of((0 until 40).map { "src/part$it.kt" }).mentioned("part").size)
        assertEquals(listOf("talk/" to "src/app", "Main.kt" to "app", "notes.md" to ""), listOf("src/app/talk/", "app/Main.kt", "notes.md").map(NamedFiles::parts))
        // Of two as near to what was typed the agent's own is first, however long its path; a nearer one of another repository stands before it.
        val several = NamedFiles.of(listOf("../api/ring.ml", "../api/a.c", "src/deep/below/ring.ml", "src/spring.txt", "src/spring.txt"))
        assertEquals(listOf("src/deep/below/ring.ml", "../api/ring.ml", "src/spring.txt"), several.mentioned("ring"))
        assertEquals(listOf("src/spring.txt", "src/deep/below/ring.ml", "src/", "src/deep/", "src/deep/below/", "../api/a.c", "../api/ring.ml", "../api/"), several.mentioned(""))
        assertTrue(files.mentioned("nothing").isEmpty())
    }

    @Test fun theFilesOpenedHereAreKnownFromTheFolderOfTheChat() {
        val opened = OpenedFiles()
        for (file in listOf("/work/web/a.ts", "/work/web/src/b.ts", "/work/api/c.rs", "/home/me/d.md", "/work/web/a.ts")) opened.opens(file)
        assertEquals(listOf("a.ts", "../api/c.rs", "src/b.ts"), opened.from("/work/web/"))
    }

    @Test fun aWordWhoseListWasClosedStaysAsItIsUntilItsSignIsWrittenAnew() {
        fun shut(words: String) = Shut(words.indexOf('@'), words)
        assertEquals(4, shut("Use @media").moved("Use @media here")?.at)
        assertEquals(11, shut("Use @media").moved("Please use @media")?.at)
        for (now in listOf("Use media", "", "Use ")) assertNull(now, shut("Use @media").moved(now))
    }

    @Test fun aFileAndACommandAreFoundHoweverTheyAreWritten() {
        val files = NamedFiles.of(listOf("docs/ışık.png", "docs/Şema.md", "İçerik.md"))
        for ((typed, path) in listOf("içerik" to "İçerik.md", "icerik" to "İçerik.md", "isik" to "docs/ışık.png", "IŞIK" to "docs/ışık.png", "sema" to "docs/Şema.md"))
            assertEquals(typed, listOf(path), files.mentioned(typed))
        val commands = listOf("/ring" to "Isıt", "/plan" to "Önce işi böl", "/işle" to "").map { (name, about) -> JSONObject().put("name", name).put("about", about) }
        val state = state(JSONObject())
        fun offered(typed: String) = Slash.offered(commands, "pi", state, typed) { "" }.map { it.first }
        assertEquals("/işle", offered("/İŞ").first())
        assertEquals(listOf("/plan"), offered("/once"))
    }

    @Test fun whatIsReadAnewStandsAsItIsKnownUntilThen() = runBlocking {
        val files = ReadOnce<List<String>>(this)
        files.read(anew = true) { listOf("ring.ml") }
        delay(20)
        files.read(anew = true) { delay(20); listOf("plan.md", "ring.ml") }
        assertTrue(files.reads)
        assertEquals(listOf("ring.ml"), files.value)
        delay(80)
        assertEquals(listOf("plan.md", "ring.ml"), files.value)
        files.read(anew = true) { throw LinkException(Failure.Offline) }
        delay(20)
        assertEquals("it did not come", listOf("plan.md", "ring.ml"), files.value)
    }

    @Test fun whatWasReadOfTheConversationBeforeIsNotThatOfTheNext() = runBlocking {
        val commands = ReadOnce<List<String>>(this)
        commands.read { listOf("/bench") }
        delay(20)
        assertEquals(listOf("/bench"), commands.value)
        commands.forget()
        assertNull(commands.value)
        // Asked of the one before, and answered once another is here.
        commands.read { delay(40); listOf("/bench") }
        commands.forget()
        assertFalse(commands.reads)
        commands.read { delay(80); listOf("/review") }
        delay(60)
        assertNull(commands.value)
        assertTrue("its own is still being read", commands.reads)
        delay(60)
        assertEquals(listOf("/review"), commands.value)
        assertFalse(commands.reads)
    }

    @Test fun commandsAreThereAtTheNextSlashWhereTheyCouldNotBeReadAtTheFirst() = runBlocking {
        var there = false
        var asked = 0
        val commands = ReadOnce<List<String>>(this)
        suspend fun slash() {
            commands.read { asked++; delay(5); if (there) listOf("/review") else throw LinkException(Failure.Offline) }
            // More is typed meanwhile: it is read once.
            commands.read { asked++; emptyList() }
            assertTrue(commands.reads)
            delay(50)
            assertFalse(commands.reads)
        }
        slash()
        assertNull(commands.value)
        assertTrue(commands.failed)
        there = true
        slash()
        assertEquals(listOf("/review"), commands.value)
        assertFalse(commands.failed)
        commands.read { asked++; emptyList() }
        assertEquals("what is there is kept", 2, asked)
    }

    @Test fun whatIsChosenTakesThePlaceOfTheWordAndTheCaretStandsBehindIt() {
        assertEquals("/plan " to 6, inPlace("/pla", sought("/pla", 4)!!, "/plan"))
        assertEquals("/plan split it" to 6, inPlace("/pl split it", sought("/pl split it", 3)!!, "/plan"))
        assertEquals("Look at @app/Row.kt " to 20, inPlace("Look at @ro", sought("Look at @ro", 11)!!, "@app/Row.kt"))
        assertEquals("Look at @app/Row.kt first" to 20, inPlace("Look at @ro first", sought("Look at @ro first", 11)!!, "@app/Row.kt"))
        assertEquals("in its own line", "Look at @app/Row.kt \nand say" to 20, inPlace("Look at @ro\nand say", sought("Look at @ro\nand say", 11)!!, "@app/Row.kt"))
    }

    // Through a chat's own line, as the app gets them.
    private fun chat(program: ChatProgram.() -> Unit, look: (ChatLine) -> Unit) = runBlocking {
        val line = ChatLine(1, "test", "Ada's phone")
        ChatProgram(this, "queue", "steer", "move").apply(program).connect(line)
        delay(20)
        look(line)
    }

    private fun Outgoing(key: String, text: String = key, takes: String? = null, place: Int? = null) =
        Outgoing(key, text, emptyList(), now = false, takes = takes, place = place)
    private fun rows(all: List<WaitRow>) = all.map { row ->
        when (row) {
            is WaitRow.Head -> if (row.held == null) "${row.count} wait" else "held"
            is WaitRow.Waits -> row.item.text + "@" + row.place
            is WaitRow.Changing -> "changing"
            is WaitRow.Rest -> "+${row.more}"
            is WaitRow.Unsent -> "unsent " + row.outgoing.key
        }
    }

    @Test fun whatWaitsStandsInTheOrderItWillBeSaid() {
        val ids = ArrayList<String>()
        chat({ for (text in listOf("one", "two", "three", "four", "five")) ids += waiting(text) }) { line ->
            val all = line.state!!.queue.mapNotNull(line::item)
            fun of(count: Int = 5, held: String? = null, changing: Pair<String, Int>? = null, outbox: List<Outgoing> = emptyList(), whole: Boolean = false, most: Int = 3) =
                rows(waitRows(all.take(count), held, changing, outbox, whole, most))
            assertEquals(emptyList<String>(), of(0))
            // One alone needs no line over it, unless it is held.
            assertEquals(listOf("one@0"), of(1))
            assertEquals(listOf("held", "one@0"), of(1, held = "Paused since you stopped it."))
            assertEquals(listOf("3 wait", "one@0", "two@1", "three@2"), of(3))
            assertEquals(listOf("5 wait", "one@0", "two@1", "three@2", "+2"), of())
            assertEquals(listOf("5 wait", "one@0", "+4"), of(most = 1))
            assertEquals(listOf("5 wait", "one@0", "two@1", "three@2", "four@3", "five@4", "+0"), of(whole = true))
            // The one that is being changed keeps its place, in the queue or out of it, and is never folded away.
            assertEquals(listOf("2 wait", "one@0", "changing"), of(2, changing = ids[1] to 1))
            assertEquals(listOf("3 wait", "one@0", "changing", "two@1", "three@2"), of(3, changing = "gone" to 1, most = 4))
            assertEquals(listOf("5 wait", "one@0", "two@1", "three@2", "changing", "+1"), of(changing = ids[4] to 4))
            // On its way back it stands there too; what is new comes last.
            assertEquals(listOf("2 wait", "unsent a", "two@1", "unsent b"), of(2, outbox = listOf(Outgoing("b"), Outgoing("a", takes = ids[0]))))
            assertEquals(listOf("2 wait", "one@0", "unsent a", "two@1"), of(2, outbox = listOf(Outgoing("a", takes = "gone", place = 1))))
            assertEquals(listOf("unsent b"), of(0, outbox = listOf(Outgoing("b"))))
            assertEquals("every row has a name of its own", 7, waitRows(all, null, null, emptyList(), true, 3).map { it.key }.toSet().size)
        }
    }

    @Test fun oneThatWaitsCanGoBeforeItsTurnWhereItsAgentReadsItMeanwhile() {
        fun goes(phase: String, held: String? = null, vararg can: String): Boolean {
            var goes: Boolean? = null
            runBlocking {
                val line = ChatLine(1, "test", "Ada's phone")
                ChatProgram(this, *can).also { it.phase = phase; it.held = held }.connect(line)
                delay(20)
                goes = line.state!!.goes
            }
            return goes!!
        }
        assertTrue(goes("working", null, "queue", "move", "steer"))
        assertFalse("it reads nothing while it works", goes("working", null, "queue", "move"))
        assertTrue("past what holds them", goes("idle", "Paused since you stopped it.", "queue", "move"))
        assertFalse("an older chat only lets the queue go on", goes("working", null, "queue", "steer"))
        // What is on its way, asked or changed comes by itself or from a person: nothing goes past it.
        for (word in listOf("clone", "trust", "edit")) assertFalse(word, goes("working", word, "queue", "move", "steer"))
        assertTrue("one written for another folder holds up no other", goes("working", "folder", "queue", "move", "steer"))
        assertFalse(goes("quiet", "folder", "queue", "move", "steer"))
    }

    private fun mode(value: String, before: String? = null) = JSONObject().put("options", JSONArray(listOf(JSONObject().put("id", "mode").put("name", "Mode").put("value", value)
        .put("shown", "Ask before edits").putOpt("before", before).put("choices", JSONArray(listOf(
            JSONObject().put("id", "default").put("name", "Ask").put("access", "ask"), JSONObject().put("id", "edits").put("name", "Edits").put("access", "edits"),
            JSONObject().put("id", "auto").put("name", "Auto").put("access", "auto"), JSONObject().put("id", "bypass").put("name", "All").put("access", "full"),
            JSONObject().put("id", "plan").put("name", "Plan").put("plan", true)))))))
    private fun state(tells: JSONObject): ChatState {
        var state: ChatState? = null
        chat({ this.tells = tells }) { state = it.state }
        return state!!
    }

    @Test fun whatTheAgentMayDoIsSaidInOneWord() {
        assertEquals(R.string.who_asks_word, modeWord(state(mode("default"))).first)
        assertEquals(R.string.who_edits_word, modeWord(state(mode("edits"))).first)
        assertEquals(R.string.who_auto, modeWord(state(mode("auto"))).first)
        assertEquals(R.string.who_full, modeWord(state(mode("bypass"))).first)
        assertEquals(R.string.who_plan, modeWord(state(mode("plan", before = "edits"))).first)
        // A chat of before that says it in its own words, and an agent's own mode.
        val own = JSONObject().put("id", "mode").put("name", "Mode").put("value", "x").put("choices", JSONArray(listOf(JSONObject().put("id", "x").put("name", "x"))))
        fun plain(shown: String) = modeWord(state(JSONObject().put("options", JSONArray(listOf(own.put("shown", shown))))))
        assertEquals(R.string.who_asks_word to "Ask before edits", plain("Ask before edits"))
        assertEquals(null to "Read only", plain("Read only"))
        assertEquals(null to "", modeWord(state(JSONObject())))
    }

    /** As while its agent sleeps: what is locked says why, and its commands are not Moonship's to do. One that says why alone is as locked. */
    @Test fun whatCannotBeChosenNowSaysWhyAndItsCommandsAreWordsForTheAgent() {
        val why = "Asleep. Your next message wakes it."
        fun told(vararg more: Pair<String, Any>) = state(mode("default").apply {
            getJSONArray("options").put(JSONObject().put("id", "model").put("name", "Model").put("value", "opus")).let { all ->
                for (at in 0 until all.length()) for ((name, value) in more) all.getJSONObject(at).put(name, value)
            }
        })
        fun ours(state: ChatState) = listOf("/plan", "/model").filter { Slash.typed(it, "claude", state) != null }
        assertEquals(listOf("/plan", "/model"), ours(told()))
        assertEquals(null to false, Access.of(told())!!.let { it.why to it.locked })
        for (state in listOf(told("locked" to true, "why" to why), told("why" to why))) {
            assertEquals(emptyList<String>(), ours(state))
            assertEquals(why to true, Access.of(state)!!.let { it.why to it.locked })
            assertEquals(why to true, state.option("model")!!.let { it.why to it.locked })
        }
        assertEquals("a computer of before says no reason", null to true, told("locked" to true).option("model")!!.let { it.why to it.locked })
    }

    /** What the chats of its account begin with is said by a computer that knows it; the mode that holds can be made it. */
    @Test fun theModeThatHoldsCanBeWhatTheChatsOfItsAccountBeginWith() {
        fun told(value: String, begins: JSONObject?) = Access.of(state(mode(value).apply { getJSONArray("options").getJSONObject(0).putOpt("begins", begins) }))!!
        val work = JSONObject().put("access", "full").put("of", "Work")
        assertNull("a computer of before", told("default", null).beginning)
        assertNull(told("default", JSONObject().put("access", "full")).beginning)
        assertEquals(Access.Beginning("ask", "Work", false), told("default", work).beginning)
        assertEquals(Access.Beginning("full", "Work", true), told("bypass", work).beginning)
        assertEquals(Access.Beginning("ask", "Work", false), told("default", JSONObject(work.toString()).put("access", "")).beginning)
    }

    @Test fun anAgentIsUsedUpByWhatHoldsForItsOwnModelAlone() {
        fun week(scope: String, used: Double, resets: Long? = 900) = PlanWindow(PlanWindow.Kind.Week, scope, used, resets, false)
        fun plan(vararg windows: PlanWindow, show: Int? = null) = PlanReading("Max", windows.toList(), show)
        val opus = plan(week("", 40.0), week("Opus", 100.0), show = 1)
        assertNull("another model goes on", opus.usedUp(100, "Sonnet 5.6 sonnet"))
        // Also where nobody chose it: a chat names the model that answers.
        for (name in listOf("Opus 5.6 opus", "Opus 5.6 default", "claude-opus-5-6")) assertEquals(name, 900L, opus.usedUp(100, name))
        assertNull("a word is a whole word", opus.usedUp(100, "Opusculum 1"))
        // What holds for every model holds for each of them, and the last of what holds one back says when it goes on.
        val both = plan(week("", 100.0, 500), week("Opus", 100.0))
        assertEquals(500L, both.usedUp(100, "Sonnet 5.6 sonnet"))
        assertEquals(900L, both.usedUp(100, "Opus 5.6 opus"))
        // One that started anew since it was read holds nothing back.
        assertNull(both.usedUp(500, "Sonnet 5.6 sonnet"))
        assertEquals(900L, both.usedUp(500, "Opus 5.6 opus"))
        assertNull(both.usedUp(900, "Opus 5.6 opus"))
        // One window may be for several models.
        val several = plan(week("Gemini Models", 3.0), week("Claude and GPT models", 100.0, null), show = 0)
        assertNull(several.usedUp(100, "Gemini 4 Neon gemini-4-neon"))
        for (name in listOf("GPT-6 gpt-6", "Claude Sonnet 5 claude-sonnet-5")) assertEquals(name, 0L, several.usedUp(100, name))
        // Of a start, or of a chat that names no model, the window counts that its computer shows for it.
        for (name in listOf("", "Default default")) {
            assertNull(several.usedUp(100, name))
            assertEquals(0L, several.copy(show = 1).usedUp(100, name))
        }
        assertNull(PlanReading(problem = PlanReading.Problem.SignedOut).usedUp(100, "Opus 5.6 opus"))
    }

    @Test fun aConversationIsNearlyFullFromFourFifthsOn() {
        fun full(used: Long, of: Long) = nearlyFull(state(JSONObject().put("context", JSONObject().put("used", used).put("of", of))))
        assertNull(full(84_000, 1_000_000))
        assertNull(full(794_000, 1_000_000))
        assertEquals(80, full(800_000, 1_000_000))
        assertEquals(100, full(1_100_000, 1_000_000))
        assertNull(full(0, 1_000_000))
        assertNull(nearlyFull(state(JSONObject())))
    }

    @Test fun aChatsModeHasOneShortWordWhereItsWholeWordsDoNotFit() {
        assertEquals("Asks", english(ChatModeWord.short("Ask before edits")!!, emptyArray()))
        assertEquals("Sorar", turkish(ChatModeWord.short("Ask before edits")!!, emptyArray()))
        assertEquals("Edits", english(ChatModeWord.short("Accept edits")!!, emptyArray()))
        assertEquals("Full", english(ChatModeWord.short("Bypass permissions")!!, emptyArray()))
        assertEquals("Tam Erişim", turkish(ChatModeWord.short("Bypass permissions")!!, emptyArray()))
        // The agent's own words, and those short already, have none.
        assertNull(ChatModeWord.short("Default"))
        assertNull(ChatModeWord.short("Plan"))
    }
}
