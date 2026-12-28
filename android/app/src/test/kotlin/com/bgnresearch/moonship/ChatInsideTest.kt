package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatInside
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.ChatPull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a sub-agent was given, said and did, told as a conversation of its own over that of its chat; and what is done with a pull request there. */
class ChatInsideTest {
    private val scope = CoroutineScope(Job() + Dispatchers.Unconfined)
    private val line = ChatLine(1, "test", "Ada")
    private lateinit var tell: (JSONObject) -> Unit
    private val asked = ArrayList<JSONObject>()
    /** What it answers, by what is asked; `error` refuses. */
    private var answers: (JSONObject) -> JSONObject = { JSONObject() }
    private var n = 1

    private fun step(state: String, more: String = "") = JSONObject("""{"id":"s1","kind":"step","verb":"agent","at":5,"title":"Asking a sub-agent","what":"Look at the parser","state":"$state","began":1000,
        "agent":{"opens":true,"task":"Look at the par…"}$more}""")

    private fun begins(follows: Boolean, vararg items: JSONObject) {
        line.connect { _, receive, _ ->
            tell = { receive("$it\n".toByteArray()) }
            object : ChatPipe {
                override fun write(bytes: ByteArray): Boolean {
                    val request = JSONObject(bytes.decodeToString())
                    asked += request
                    tell(answers(request).put("re", request.getString("key")))
                    return true
                }
                override fun close() = Unit
            }
        }
        tell(JSONObject().put("hello", 1).put("version", "0.53.0").put("chat", "9f").put("epoch", "k").put("agent", "claude").put("name", "Claude Code").put("folder", "/orbit").put("follows", follows).put("find", true))
        tell(JSONObject().put("n", n++).put("set", JSONArray(items.toList())).put("state", JSONObject().put("phase", "working")).put("ready", true))
    }

    private fun sets(vararg items: JSONObject) = tell(JSONObject().put("n", n++).put("set", JSONArray(items.toList())))
    private fun words(id: String, at: Double, text: String, open: Boolean = false) = JSONObject().put("id", id).put("kind", "text").put("at", at).put("in", "s1").put("turn", "t1").put("text", text).put("open", open)

    private fun read(inside: ChatInside) = ChatLine(1, "test", "Ada").also { it.connect(inside::open) }

    @Test fun whatASubAgentDidIsReadAsAConversationOfItsOwn() {
        begins(follows = true, step("doing"))
        line.onInside = {}
        val inside = ChatInside(line, "s1", scope) { line.item("s1") }
        line.onInside = { inside.told(listOf(it)) }
        line.onInsideGrew = inside::grew
        line.onChange = { change -> inside.told(change.items.mapNotNull(line::item), change.gone) }
        answers = { request ->
            when (request.getString("do")) {
                "item" -> JSONObject().put("item", step("doing").put("agent", JSONObject().put("opens", true).put("task", "Look at the parser and say what is wrong.")))
                "page" -> JSONObject().put("items", JSONArray().put(words("i1", 5.1, "I look."))).put("more", false)
                else -> JSONObject().put("error", "no")
            }
        }
        val own = read(inside)
        assertEquals("s1", asked.first { it.getString("do") == "page" }.getString("in"))
        assertEquals(listOf("s1-given", "i1"), own.items.map { it.id })
        assertEquals("Look at the parser and say what is wrong.", own.items.first().text)
        assertTrue(own.items.all { it.turn == null && it.within == null })
        assertEquals("working", own.state?.phase)
        assertTrue(own.hello?.find == false && own.state!!.can.isEmpty())
        // What comes in the Terminal's own conversation is told here, and is no item there.
        sets(words("i2", 5.2, "It is", open = true))
        assertNull(line.item("i2"))
        tell(JSONObject().put("n", n++).put("grow", JSONObject().put("id", "i2").put("from", 5).put("text", " the lexer.")))
        assertEquals("It is the lexer.", own.item("i2")?.text)
        // Its end comes with its step; the report that it said last stands there once.
        sets(step("done", ""","ms":4000,"out":"It is the lexer.""""))
        assertEquals("quiet", own.state?.phase)
        assertEquals(listOf("s1-given", "i1", "i2"), own.items.map { it.id })
        // Nothing can be said in it.
        assertFalse(asked.any { it.getString("do") == "draft" })
    }

    @Test fun oneThatFailedSaysWhyAndOneThatIsGoneSaysThat() {
        begins(follows = false, step("failed", ""","why":"You've hit your limit""""), words("i1", 5.1, "I look."))
        answers = { if (it.getString("do") == "page") JSONObject().put("items", JSONArray().put(words("i1", 5.1, "I look."))) else JSONObject().put("item", step("failed", ""","why":"You've hit your limit"""")) }
        assertEquals(listOf("I look.", "You've hit your limit"), read(ChatInside(line, "s1", scope) { line.item("s1") }).items.map { it.text }.takeLast(2))
        answers = { JSONObject().put("error", "What this sub-agent said and did is no longer on this computer.") }
        val gone = ChatLine(1, "test", "Ada")
        var ended = false
        gone.onEnd = { ended = true }
        gone.connect(ChatInside(line, "s1", scope) { line.item("s1") }::open)
        assertTrue(ended)
        assertEquals("What this sub-agent said and did is no longer on this computer.", gone.refused)
    }

    private fun pull(more: String) = ChatPull.of(JSONObject("""{"url":"https://github.com/team/orbit/pull/3","repo":"team/orbit","number":3,"title":"Mend the parser","state":"open","head":"8d5f74b","base":"main"$more}"""))!!

    @Test fun thePullRequestWithSomethingToDoStandsOverTheFieldAndAMergeIsAskedAbout() {
        begins(follows = false)
        val written = ArrayList<String>()
        val problems = ArrayList<String?>()
        val pulls = ChatPulls(line, scope, { "not sent" }, written::add, problems::add)
        val quiet = pull("").copy(url = "https://github.com/team/orbit/pull/4", number = 4)
        val fails = pull(""","own":true,"next":"fix","checks":{"of":5,"passed":3,"failed":2}""")
        pulls.told(listOf(quiet, fails))
        assertEquals(3L to 1, pulls.shown?.number to pulls.more)
        assertEquals("#3" to "orbit #4", fails.name to quiet.name)
        answers = { JSONObject().put("text", "Mend the checks of #3.") }
        pulls.next(fails)
        assertEquals(listOf("Mend the checks of #3."), written)
        // Put away it stays so until it stands otherwise.
        pulls.leave(fails)
        assertEquals(4L, pulls.shown?.number)
        val merges = pull(""","own":true,"next":"merge","methods":["squash","merge","odd"]""")
        pulls.told(listOf(quiet, merges))
        assertEquals(3L, pulls.shown?.number)
        asked.clear()
        pulls.next(merges)
        assertTrue(asked.isEmpty() && pulls.asks == merges)
        // A commit that nobody saw is not merged.
        pulls.told(listOf(merges.copy(head = "aaa")))
        assertNull(pulls.asks)
        answers = { JSONObject().put("error", "It has conflicts.") }
        pulls.merge(merges, "squash")
        assertEquals(listOf("squash", "8d5f74b"), asked.single().let { listOf(it.getString("how"), it.getString("head")) })
        assertEquals("It has conflicts.", problems.last())
        assertTrue(pulls.busy.isEmpty())
        assertNull("a step this app does not know", pull(""","next":"dance"""").next)
        assertNull("no way to merge it", pull(""","next":"merge"""").next)
    }
}
