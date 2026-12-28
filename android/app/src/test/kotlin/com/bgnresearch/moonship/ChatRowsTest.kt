package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.kit.Status
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

/** The rows a conversation makes, from lines as the computer says them. */
class ChatRowsTest {
    private lateinit var line: ChatLine

    private fun items(set: String): List<ChatItem> {
        line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { said = receive }
        }
        val hello = """{"hello":1,"version":"0.18.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}"""
        said((hello + "\n" + """{"n":1,"first":true,"more":false,"set":[$set],"state":{"phase":"quiet"}}""" + "\n").toByteArray())
        return line.items
    }

    /** As a conversation goes on its rows are those that all of it makes, whatever comes, in whichever turn; and nothing is laid out again of a turn that is over. */
    @Test fun whatComesIsLaidOutAsAllOfItWouldBe() {
        items("")
        val chance = Random(49)
        val laid = ChatRows()
        val told = LinkedHashMap<String, JSONObject>()
        val opened = HashMap<String, Boolean>()
        val turns = ArrayList<String>()
        var line = 1
        var at = 0
        fun any(kind: String) = told.values.filter { it.getString("kind") == kind }.randomOrNull(chance)
        fun tell(item: JSONObject) {
            told[item.getString("id")] = item
            said("""{"n":${++line},"set":[$item]}""".plus("\n").toByteArray())
        }
        fun new(kind: String, turn: String?, place: Double = (++at).toDouble()) = JSONObject().put("id", "$kind${++line}").put("kind", kind).put("at", place).putOpt("turn", turn)
        repeat(2_500) {
            // In the last turn mostly, or late in an older one.
            val turn = if (chance.nextInt(12) == 0) turns.randomOrNull(chance) else turns.lastOrNull()
            val late = told[turn]?.takeIf { chance.nextInt(8) == 0 }?.let { it.getDouble("at") + .5 }
            when (chance.nextInt(16)) {
                0 -> tell(new("user", null).put("text", "Go on").put("state", listOf("sent", "waiting").random(chance)))
                1 -> if (chance.nextInt(4) == 0) tell(new("turn", null).put("began", 1_000).also { turn ->
                    // Work that goes on after a message, or by itself, is one with what it goes on with.
                    if (chance.nextInt(3) == 0) turns.randomOrNull(chance)?.let { of -> turn.put("joins", told.getValue(of).optString("joins").ifEmpty { of }) }
                    turns += turn.getString("id")
                })
                2 -> turn?.let { tell(JSONObject(told.getValue(it).toString()).put("ms", 5_000).put("end", listOf("done", "failed", "stopped", "unknown").random(chance)).apply {
                    if (chance.nextBoolean()) put("keeps", JSONArray(listOfNotNull(any("text")?.getString("id"))))
                    any("user")?.takeIf { chance.nextBoolean() }?.let { put("parts", JSONArray(listOf(JSONObject().put("ms", 100), JSONObject().put("from", it.getString("id")).put("ms", 900).put("steps", 2)))) }
                    if (chance.nextInt(4) == 0) put("waits", 1)
                }) }
                3, 4, 5 -> tell(new("step", turn, late ?: (++at).toDouble()).put("verb", listOf("run", "agent").random(chance)).put("title", "Ran").put("state", listOf("doing", "done", "failed").random(chance)))
                6 -> any("step")?.let { of -> tell(new("step", of.optString("turn").ifEmpty { null }).put("verb", "read").put("title", "Read").put("state", "done").put("in", of.getString("id"))) }
                7 -> any("step")?.let { tell(JSONObject(it.toString()).put("state", listOf("done", "failed").random(chance)).apply {
                    any("step")?.takeIf { of -> of !== it && chance.nextInt(6) == 0 && !it.has("in") && of.getDouble("at") < it.getDouble("at") }?.let { of -> put("again", JSONObject().put("of", of.getString("id")).put("times", 2)) }
                    if (chance.nextInt(6) == 0) put("mended", "g")
                }) }
                8, 9 -> tell(new("text", turn).put("text", "Words $line").put("open", chance.nextBoolean()))
                10 -> tell(new("thought", turn).put("text", "Thought").put("open", chance.nextBoolean()).put("ms", chance.nextInt(9_000)))
                11 -> tell(new("note", turn).put("text", "Note").put("tone", "warn"))
                12 -> tell(new("ask", turn).put("title", "Ask").put("state", listOf("open", "answered").random(chance)).putOpt("step", any("step")?.getString("id")))
                13 -> told.keys.randomOrNull(chance)?.let { opened[listOf(it, "run$it", crewKey(it), wentKey(it)).random(chance)] = chance.nextBoolean() }
                14 -> told.keys.randomOrNull(chance)?.takeIf { it !in turns }?.let { gone -> told.remove(gone); said("""{"n":${++line},"gone":["$gone"]}""".plus("\n").toByteArray()) }
                else -> tell(new("plan", turn).put("steps", JSONArray(listOf(JSONObject().put("text", "One")))))
            }
            val all = this.line.items.toList()
            val (works, asks) = chance.nextBoolean() to chance.nextBoolean()
            val now = listOf(null, "", any("thought")?.getString("id")).random(chance)
            val shows = if (it % 500 < 400) Shows.EVERYTHING else Shows.HIDE
            val floor = all.getOrNull(all.size / 3)?.at.takeIf { _ -> it % 700 > 600 }
            val rows = laid.of(all, opened.toMap(), works, shows, floor, now = now, asks = asks)
            assertEquals("after $it", chatRows(all, opened, works, shows, floor, now = now, asks = asks), rows)
            assertSame(rows, laid.of(all, opened.toMap(), works, shows, floor, now = now, asks = asks))
        }
        // What was over before the last turn began is the same as ever.
        val before = laid.of(this.line.items.toList(), opened.toMap(), true).also { turns += "last" }
        tell(JSONObject().put("id", "last").put("kind", "turn").put("at", ++at).put("began", 1_000))
        val after = laid.of(this.line.items.toList(), opened.toMap(), true)
        tell(new("step", "last").put("verb", "run").put("title", "Ran").put("state", "doing"))
        val more = laid.of(this.line.items.toList(), opened.toMap(), true)
        assertTrue(before.size > 100 && more.size > after.size)
        after.forEachIndexed { row, was -> assertSame(was, more[row]) }
    }

    /** A turn that goes on after a message is one with that: one line, one foot, and how long from where the first began to where the last ended. */
    @Test fun turnsThatGoOnAreOne() {
        val set = arrayOf(
            """{"id":"t","kind":"turn","at":1,"began":1000,"ms":4000,"end":"done","steps":1}""", step("a", 2, """"state":"done","turn":"t""""),
            """{"id":"x","kind":"text","at":3,"turn":"t","text":"It runs."}""",
            """{"id":"u","kind":"turn","at":5,"began":21000,"ms":9000,"end":"done","steps":1,"joins":"t"}""", step("b", 6, """"state":"done","turn":"u""""),
            """{"id":"y","kind":"text","at":7,"turn":"u","text":"Done."}""",
        )
        val folded = chatRows(items(set.joinToString(",")), emptyMap(), false)
        assertEquals(1, folded.count { it is ChatRow.Fold })
        assertEquals(1, folded.count { it is ChatRow.Foot })
        val fold = folded.filterIsInstance<ChatRow.Fold>().single()
        assertEquals(29_000L, fold.ms)
        assertEquals(listOf("t", "u"), fold.all)
        assertEquals(listOf("line of t", "words y", "foot of u"), told(*set).filterNot { it.startsWith("words x") })
        // Open, the steps of both lie under that line.
        assertEquals(listOf("line of t", "step a", "words x", "step b", "words y", "foot of u"), told(*set, opened = mapOf("t" to true)))
    }

    /** The last turn that was stopped stands open until somebody folds it. */
    @Test fun theLastTurnThatWasStoppedStandsOpen() {
        val set = arrayOf("""{"id":"t","kind":"turn","at":1,"began":1000,"ms":4000,"end":"stopped","steps":1}""", step("a", 2, """"state":"done","turn":"t""""))
        assertTrue("step a" in told(*set))
        assertFalse("step a" in told(*set, opened = mapOf("t" to false)))
        val next = """{"id":"m","kind":"user","at":3,"text":"Go on"}"""
        val after = """{"id":"v","kind":"turn","at":4,"began":9000,"ms":10,"end":"done"}"""
        assertFalse("step a" in told(*set, next, after))
    }

    /** Edits of one file one after the other have one row, that of the last; what went well later leaves no mark of a failure. */
    @Test fun editsOfOneFileAreOneRowAndWhatWasMendedIsQuiet() {
        fun edit(id: String, at: Int, more: String = "") = """{"id":"$id","kind":"step","at":$at,"turn":"t","verb":"edit","title":"Edited","what":"a.kt","state":"done"$more}"""
        val turn = """{"id":"t","kind":"turn","at":1,"began":1000,"ms":4000,"end":"done","steps":4}"""
        val set = arrayOf(turn, edit("a", 2), edit("b", 3, ""","again":{"of":"a","times":2,"add":3,"del":1}"""), edit("c", 4, ""","again":{"of":"a","times":3,"add":9,"del":5}"""))
        assertEquals(listOf("step c"), told(*set, opened = mapOf("t" to true, "runa" to true, "runc" to true)).filter { it.startsWith("step") })
        val bad = step("f", 5, """"state":"failed","turn":"t","exit":1""")
        val mended = step("f", 5, """"state":"failed","turn":"t","exit":1,"mended":"g"""")
        assertEquals(1, items(bad).count(::failed))
        assertEquals(0, items(mended).count(::failed))
    }

    private fun rows(set: String, opened: Map<String, Boolean> = emptyMap(), working: Boolean = false): List<String> =
        chatRows(items(set), opened, working).map { row ->
            when (row) {
                is ChatRow.Fold -> "fold" + row.pictures.joinToString("") { " ${it.name}" }
                is ChatRow.Words -> "words ${row.item.text}"
                is ChatRow.Step -> "${"  ".repeat(row.depth)}step ${row.item.id}"
                is ChatRow.Foot -> "foot" + (row.words?.let { " ${it.copied}" } ?: "")
                else -> row.javaClass.simpleName
            }
        }

    /** The same by what each row is and whose. */
    private fun told(vararg set: String, opened: Map<String, Boolean> = emptyMap(), working: Boolean = false, shows: String = Shows.EVERYTHING): List<String> =
        chatRows(items(set.joinToString(",")), opened, working, shows).map { row ->
            when (row) {
                is ChatRow.Fold -> "line of ${row.turn.id}"
                is ChatRow.Words -> "words ${row.item.id}"
                is ChatRow.Step -> "step ${row.item.id}"
                is ChatRow.Note -> "note ${row.item.id}"
                is ChatRow.Foot -> "foot of ${row.turn.id}"
                is ChatRow.Lost -> "lost ${row.turn.id}"
                else -> row.key
            }
        }

    private lateinit var said: (ByteArray) -> Unit

    private fun step(id: String, at: Int, rest: String) = """{"id":"$id","kind":"step","at":$at,"verb":"run","title":"Ran","what":"ls",$rest}"""

    /** What is told while something lies before the part held without a gap, which begins at [floor]. */
    private fun parted(floor: Double, vararg set: String, opened: Map<String, Boolean> = emptyMap(), working: Boolean = false): List<String> =
        chatRows(begun(items(set.joinToString(",")), more = true, floor), opened, working, floor = floor).map { row ->
            when (row) {
                is ChatRow.Fold -> "line of ${row.turn.id}, ${row.steps} steps"
                is ChatRow.Foot -> "foot of ${row.turn.id}"
                is ChatRow.Run -> "run of ${row.items.size}"
                else -> row.key
            }
        }

    /** A turn at work says for how long over what will fold once it is over, or that it waits for the person. A thought is the line that says what goes on, where that is what does;
     * and who opened it reads on once it ended, however short it was. */
    @Test fun aTurnAtWorkSaysForHowLongOverWhatWillFold() {
        fun shown(more: String, shows: String = Shows.EVERYTHING, now: String? = null, opened: String = "", asks: Boolean = false): List<String> {
            val set = """{"id":"t","kind":"turn","at":1,"began":1000},{"id":"x","kind":"text","at":2,"turn":"t","text":"I look."}"""
            return chatRows(items(set + more), mapOf(opened to true), working = true, shows, now = now, asks = asks)
                .map { if (it is ChatRow.Working) if (it.asks) "waits" else "working" else it.key }
        }
        val step = "," + step("s", 3, """"state":"doing","turn":"t"""")
        fun thought(rest: String) = """,{"id":"h","kind":"thought","at":4,"turn":"t",$rest}"""
        assertEquals(listOf("tx"), shown(""))
        assertEquals(listOf("working", "tx", "ss"), shown(step))
        assertEquals(listOf("working", "tx", "ss"), shown(step, Shows.HIDE))
        assertEquals(listOf("tx"), shown(step, Shows.MESSAGES))
        assertEquals(listOf("tx", "hh"), shown(thought(""""text":"","open":true"""), now = "h"))
        assertEquals(listOf("tx"), shown(thought(""""text":"Hm.","open":true"""), now = "s"))
        assertEquals(listOf("tx"), shown(thought(""""text":"Hm.","open":true"""), now = ""))
        assertEquals(listOf("tx", "hh"), shown(thought(""""text":"Hm.","open":true"""), now = "s", opened = "h"))
        assertEquals("a program of before does not say what goes on", listOf("tx", "hh"), shown(thought(""""text":"Hm.","open":true""")))
        assertEquals(listOf("working", "tx", "hh"), shown(thought(""""text":"Hm.","ms":6000""")))
        for (shows in listOf(Shows.EVERYTHING, Shows.HIDE)) {
            assertEquals(listOf("tx"), shown(thought(""""text":"Hm.","ms":900"""), shows, now = "").filter { it != "working" })
            assertEquals(listOf("tx", "hh"), shown(thought(""""text":"Hm.","ms":900"""), shows, now = "", opened = "h").filter { it != "working" })
        }
        assertEquals(listOf("waits", "tx"), shown("", asks = true))
        assertEquals(listOf("tx"), shown("", Shows.MESSAGES, asks = true))
    }

    /** The list of a turn that runs stands over the field and parts no run of its steps; of one that is over it is a line, once that is opened. */
    @Test fun theListOfAFinishedTurnIsALineOfIt() {
        fun plan(steps: String) = """{"id":"p","kind":"plan","at":4,"turn":"t","steps":[$steps]}"""
        val steps = steps(2, 3, "t") + plan("""{"text":"One","state":"done"},{"text":"Two","state":"next"}""") + steps(5, 7, "t") + """{"id":"x","kind":"text","at":8,"turn":"t","text":"Done."}"""
        assertEquals(listOf("rs2", "ss5", "ss6", "ss7", "tx"), told("""{"id":"t","kind":"turn","at":1}""", *steps, working = true).map { it.replace("step ", "s").replace("words ", "t") })
        val over = """{"id":"t","kind":"turn","at":1,"ms":9000,"end":"done"}"""
        assertEquals(listOf("line of t", "words x", "foot of t"), told(over, *steps))
        assertEquals(listOf("line of t", "step s2", "step s3", "pp", "step s5", "step s6", "step s7", "words x", "foot of t"), told(over, *steps, opened = mapOf("t" to true)))
        assertEquals("with nothing on it", listOf("line of t", "words x", "foot of t"),
            told(over, plan(""), """{"id":"x","kind":"text","at":8,"turn":"t","text":"Done."}""", opened = mapOf("t" to true)))
    }

    /** Steps [from] to [to] of turn [turn], each at its number. */
    private fun steps(from: Int, to: Int, turn: String) = (from..to).map { step("s$it", it, """"state":"done","turn":"$turn"""") }.toTypedArray()

    @Test fun aRunningTurnFoldsThoughItsBeginningIsOnItsWayAndNothingStandsOverTheGap() {
        val turn = """{"id":"t1","kind":"turn","at":2}"""
        // Of before the part only what its rows lie in: neither the message of hours ago nor a step that was looked at stands over it.
        val far = arrayOf("""{"id":"u","kind":"user","at":1,"text":"Go"}""", turn, *steps(5, 5, "t1"))
        assertEquals(listOf("run of 7", "ss18", "ss19", "ss20"), parted(11.0, *far, *steps(11, 20, "t1"), working = true))
        // An agent asked long before still works, and its last step is of now: it is seen to, and what lies between is on its way.
        val agent = """{"id":"a","kind":"step","at":3,"verb":"agent","title":"Agent","what":"Look","state":"doing","turn":"t1"}"""
        val own = """{"id":"in","kind":"step","at":12.5,"verb":"run","title":"Ran","what":"ls","state":"done","turn":"t1","in":"a"}"""
        assertEquals(listOf("sa", "sin", "between", "run of 7", "ss18", "ss19", "ss20"), parted(11.0, turn, agent, own, *steps(11, 20, "t1"), working = true))
        // All of it here, it is one run, and nothing is on its way.
        assertEquals(listOf("ss3", "ss4", "ss5"), told(turn, *steps(3, 5, "t1"), working = true).map { it.replace("step ", "s") })
    }

    /** What ended folds, beyond the last three of it; a step at work never does, and the line that folds the others closes them again. */
    @Test fun aStepAtWorkNeverFoldsAndTheLineOverTheOthersStays() {
        val turn = """{"id":"t","kind":"turn","at":1}"""
        val serves = step("w", 3, """"state":"doing","turn":"t"""")
        fun shown(steps: Array<String>, opened: Map<String, Boolean> = emptyMap()) =
            told(turn, steps.first(), serves, *steps.drop(1).toTypedArray(), opened = opened, working = true).map { it.removePrefix("step ") }
        assertEquals(listOf("rs2", "w", "s6", "s7", "s8"), shown(arrayOf(*steps(2, 2, "t"), *steps(4, 8, "t"))))
        assertEquals(listOf("rs2", "s2", "w", "s4", "s5", "s6", "s7", "s8"), shown(arrayOf(*steps(2, 2, "t"), *steps(4, 8, "t")), mapOf("runs2" to true)))
        assertEquals("a line for one step alone would be none the less", listOf("s2", "w", "s4", "s5", "s6"), shown(arrayOf(*steps(2, 2, "t"), *steps(4, 6, "t"))))
    }

    /** Three sub-agents or more, begun in a row, are one line, which opens to them; one that asks stays in sight. */
    @Test fun subAgentsBegunTogetherAreOneLine() {
        fun agent(id: String, state: String) = """{"id":"$id","kind":"step","at":3,"verb":"agent","title":"Agent","what":"Look","state":"$state","turn":"t"}"""
        fun crew(vararg states: String) = states.mapIndexed { i, state -> agent("a$i", state) }.toTypedArray()
        val turn = """{"id":"t","kind":"turn","at":1}"""
        val asks = """{"id":"q","kind":"ask","at":9,"state":"open","turn":"t","in":"a1"}"""
        for (shows in listOf(Shows.EVERYTHING, Shows.HIDE)) {
            assertEquals(listOf("ga0"), told(turn, *crew("doing", "done", "doing"), working = true, shows = shows))
            assertEquals(listOf("ga0", "step a1"), told(turn, *crew("doing", "doing", "doing"), asks, working = true, shows = shows))
            assertEquals(listOf("ga0", "step a0", "step a1", "step a2"), told(turn, *crew("doing", "failed", "done"), working = true, shows = shows, opened = mapOf("crew:a0" to true)))
            assertEquals("two are no crew", listOf("step a0", "step a1"), told(turn, *crew("doing", "doing"), working = true, shows = shows))
        }
        // What went well folds with the rest of that; a step out of it is found through both lines.
        val over = arrayOf("""{"id":"t","kind":"turn","at":1,"ms":9000,"end":"done"}""", step("s", 2, """"state":"done","turn":"t""""), *crew("done", "done", "done"))
        val open = mapOf("t" to true)
        assertEquals(listOf("line of t", "rs"), told(*over, shows = Shows.HIDE, opened = open))
        assertEquals(listOf("line of t", "rs", "step s", "ga0"), told(*over, shows = Shows.HIDE, opened = open + ("runs" to true)))
        val all = items(over.joinToString(","))
        for (shows in listOf(Shows.EVERYTHING, Shows.HIDE)) {
            val seen = toSee(all.first { it.id == "a1" }, all, emptyMap(), shows)
            assertTrue("$seen", "step a1" in told(*over, shows = shows, opened = seen.associateWith { true }))
        }
    }

    @Test fun aTurnWhoseBeginningIsOnItsWaySaysNoCountAndWhereSomethingIsMissing() {
        val turn = """{"id":"t1","kind":"turn","at":2,"ms":9000,"end":"done","files":2}"""
        val words = """{"id":"w","kind":"text","at":21,"text":"It is done","turn":"t1"}"""
        val next = """{"id":"u2","kind":"user","at":22,"text":"Thanks"},{"id":"t2","kind":"turn","at":23}"""
        assertEquals(listOf("line of t1, 0 steps", "between", "tw", "foot of t1", "uu2"), parted(11.0, turn, *steps(11, 20, "t1"), words, next))
        assertEquals(listOf("line of t1, 0 steps", "between", *(11..20).map { "ss$it" }.toTypedArray(), "tw", "foot of t1", "uu2"),
            parted(11.0, turn, *steps(11, 20, "t1"), words, next, opened = mapOf("t1" to true)))
        // Of one whose steps are all on their way nobody knows that it did nothing but answer.
        assertEquals(listOf("line of t1, 0 steps", "between", "tw", "foot of t1"), parted(21.0, turn, words))
        // One that is here whole says how many, whatever lies before it.
        assertEquals(listOf("line of t1, 10 steps", "tw", "foot of t1"), parted(2.0, turn, *steps(11, 20, "t1"), words))
    }

    @Test fun ofATurnThatIsNotHereAtAllNothingIsShownUnderOneThatIs() {
        val far = """{"id":"t0","kind":"turn","at":1,"ms":5000,"end":"done"}"""
        val server = """{"id":"b","kind":"step","at":2,"verb":"run","title":"Run","what":"serve","state":"doing","background":true,"turn":"t0"}"""
        val turn = """{"id":"t2","kind":"turn","at":30}"""
        val ask = """{"id":"q","kind":"ask","at":3,"of":"choose","state":"open","turn":"t0"}"""
        // The end of the turn before is not shown until its beginning came, and of what was started long before and goes on nothing until its page did: it is
        // only counted. What asks something is, with the turn it lies in.
        assertEquals(listOf("line of t0, 0 steps", "between", "ss31"), parted(11.0, far, server, ask, *steps(11, 20, "t1"), turn, *steps(31, 31, "t2"), working = true))
        assertEquals(listOf("q", "s11"), begun(items(listOf(ask, *steps(11, 11, "t1")).joinToString(",")), more = true, 11.0).map { it.id })
        assertEquals(listOf("t2", "s31"), begun(items(listOf(server, turn, *steps(31, 31, "t2")).joinToString(",")), more = true, 30.0).map { it.id })
        assertEquals(listOf("line of t0, 1 steps", "sb", "ss31"), parted(1.0, far, server, turn, *steps(31, 31, "t2"), working = true))
    }

    @Test fun aFoldedTurnKeepsThePicturesOfItsStepsAndOfItsAgents() {
        val shown = """"pictures":[{"type":"image/png","bytes":9,"w":80,"h":60}],"state":"done","turn":"t1""""
        val set = """{"id":"t1","kind":"turn","at":1,"ms":9000,"end":"done"},""" +
            """{"id":"s1","kind":"step","at":2,"verb":"read","title":"Read","what":"a/one.png",$shown},""" +
            """{"id":"s2","kind":"step","at":3,"verb":"agent","title":"Agent","what":"Look","state":"done","turn":"t1"},""" +
            """{"id":"s3","kind":"step","at":4,"verb":"read","title":"Read","what":"two.png","in":"s2",$shown},""" +
            """{"id":"x1","kind":"text","at":5,"text":"Seen.","turn":"t1"}"""
        assertEquals(listOf("fold one.png two.png", "words Seen.", "foot Seen."), rows(set))
        assertEquals(listOf("fold", "step s1", "step s2", "words Seen.", "foot Seen."), rows(set, mapOf("t1" to true)))
    }

    @Test fun aTurnWithAllOfItInSightHasNothingToOpen() {
        fun opens(vararg set: String, end: String = "stopped", shows: String = Shows.EVERYTHING, open: Boolean = false) =
            chatRows(items((listOf("""{"id":"t","kind":"turn","at":1,"began":0,"end":"$end"}""") + set).joinToString(",")), mapOf("t" to open), working = false, shows)
                .filterIsInstance<ChatRow.Fold>().single().opens
        val words = """{"id":"x","kind":"text","turn":"t","at":9,"text":"Half an ans"}"""
        val ran = step("a", 3, """"turn":"t","state":"done"""")
        assertFalse(opens())
        assertFalse(opens(words))
        assertFalse(opens("""{"id":"n","kind":"note","turn":"t","at":4,"tone":"bad","text":"It ran out of memory."}""", end = "failed"))
        // Words that never came are nothing to see, and a step that goes on in the background is in sight.
        assertFalse(opens("""{"id":"y","kind":"text","turn":"t","at":2,"text":" "}""", words, step("b", 10, """"turn":"t","state":"doing"""")))
        assertTrue(opens(ran, words))
        assertTrue(opens("""{"id":"h","kind":"thought","turn":"t","at":2,"ms":9000,"text":"Hm"}""", words))
        // An open one is closed by a press.
        assertTrue(opens(words, open = true))
        // Where only messages show, its steps do not, opened or not.
        assertFalse(opens(ran, words, shows = Shows.MESSAGES))
    }

    @Test fun whatATurnCameToIsCopiedRightUnderItsWordsOrBesideItsFiles() {
        fun turn(rest: String) = """{"id":"t","kind":"turn","at":1,"began":0$rest}"""
        val words = """{"id":"x","kind":"text","at":2,"text":"**Yes**, it does.","turn":"t"}"""
        val runs = step("a", 3, """"turn":"t","state":"doing"""")
        assertEquals(listOf("words **Yes**, it does.", "foot **Yes**, it does."), rows(turn(""","ms":900,"end":"done"""") + "," + words))
        assertEquals(listOf("words **Yes**, it does."), rows(turn("") + "," + words, working = true))
        // Under a step that goes on in the background it would be that step's.
        assertEquals(listOf("fold", "words **Yes**, it does.", "step a"), rows(turn(""","ms":900,"end":"done"""") + "," + words + "," + runs))
        assertEquals("foot **Yes**, it does.", rows(turn(""","ms":900,"end":"done","files":1""") + "," + words + "," + runs).last())
        assertEquals("foot", rows(turn(""","ms":900,"end":"stopped","files":1""") + "," + runs).last())
    }

    @Test fun aStepIsCopiedAsItRanButForTheWayIntoItsOwnFolder() {
        val steps = items("""{"id":"a","kind":"step","at":1,"verb":"run","what":"cd /w && make\nmake test"},""" +
            """{"id":"b","kind":"step","at":2,"verb":"run","what":"cd /w && make\nmake test","short":"make\nmake test"},""" +
            // One that has the way to another repository in its line opens, and is copied, as it ran.
            """{"id":"c","kind":"step","at":3,"verb":"run","what":"cd \"/w/acme/server\" && npm test","short":"cd ../server && npm test"},""" +
            // Told by its line alone.
            """{"id":"d","kind":"step","at":4,"verb":"run","short":"make"}""")
        assertEquals(listOf("cd /w && make\nmake test", "make\nmake test", "cd \"/w/acme/server\" && npm test", "make"), steps.map { it.copied })
    }

    /** At work it says what it says when it is done: a narrow line that begins with a long folder ends before what runs. */
    @Test fun aStepAtWorkIsNamedAsOneThatIsDone() {
        fun step(state: String, what: String) = items("""{"id":"a","kind":"step","at":1,"verb":"run","state":"$state",$what}""").single().acted
        for (state in listOf("doing", "done")) {
            assertEquals("npm test", step(state, """"what":"cd /w/acme/web && npm test","short":"npm test""""))
            assertEquals("cd ../server && npm test", step(state, """"what":"cd /w/acme/server && npm test","short":"cd ../server && npm test""""))
            assertEquals("make", step(state, """"what":"make""""))
        }
    }

    @Test fun howFullAConversationIsStandsInNumbers() {
        val turkish = java.util.Locale.forLanguageTag("tr")
        assertEquals(Triple("84K", "1M", 8), fullness(84_000, 1_000_000, turkish))
        assertEquals(Triple("28K", "512K", 6), fullness(28_400, 512_000, turkish))
        assertEquals(Triple("1M", "1,5M", 67), fullness(999_600, 1_500_000, turkish))
        assertEquals(Triple("900", "200K", 0), fullness(900, 200_000, turkish))
    }

    @Test fun aSubAgentsStepsLieUnderItAndTheLastIsSeenWhileItWorks() {
        fun agent(state: String) = listOf(
            """{"id":"t","kind":"turn","at":1,"began":0}""", step("a", 2, """"turn":"t","state":"$state""""),
            step("s1", 3, """"in":"a","state":"done""""), step("s2", 4, """"in":"a","state":"done""""),
        ).joinToString(",")
        assertEquals(listOf("step a", "  step s2"), rows(agent("doing"), working = true))
        assertEquals(listOf("step a"), rows(agent("done"), working = true))
        assertEquals(listOf("step a", "  step s1", "  step s2"), rows(agent("done"), mapOf("a" to true), working = true))
    }

    @Test fun whatGoesOnInTheBackgroundStaysUnderAFoldedTurn() {
        fun turn(state: String) = listOf(
            """{"id":"t","kind":"turn","at":1,"began":0,"ms":11000,"end":"done"}""", step("a", 2, """"turn":"t","state":"$state""""),
            step("r", 3, """"turn":"t","state":"done""""), """{"id":"x","kind":"text","turn":"t","at":4,"text":"It runs."}""",
        ).joinToString(",")
        assertEquals(listOf("fold", "words It runs.", "step a"), rows(turn("doing")))
        assertEquals(listOf("fold", "words It runs.", "foot It runs."), rows(turn("done")))
        // What the sub-agent says afterwards is never the turn's last word.
        val later = turn("done") + "," + """{"id":"y","kind":"text","turn":"t","in":"a","at":9,"text":"Two callers."}"""
        assertEquals(listOf("fold", "words It runs.", "foot It runs."), rows(later))
    }

    private fun item(json: String): ChatItem = items(json).last()

    private fun question(rest: String) = """{"id":"q","kind":"ask","turn":"t","at":2,"of":"choose","title":"Which checks?",""" +
        """"questions":[{"id":"q1","title":"Which checks?","choices":[{"id":"1","name":"Unit tests"},{"id":"2","name":"Format"}]}],$rest}"""

    @Test fun whatThePersonDecidedStaysInAFoldedTurn() {
        fun turn(rest: String, step: Boolean) = rows(listOfNotNull(
            """{"id":"t","kind":"turn","at":1,"began":0,"ms":11000,"end":"done"}""", question(rest),
            if (step) step("r", 3, """"turn":"t","state":"done"""") else null, """{"id":"x","kind":"text","turn":"t","at":4,"text":"Set up."}""",
        ).joinToString(","))
        val told = """"state":"answered","answer":{"by":"MacBook","answers":{"q1":["1"]}}"""
        assertEquals(listOf("fold", "Answered", "words Set up.", "foot Set up."), turn(told, step = true))
        // To answer is no work of the agent's.
        assertEquals(listOf("Answered", "words Set up.", "foot Set up."), turn(told, step = false))
        assertEquals(listOf("fold", "words Set up.", "foot Set up."), turn(""""state":"gone"""", step = true))
    }

    /** A no is nothing that was done; and what nobody answered is neither a yes nor a no. */
    @Test fun aCardAnsweredWithANoHasACross() {
        fun sign(rest: String) = answeredSign(item("""{"id":"a","kind":"ask","turn":"t","at":2,"of":"allow","title":"Run this command?","choices":[{"id":"allow","name":"Allow","main":true},""" +
            """{"id":"always","name":"Always allow cargo bench","standing":true},{"id":"deny","name":"Don’t Allow","no":true}],$rest}"""))
        assertEquals(listOf(null, null, G.CircleX), listOf("allow", "always", "deny").map { sign(""""state":"answered","answer":{"by":"MacBook","choice":"$it"}""") })
        assertEquals(G.CircleStop, sign(""""state":"gone""""))
    }

    @Test fun aMessageLiesWhereItWasSaidAlsoWithinATurn() {
        fun turn(end: String) = listOf(
            """{"id":"u","kind":"user","at":1,"text":"Plan it","state":"sent"}""", """{"id":"t","kind":"turn","at":2,"began":0$end}""",
            step("a", 3, """"turn":"t","state":"done""""), """{"id":"w","kind":"user","at":4,"text":"Leave out 2.","state":"sent"}""",
            """{"id":"x","kind":"text","turn":"t","at":5,"text":"Left out."}""", """{"id":"v","kind":"user","at":6,"text":"Now begin","state":"sent"}""",
        ).joinToString(",")
        assertEquals(listOf("Said", "fold", "Said", "words Left out.", "foot Left out.", "Said"), rows(turn(""","ms":11000,"end":"done"""")))
        assertEquals(listOf("Said", "step a", "Said", "words Left out.", "Said"), rows(turn(""), working = true))
        // One that still waits is over the composer.
        assertEquals(listOf("Said", "step a", "words Left out.", "Said"), rows(turn("").replace(""""Leave out 2.","state":"sent"""", """"Leave out 2.","state":"waiting""""), working = true))
    }

    @Test fun theAnswerToWhatWasSaidIntoATurnStaysWhenItIsFolded() {
        fun said(id: String, state: String = "sent") = """{"id":"$id","kind":"user","at":1,"text":"$id","state":"$state"}"""
        fun words(id: String, rest: String = "") = """{"id":"$id","kind":"text","at":1,"text":"$id","turn":"t"$rest}"""
        fun done(id: String) = step(id, 1, """"turn":"t","state":"done"""")
        val turn = """{"id":"t","kind":"turn","at":1,"began":0,"ms":11000,"end":"done"}"""
        fun shown(vararg set: String) = chatRows(items(set.joinToString(",")), emptyMap(), working = false).map { row ->
            when (row) {
                is ChatRow.Said -> row.item.id
                is ChatRow.Words -> row.item.id
                is ChatRow.Fold -> row.turn.id
                is ChatRow.Foot -> "foot of ${row.words?.id}"
                else -> row.javaClass.simpleName
            }
        }
        val whole = arrayOf(said("u"), turn, words("a"), done("s1"), said("q1"), done("s2"), words("b"), words("c"), done("s3"), said("q2"), said("q3"),
            words("d"), done("s4"), words("e"))
        assertEquals(listOf("u", "t", "q1", "b", "q2", "q3", "d", "e", "foot of e"), shown(*whole))
        // Neither what a sub-agent says nor empty words are an answer, and what still waits over the composer has none.
        assertEquals(listOf("t", "q1", "b", "e", "foot of e"), shown(turn, done("s1"), said("q1"), words("x", ""","in":"s1""""),
            words("y").replace(""""text":"y"""", """"text":" """"), words("b"), said("q2", "waiting"), words("c"), words("e")))
        // The last words can be the answer: they are there once.
        assertEquals(listOf("t", "q1", "b", "foot of b"), shown(turn, done("s1"), said("q1"), words("b")))

        fun apart(vararg set: String, open: Boolean = false) = chatRows(items(set.joinToString(",")), mapOf("t" to open), working = false)
            .filterIsInstance<ChatRow.Words>().filter { it.apart }.map { it.item.id }
        // The last words would read as a part of the answer over them: what was done between them is out of sight.
        assertEquals(listOf("e"), apart(*whole))
        assertEquals(emptyList<String>(), apart(*whole, open = true))
        // Nothing was left out between them.
        assertEquals(emptyList<String>(), apart(turn, done("s1"), said("q1"), words("b"), words("e")))
        // What a note only mentions is out of sight as work is; one that asks for a hand stands between them itself.
        fun note(rest: String) = """{"id":"n","kind":"note","at":1,"text":"Set the model to Opus","turn":"t"$rest}"""
        assertEquals(listOf("e"), apart(turn, done("s1"), said("q1"), words("b"), note(""), words("e")))
        assertEquals(emptyList<String>(), apart(turn, done("s1"), said("q1"), words("b"), done("s2"), note(""","action":{"id":"undo","name":"Undo"}"""), words("e")))
    }

    private fun turn(end: String?, rest: String = "", id: String = "t") = """{"id":"$id","kind":"turn","at":1,"began":0""" +
        (if (end == null) "" else ""","ms":72000,"end":"$end"""") + "$rest}"
    private fun words(id: String, rest: String = "", turn: String = "t") = """{"id":"$id","kind":"text","at":1,"text":"$id","turn":"$turn"$rest}"""
    private fun work(id: String, state: String = "done", rest: String = "", turn: String = "t") = step(id, 1, """"turn":"$turn","state":"$state"$rest""")
    private fun note(id: String, rest: String = "") = """{"id":"$id","kind":"note","at":1,"text":"$id","turn":"t"$rest}"""

    /** A turn that was stopped, cut short by a message or came to its plan's end did not fail, and none of them "worked for" its time. */
    @Test fun aTurnsLineSaysHowItEnded() {
        fun ended(end: String?, rest: String = "") = Ended.of(items(turn(end, rest)).single())
        assertEquals(listOf(Ended.Well, Ended.Well, Ended.Stopped, Ended.Failed, Ended.Unseen), listOf("done", null, "stopped", "failed", "unknown").map { ended(it) })
        assertEquals(Ended.Cut, ended("stopped", ""","by":"message""""))
        assertEquals(Ended.Plan, ended("failed", ""","by":"plan""""))
        // Nobody saw when it ended: its line names no time.
        assertEquals(Ended.Unseen.plainly, Ended.Unseen.after)
    }

    /** In a folded turn a note that asks for a hand stays where it was said, and what one only mentions is out of sight as work is. */
    @Test fun whatANoteAsksForStaysInAFoldedTurn() {
        val undo = ""","action":{"id":"undo","name":"Undo"}"""
        val warns = ""","tone":"warn""""
        assertEquals(listOf("line of t", "note hand", "note cut", "words x", "foot of t", "note late"), told(turn("done"), work("s"), note("model"), note("hand", undo),
            note("early", warns), note("cut", ""","of":"cut""""), words("x"), note("late", warns), note("said")))
        assertEquals(listOf("line of t", "step s", "note model", "words x", "foot of t"),
            told(turn("done"), work("s"), note("model"), words("x"), opened = mapOf("t" to true)))
        // Of a turn that failed each of them is told: what the agent says of it itself is not said again.
        assertEquals(listOf("line of t", "note model", "words x", "foot of t"), told(turn("failed"), work("s"), note("model"), words("x")))
        assertEquals(listOf("line of t", "words x", "foot of t", "lost t"), told(turn("failed"), work("s"), words("x")))
        // That its files could not be kept says nothing of why it failed.
        assertEquals(listOf("line of t", "note unkept-1", "words x", "foot of t", "lost t"), told(turn("failed"), work("s"), note("unkept-1"), words("x")))
        // One that was cut off is told of once, too: by the program's note, else at the end of the conversation, and long after by its line alone.
        assertEquals(listOf("line of t", "words x", "foot of t", "note cut"), told(turn("unknown"), work("s"), words("x"), note("cut", ""","of":"cut-off"""")))
        assertEquals(listOf("line of t", "words x", "foot of t", "lost t"), told(turn("unknown"), work("s"), words("x")))
        assertEquals(listOf("line of t", "words x", "foot of t", "line of t2", "words y", "foot of t2"),
            told(turn("unknown"), work("s"), words("x"), turn("done", id = "t2"), work("s2", turn = "t2"), words("y", turn = "t2")))
    }

    @Test fun aNoteOffersUpToThreeThings() {
        fun names(rest: String) = offers(items(note("n", rest)).single()).map { it.getString("name") }
        assertEquals(emptyList<String>(), names(""))
        assertEquals(listOf("Undo"), names(""","action":{"id":"undo","name":"Undo"}"""))
        assertEquals(listOf("A", "B", "C"), names(""","actions":[{"id":"a","name":"A"},{"id":"b","name":"B"},{"id":"c","name":"C"},{"id":"d","name":"D"}]"""))
    }

    /** The last line of a conversation whose agent sleeps, as its computer tells it: outside of any turn, with the sign its row has in the list. */
    @Test fun thatItsAgentSleepsStandsLastWithTheSignOfItsRow() {
        fun line(of: String, tone: String = "plain", id: String = "asleep") = """{"id":"$id","kind":"note","at":9,"tone":"$tone","of":"$of","text":"x"}"""
        fun sign(note: String) = sleepOf(items(note).single())
        assertEquals(Status.Asleep, sign(line("asleep")))
        assertEquals(Status.Waking, sign(line("waking")))
        assertEquals(Status.Failed, sign(line("asleep", tone = "bad")))
        // Awake it asks something, which is its Terminal's to show; and no other note has a sign.
        assertNull(sign(line("asks")))
        assertNull(sign(line("asleep", id = "asleep-unkept")))
        assertEquals(listOf("line of t", "words x", "foot of t", "note asleep"), told(turn("done"), work("s"), words("x"), line("asleep")))
        // Also where only what was said is shown.
        assertEquals(listOf("words x", "foot of t", "note asleep"), told(turn("done"), work("s"), words("x"), line("asleep"), shows = Shows.MESSAGES))
    }

    /** What copies an answer and goes on from it stands under that answer, also where the turn is open and went on after it. */
    @Test fun aTurnsFootStandsRightUnderItsLastWords() {
        val files = ""","files":2"""
        val open = mapOf("t" to true)
        assertEquals(listOf("line of t", "words x", "foot of t", "step s"), told(turn("done", files), words("x"), work("s"), opened = open))
        assertEquals(listOf("line of t", "words x", "foot of t"), told(turn("done", files), words("x"), work("s")))
        // What it left running is seen between them.
        assertEquals(listOf("line of t", "words x", "step b", "foot of t"), told(turn("done", files), work("b", "doing"), words("x")))
        // One that said nothing has only its files.
        assertEquals(listOf("line of t", "foot of t"), told(turn("done", files), work("s")))
        assertEquals(listOf("line of t", "step s", "foot of t"), told(turn("done", files), work("s"), opened = open))
        assertEquals(listOf("line of t"), told(turn("done"), work("s")))
    }

    @Test fun onlyTheNewestFootIsMarked() {
        val feet = chatRows(items(listOf(turn("done", id = "one"), words("x", turn = "one"), turn("done", id = "two"), words("y", turn = "two"), turn("stopped", id = "three"))
            .joinToString(",")), emptyMap(), working = false).filterIsInstance<ChatRow.Foot>()
        assertEquals(listOf("one" to false, "two" to true), feet.map { it.turn.id to it.newest })
    }

    @Test fun aTurnThatOnlyCompactedTheConversationHasNoLineOfItsOwn() {
        assertEquals(listOf("note c"), told(turn("done"), note("c", ""","of":"compact"""")))
        // Where the turn did something else it folds with that.
        val both = arrayOf(turn("done"), work("s"), note("c", ""","of":"compact""""))
        assertEquals(listOf("line of t"), told(*both))
        assertEquals(listOf("line of t", "step s", "note c"), told(*both, opened = mapOf("t" to true)))
    }

    /** Told folded (0.48) a turn has the count it was told, and stands so, whatever was pressed, until all of it is here. */
    @Test fun aTurnToldFoldedStandsSoUntilAllOfItIsHere() {
        val held = items(listOf(turn("done"), words("a"), work("b", "failed"), words("x")).joinToString(","))
        fun told(opened: Boolean = false, left: Map<String, Int> = mapOf("t" to 243), rest: ChatTurns.Rest? = null, shows: String = Shows.EVERYTHING) =
            chatRows(held, mapOf("t" to opened), working = false, shows, left = left, rests = if (rest == null) emptyMap() else mapOf("t" to rest)).map { row ->
                when (row) {
                    is ChatRow.Fold -> "${row.steps} steps" + (if (row.open) ", open" else "") + if (row.opens) "" else ", nothing to open"
                    is ChatRow.Rest -> "${row.steps} " + if (row.failed) "did not come" else "on their way"
                    is ChatRow.Foot -> "foot"
                    else -> row.key
                }
            }
        val folded = listOf("243 steps", "tx", "foot")
        assertEquals(folded, told())
        assertEquals(folded, told(opened = true))
        assertEquals(listOf("243 steps", "243 on their way", "tx", "foot"), told(opened = true, rest = ChatTurns.Rest.Coming))
        assertEquals(listOf("243 steps", "243 did not come", "tx", "foot"), told(opened = true, rest = ChatTurns.Rest.Failed))
        assertEquals(listOf("243 steps", "sb", "tx", "foot"), told(shows = Shows.HIDE))
        // Where only messages show it has no line until it is opened from elsewhere.
        assertEquals(listOf("tx", "foot"), told(shows = Shows.MESSAGES))
        assertEquals(listOf("243 steps", "243 on their way", "tx", "foot"), told(opened = true, rest = ChatTurns.Rest.Coming, shows = Shows.MESSAGES))
        assertEquals(listOf("1 steps, open", "ta", "sb", "tx", "foot"), told(opened = true, left = emptyMap()))
    }

    /** Where what worked is hidden, what went wrong stays where it was among what was said. */
    @Test fun whatWentWrongStaysInItsPlaceWhereWorkIsHidden() {
        val set = arrayOf(turn("done"), work("s"), work("a", "failed"), words("x"), work("b", rest = ""","exit":1"""))
        assertEquals(listOf("line of t", "step a", "words x", "foot of t", "step b"), told(*set, shows = Shows.HIDE))
        assertEquals(listOf("line of t", "words x", "foot of t"), told(*set))
    }

    @Test fun whatASubAgentSaysStandsWhereItsWorkDoes() {
        val rows = chatRows(items(listOf(turn(null), work("a"), words("w", ""","in":"a""""), work("s", rest = ""","in":"a""""), words("x")).joinToString(",")),
            mapOf("a" to true), working = true)
        assertEquals(listOf("w" to 1, "x" to 0), rows.filterIsInstance<ChatRow.Words>().map { it.item.id to it.depth })
    }

    /** While more may come before it, a turn whose beginning is not here has no rows: they would fold under what is being read as it comes. */
    @Test fun ofATurnWhoseBeginningIsNotHereNothingIsShown() {
        fun said(id: String) = """{"id":"$id","kind":"user","at":1,"text":"$id","state":"sent"}"""
        val rest = arrayOf(work("s", turn = "old"), said("into"), words("w", turn = "old"))
        val held = items((rest.toList() + said("u") + turn("done") + words("x")).joinToString(","))
        assertEquals(listOf("u", "t", "x"), begun(held, more = true).map { it.id })
        assertEquals(held, begun(held, more = false))
        // Where that is all there is it is shown: one sees what goes on.
        val all = items(rest.joinToString(","))
        assertEquals(all, begun(all, more = true))
        val whole = items(listOf(said("u"), turn("done"), words("x")).joinToString(","))
        assertEquals(whole, begun(whole, more = true))
    }

    @Test fun aQuestionIsShownWithItsAnswer() {
        fun answered(answer: String) = decisions(item(question(""""state":"answered","answer":$answer""")))
        val given = listOf(Decision.Answer("Unit tests", marked = true), Decision.Answer("and lint", marked = false))
        assertEquals(listOf(Decision("Which checks?", given)), answered("""{"answers":{"q1":["1","and lint"]}}"""))
        // Passed over, and not told yet.
        assertEquals(listOf(Decision("Which checks?", emptyList())), answered("""{"answers":{"q1":[]}}"""))
        assertEquals(listOf(Decision("Which checks?", emptyList())), answered("""{"by":"Terminal"}"""))
        assertFalse(decided(item(question(""""state":"answered","answer":{"by":"Terminal"}"""))))
    }

    @Test fun aQuestionSaysWhichOfHowManyItIs() {
        assertEquals(2 to 3, place(item(question(""""state":"open","number":2,"count":3""")), 0))
        assertNull(place(item(question(""""state":"open","number":1,"count":1""")), 0))
        assertNull(place(item(question(""""state":"open"""")), 0))
        val two = item("""{"id":"q","kind":"ask","at":2,"of":"choose","state":"open","questions":[{"id":"a"},{"id":"b"}]}""")
        assertEquals(1 to 2, place(two, 0))
        assertEquals(2 to 2, place(two, 1))
    }

    @Test fun aTurnThatOnlyAnsweredHasNoLineOfItsOwn() {
        fun turn(ms: Int, end: String) = rows(listOf(
            """{"id":"t","kind":"turn","at":1,"began":0,"ms":4000,"end":"$end"}""",
            """{"id":"h","kind":"thought","turn":"t","at":2,"text":"Hm.","ms":$ms}""",
            """{"id":"x","kind":"text","turn":"t","at":3,"text":"Both are back."}""",
        ).joinToString(","))
        assertEquals(listOf("words Both are back.", "foot Both are back."), turn(1200, "done"))
        assertEquals(listOf("fold", "words Both are back.", "foot Both are back."), turn(9000, "done"))
        // The last that was stopped stands open.
        assertEquals(listOf("fold", "Thought", "words Both are back.", "foot Both are back."), turn(1200, "stopped"))
    }

    /** What a Codex chat tells with no turn (0.29): a plain note of a plan used up stands in sight after its turn, and a line
     * the person ran with `!` on its own line as theirs, by the path a Pi chat's line takes. */
    @Test fun whatATurnDoesNotHoldStandsAfterIt() {
        val set = """{"id":"t","kind":"turn","at":1,"began":0,"ms":9000,"end":"failed","by":"plan"},""" +
            """{"id":"x","kind":"text","at":2,"text":"Halfway.","turn":"t"},""" +
            """{"id":"note-plan","kind":"note","at":3,"tone":"plain","turn":null,"text":"Plan used up until 14:26"},""" +
            """{"id":"you-1","kind":"step","at":4,"verb":"run","title":"You ran","what":"ls","by":"you","turn":null,"state":"done"}"""
        val shown = rows(set)
        assertEquals(listOf("fold", "words Halfway.", "foot Halfway.", "Note", "step you-1"), shown)
        assertEquals(listOf(null, null), items(set).filter { it.id == "note-plan" || it.id == "you-1" }.map { it.turn })
    }

    /** A repository that joined is told with the next message: once that went, and right over it, in no turn. */
    @Test fun whatChangesWithAMessageStandsOverIt() {
        val set = """{"id":"t1","kind":"turn","at":1,"began":0,"ms":9000,"end":"done"},""" +
            """{"id":"x","kind":"text","at":2,"text":"Fixed.","turn":"t1"},""" +
            """{"id":"m","kind":"user","at":3,"text":"And the server","state":"sent"},""" +
            """{"id":"t2","kind":"turn","at":4,"began":10000,"ms":9000,"end":"done"},""" +
            """{"id":"y","kind":"text","at":5,"text":"That too.","turn":"t2"},""" +
            """{"id":"repositories-1","kind":"note","at":2.5,"tone":"plain","text":"server was added. Claude Code has it from the next message on."}"""
        assertEquals(listOf("words Fixed.", "foot Fixed.", "Note", "Said"), rows(set).filter { it != "fold" }.take(4))
    }

    /** Why a message was not sent, by the window's rule (`chat::refusal`). */
    @Test fun aMessageNotSentSaysWhyByTheWindowsRule() {
        assertEquals("Nobody had this chat open for a minute while it waited.",
            refusal("It was not sent: nobody had this chat open for a minute while it waited."))
        assertEquals("Codex was not in front again within ten minutes. Its words stand unsent in Codex's prompt.",
            refusal(" It was not sent: Codex was not in front again within ten minutes. Its words stand unsent in Codex's prompt."))
        assertEquals("Could not keep it on disk.", refusal("Could not keep it on disk."))
        assertEquals("Its scheduled run ended before its turn came, so it was not sent.",
            refusal("Its scheduled run ended before its turn came, so it was not sent."))
        assertNull(refusal("It was not sent."))
        assertNull(refusal(""))
    }

    /** Who sent a message the person did not write (0.29): named as the computer names it, and said once, by the note the
     * computer puts over it; a computer of 0.28 puts none, and the bubble's line says it. */
    @Test fun whoSentAMessageIsSaidOnce() {
        val set = """{"id":"m1-task","kind":"note","at":1,"tone":"plain","text":"Pull requests sent this."},""" +
            """{"id":"m1","kind":"user","at":2,"text":"An update on pull request #128.","by":"Pull requests","state":"sent"},""" +
            """{"id":"m2","kind":"user","at":3,"text":"Nightly bench.","by":"someone","task":{"id":"t1","name":"Nightly"},"state":"waiting"},""" +
            """{"id":"m3","kind":"user","at":4,"text":"fix it","by":"Terminal","state":"sent"},""" +
            """{"id":"m4","kind":"user","at":5,"text":"mine","state":"sent"},""" +
            """{"id":"m5","kind":"user","at":6,"text":"from 0.28","by":"Terminal 2","state":"sent"}"""
        val all = items(set)
        fun of(id: String) = all.first { it.id == id }
        assertEquals(listOf("Pull requests", "Scheduled task “Nightly”", null, null, "Terminal 2"),
            listOf("m1", "m2", "m3", "m4", "m5").map { sender(of(it)) })
        assertEquals(listOf(true, false, false), listOf("m1", "m4", "m5").map { noted(all, of(it)) })
        assertNull(sender(of("m1-task")))
    }

    /** For "@": what a message names, and what was read or edited, the newest first. */
    @Test fun theFilesThatAConversationIsAbout() {
        val items = items("""{"id":"u","kind":"user","at":1,"text":"See @src/a.rs, and @b.md (@c) or @","state":"sent"},{"id":"s","kind":"step","at":2,"verb":"run","title":"Ran","what":"ls"},
            {"id":"r","kind":"step","at":3,"verb":"read","title":"Read","what":"src/main.rs"},{"id":"e","kind":"step","at":4,"verb":"edit","title":"Edited","what":"docs/x.md"}""".replace("\n", ""))
        assertEquals(listOf("docs/x.md", "src/main.rs", "b.md", "src/a.rs"), usedIn(items))
    }
}
