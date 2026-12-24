package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The chat of an agent in its own Terminal has the program there show another conversation: back to before a message, that undone, or a new one. */
class ChatThereTest {
    @get:Rule val files = TemporaryFolder()

    /** Two messages typed in the Terminal, each answered. */
    private val said = listOf(
        JSONObject().put("id", "i1").put("kind", "user").put("text", "one").put("state", "sent").put("by", "Terminal"),
        JSONObject().put("id", "i2").put("kind", "turn").put("end", "done"), JSONObject().put("id", "i3").put("kind", "text").put("turn", "i2").put("text", "Said one."),
        JSONObject().put("id", "i4").put("kind", "user").put("text", "two").put("state", "sent").put("by", "Terminal"),
        JSONObject().put("id", "i5").put("kind", "turn").put("end", "done"), JSONObject().put("id", "i6").put("kind", "text").put("turn", "i5").put("text", "Said two."))

    private fun ChatCase.says(all: List<JSONObject> = said) = all.forEachIndexed { at, item -> program.items[item.getString("id")] = JSONObject(item.toString()).put("at", at + 1) }

    /** The chat of that conversation as a phone has it, with a program that can do these. */
    private fun inTerminal(vararg can: String = arrayOf("queue", "back"), block: suspend ChatCase.(ChatPhone) -> Unit) = played(files.root, *can) {
        program.phase = "quiet"
        says()
        val phone = phone(follows = true)
        soon()
        block(phone)
    }

    private fun ChatPhone.editable(id: String) = goesBackTo(item(id), line.items, line.state!!, follows = true)
    /** What the phone keeps for a conversation. */
    private fun ChatPhone.kept(chat: String) = store["draft.ada.$chat"]

    @Test fun aMessageTypedInItsTerminalCanBeGoneBackToWhereItsProgramSaysSo() = inTerminal { phone ->
        assertTrue(phone.editable("i1") && phone.editable("i4"))
        // Said into a turn it began none.
        program.set(JSONObject().put("id", "x").put("kind", "user").put("turn", "i5").put("state", "sent"))
        soon()
        assertFalse(phone.editable("x"))
        // While it goes back no message is one to go back to, and nothing else is said over the field.
        program.going("back")
        soon()
        assertFalse(phone.editable("i4"))
        assertEquals(R.string.there_back, goingWords(phone.there.going))
        program.going("undo")
        soon()
        assertEquals(R.string.there_undo, goingWords(phone.there.going))
        program.going(null)
        soon()
        assertTrue(phone.editable("i4"))
        assertNull(goingWords(phone.there.going))
        program.can -= "back"
        program.tellState()
        soon()
        assertFalse(phone.editable("i4"))
    }

    /** What was said before another conversation began, here or in the Terminal, is not in the one the agent has; what was said since can be gone back to. */
    @Test fun whatWasSaidBeforeAnotherConversationBeganCannotBeGoneBackTo() {
        for (note in listOf("A new conversation begins here: Claude Code no longer has what was said above in mind.", "A new conversation began in the Terminal.")) inTerminal { phone ->
            program.set(JSONObject().put("id", "n").put("kind", "note").put("at", 7).put("tone", "plain").put("text", note))
            program.set(JSONObject().put("id", "i8").put("kind", "user").put("at", 8).put("text", "three").put("state", "sent").put("by", "Terminal"))
            soon()
            assertEquals(note, listOf("i8"), listOf("i1", "i4", "i8").filter { phone.editable(it) })
        }
    }

    /** A chat with a program of its own goes back only to what went from a client, as before. */
    @Test fun inAChatOfItsOwnOneFromTheAgentsRecordCannotBeGoneBackTo() = played(files.root, "queue", "rewind") {
        program.phase = "quiet"
        says()
        val phone = phone()
        soon()
        assertFalse(goesBackTo(phone.item("i4"), phone.line.items, phone.line.state!!, follows = false))
        program.set(JSONObject(said[3].toString()).put("at", 4).put("key", "k"))
        soon()
        assertTrue(goesBackTo(phone.item("i4"), phone.line.items, phone.line.state!!, follows = false))
    }

    /** The conversation has another name after it: the message stands in the field by that one, over what was being written, and Undo has both as they were. */
    @Test fun theWordsGoToTheConversationItsTerminalShowsThen() = inTerminal { phone ->
        phone.writing.type("Half a thought")
        program.session = "next"
        phone.goesBack("i4")
        soon()
        assertEquals("two\n\nHalf a thought", phone.words)
        // The computer names it a moment later, and nothing is said of that.
        assertTrue(phone.goesOn("next"))
        assertEquals("two\n\nHalf a thought", phone.kept("next"))
        assertNull(phone.kept("9f"))
        assertNull(phone.writing.note)
        // What is written on is kept by the new name, and what is asked is meant for it.
        phone.writing.type("two\n\nHalf a thought, and more")
        assertEquals("two\n\nHalf a thought, and more", phone.kept("next"))
        assertNull(phone.kept("9f"))
        scope.launch { phone.line.stop() }
        soon()
        assertEquals("next", program.did("stop").last().getString("for"))
        program.session = "9f"
        scope.launch { phone.there.undo() }
        soon()
        assertTrue(phone.goesOn("9f"))
        assertEquals("Half a thought, and more", phone.words)
        assertEquals("Half a thought, and more", phone.kept("9f"))
        assertNull(phone.kept("next"))
    }

    /** At the desk, or on another phone. */
    @Test fun whatAnotherDeviceHasItShowTakesTheFieldAlongWithoutAWord() = inTerminal { phone ->
        phone.writing.type("Half a thought")
        assertFalse("nobody had it show another one: it was begun in the Terminal", phone.goesOn("other"))
        program.going("new")
        soon()
        program.going(null)
        soon()
        assertNull(phone.there.going)
        assertTrue(phone.goesOn("next"))
        assertEquals("Half a thought", phone.kept("next"))
        // Later on it is another conversation again.
        settled()
        delay(ChatPhone.LULL)
        assertFalse(phone.goesOn("later"))
        assertEquals("Half a thought", phone.kept("next"))
    }

    /** What stands there already for that conversation is not written over. */
    @Test fun whatWasWrittenForTheOtherOneIsNeverWrittenOver() = inTerminal { phone ->
        phone.store["draft.ada.next"] = "From last week"
        phone.writing.type("Half a thought")
        program.going("back")
        soon()
        assertFalse(phone.goesOn("next"))
        assertEquals("From last week", phone.kept("next"))
        assertEquals("Half a thought", phone.kept("9f"))
    }

    /** A connection that is lost while it goes back ends what is said of it; the answer comes once it is there again, to the same chat. */
    @Test fun anAnswerThatWasLostWithTheLineComesAfterIt() = inTerminal { phone ->
        program.session = "next"
        program.going("back")
        program.unheard()
        phone.goesBack("i4")
        soon()
        program.lose()
        soon()
        assertNull(phone.there.going)
        program.tells.remove("going")
        assertTrue("it went on without the phone", phone.goesOn("next"))
        program.connect(phone.line)
        soon()
        assertEquals("two", phone.words)
        assertEquals("two", phone.kept("next"))
        assertEquals(1, program.did("rewind").size)
    }

    /** However long the phone was away: it waits for its own answer, and the conversation it comes back to is that one. */
    @Test fun whatIsNotAnsweredYetKeepsTheFieldWithItsConversation() = inTerminal { phone ->
        program.session = "next"
        program.unheard()
        phone.goesBack("i4")
        soon()
        program.lose()
        settled()
        delay(ChatPhone.LULL)
        assertTrue(phone.goesOn("next"))
        program.connect(phone.line)
        soon()
        assertEquals("two", phone.words)
        settled()
        delay(ChatPhone.LULL)
        program.session = "9f"
        program.unheard()
        scope.launch { phone.there.undo() }
        soon()
        program.lose()
        settled()
        delay(ChatPhone.LULL)
        assertTrue(phone.goesOn("9f"))
        program.connect(phone.line)
        soon()
        assertEquals("", phone.words)
        // Answered, and a while ago: another name is another conversation.
        settled()
        delay(ChatPhone.LULL)
        assertFalse(phone.goesOn("other"))
    }

    /** Back on the line while the program is at it still: the message stands there yet, and its words come all the same, by the one request. */
    @Test fun aPhoneThatComesBackWhileItGoesBackHasTheWordsToo() = inTerminal { phone ->
        program.session = "next"
        program.holds += "rewind"
        phone.goesBack("i4")
        soon()
        program.going("back")
        soon()
        program.lose()
        soon()
        program.holds.clear()
        program.connect(phone.line)
        soon()
        assertEquals("two", phone.words)
        assertEquals(1, program.did("rewind").map { it.getString("key") }.distinct().size)
    }

    /** What stands in the agent's own prompt is the person's: the words say so, and the button beside them leads there. */
    @Test fun theButtonThatHelpsStandsBesideWhyItWasNotDone() = inTerminal { phone ->
        val why = "There is unsent text in the Terminal's own prompt."
        program.refuses["rewind"] = why
        program.offers["rewind"] = "terminal"
        phone.writing.type("Half a thought")
        phone.goesBack("i4")
        soon()
        assertEquals(listOf(why), phone.refused)
        fun offer(said: String?) = offerOf(said, phone.line.state?.back, phone.line.refusal)
        assertEquals(ChatOffer.Terminal, offer(why))
        assertEquals("Half a thought", phone.words)
        // Other words have none, and neither has none.
        assertNull(offer("It was not sent."))
        assertNull(offer(null))
        // One of the same words that names no help has none.
        program.offers.clear()
        phone.goesBack("i4")
        soon()
        assertNull(offer(why))
    }

    /** What the agent needs first is asked with its file named. */
    @Test fun anAgentThatNeedsMoonshipsExtensionSaysSoAndNamesTheFile() = inTerminal { phone ->
        val why = "Going back in Pi needs Moonship's extension."
        val file = "~/.pi/agent/extensions/moonship.js"
        program.tells.put("back", JSONObject().put("why", why).put("offer", "set-up").put("file", file))
        program.tellState()
        soon()
        val back = phone.line.state?.back
        assertEquals(why, back?.why)
        assertEquals(ChatOffer.SetUp(file), offerOf(why, back, null))
        // It cannot be asked about where nobody says which file that is.
        program.tells.put("back", JSONObject().put("why", why).put("offer", "set-up"))
        program.tellState()
        soon()
        assertNull(offerOf(why, phone.line.state?.back, null))
    }

    /** The turn's own word first, then the note's under it, then the conversation's. */
    @Test fun whyTheFilesStayIsTheTurnsOwnWord() {
        fun item(json: String) = item(JSONObject(json))
        fun turn(checkpoint: String? = null) = item(JSONObject().put("id", "i5").put("kind", "turn").put("at", 5).apply { if (checkpoint != null) put("checkpoint", JSONObject(checkpoint)) })
        val noted = item("""{"id":"unrecorded-i5","kind":"note","turn":"i5","text":"…","why":"the disk was full."}""")
        val off = item("""{"id":"checkpoints-off","kind":"note","text":"Checkpoints are off here."}""")
        assertNull(unkept(listOf(off), turn("""{"before":"a1"}"""), git = true))
        assertEquals(Stays(R.string.rewind_no_checkpoint_plain), unkept(emptyList(), turn(), git = null))
        assertEquals(Stays(R.string.rewind_no_checkpoint_plain), unkept(emptyList(), null, git = true))
        assertEquals("only where it is told that this is the reason", Stays(R.string.rewind_no_checkpoint), unkept(emptyList(), turn(), git = false))
        assertEquals(Stays(null, "Checkpoints are off here."), unkept(listOf(off), turn(), git = false))
        assertEquals(Stays(R.string.rewind_files_why, "the disk was full."), unkept(listOf(off, noted), turn(), git = false))
        val own = "another agent worked in this folder at the same time."
        assertEquals(Stays(R.string.rewind_files_why, own), unkept(listOf(off, noted), turn("""{"why":"$own"}"""), git = false))
        assertEquals("another turn's note is none of it", Stays(R.string.rewind_no_checkpoint_plain),
            unkept(listOf(item("""{"id":"unrecorded-i2","kind":"note","why":"the disk was full."}""")), turn(), git = null))
    }

    private fun item(json: JSONObject): ChatItem {
        val line = com.bgnresearch.moonship.bridge.ChatLine(1, "test", "Ada's phone")
        var receive: (ByteArray) -> Unit = {}
        line.connect { _, got, _ ->
            receive = got
            object : com.bgnresearch.moonship.bridge.ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() {}
            }
        }
        receive((JSONObject().put("n", 1).put("set", JSONArray(listOf(json))).toString() + "\n").toByteArray())
        return line.items.single()
    }
}
