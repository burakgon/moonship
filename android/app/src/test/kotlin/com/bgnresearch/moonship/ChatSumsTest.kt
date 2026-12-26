package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** What several steps come to in one line, and which lines of an output stand in the conversation: as the desktop's window counts them. */
class ChatSumsTest {
    private var at = 0

    private fun step(verb: String, what: String = "", rest: String = """"state":"done""""): ChatItem {
        val line = ChatLine(1, "test", "Ada")
        var receive: (ByteArray) -> Unit = {}
        line.connect { _, got, _ ->
            receive = got
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }
        }
        val step = JSONObject("""{"id":"s${at++}","kind":"step","verb":"$verb",$rest}""").put("what", what)
        receive((JSONObject().put("n", 1).put("set", JSONArray(listOf(step))).toString() + "\n").toByteArray())
        return line.items.single()
    }

    private val lost = """"state":"failed""""

    @Test fun eachKindStandsWhereItWasFirstUsedAndAFileCountsOnce() {
        val steps = listOf(step("search", "fn"), step("read", "a.rs"), step("edit", "a.rs"), step("read", "b.rs, a.rs"), step("tool"), step("edit", "a.rs"), step("read"), step("ask"))
        assertEquals(listOf(Tally("search", 1), Tally("read", 3), Tally("edit", 1), Tally("", 2)), sums(steps))
    }

    /** What went well after it is no failure any more. */
    @Test fun ofEachKindTheFailuresAfterItsLastSuccessCount() {
        assertEquals(0, failedAtLast(listOf(step("run", rest = lost), step("run"))))
        assertEquals(1, failedAtLast(listOf(step("run"), step("run", rest = """"state":"done","exit":1"""), step("read"))))
        assertEquals(3, failedAtLast(listOf(step("run", rest = lost), step("run", rest = lost), step("read"), step("edit", rest = lost))))
        assertEquals("what was stopped did not fail", 0, failedAtLast(listOf(step("run", rest = """"state":"stopped""""))))
    }

    @Test fun aSearchCountsTheFilesItNames() {
        assertEquals(Found(2, files = true), found("src/a.rs:12:fn main\nsrc/a.rs:40:fn\n\nsrc/b.rs:1:fn"))
        assertEquals(Found(3, files = false), found("a.rs\nb.rs\nc.rs\n"))
    }

    @Test fun twelveLinesOfAnOutputStandInTheConversation() {
        fun lines(from: Int, to: Int) = (from..to).joinToString("\n")
        assertEquals(SomeLines(lines(15, 26), 14), someOf(lines(1, 26) + "\n\n", end = true))
        assertEquals(SomeLines(lines(1, 12), 14), someOf(lines(1, 26) + "\n", end = false))
        for (end in listOf(true, false)) {
            assertEquals(SomeLines(lines(1, 12), 0), someOf(lines(1, 12) + "\n", end))
            assertEquals(SomeLines("", 0), someOf("\n\n", end))
        }
    }

    @Test fun aCrewSaysHowManyWorkAndForHowLong() {
        fun agent(state: String, rest: String) = step("agent", rest = """"state":"$state",$rest""")
        val one = agent("done", """"began":10000,"ms":5000""")
        assertEquals(CrewSum(1, 1, 0, 9000, null), CrewSum.of(listOf(one, agent("failed", """"began":9000,"ms":100"""), agent("doing", """"began":12000"""))))
        assertEquals("from the first beginning to the last end", CrewSum(0, 0, 1, 9000, 6000),
            CrewSum.of(listOf(one, agent("stopped", """"began":9000,"ms":100"""), agent("done", """"began":12000,"ms":3000"""))))
        assertEquals("as long as the longest, where one does not say since when", 7000L, CrewSum.of(listOf(one, agent("done", """"ms":7000"""))).ms)
    }
}
