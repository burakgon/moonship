package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.ChatState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What a chat says of what goes on in it now: its last line, and the list over its field. */
class ChatLiveTest {
    private fun told(state: String, vararg set: String): Pair<ChatState, List<ChatItem>> {
        lateinit var said: (ByteArray) -> Unit
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { said = receive }
        }
        val hello = """{"hello":1,"version":"0.49.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}"""
        said((hello + "\n" + """{"n":1,"first":true,"more":false,"set":[${set.joinToString(",")}],"state":$state}""" + "\n").toByteArray())
        return line.state!! to line.items
    }

    private fun last(state: String, row: String? = null, going: Int? = null, beside: Boolean = false, tells: Boolean = true): LastLine? {
        val (chat, items) = told(state, *listOfNotNull(row).toTypedArray())
        val item = items.firstOrNull()
        return lastLine(chat, going, when (item?.kind) { null -> null; "thought" -> ChatRow.Thought(item, 0); "step" -> ChatRow.Step(item, 0); else -> ChatRow.Words(item) }, beside, tells)
    }

    private fun now(rest: String) = """{"phase":"working","turn":{"began":1000},"now":{$rest}}"""

    @Test fun theLastLineSaysWhatTheAgentDoesWhereItsLastRowDoesNot() {
        val reads = now(""""text":"Reading a.rs","since":2000,"item":"s"""")
        val step = """{"id":"s","kind":"step","at":2,"verb":"read","title":"Reading","what":"a.rs","state":"doing"}"""
        assertEquals(LastLine("Reading a.rs", since = 2_000, step = "s"), last(reads))
        assertEquals(LastLine("Reading a.rs", since = 2_000, step = "s"), last(reads, """{"id":"x","kind":"text","at":2,"text":"I look."}"""))
        assertNull(last(reads, step))
        assertNull("what a sub-agent does lies in it", last(reads, step.replace("\"id\":\"s\"", "\"id\":\"b\",\"in\":\"s\"")))
        assertEquals(LastLine("Waiting for Claude", since = 2_000), last(now(""""text":"Waiting for Claude","since":2000"""), step))
        assertNull(last(now(""""text":"The gate","since":2000,"item":"h""""), """{"id":"h","kind":"thought","at":2,"text":"","open":true}"""))
        assertEquals(LastLine("Retrying", until = 9_000), last(now(""""text":"Retrying","until":9000""")))
        // What it waits for by itself is said over the field, where that has it.
        val waits = now(""""text":"Waiting for 2 agents","since":2000,"agents":2""")
        assertNull(last(waits, beside = true))
        assertEquals(LastLine("Waiting for 2 agents", since = 2_000), last(waits))
        // At rest and while a card asks there is none.
        for (phase in listOf("quiet", "asking", "ended")) assertNull(phase, last("""{"phase":"$phase"}"""))
        assertEquals(LastLine(own = R.string.compacting, since = 7_000), last("""{"phase":"compacting","compacting":7000}""", step))
        assertEquals(LastLine(own = R.string.there_back), last(reads, step, going = R.string.there_back))
        // A program of before tells only that it works.
        val works = """{"phase":"working","turn":{"began":1000}}"""
        assertEquals(LastLine(own = R.string.kit_working, since = 1_000), last(works, tells = false))
        assertNull(last(works, step, tells = false))
        assertNull(last(works))
    }

    @Test fun theListIsAtWhatIsUnderWayOrComesNext() {
        fun list(vararg states: String) = Todos(told("""{"phase":"quiet"}""", """{"id":"p","kind":"plan","at":1,"steps":[${states.mapIndexed { n, state ->
            """{"text":"Step\n $n","does":"Doing $n","state":"$state"}""" }.joinToString(",")}]}""").second.single())
        val under = list("done", "next", "doing")
        assertEquals(listOf("Step 0", "Step 1", "Doing 2"), under.steps.map { it.words })
        assertEquals(2 to "1/3", under.at to under.count)
        assertEquals(1, list("done", "next", "next").at)
        assertEquals(null to "2/2", list("done", "done").let { it.at to it.count })
    }
}
