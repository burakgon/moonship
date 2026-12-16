package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.junit.Assert.assertEquals
import org.junit.Test

/** The rows a conversation makes, from lines as the computer says them. */
class ChatRowsTest {
    private fun rows(set: String, opened: Map<String, Boolean> = emptyMap(), working: Boolean = false): List<String> {
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { said = receive }
        }
        val hello = """{"hello":1,"version":"0.18.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}"""
        said((hello + "\n" + """{"n":1,"first":true,"more":false,"set":[$set],"state":{"phase":"quiet"}}""" + "\n").toByteArray())
        return chatRows(line.items, opened, working).map { row ->
            when (row) {
                is ChatRow.Fold -> "fold"
                is ChatRow.Words -> "words ${row.item.text}"
                is ChatRow.Step -> "${"  ".repeat(row.depth)}step ${row.item.id}"
                else -> row.javaClass.simpleName
            }
        }
    }
    private lateinit var said: (ByteArray) -> Unit

    private fun step(id: String, at: Int, rest: String) = """{"id":"$id","kind":"step","at":$at,"verb":"run","title":"Ran","what":"ls",$rest}"""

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
