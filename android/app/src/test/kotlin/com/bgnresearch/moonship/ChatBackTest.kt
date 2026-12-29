package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Going back to before a message: once, over a lost line too, and its words are never lost with that. */
class ChatBackTest {
    private class Case(scope: CoroutineScope) {
        val program = ChatProgram(scope, "rewind").apply {
            phase = "quiet"
            for (id in listOf("a", "b", "c")) items[id] = JSONObject().put("id", id).put("kind", "user").put("at", items.size).put("text", "Words of $id").put("state", "sent")
        }
        val line = ChatLine(1, "test", "Ada's phone")
        /** What came into the field, and what the chat said where it did not go back. */
        val came = ArrayList<String>()
        val refused = ArrayList<String>()
        val back = ChatBack(line, scope, { came += it.getString("text") }) { refused += it }
        val left get() = line.items.map { it.id }

        init {
            line.onChange = { if (it.ready) back.ready() }
            line.onEnd = { back.lost() }
        }
        suspend fun connect() {
            program.connect(line)
            delay(SOON)
        }
        suspend fun go(message: String, files: Boolean = false, all: Boolean = false, stop: Boolean = false) {
            back.go(message, files, all, stop)
            delay(SOON)
        }
        suspend fun lose() {
            program.lose()
            delay(SOON)
        }
    }

    private fun played(block: suspend Case.() -> Unit) = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        Case(CoroutineScope(coroutineContext + job)).block()
        job.cancelChildren()
        job.complete()
    }

    @Test fun theConversationGoesBackOnceAndTheWordsOfTheMessageComeBack() = played {
        connect()
        program.slow = true
        go("b", files = true)
        // A second press while it is under way asks nothing.
        go("a")
        program.slow = false
        delay(SOON)
        assertEquals(listOf("a"), left)
        assertEquals(listOf("Words of b"), came)
        assertEquals(listOf("b"), program.did("rewind").map { it.getString("id") })
        assertTrue(program.did("rewind").single().getBoolean("files"))
        // It can go back further.
        go("a")
        assertEquals(listOf("Words of b", "Words of a"), came)
        assertFalse(program.did("rewind").last().has("files"))
    }

    /** In every repository or in none, also where it is asked for again over the next line; the conversation alone asks for no files. */
    @Test fun theFilesGoBackInAllOrInNone() = played {
        connect()
        program.refuses["rewind"] = Examples.words("neither")
        go("c", files = true, all = true)
        assertEquals(listOf(Examples.words("neither")), refused)
        assertEquals(listOf("a", "b", "c"), left)
        program.refuses.clear()
        // The line is lost before it was heard, and the chat says that it is at it.
        program.slow = true
        go("c", files = true, all = true)
        lose()
        program.slow = false
        program.going("back")
        connect()
        assertEquals(listOf("Words of c"), came)
        go("b", files = true)
        go("a", all = true)
        // The refused one, the one that was asked for again, and the two that were for one repository.
        assertEquals(listOf(true, true, false, false), program.did("rewind").map { it.has("all") })
    }

    /** The question said so: whatever the agent is at is stopped for it, also where that is asked for again over the next line. */
    @Test fun theAgentIsStoppedForIt() = played {
        connect()
        program.phase = "working"
        program.tellState()
        go("c", stop = true)
        program.slow = true
        go("b", stop = true)
        lose()
        program.slow = false
        program.going("back")
        connect()
        assertEquals(listOf("Words of c", "Words of b"), came)
        assertEquals(listOf(true, true), program.did("rewind").map { it.optBoolean("stop") })
        go("a")
        assertFalse(program.did("rewind").last().has("stop"))
    }

    /** Every message that the agent has read, where its program goes back to them; what it has not read is taken back in another way. */
    @Test fun whichMessagesAConversationGoesBackTo() = played {
        val typed = JSONObject().put("id", "typed").put("kind", "user").put("at", 9).put("text", "Typed in its Terminal").put("state", "sent")
        for (one in listOf("a", "b", "c")) program.items.getValue(one).put("key", "k-$one")
        program.items["typed"] = typed
        program.items["t"] = JSONObject().put("id", "t").put("kind", "turn").put("at", 10)
        program.items["into"] = JSONObject().put("id", "into").put("kind", "user").put("at", 11).put("turn", "t").put("text", "Said into it").put("state", "sent").put("key", "k-into")
        program.items["later"] = JSONObject().put("id", "later").put("kind", "user").put("at", 12).put("turn", "t").put("text", "Not read").put("state", "sent").put("key", "k-later").put("unread", true)
        connect()
        fun back() = line.items.filter { goesBackTo(it, line.items, line.state!!, follows = false) }.map { it.id }
        assertEquals("as before 0.55", listOf("a", "b", "c"), back())
        program.can += listOf("typed", "midturn")
        program.tellState()
        delay(SOON)
        assertEquals(listOf("a", "b", "c", "typed", "into"), back())
        // While it works: at once where that is stopped first.
        program.phase = "working"
        program.tellState()
        delay(SOON)
        assertFalse(line.state!!.goesBackNow)
        program.can += "anytime"
        program.tellState()
        delay(SOON)
        assertTrue(line.state!!.goesBackNow)
        // How the files were just then was not kept.
        assertEquals(R.string.rewind_midway, filesStay(line.items, line.items.first { it.id == "into" }, "/orbit", true) { false }?.words)
    }

    @Test fun aRefusalIsSaidAndTakesNothing() = played {
        connect()
        program.refuses["rewind"] = "Another agent works in this folder now: Codex in “Bench”."
        go("b", files = true)
        assertEquals(listOf("Another agent works in this folder now: Codex in “Bench”."), refused)
        assertEquals(emptyList<String>(), came)
        assertEquals(listOf("a", "b", "c"), left)
        // It can be asked again.
        program.refuses.clear()
        go("b")
        assertEquals(listOf("Words of b"), came)
    }

    @Test fun wordsWhoseAnswerWasLostWithTheLineAreAskedForAgain() = played {
        connect()
        program.unheard()
        go("b")
        lose()
        assertEquals(emptyList<String>(), came)
        connect()
        assertEquals(listOf("a"), left)
        assertEquals(listOf("Words of b"), came)
        assertEquals("the chat went back once", 1, program.did("rewind").size)
        // Once they came they are not asked for again.
        lose()
        connect()
        assertEquals(listOf("Words of b"), came)
    }

    @Test fun whatTheChatDidNotHearItDoesNotHearLater() = played {
        connect()
        program.slow = true
        go("b")
        lose()
        program.slow = false
        program.items["d"] = JSONObject().put("id", "d").put("kind", "user").put("at", 9).put("text", "Said meanwhile").put("state", "sent")
        connect()
        assertEquals(listOf("a", "b", "c", "d"), left)
        assertEquals(emptyList<String>(), came)
        assertEquals(0, program.did("rewind").size)
        // Nothing is owed: the next one goes.
        go("c")
        assertEquals(listOf("Words of c"), came)
        // Nor is anything asked where the chat is not there.
        lose()
        go("a")
        connect()
        assertEquals(1, program.did("rewind").size)
    }

    /** Somebody else went back meanwhile, and the chat has nothing to say to what it never heard. */
    @Test fun aMessageThatIsGoneByAnotherHandIsNoFault() = played {
        connect()
        program.slow = true
        go("b")
        lose()
        program.slow = false
        program.leaves(listOf("b", "c"))
        connect()
        assertEquals(listOf("a"), left)
        assertEquals(emptyList<String>(), came)
        assertEquals("nobody is told of it", emptyList<String>(), refused)
    }

    @Test fun whatIsDoneInAFolderIsDoneInTheFoldersRoundItToo() {
        assertTrue(overlap("/w/orbit", "/w/orbit/"))
        assertTrue(overlap("/w/orbit", "/w/orbit/docs"))
        assertTrue(overlap("/w/orbit/docs", "/w/orbit"))
        assertFalse(overlap("/w/orbit", "/w/orbit-two"))
        assertFalse(overlap("/w/orbit", "/w/other"))
        // One that is not told is no folder.
        assertFalse(overlap("", ""))
        assertFalse(overlap("/w/orbit", ""))
    }

    private companion object {
        const val SOON = 30L
    }
}
