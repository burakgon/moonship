package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

/** The rows a conversation makes, from lines as the computer says them. */
class ChatRowsTest {
    private fun items(set: String): List<ChatItem> {
        val line = ChatLine(1, "test", "Ada")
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

    private fun rows(set: String, opened: Map<String, Boolean> = emptyMap(), working: Boolean = false): List<String> =
        chatRows(items(set), opened, working).map { row ->
            when (row) {
                is ChatRow.Fold -> "fold" + row.pictures.joinToString("") { " ${it.name}" }
                is ChatRow.Words -> "words ${row.item.text}"
                is ChatRow.Step -> "${"  ".repeat(row.depth)}step ${row.item.id}"
                else -> row.javaClass.simpleName
            }
        }

    private lateinit var said: (ByteArray) -> Unit

    private fun step(id: String, at: Int, rest: String) = """{"id":"$id","kind":"step","at":$at,"verb":"run","title":"Ran","what":"ls",$rest}"""

    @Test fun aFoldedTurnKeepsThePicturesOfItsStepsAndOfItsAgents() {
        val shown = """"pictures":[{"type":"image/png","bytes":9,"w":80,"h":60}],"state":"done","turn":"t1""""
        val set = """{"id":"t1","kind":"turn","at":1,"ms":9000,"end":"done"},""" +
            """{"id":"s1","kind":"step","at":2,"verb":"read","title":"Read","what":"a/one.png",$shown},""" +
            """{"id":"s2","kind":"step","at":3,"verb":"agent","title":"Agent","what":"Look","state":"done","turn":"t1"},""" +
            """{"id":"s3","kind":"step","at":4,"verb":"read","title":"Read","what":"two.png","in":"s2",$shown},""" +
            """{"id":"x1","kind":"text","at":5,"text":"Seen.","turn":"t1"}"""
        assertEquals(listOf("fold one.png two.png", "words Seen."), rows(set))
        assertEquals(listOf("fold", "step s1", "step s2", "words Seen."), rows(set, mapOf("t1" to true)))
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
        assertEquals(listOf("fold", "words It runs."), rows(turn("done")))
        // What the sub-agent says afterwards is never the turn's last word.
        val later = turn("done") + "," + """{"id":"y","kind":"text","turn":"t","in":"a","at":9,"text":"Two callers."}"""
        assertEquals(listOf("fold", "words It runs."), rows(later))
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
        assertEquals(listOf("fold", "Answered", "words Set up."), turn(told, step = true))
        // To answer is no work of the agent's.
        assertEquals(listOf("Answered", "words Set up."), turn(told, step = false))
        assertEquals(listOf("fold", "words Set up."), turn(""""state":"gone"""", step = true))
    }

    @Test fun aMessageLiesWhereItWasSaidAlsoWithinATurn() {
        fun turn(end: String) = listOf(
            """{"id":"u","kind":"user","at":1,"text":"Plan it","state":"sent"}""", """{"id":"t","kind":"turn","at":2,"began":0$end}""",
            step("a", 3, """"turn":"t","state":"done""""), """{"id":"w","kind":"user","at":4,"text":"Leave out 2.","state":"sent"}""",
            """{"id":"x","kind":"text","turn":"t","at":5,"text":"Left out."}""", """{"id":"v","kind":"user","at":6,"text":"Now begin","state":"sent"}""",
        ).joinToString(",")
        assertEquals(listOf("Said", "fold", "Said", "words Left out.", "Said"), rows(turn(""","ms":11000,"end":"done"""")))
        assertEquals(listOf("Said", "step a", "Said", "words Left out.", "Said"), rows(turn(""), working = true))
        // One that still waits is over the composer.
        assertEquals(listOf("Said", "step a", "words Left out.", "Said"), rows(turn("").replace(""""Leave out 2.","state":"sent"""", """"Leave out 2.","state":"waiting""""), working = true))
    }

    @Test fun aQuestionIsShownWithItsAnswer() {
        fun answered(answer: String) = decisions(item(question(""""state":"answered","answer":$answer""")))
        assertEquals(listOf(Decision("Which checks?", "Unit tests, and lint")), answered("""{"answers":{"q1":["1","and lint"]}}"""))
        // Passed over, and not told yet.
        assertEquals(listOf(Decision("Which checks?", null)), answered("""{"answers":{"q1":[]}}"""))
        assertEquals(listOf(Decision("Which checks?", null)), answered("""{"by":"Terminal"}"""))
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
        assertEquals(listOf("words Both are back."), turn(1200, "done"))
        assertEquals(listOf("fold", "words Both are back."), turn(9000, "done"))
        assertEquals(listOf("fold", "words Both are back."), turn(1200, "stopped"))
    }
}
