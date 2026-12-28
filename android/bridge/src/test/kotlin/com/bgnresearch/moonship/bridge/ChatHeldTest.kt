package com.bgnresearch.moonship.bridge

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** What a line holds is kept by its device and gone on with once the app was started anew: then its program tells only what changed. */
class ChatHeldTest {
    private class Loop : ChatPipe {
        val said = ArrayList<JSONObject>()
        override fun write(bytes: ByteArray): Boolean {
            bytes.decodeToString().lines().filter { it.isNotBlank() }.mapTo(said, ::JSONObject)
            return true
        }
        override fun close() = Unit
    }

    private inner class Talk(val line: ChatLine = ChatLine(4, "test", "phone")) {
        val loop = Loop()
        val changes = ArrayList<ChatChange>()
        private var receive: (ByteArray) -> Unit = {}

        init { line.onChange = changes::add }

        fun connect(): JSONObject {
            line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
            return loop.said.last { it.has("hello") }
        }

        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
    }

    private fun hello(epoch: String = "e1", part: String = "") =
        """{"hello":1,"version":"0.51.0","chat":"c","epoch":"$epoch","agent":"claude","name":"Claude Code","folder":"/f","clock":5,"paths":true,"find":true$part}"""

    private fun turn(id: Int, at: Int, more: String = "") = """{"id":"t$id","kind":"turn","at":$at,"began":5$more}"""
    private fun said(id: Int, at: Int) = """{"id":"u$id","kind":"user","at":$at,"text":"Said $id"}"""
    private fun step(at: Int, turn: Int, state: String = "done", more: String = "") = """{"id":"s$at","kind":"step","at":$at,"state":"$state","turn":"t$turn","verb":"run","what":"ls"$more}"""

    /** As it comes back from where it was kept. */
    private fun ChatHeld.kept(most: Int = 500, bytes: Int = 4 shl 20) = ChatHeld.of(lines(most, bytes)!!)

    @Test fun whatIsHeldIsGoneOnWithAndOnlyWhatChangedIsTold() {
        val before = Talk()
        assertNull("nothing was told yet", before.line.held())
        before.connect()
        before.say(hello(part = ""","part":{"from":1,"more":true,"left":{"t1":12}}"""), """{"n":3,"set":[${said(1, 1)},${turn(1, 2, ""","end":"done"""")},{"id":"w1","kind":"text","at":3,"turn":"t1","text":"Done.","open":true}]}""")
        assertNull("half of its first part is no conversation", before.line.held())
        before.say("""{"n":4,"state":{"phase":"quiet","can":["queue"],"options":[{"id":"model","name":"Model","value":"opus","shown":"Opus 5.5"}]}}""", """{"n":4,"ready":true}""",
            """{"n":5,"grow":{"id":"w1","from":5,"text":" All of it."}}""", """{"n":6,"set":[${step(4, 1, "doing")}]}""", """{"n":7,"grow":{"id":"s4","from":0,"out":"a\nb"}}""")
        val held = before.line.held()!!

        val after = Talk()
        assertTrue(after.line.goOn(held.kept()))
        assertEquals("whoever draws has it at once", listOf(false, false, true, setOf("u1", "t1", "w1", "s4")), after.changes.single().run { listOf(reset, ready, state, items) })
        assertEquals(before.line.items.map { it.id }, after.line.items.map { it.id })
        assertEquals("Done. All of it.", after.line.item("w1")!!.text)
        assertEquals("a\nb", after.line.item("s4")!!.out)
        assertEquals(listOf("claude", "/f", "Opus 5.5", true), after.line.run { listOf(hello!!.agent, folder, state!!.option("model")!!.shown, hello!!.find) })
        assertNull("the clock of another connection says nothing now", after.line.hello!!.ahead)
        assertEquals(listOf(1.0, true, mapOf("t1" to 12), true), after.line.run { listOf(floor, more, left, folds) })
        assertTrue("nobody has it from its program yet", !after.line.ready && !after.line.connected)

        val asked = after.connect()
        assertEquals(listOf("e1", 7L), asked.getJSONObject("since").run { listOf(getString("epoch"), getLong("n")) })
        after.say(hello(), """{"n":8,"grow":{"id":"w1","from":16,"text":" Really."}}""", """{"n":8,"ready":true}""")
        assertEquals("Done. All of it. Really.", after.line.item("w1")!!.text)
        assertEquals(before.line.items.size, after.line.items.size)
        assertFalse(after.changes.any { it.reset })
    }

    @Test fun whatWasToldAlreadyIsNotOverwritten() {
        val held = Talk().run { connect(); say(hello(), """{"n":1,"set":[${said(1, 1)}]}""", """{"n":1,"ready":true}"""); line.held()!!.kept() }
        val live = Talk()
        live.connect()
        assertFalse("its line is open", live.line.goOn(held))
        live.say(hello("e2"), """{"n":1,"set":[${said(2, 1)}]}""", """{"n":1,"ready":true}""")
        live.line.close()
        assertFalse(live.line.goOn(held))
        assertEquals(listOf("u2"), live.line.items.map { it.id })
    }

    @Test fun anotherEpochTakesThePlaceOfWhatWasThereAtOnceAndNotBeforeItIsWhole() {
        val first = Talk()
        first.connect()
        first.say(hello(), """{"n":2,"set":[${said(1, 1)},${turn(1, 2)}]}""", """{"n":2,"ready":true}""")
        first.changes.clear()
        first.connect()
        first.say(hello("e2"))
        first.say("""{"n":1,"set":[${said(1, 1)}]}""")
        assertTrue("half of it is nothing to draw: " + first.changes, first.changes.isEmpty())
        // The connection ends in the middle: the rest of it comes with the next.
        first.connect()
        first.say(hello("e2"))
        first.say("""{"n":2,"set":[${turn(1, 2)}]}""")
        assertTrue(first.changes.isEmpty())
        first.say("""{"n":3,"state":{"phase":"quiet"}}""", """{"n":3,"ready":true}""")
        assertEquals(listOf(true, true, true, setOf("u1", "t1")), first.changes.single().run { listOf(reset, ready, state, items) })
        first.say("""{"n":4,"set":[${said(2, 9)}]}""")
        assertEquals("what comes then is told as ever", setOf("u2"), first.changes.last().items)
        // Where nothing was held there is nothing to wait for.
        val empty = Talk()
        empty.connect()
        empty.say(hello())
        assertTrue(empty.changes.single().reset)
    }

    @Test fun ofAnOldCopyTheLastPartIsAskedForAnew() {
        val held = Talk().run { connect(); say(hello(), """{"n":9,"set":[${said(1, 1)}]}""", """{"n":9,"ready":true}"""); line.held()!!.kept() }
        val after = Talk()
        assertTrue(after.line.goOn(held, changes = false))
        after.changes.clear()
        after.line.last = 120
        val asked = after.connect()
        assertEquals(listOf(false, 120), listOf(asked.has("since"), asked.getInt("last")))
        after.say(hello())
        assertEquals("it stands there meanwhile", 0, after.changes.size)
        after.say("""{"n":12,"set":[${said(2, 9)}]}""", """{"n":12,"ready":true}""")
        assertTrue(after.changes.single().reset)
        assertEquals(listOf("u2"), after.line.items.map { it.id })
    }

    /** A copy has the last of a long conversation, from where a turn begins, with what its items lie in, what waits for somebody and what goes on. */
    @Test fun aCopyIsOfTheLastItemsAndLacksNothingTheyNeed() {
        val talk = Talk()
        talk.connect()
        // Something that goes on in the background since the first turn, and a message that waits; then turns of ten steps.
        val items = ArrayList(listOf(said(0, 1), turn(0, 2, ""","end":"done""""), step(3, 0, "doing"), """{"id":"inner","kind":"step","at":4,"state":"doing","turn":"t0","in":"s3"}""",
            """{"id":"q","kind":"user","at":5,"text":"Later","state":"waiting"}"""))
        for (k in 1..60) {
            val at = k * 12
            items += listOf(said(k, at), turn(k, at + 1, ""","end":"done"""")) + (2..11).map { step(at + it, k) }
        }
        talk.say(hello(), """{"n":900,"set":[${items.joinToString(",")}]}""", """{"n":900,"state":{"phase":"quiet","queue":["q"],"todos":{"item":"s14","of":2}}}""", """{"n":900,"ready":true}""")
        val copy = talk.line.held()!!.kept(most = 100)
        val ids = copy.items.map { it.id }
        assertEquals("what stays from before is in its order", listOf("t0", "s3", "inner", "q", "t1", "s14"), ids.take(6))
        assertEquals("it begins where a turn does", listOf("u53", "t53"), ids.subList(6, 8))
        assertEquals(6 + 8 * 12, ids.size)
        assertEquals(listOf(53.0 * 12, true), listOf(copy.floor, copy.more))

        val after = Talk()
        after.line.goOn(copy)
        assertEquals("a page is asked for from where it begins", "u53", after.line.first?.id)
        // One turn longer than all that is kept is cut in its midst, and it is there itself.
        val long = Talk()
        long.connect()
        long.say(hello(), """{"n":9,"set":[${said(1, 1)},${turn(1, 2)},${(3..400).joinToString(",") { step(it, 1) }}]}""", """{"n":9,"ready":true}""")
        val part = long.line.held()!!.kept(most = 50)
        assertEquals(listOf("t1", "s351", 51), listOf(part.items[0].id, part.items[1].id, part.items.size))
        assertEquals(351.0, part.floor!!, .0)
    }

    @Test fun aCopyIsNoLongerThanItMayBe() {
        val talk = Talk()
        talk.connect()
        talk.say(hello(), """{"n":9,"set":[${(1..30).joinToString(",") { """{"id":"w$it","kind":"text","at":$it,"text":"${"long ".repeat(200)}"}""" }}]}""", """{"n":9,"ready":true}""")
        val held = talk.line.held()!!
        val lines = held.lines(500, 10_000)!!
        assertTrue("${lines.drop(1).sumOf { it.length }} letters", lines.drop(1).sumOf { it.length } in 8_000..10_000)
        assertEquals("w30", ChatHeld.of(lines).items.last().id)
        assertNull("not even its last item has room", held.lines(500, 500))
        assertEquals(30, held.kept().items.size)
        assertEquals("all of it is there", false, held.kept().more)
    }
}
