package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** Finished turns that were told folded (0.48): what is missing of one is asked for as it is opened. */
class ChatTurnsTest {
    private class Case(scope: CoroutineScope, more: Boolean) {
        val program = ChatProgram(scope).apply {
            phase = "quiet"
            for ((at, turn) in listOf("one", "two").withIndex()) {
                item(turn, "turn", at * 10, "end", "done")
                item("$turn-words", "text", at * 10 + 9, "turn", turn)
            }
            part = JSONObject("""{"from":0,"more":$more,"left":{"one":20,"two":30}}""")
            steps("one", "two")
        }
        val line = ChatLine(1, "test", "Ada's phone")
        val opened = HashMap<String, Boolean>()
        val turns = ChatTurns(line, scope, opened)
        /** The turns it asked for, in their order. */
        val asked get() = program.did("page").map { it.getString("turn") }

        init { line.onChange = { turns.told(line.items.toList()) } }

        private fun ChatProgram.item(id: String, kind: String, at: Int, name: String, value: String) =
            items.set(id, JSONObject().put("id", id).put("kind", kind).put("at", at).put("text", id).put(name, value))

        /** What it knows of the steps of these turns, whichever is asked for. */
        fun steps(vararg turns: String) = program.steps(*turns)
        private fun ChatProgram.steps(vararg turns: String) {
            knows["page"] = JSONObject().put("more", false).put("items", JSONArray(turns.map {
                JSONObject().put("id", "$it-step").put("kind", "step").put("at", items.getValue(it).getInt("at") + 1).put("state", "done").put("turn", it)
            }))
        }
        /** On a busy computer the time can be over before what was asked has had its turn: so all that waits for one has it first. */
        suspend fun soon() {
            delay(SOON)
            repeat(20) { yield() }
        }
        fun has(step: String) = line.item(step) != null
    }

    private fun played(more: Boolean = false, block: suspend Case.() -> Unit) = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        Case(CoroutineScope(coroutineContext + job), more).apply { program.connect(line); soon() }.block()
        job.cancelChildren()
        job.complete()
    }

    @Test fun oneThatIsOpenedIsAskedForAndOpensOnceAllOfItIsHere() = played {
        assertEquals(mapOf("one" to 20, "two" to 30), turns.left)
        assertEquals(emptyList<String>(), asked)
        program.slow = true
        turns.press("two")
        soon()
        assertEquals(listOf(mapOf("one" to 20, "two" to 30), emptyMap<String, ChatTurns.Rest>()), listOf(turns.left, turns.rests))
        // It says so only where that takes a moment.
        delay(ChatTurns.SLOW)
        assertEquals(mapOf("two" to ChatTurns.Rest.Coming), turns.rests)
        program.slow = false
        soon()
        assertEquals(listOf(mapOf("one" to 20), emptyMap<String, ChatTurns.Rest>(), true), listOf(turns.left, turns.rests, has("two-step")))
        // Folded and opened again it is all here.
        turns.press("two")
        turns.press("two")
        soon()
        assertEquals(listOf("two"), asked)
    }

    @Test fun oneThatDidNotComeSaysSoAndIsAskedForAgain() = played {
        program.refuses["page"] = "It could not be read."
        turns.press("one")
        soon()
        assertEquals(listOf(mapOf("one" to ChatTurns.Rest.Failed), 20), listOf(turns.rests, turns.left["one"]))
        program.refuses.clear()
        var seen = 0
        // What was to be seen of it is, once it is here.
        turns.open("one") { seen++ }
        assertEquals(0, seen)
        soon()
        assertEquals(listOf<Any?>(1, emptyMap<String, ChatTurns.Rest>(), null), listOf(seen, turns.rests, turns.left["one"]))
        assertEquals(listOf("one", "one"), asked)
    }

    @Test fun severalAreAskedForOneAfterTheOtherTheNewestFirst() = played {
        program.slow = true
        opened["one"] = true
        turns.press("two")
        soon()
        program.slow = false
        soon()
        assertEquals(listOf("two", "one"), asked)
        assertEquals(emptyMap<String, Int>(), turns.left)
    }

    /** A sub-agent that began long before is counted at once; who goes to it has its page first, unless they scroll on by themself. */
    @Test fun aStepFromBeforeThePartIsCountedAndItsPageComesAsOneGoesToIt() = played(more = true) {
        program.set(JSONObject("""{"id":"far","kind":"step","at":-5,"verb":"agent","state":"doing","turn":"old"}"""))
        soon()
        val far = line.item("far")!!
        assertEquals(listOf(true, 1), listOf(turns.far(far), line.items.goingOn().size))
        program.knows["page"] = JSONObject("""{"more":false,"items":[{"id":"old","kind":"turn","at":-6,"end":"done"}]}""")
        var seen = 0
        program.slow = true
        turns.reach(far) { seen++ }
        turns.stays()
        program.slow = false
        soon()
        assertEquals(listOf(0, true), listOf(seen, turns.far(far)))
        turns.reach(far) { seen++ }
        soon()
        assertEquals(listOf(1, false, 200), listOf(seen, turns.far(far), program.did("page").last().getInt("count")))
    }

    private companion object { const val SOON = 30L }
}
