package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What is typed in a chat's field is never lost and never comes back by itself: over a slow line and a lost one, as the app ends, while a
 * waiting message is changed, over a card, and beside what is written in a window meanwhile. */
class ChatWritingTest {
    @get:Rule val folder = TemporaryFolder()

    private class Store : ChatStore {
        val held = HashMap<String, String>()
        override fun get(name: String) = held[name]
        override fun set(name: String, value: String?) { if (value.isNullOrEmpty()) held.remove(name) else held[name] = value }
        override fun names(prefix: String) = held.keys.filter { it.startsWith(prefix) }
    }

    /** The phone's side of the chat. Another one with the same [store] is the app after it was ended and opened again. */
    private inner class Phone(val scope: CoroutineScope, val store: Store = Store(), follows: Boolean = false) {
        private val keep = ChatKeep(store, "ada", "9f", folder.root, "first run")
        val line = ChatLine(1, "test", "Ada's phone")
        var card: ChatAsk? = null
        val answering = HashSet<String>()
        val refused = ArrayList<String>()
        val writing = ChatWriting(line, keep, "Ada's phone", follows, scope, { card }, { it in answering }, { it.startsWith("/bench") },
            { away, why -> away.card?.let(answering::remove); if (why != null) refused += why }, { "It was not sent." }, { System.nanoTime() / 1_000_000 },
            pause = PAUSE, lull = LULL)
        init {
            answering += writing.cardsAway
            writing.resume()
            line.onChange = { change ->
                card = askedCard(openAsks(line.state?.asks.orEmpty(), line.items), card)
                if (change.draft) line.draft?.let(writing::heard)
                if (change.ready) writing.ready()
                writing.follow()
            }
        }
        val words get() = writing.draft
        fun item(id: String) = line.item(id)!!
        fun saysNo() {
            val of = writing.card!!
            val words = writing.instead!!
            answering += of
            writing.give(JSONObject().put("do", "answer").put("ask", of).put("choice", "deny").put("words", words), of)
        }
    }

    private fun test(vararg can: String = arrayOf("queue", "steer", "move", "draft", "rewind"), block: suspend Case.() -> Unit) = runBlocking {
        val job = Job(coroutineContext[Job])
        val scope = CoroutineScope(coroutineContext + job)
        Case(scope, ChatProgram(scope, *can)).block()
        job.cancelChildren()
        job.complete()
        Unit
    }

    private inner class Case(val scope: CoroutineScope, val program: ChatProgram) {
        fun phone(store: Store = Store()) = Phone(scope, store).also { program.connect(it.line) }
        /** Everything under way has come through, and no pause is still running. */
        suspend fun settled() = delay(PAUSE * 3)
        suspend fun soon() = delay(PAUSE / 6)
        fun file(name: String, words: String = name) = File(folder.root, name).apply { writeText(words) }.let { ChatFile(name, "text/plain", it.length(), it) }
    }

    private fun approval(id: String) = JSONObject("""{"id":"$id","kind":"ask","at":50,"of":"allow","title":"Run this command?","code":"cargo bench","state":"open",
        "choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}]}""")
    private fun onComputer(name: String) = JSONObject().put("path", "/orbit/$name").put("name", name).put("type", "image/png").put("bytes", 12)
    private fun paths(request: JSONObject) = request.getJSONArray("files").let { all -> (0 until all.length()).map { all.optJSONObject(it)?.optString("path") ?: all.getString(it) } }

    // The words on every client.

    @Test fun theOlderHalfOfWhatWasTypedNeverComesBackOverALine() = test {
        val phone = phone()
        settled()
        program.slow = true
        phone.writing.type("Check the cover")
        delay(PAUSE + PAUSE / 2)
        // It is on its way to the computer; then more is typed, and all of it said.
        phone.writing.type("Check the cover and the inner screen")
        phone.writing.send(now = true)
        assertEquals("", phone.words)
        program.slow = false
        settled()
        assertEquals("", phone.words)
        assertEquals("", program.draft!!.getString("text"))
        assertEquals(listOf("Check the cover and the inner screen"), program.did("send").map { it.getString("text") })
    }

    @Test fun whatWasDeletedJustAsItWasToldStaysDeleted() = test {
        val phone = phone()
        settled()
        for (wait in listOf(PAUSE - 4, PAUSE - 1, PAUSE, PAUSE + 1, PAUSE + 4)) {
            phone.writing.type("/")
            delay(wait)
            phone.writing.type("")
            repeat(12) { soon(); assertEquals("after $wait ms", "", phone.words) }
            assertEquals("after $wait ms", "", program.draft?.optString("text").orEmpty())
        }
    }

    @Test fun whatIsTypedWithoutAConnectionIsThereWhenItComesBackAndIsToldThen() = test {
        val phone = phone()
        phone.writing.type("Measure the")
        settled()
        program.slow = true
        phone.writing.type("Measure the hidden")
        delay(PAUSE * 2)
        program.lose()
        phone.writing.type("Measure the hidden panes")
        settled()
        phone.writing.type("Measure the hidden panes too")
        settled()
        assertEquals("Measure the", program.draft!!.getString("text"))
        program.slow = false
        program.connect(phone.line)
        settled()
        assertEquals("Measure the hidden panes too", phone.words)
        assertEquals("Measure the hidden panes too", program.draft!!.getString("text"))
    }

    @Test fun whatIsWrittenAfterAMessageSaidWithoutAConnectionStays() = test {
        val phone = phone()
        phone.writing.type("Run the bench")
        settled()
        program.lose()
        phone.writing.send(now = true)
        phone.writing.type("And then the tests")
        settled()
        program.connect(phone.line)
        settled()
        assertEquals("And then the tests", phone.words)
        assertEquals("And then the tests", program.draft!!.getString("text"))
        assertEquals(listOf("Run the bench"), program.did("send").map { it.getString("text") })
        assertTrue(phone.writing.outbox.isEmpty())
    }

    @Test fun whatAWindowWroteComesInWhereNothingWasWrittenHere() = test {
        val phone = phone()
        settled()
        program.drafted("From the desk")
        assertEquals("From the desk", phone.words)
        // Typed on here, it is told; and the desk goes on from there.
        phone.writing.type("From the desk and the phone")
        settled()
        assertEquals("From the desk and the phone", program.draft!!.getString("text"))
        delay(LULL)
        program.drafted("From the desk again")
        assertEquals("From the desk again", phone.words)
        program.drafted("")
        assertEquals("", phone.words)
    }

    @Test fun whatAWindowWroteWaitsWhileOneWritesHereAndNeverWritesOverIt() = test {
        val phone = phone()
        settled()
        phone.writing.type("Half a though")
        settled()
        phone.writing.type("Half a thought")
        settled()
        // Told and agreed, but the finger is still over the keys.
        phone.writing.type("Half a thought ")
        settled()
        program.drafted("Something else")
        assertEquals("Half a thought ", phone.words)
        delay(LULL + PAUSE)
        assertEquals("Something else", phone.words)
        // Written since the two agreed: it stays, whatever comes and however long it lies there.
        program.lose()
        phone.writing.type("Mine, and not told yet")
        program.draft!!.put("text", "The desk's")
        program.connect(phone.line)
        delay(LULL + PAUSE)
        assertEquals("Mine, and not told yet", phone.words)
        assertEquals("The desk's", program.draft!!.getString("text"))
        // Saying it does not empty the desk's field: its words are here now.
        phone.writing.send(now = true)
        delay(LULL + PAUSE)
        assertEquals("The desk's", program.draft!!.getString("text"))
        assertEquals("The desk's", phone.words)
    }

    @Test fun theNextKeyDoesNotWriteOverWhatAWindowWroteMeanwhile() = test {
        val phone = phone()
        phone.writing.type("The fold")
        settled()
        program.lose()
        phone.writing.type("The fold on the train")
        program.drafted("The fold at the desk")
        program.connect(phone.line)
        settled()
        // Both stand where they were written. Told, these would take the place of the desk's, which would be nowhere then.
        phone.writing.type("The fold on the train again")
        delay(LULL + PAUSE)
        assertEquals("The fold at the desk", program.draft!!.getString("text"))
        assertEquals("The fold on the train again", phone.words)
        val again = phone(phone.store)
        again.writing.type("The fold on the train again, twice")
        delay(LULL + PAUSE)
        assertEquals("The fold at the desk", program.draft!!.getString("text"))
        // Once these are said the desk's are here too.
        again.writing.send(now = true)
        delay(LULL + PAUSE)
        assertEquals("The fold at the desk", again.words)
    }

    @Test fun whatIsWrittenHereIsToldOnceTheWindowsFieldIsEmptied() = test {
        val phone = phone()
        settled()
        program.lose()
        phone.writing.type("On the train")
        program.drafted("At the desk")
        program.connect(phone.line)
        settled()
        assertEquals("At the desk", program.draft!!.getString("text"))
        program.drafted("")
        settled()
        assertEquals("On the train", phone.words)
        assertEquals("On the train", program.draft!!.getString("text"))
    }

    @Test fun whatWasOnItsWayAsTheLineWasLostIsNotSaidOverWhatAWindowWroteSince() = test {
        val phone = phone()
        settled()
        program.slow = true
        phone.writing.type("On the train")
        delay(PAUSE * 2)
        program.lose()
        program.slow = false
        program.drafted("At the desk")
        program.connect(phone.line)
        settled()
        assertEquals("At the desk", program.draft!!.getString("text"))
        assertEquals("On the train", phone.words)
        // Heard, though its answer was lost, it is this phone's own, and what was deleted since does not come back.
        phone.writing.type("")
        delay(LULL + PAUSE)
        assertEquals("At the desk", phone.words)
        program.slow = true
        phone.writing.type("At the desk and here")
        delay(PAUSE * 2)
        program.lose()
        program.drafted("At the desk and here", by = "Ada's phone")
        phone.writing.type("At the desk")
        program.slow = false
        program.connect(phone.line)
        settled()
        assertEquals("At the desk", phone.words)
        assertEquals("At the desk", program.draft!!.getString("text"))
    }

    @Test fun whatTheAppAgreedOnBeforeItWasUpdatedIsNotWrittenAnew() = test {
        val store = Store()
        store["draft.ada.9f"] = "Sent from the desk meanwhile"
        store["synced.ada.9f"] = "Sent from the desk meanwhile"
        program.drafted("")
        val phone = phone(store)
        settled()
        assertEquals("", phone.words)
        assertEquals("", program.draft!!.getString("text"))
        assertTrue("synced.ada.9f" !in store.held)
    }

    @Test fun wordsPutThereWhileNobodyLooksAreThereWhenTheChatAppears() = test {
        // A computer that holds the words of before, and a chat not opened yet: the notes of a review are handed to it.
        val phone = Phone(scope)
        program.drafted("What stood there", by = "Ada's phone")
        phone.writing.write("Three notes on the review")
        program.connect(phone.line)
        settled()
        assertEquals("Three notes on the review", phone.words)
        assertEquals("Three notes on the review", program.draft!!.getString("text"))
    }

    @Test fun afterTheAppEndedTheWordsAreAsTheyWereTyped() = test {
        val first = phone()
        first.writing.type("Only half of this was told")
        settled()
        first.writing.type("Only half of this was told before the app ended")
        val again = phone(first.store)
        settled()
        assertEquals("Only half of this was told before the app ended", again.words)
        assertEquals("Only half of this was told before the app ended", program.draft!!.getString("text"))
        // Emptied without anybody having heard so: the words do not come back.
        program.lose()
        again.writing.type("")
        assertEquals("", phone(first.store).words)
        settled()
        assertEquals("", program.draft!!.getString("text"))
    }

    @Test fun theWordsOfAMessageDoNotComeBackWhereTheAppEndedAsItWent() = test {
        val phone = phone()
        settled()
        program.slow = true
        phone.writing.type("Measure the")
        delay(PAUSE * 2)
        phone.writing.type("Measure the fold")
        phone.writing.send(now = false)
        soon()
        // The first words have come to the computer. That they have, and all that was said after them, was lost as the app ended.
        program.lose()
        program.drafted("Measure the", by = "Ada's phone")
        program.slow = false
        val again = phone(phone.store)
        settled()
        assertEquals("", again.words)
        assertEquals("", program.draft!!.getString("text"))
        assertEquals(listOf("Measure the fold"), program.did("send").map { it.getString("text") })
        assertTrue("told.ada.9f" !in phone.store.held)
        // What a window wrote after them is news, also where it went on from them.
        program.slow = true
        again.writing.type("Fold it")
        delay(PAUSE * 2)
        again.writing.send(now = false)
        program.lose()
        program.drafted("Fold it on the train")
        program.slow = false
        val third = phone(phone.store)
        delay(LULL + PAUSE)
        assertEquals("Fold it on the train", third.words)
        assertEquals("Fold it on the train", program.draft!!.getString("text"))
    }

    @Test fun aDraftTheComputerWouldNotHoldStaysAsItIs() = test {
        val phone = phone()
        settled()
        program.refuses["draft"] = "A draft says at most 1 MB."
        phone.writing.type("A very long one")
        settled()
        program.drafted("From the desk")
        settled()
        assertEquals("A very long one", phone.words)
    }

    @Test fun whatAWindowPutBesideTheWordsGoesWithThem() = test {
        val phone = phone()
        val quote = JSONObject().put("from", "src/render.rs, lines 12 to 13").put("text", "let a = 1;").put("code", "rust")
        program.drafted("Why?", quotes = listOf(quote), files = listOf(onComputer("a.png")))
        assertEquals(listOf(1, 1), listOf(phone.writing.quotes.size, phone.writing.kept.size))
        // Typed on, they are told again with the words.
        phone.writing.type("Why this?")
        settled()
        assertEquals(1, program.draft!!.getJSONArray("quotes").length())
        assertEquals(1, program.draft!!.getJSONArray("files").length())
        // Also after the app ended.
        val again = phone(phone.store)
        settled()
        again.writing.send(now = true)
        settled()
        val sent = program.did("send").single()
        assertEquals("> **src/render.rs, lines 12 to 13**\n> ```rust\n> let a = 1;\n> ```\n\nWhy this?", sent.getString("text"))
        assertEquals(listOf("/orbit/a.png"), paths(sent))
        assertTrue(again.writing.empty)
        assertEquals("", program.draft!!.getString("text"))
        assertFalse(program.draft!!.has("files"))
    }

    @Test fun aQuoteIsWrittenAsTheWindowWritesIt() {
        val code = JSONObject().put("from", "src/render.rs:12-13").put("text", "let a = 1;\n```\nlet b = 2;\n").put("code", "rust")
        val words = JSONObject().put("from", "Claude Code's answer").put("text", "One.\n\nTwo\u2029Three")
        assertEquals("> **src/render.rs:12-13**\n> ````rust\n> let a = 1;\n> ```\n> let b = 2;\n> ````\n\n> **Claude Code's answer**\n>\n> One.\n>\n> Two\n> Three\n\nWhy?",
            withQuotes(listOf(code, words), "Why?"))
        assertEquals("> **Claude Code's answer**\n>\n> One.\n>\n> Two\n> Three", withQuotes(listOf(words), ""))
    }

    // Saying it.

    @Test fun messagesGoInTheOrderTheyWereSaidWithTheirFiles() = test {
        val phone = phone()
        phone.writing.files.add(file("log.txt", "one\ntwo\n"))
        phone.writing.type("Here is the log")
        phone.writing.send(now = true)
        phone.writing.type("Fix what it says")
        phone.writing.send(now = true)
        settled()
        assertEquals(listOf("file", "part", "send", "send"), program.did.map { it.getString("do") }.filter { it != "draft" })
        assertEquals(listOf("Here is the log", "Fix what it says"), program.did("send").map { it.getString("text") })
        assertEquals(1, paths(program.did("send")[0]).size)
        assertFalse("its copy goes with it", File(folder.root, "log.txt").exists())
    }

    @Test fun aRefusedMessageKeepsItsWordsAndIsAskedAnewNotAnsweredFromMemory() = test {
        val phone = phone()
        program.refuses["send"] = "a.png is no longer there."
        phone.writing.type("Look at this")
        phone.writing.send(now = true)
        settled()
        val refused = phone.writing.outbox.single()
        assertEquals("a.png is no longer there.", refused.why)
        assertFalse("nothing is on its way", phone.writing.goes || ChatKeep(phone.store, "ada", "9f", folder.root).sends)
        // The same key would be answered as it was.
        program.refuses.clear()
        phone.writing.retry(refused)
        settled()
        assertTrue(phone.writing.outbox.isEmpty())
        assertEquals(2, program.did("send").size)
        assertNotEquals(program.did("send")[0].getString("key"), program.did("send")[1].getString("key"))
    }

    @Test fun aRefusedMessageIsSaidAgainByThePersonAloneAlsoAfterTheAppEnded() = test {
        val phone = phone()
        program.refuses["send"] = "a.png is no longer there."
        phone.writing.type("Look at this")
        phone.writing.files.add(file("b.txt"))
        phone.writing.send(now = true)
        settled()
        val said = program.did("send").size
        program.refuses.clear()
        val again = phone(phone.store)
        settled()
        assertEquals("nobody asked for it", said, program.did("send").size)
        assertEquals("a.png is no longer there.", again.writing.outbox.single().why)
        // Into the field again it stands before what is being written there, with its file.
        again.writing.type("And this")
        again.writing.recall(again.writing.outbox.single())
        assertEquals("Look at this\n\nAnd this", again.words)
        assertEquals("b.txt", again.writing.files.single().name)
        assertTrue(again.writing.outbox.isEmpty() && again.writing.files.single().file.isFile)
        assertTrue(Phone(scope, again.store).writing.outbox.isEmpty())
    }

    @Test fun aCommandTakesOnlyItsOwnWordsAndGivesThemBackWhereItIsRefused() = test {
        val phone = phone()
        phone.writing.type("/compact keep the plan")
        program.slow = true
        phone.writing.give(JSONObject().put("do", "compact").put("words", "keep the plan"))
        assertEquals("", phone.words)
        soon()
        phone.writing.type("Then go on")
        program.refuses["compact"] = "It works on something."
        program.slow = false
        settled()
        assertEquals("/compact keep the plan\n\nThen go on", phone.words)
        assertEquals(listOf("It works on something."), phone.refused)
        // One that takes no words leaves what stands behind it.
        phone.writing.type("/status and then this")
        phone.writing.leaves("/status")
        assertEquals("and then this", phone.words)
    }

    @Test fun wordsAfterACommandGoOnlyOnceTheChatDidIt() = test {
        val phone = phone()
        val plan = JSONObject().put("do", "option").put("id", "mode").put("value", "plan")
        phone.writing.say("Split the module", now = true, first = plan)
        settled()
        assertEquals(listOf("option", "send"), program.did.map { it.getString("do") }.filter { it != "draft" })
        program.refuses["option"] = "It can't change while it works."
        phone.writing.say("Split the other one", now = true, first = plan)
        settled()
        assertEquals("it would have been done, not planned", 1, program.did("send").size)
        assertEquals("It can't change while it works.", phone.writing.outbox.single().why)
        assertEquals("Split the other one", phone.writing.outbox.single().text)
    }

    @Test fun whatIsLeftOfAChatThatIsNoMoreCanStillBeTakenAlong() = test {
        val phone = phone()
        assertNull(phone.writing.closed())
        val id = program.waiting("Run the bench")
        program.lose()
        phone.writing.type("Said and heard by nobody")
        phone.writing.send(now = true)
        phone.writing.type("Half-written")
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench twice")
        assertEquals("Said and heard by nobody\n\nHalf-written\n\nRun the bench twice", phone.writing.closed())
        // Taken up again, the conversation has it here, not sent, and it goes only where the person says so.
        val again = phone(phone.store)
        settled()
        assertEquals("It was not sent.", again.writing.outbox.single().why)
        assertTrue(program.did("send").isEmpty())
        again.writing.retry(again.writing.outbox.single())
        settled()
        assertEquals("Said and heard by nobody", program.did("send").single().getString("text"))
    }

    @Test fun whatWasSaidInAChatThatWasClosedWhileTheAppWasNotOpenIsToldOnce() = test {
        val phone = phone()
        settled()
        program.lose()
        phone.writing.type("In the tunnel")
        phone.writing.send(now = false)
        phone.writing.say("", now = false, kept = listOf(onComputer("frames.png")))
        phone.writing.type("Not said")
        assertTrue(phone.writing.goes)
        assertEquals(listOf("9f"), ChatKeep.said(phone.store, "ada", "first run"))
        assertEquals("a computer that was started anew may only not have it back yet", emptyList<String>(), ChatKeep.said(phone.store, "ada", "second run"))
        assertEquals(emptyList<String>(), ChatKeep.said(phone.store, "ad", "first run"))
        val keep = ChatKeep(phone.store, "ada", "9f", folder.root, "first run")
        assertEquals("In the tunnel\n\nframes.png", keep.stopped("It was not sent."))
        assertNull(keep.stopped("It was not sent."))
        // Taken up again, the conversation has all of it, and nothing goes by itself after that was told.
        val again = phone(phone.store)
        settled()
        assertEquals(listOf("It was not sent.", "It was not sent."), again.writing.outbox.map { it.why })
        assertEquals("Not said", again.words)
        assertTrue(program.did("send").isEmpty())
    }

    @Test fun whatWasSaidGoesAfterTheAppEndedAndOnce() = test {
        val phone = phone()
        settled()
        program.lose()
        phone.writing.type("In the tunnel")
        phone.writing.send(now = false)
        val again = phone(phone.store)
        settled()
        assertEquals(listOf("In the tunnel"), program.did("send").map { it.getString("text") })
        assertTrue(again.writing.outbox.isEmpty())
        assertTrue(ChatKeep.said(phone.store, "ada", "first run").isEmpty())
        assertEquals("", again.words)
        // The answer that never came is not a second message.
        program.slow = true
        again.writing.type("Twice?")
        again.writing.send(now = false)
        soon()
        program.answerNext()
        val third = phone(phone.store)
        program.slow = false
        settled()
        assertEquals(1, program.did("send").count { it.getString("text") == "Twice?" })
        assertEquals("", third.words)
    }

    @Test fun aMessageIsSaidAgainOnceAndWithItsFiles() = test {
        val phone = phone()
        program.set(JSONObject().put("id", "m9").put("kind", "user").put("at", 9).put("text", "What is wrong here?").put("state", "unsure")
            .put("files", org.json.JSONArray(listOf(onComputer("a.png")))))
        val item = phone.item("m9")
        repeat(2) { phone.writing.say(item.text, now = true, kept = item.onComputer(), once = item.id) }
        settled()
        phone.writing.say(item.text, now = true, kept = item.onComputer(), once = item.id)
        settled()
        assertEquals(listOf("/orbit/a.png"), paths(program.did("send").single()))
        assertTrue(phone.writing.said("m9"))
        // What it goes on from once can come again: a plan's next stop.
        phone.writing.over("m9")
        phone.writing.say("continue", now = true, once = "m9")
        settled()
        assertEquals(2, program.did("send").size)
    }

    // A waiting message, changed in the field.

    @Test fun changingAWaitingMessageLeavesWhatWasBeingWritten() = test {
        val phone = phone()
        val first = program.waiting("Run the bench")
        val second = program.waiting("Then tag it", files = listOf(onComputer("a.png")))
        program.waiting("Then rest")
        phone.writing.type("A long half-written")
        phone.writing.files.add(file("notes.txt"))
        settled()
        phone.writing.change(phone.item(second))
        assertEquals("Then tag it", phone.words)
        assertEquals(listOf(0, 1), listOf(phone.writing.files.size, phone.writing.kept.size))
        settled()
        // It is out of the queue meanwhile, and what is on the desk is what was being written, not the message.
        assertEquals(listOf(first), program.queue.take(1))
        assertEquals(2, program.queue.size)
        assertEquals("A long half-written", program.draft!!.getString("text"))
        phone.writing.type("Then tag it and push")
        phone.writing.send(now = true)
        assertEquals("A long half-written", phone.words)
        assertEquals("notes.txt", phone.writing.files.single().name)
        settled()
        assertEquals(listOf("Run the bench", "Then tag it and push", "Then rest"), program.queue.map { program.items.getValue(it).getString("text") })
        assertEquals(listOf("/orbit/a.png"), paths(program.did("send").single()))
        assertNull(phone.writing.editing)
    }

    @Test fun changingCanBeLeftAndTheMessageIsAsItWas() = test {
        val phone = phone()
        program.waiting("Run the bench")
        val second = program.waiting("Then tag it", files = listOf(onComputer("a.png")))
        phone.writing.type("Half-written")
        phone.writing.change(phone.item(second))
        phone.writing.type("Then")
        settled()
        phone.writing.leave()
        assertEquals("Half-written", phone.words)
        settled()
        assertEquals(listOf("Run the bench", "Then tag it"), program.queue.map { program.items.getValue(it).getString("text") })
        assertEquals(listOf("/orbit/a.png"), paths(program.items.getValue(program.queue[1])))
    }

    @Test fun anEmptiedFieldChangesNothingAndTheNextWordsAreNotTheMessage() = test {
        val phone = phone()
        val id = program.waiting("Run the bench")
        phone.writing.change(phone.item(id))
        phone.writing.type("")
        phone.writing.send(now = false)
        settled()
        assertTrue("nothing empty goes", program.did("send").isEmpty() && program.did("edit").isEmpty())
        assertEquals(id, phone.writing.editing!!.item)
        phone.writing.leave()
        settled()
        phone.writing.type("Something new")
        phone.writing.send(now = false)
        settled()
        assertEquals(listOf("Run the bench", "Something new"), program.queue.map { program.items.getValue(it).getString("text") })
    }

    @Test fun aMessageThatWentMeanwhileLeavesWhatItWasChangedToInTheField() = test {
        val phone = phone()
        val id = program.waiting("Run the bench")
        phone.writing.type("Half-written")
        settled()
        program.slow = true
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench twice")
        soon()
        program.goes(id)
        program.slow = false
        settled()
        assertNull(phone.writing.editing)
        assertEquals("Half-written\n\nRun the bench twice", phone.words)
        assertEquals("It is not waiting any more.", phone.writing.problem)
        // Not changed yet, only what stood there before is.
        val second = program.waiting("Then rest")
        program.slow = true
        phone.writing.change(phone.item(second))
        soon()
        program.goes(second)
        program.slow = false
        settled()
        assertEquals("Half-written\n\nRun the bench twice", phone.words)
    }

    @Test fun aChangeSaidBeforeTheMessageWasOutOfTheQueueIsAskedAbout() = test {
        val phone = phone()
        val id = program.waiting("Run the bench")
        program.slow = true
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench twice")
        phone.writing.send(now = false)
        soon()
        program.goes(id)
        program.slow = false
        settled()
        assertTrue("the old one went; the new one waits for the person's word", program.did("send").isEmpty())
        val refused = phone.writing.outbox.single()
        assertEquals("Run the bench twice", refused.text)
        assertEquals("It is not waiting any more.", refused.why)
        phone.writing.retry(refused)
        settled()
        assertEquals(listOf("Run the bench twice"), program.did("send").map { it.getString("text") })
    }

    @Test fun aMessageThatWentAsItWasBeingLeftIsNotThereTwice() = test {
        val phone = phone()
        val id = program.waiting("Run the bench", files = listOf(onComputer("a.png")))
        program.slow = true
        phone.writing.change(phone.item(id))
        phone.writing.leave()
        soon()
        program.goes(id)
        program.slow = false
        settled()
        assertTrue(phone.writing.outbox.isEmpty())
        assertTrue(program.did("send").isEmpty())
    }

    @Test fun oneThatWentLongAgoIsNotTakenForOneThatWasTakenOut() = test {
        val phone = phone()
        val id = program.waiting("Run the bench")
        program.slow = true
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench twice")
        soon()
        // Nobody heard of the change before the app ended; the message went, and much came after it.
        program.lose()
        program.slow = false
        program.goes(id)
        program.longAgo += id
        val again = phone(phone.store)
        settled()
        assertNull(again.writing.editing)
        assertEquals("Run the bench twice", again.words)
        assertEquals("It is not waiting any more.", again.writing.problem)
        assertTrue(program.did("send").isEmpty())
    }

    @Test fun aStoppedAgentDoesNotBeginAgainWithAMessageThatWasLeft() = test {
        val phone = phone()
        val id = program.waiting("Run the bench")
        phone.writing.type("Half-written")
        phone.writing.change(phone.item(id))
        settled()
        assertTrue("it is out of the queue, so nothing is left that would be held", program.queue.isEmpty())
        program.phase = "quiet"
        program.set(JSONObject().put("id", "t1").put("kind", "turn").put("at", 60).put("began", 1).put("end", "stopped"))
        phone.writing.leave()
        settled()
        assertEquals("Half-written", phone.words)
        assertTrue(program.did("send").isEmpty())
        val left = phone.writing.outbox.single()
        assertEquals(listOf("Run the bench", "It was not sent."), listOf(left.text, left.why))
        phone.writing.retry(left)
        settled()
        assertEquals("Run the bench", program.did("send").single().getString("text"))
    }

    @Test fun aMessageSomebodyElseSentIsChangedWhereItWaits() = test {
        val phone = phone()
        val id = program.waiting("Look at the nightly run", by = "Nightly")
        phone.writing.change(phone.item(id))
        settled()
        assertEquals("put back it would be this person's own", listOf(id), program.queue)
        phone.writing.leave()
        settled()
        assertTrue(program.did("drop").isEmpty() && program.did("send").isEmpty() && program.did("edit").isEmpty())
    }

    @Test fun inAPausedQueueAMessageIsChangedWhereItWaits() = test {
        val phone = phone()
        program.held = "Paused since you stopped it."
        program.phase = "quiet"
        val id = program.waiting("Run the bench", files = listOf(onComputer("a.png")))
        phone.writing.type("Half-written")
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench twice")
        settled()
        // A new message would set the queue going.
        assertEquals(listOf(id), program.queue)
        phone.writing.send(now = true)
        assertEquals("Half-written", phone.words)
        settled()
        assertTrue(program.did("send").isEmpty())
        assertEquals("Run the bench twice", program.items.getValue(id).getString("text"))
        assertEquals(listOf("/orbit/a.png"), paths(program.items.getValue(id)))
    }

    @Test fun anOlderChatChangesItWhereItWaitsAndARefusalKeepsTheWords() = test("queue", "steer") {
        val phone = phone()
        val id = program.waiting("Run the bench")
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench twice")
        program.refuses["edit"] = "Write something, at most 1 MB."
        phone.writing.send(now = false)
        settled()
        assertEquals("Run the bench twice", phone.writing.outbox.single().text)
        program.refuses.clear()
        phone.writing.retry(phone.writing.outbox.single())
        settled()
        assertEquals("Run the bench twice", program.items.getValue(id).getString("text"))
        assertFalse("it knows of no files there", program.did("edit").last().has("files"))
        // It goes while its words are being changed: they stay.
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench thrice")
        program.goes(id)
        assertEquals("Run the bench thrice", phone.words)
        assertNull(phone.writing.editing)
    }

    @Test fun changingGoesOnAfterTheAppEnded() = test {
        val phone = phone()
        program.waiting("Run the bench")
        val second = program.waiting("Then tag it", files = listOf(onComputer("a.png")))
        phone.writing.type("Half-written")
        phone.writing.change(phone.item(second))
        phone.writing.type("Then tag it and pu")
        settled()
        val again = phone(phone.store)
        settled()
        assertEquals("Then tag it and pu", again.words)
        assertEquals(second, again.writing.editing!!.item)
        again.writing.type("Then tag it and push")
        again.writing.send(now = false)
        assertEquals("Half-written", again.words)
        // Ended again before anybody answered.
        val third = phone(phone.store)
        settled()
        assertEquals("Half-written", third.words)
        assertEquals(listOf("Run the bench", "Then tag it and push"), program.queue.map { program.items.getValue(it).getString("text") })
    }

    // Over a card.

    @Test fun aRefusedNoGivesTheWordsBackForTheSameCard() = test {
        val phone = phone()
        program.set(approval("a1"))
        phone.writing.type("Use tabs")
        assertEquals("Use tabs", phone.writing.instead)
        program.slow = true
        phone.saysNo()
        assertEquals("", phone.words)
        soon()
        // Written on meanwhile, both are there.
        phone.writing.type("And no semicolons")
        program.refuses["answer"] = "Ada's Mac was first."
        program.slow = false
        settled()
        assertEquals("Use tabs\n\nAnd no semicolons", phone.words)
        assertEquals(listOf("Ada's Mac was first."), phone.refused)
        assertEquals("a1", phone.writing.card)
    }

    @Test fun aNoOnItsWayAsTheAppEndsIsGivenOnceOrIsThereAgain() = test {
        val phone = phone()
        program.set(approval("a1"))
        settled()
        program.lose()
        phone.writing.type("Use tabs")
        phone.saysNo()
        val again = phone(phone.store)
        assertTrue("a1" in again.answering)
        settled()
        assertEquals("Use tabs", program.did("answer").single().getString("words"))
        assertEquals("", again.words)
        assertTrue(again.answering.isEmpty())
        // And words begun under a card are still its no after that.
        program.set(approval("a2"))
        again.writing.type("Not yet")
        val third = phone(phone.store)
        assertEquals("Not yet", third.writing.instead)
    }

    @Test fun wordsForACardOfOneConversationAreNotTheNoToOneOfTheNext() = test {
        val phone = phone()
        program.set(approval("a1"))
        phone.writing.type("Use tabs")
        assertEquals("Use tabs", phone.writing.instead)
        phone.writing.anew()
        assertNull(phone.writing.instead)
        assertEquals("Use tabs", phone.words)
        assertNull(phone(phone.store).writing.card)
    }

    @Test fun wordsWithAFileOrAQuoteAnswerNoCard() = test {
        val phone = phone()
        program.set(approval("a1"))
        phone.writing.type("Like this")
        assertEquals("Like this", phone.writing.instead)
        phone.writing.files.add(file("a.txt"))
        assertNull(phone.writing.instead)
        phone.writing.files.clear()
        val read = CompletableDeferred<ChatFile>()
        phone.writing.take("b.txt", {}) { read.await() }
        assertNull("one is being read for it", phone.writing.instead)
    }

    @Test fun aCommandWrittenUnderACardIsAMessageOfItsOwn() = test {
        val phone = phone()
        program.set(approval("a1"))
        phone.writing.type("/bench the idle one")
        assertNull(phone.writing.instead)
        phone.writing.send(now = false)
        settled()
        assertEquals(listOf("/bench the idle one"), program.did("send").map { it.getString("text") })
        assertEquals("after", program.did("send").single().getString("when"))
        assertTrue(program.did("answer").isEmpty())
        // The card still waits, and what is written under it now is its no.
        phone.writing.type("Not /bench")
        assertEquals("Not /bench", phone.writing.instead)
        phone.writing.type("/etc/hosts stays as it is")
        assertEquals("the name of a file is no command", "/etc/hosts stays as it is", phone.writing.instead)
    }

    @Test fun theFieldSaysThatAMessageWaitsForTheAnswerToACard() = test {
        val phone = phone()
        phone.writing.type("Measure it")
        phone.writing.send(now = false)
        settled()
        assertNull("nothing asks", phone.writing.note)
        phone.writing.type("Keep the old names")
        program.set(approval("a1"))
        phone.writing.send(now = false)
        settled()
        assertEquals(FieldNote.Queued, phone.writing.note)
        // What is written next is no longer that message.
        phone.writing.type("A")
        assertNull(phone.writing.note)
        phone.writing.type("")
        phone.writing.write("And the tests")
        phone.writing.send(now = false)
        settled()
        assertEquals(FieldNote.Queued, phone.writing.note)
        // Answered, the card is not over the field any more.
        program.set(approval("a1").put("state", "answered"))
        assertNull(phone.writing.note)
        // One that was not taken waits for the person, and says so itself.
        program.set(approval("a2"))
        program.refuses["send"] = "The queue is full."
        phone.writing.write("One more")
        phone.writing.send(now = false)
        assertEquals(FieldNote.Queued, phone.writing.note)
        settled()
        assertNull(phone.writing.note)
        assertEquals("The queue is full.", phone.writing.outbox.single().why)
    }

    // Files.

    @Test fun aFileComesToTheMessageItWasChosenFor() = test {
        val phone = phone()
        val id = program.waiting("Run the bench")
        phone.writing.type("With a picture")
        val read = CompletableDeferred<ChatFile>()
        phone.writing.take("shot.jpg", {}) { read.await() }
        assertTrue(phone.writing.waits)
        phone.writing.send(now = true)
        assertEquals("it waits for its file", "With a picture", phone.words)
        // Meanwhile a waiting message is changed: the file is not that one's.
        phone.writing.change(phone.item(id))
        assertFalse(phone.writing.waits)
        read.complete(file("shot.jpg"))
        soon()
        assertTrue(phone.writing.files.isEmpty())
        phone.writing.leave()
        assertEquals("shot.jpg", phone.writing.files.single().name)
        // Kept with the words as the app ends.
        val again = phone(phone.store)
        assertEquals("shot.jpg", again.writing.files.single().name)
        assertEquals("With a picture", again.words)
    }

    @Test fun aFileThatIsReadForAMessageThatWentStaysWithItsWords() = test {
        val phone = phone()
        program.held = "Paused since you stopped it."
        val id = program.waiting("Run the bench")
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench on this")
        val read = CompletableDeferred<ChatFile>()
        phone.writing.take("shot.jpg", {}) { read.await() }
        program.goes(id)
        assertNull(phone.writing.editing)
        assertTrue("the words wait for it as before", phone.writing.waits)
        val shot = file("shot.jpg")
        read.complete(shot)
        soon()
        assertEquals("Run the bench on this", phone.words)
        assertEquals("shot.jpg", phone.writing.files.single().name)
        assertTrue(shot.file.exists())
    }

    @Test fun aFileIsThereThoughACardCameWhileItWasRead() = test {
        val phone = phone()
        phone.writing.type("With a picture")
        val read = CompletableDeferred<ChatFile>()
        phone.writing.take("shot.jpg", {}) { read.await() }
        program.set(approval("a1"))
        soon()
        assertEquals("a1", phone.card?.item?.id)
        read.complete(file("shot.jpg"))
        soon()
        assertEquals("shot.jpg", phone.writing.files.single().name)
        assertEquals("With a picture", phone.words)
    }

    @Test fun aFileThatCannotBeReadIsSaidAndLeavesTheWords() = test {
        val phone = phone()
        phone.writing.type("With a picture")
        var said = false
        phone.writing.take("shot.jpg", { said = true }) { throw java.io.IOException() }
        soon()
        assertTrue(said && phone.writing.reading.isEmpty())
        assertEquals("With a picture", phone.words)
    }

    // A turn taken back.

    @Test fun aMessageGoneBackToStandsBeforeWhatIsBeingWritten() = test {
        val phone = phone()
        phone.writing.type("And the tests")
        phone.writing.rewound("Run the bench", listOf(onComputer("a.png")))
        assertEquals("Run the bench\n\nAnd the tests", phone.words)
        assertEquals(1, phone.writing.kept.size)
        // Taken back, only what was being written is there.
        phone.writing.unwound()
        assertEquals("And the tests", phone.words)
        assertTrue(phone.writing.kept.isEmpty())
        // The same words are not there twice; and changed there, they stay.
        phone.writing.type("")
        phone.writing.rewound("Run the bench", emptyList())
        phone.writing.rewound("Run the bench", emptyList())
        assertEquals("Run the bench", phone.words)
        phone.writing.type("Ran the bench")
        phone.writing.unwound()
        assertEquals("Ran the bench", phone.words)
    }

    // The conversation of a Terminal, begun anew there.

    @Test fun whatWasBeingWrittenGoesOnInTheConversationThatComesNext() = test {
        val store = Store()
        val before = Phone(scope, store, follows = true)
        before.writing.type("Said and heard by nobody")
        before.writing.send(now = true)
        before.writing.say("", now = true, kept = listOf(onComputer("b.png")))
        before.writing.type("Half-written")
        before.writing.files.add(file("a.txt"))
        val next = Phone(scope, Store(), follows = true)
        next.writing.takeFrom(before.writing)
        assertEquals("Said and heard by nobody\n\nHalf-written", next.words)
        assertEquals("a.txt", next.writing.files.single().name)
        assertEquals("b.png", next.writing.kept.single().getString("name"))
        assertEquals("the field says where they are from", FieldNote.Before, next.writing.note)
        assertTrue("in one place, not in two", before.writing.empty && before.writing.outbox.isEmpty() && Phone(scope, store).writing.empty)
        // Never over what is being written there already.
        before.writing.type("Older")
        next.writing.takeFrom(before.writing)
        assertEquals("Said and heard by nobody\n\nHalf-written", next.words)
        assertEquals("Older", before.words)
    }

    private companion object {
        const val PAUSE = 60L
        const val LULL = 400L
    }
}
