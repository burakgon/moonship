package com.bgnresearch.moonship

import java.io.File
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What goes beside the choice a question is answered with, where its agent hears it: words, and files, each with the question it was given for. */
class ChatAnswerNotesTest {
    @get:Rule val folder = TemporaryFolder()

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)

    /** One question, or [then] a second one on the same card; [notes]: words and files may stand beside a choice. */
    private fun question(id: String = "q1", then: Boolean = false, many: Boolean = false, notes: Boolean = true): JSONObject {
        fun one(id: String, title: String) = JSONObject().put("id", id).put("title", title).put("own", true).put("many", many)
            .put("choices", JSONArray("""[{"id":"1","name":"The first"},{"id":"2","name":"The second"}]"""))
        return JSONObject().put("id", id).put("kind", "ask").put("at", id.drop(1).toInt()).put("of", "choose").put("title", "Which ring?").put("state", "open")
            .put("questions", JSONArray(listOfNotNull(one("a", "Which ring?"), if (then) one("b", "Which box?") else null))).apply { if (notes) put("notes", true) }
    }

    private fun file(name: String) = File(folder.root, name).apply { writeText(name) }.let { ChatFile(name, "text/plain", it.length(), it) }
    private fun ChatPhone.chooses(name: String) = writing.take(name, {}) { file(name) }
    private fun ChatCase.answer() = program.did("answer").last()
    private fun JSONObject.of(name: String) = optJSONObject(name).lists()
    /** The names of the files it was given, by what the computer called them. */
    private fun ChatCase.sent() = program.did("file").map { it.getString("name") }
    private val ChatPhone.draft get() = asks.draft(asks.card as ChatAsk.Question)

    @Test fun wordsAfterAChoiceStandBesideItWhereItTakesThem() = test {
        val phone = phone()
        program.set(question())
        assertFalse(phone.asks.notes)
        phone.asks.choose("1")
        assertTrue(phone.asks.notes)
        phone.writing.type("a deep one")
        assertEquals(listOf("1"), phone.draft.chosen["a"])
        phone.sends()
        settled()
        assertEquals(mapOf("a" to listOf("1")), answer().of("answers"))
        assertEquals("a deep one", answer().getJSONObject("notes").getString("a"))
        assertFalse(answer().has("files"))
        assertEquals("", phone.words)
        // Without a choice they are the answer, and the second of two is given with what stands beside the first.
        program.set(question("q2", then = true))
        phone.asks.choose("2")
        delay(400)
        phone.asks.back()
        phone.writing.type("not the red one")
        phone.asks.forth()
        phone.writing.type("none of these")
        phone.asks.finish()
        settled()
        assertEquals(mapOf("a" to listOf("2"), "b" to listOf("none of these")), answer().of("answers"))
        assertEquals("""{"a":"not the red one"}""", answer().getJSONObject("notes").toString())
    }

    @Test fun ofSeveralChoicesWordsAreOneMore() = test {
        val phone = phone()
        program.set(question(many = true))
        phone.asks.choose("1")
        assertFalse(phone.asks.notes)
        phone.writing.type("and a string")
        phone.asks.finish()
        settled()
        assertEquals(mapOf("a" to listOf("1", "and a string")), answer().of("answers"))
        assertFalse(answer().has("notes"))
    }

    @Test fun aChoicePressedAgainLeavesTheWordsAsTheAnswer() = test {
        val phone = phone()
        program.set(question())
        phone.asks.choose("1")
        // With nothing beside it there is nothing else the answer could be.
        phone.later += 1_000
        phone.asks.choose("1")
        assertEquals(listOf("1"), phone.draft.chosen["a"])
        phone.writing.type("neither")
        // Twice by one finger is once.
        phone.asks.choose("1")
        assertEquals(listOf("1"), phone.draft.chosen["a"])
        phone.later += 1_000
        phone.asks.choose("1")
        assertNull(phone.draft.chosen["a"])
        phone.asks.finish()
        settled()
        assertEquals(mapOf("a" to listOf("neither")), answer().of("answers"))
        assertFalse(answer().has("notes"))
    }

    @Test fun wordsBesideAChoiceStayWithTheirQuestionThroughTheAppsEnd() = test {
        val before = phone()
        program.set(question(then = true))
        before.asks.choose("1")
        delay(400)
        before.asks.back()
        before.writing.type("a deep one")
        program.lose()
        val phone = phone(before.store)
        assertEquals("a deep one", phone.writing.instead)
        assertEquals(listOf("1"), phone.draft.chosen["a"])
        // Somebody else was first: it was no part of that answer.
        program.over("q1", "answered", JSONObject("""{"by":"MacBook","answers":{"a":["2"],"b":["2"]}}"""))
        settled()
        assertEquals("a deep one", phone.words)
        assertNull(phone.writing.instead)
    }

    @Test fun filesGoWithTheAnswerOfTheirQuestion() = test {
        val phone = phone()
        program.set(question(then = true))
        phone.chooses("ring.jpg")
        soon()
        assertEquals("a file alone is an answer", "", phone.writing.instead)
        assertTrue(phone.asks.answers(phone.asks.card as ChatAsk.Question))
        phone.writing.type("like this")
        phone.sends()
        // The next question has none of it, and has its own.
        assertEquals(1, phone.draft.at)
        assertTrue(phone.writing.clear)
        phone.asks.choose("2")
        phone.chooses("box.png")
        phone.chooses("lid.png")
        soon()
        phone.asks.back()
        assertEquals("like this", phone.words)
        assertEquals(listOf("ring.jpg"), phone.writing.files.map { it.name })
        phone.asks.forth()
        assertEquals("", phone.words)
        assertEquals(listOf("box.png", "lid.png"), phone.writing.files.map { it.name })
        phone.asks.finish()
        settled()
        assertEquals(mapOf("a" to listOf("like this"), "b" to listOf("2")), answer().of("answers"))
        assertEquals(listOf("ring.jpg", "box.png", "lid.png"), sent().sortedByDescending { it.startsWith("ring") })
        val ids = answer().of("files")
        assertEquals(setOf("a", "b"), ids.keys)
        assertEquals(1, ids.getValue("a").size)
        assertEquals(2, ids.getValue("b").size)
        assertTrue(program.did("send").isEmpty())
        assertTrue("they are kept no longer", listOf("ring.jpg", "box.png", "lid.png").none { File(folder.root, it).exists() })
    }

    @Test fun aFileThatComesLateIsWithTheQuestionItWasChosenFor() = test {
        val phone = phone()
        program.set(question(then = true))
        val read = CompletableDeferred<Unit>()
        phone.writing.take("ring.jpg", {}) { read.await(); file("ring.jpg") }
        assertTrue(phone.writing.waits)
        phone.asks.choose("1")
        delay(400)
        assertEquals(1, phone.draft.at)
        read.complete(Unit)
        soon()
        assertTrue(phone.writing.files.isEmpty())
        assertEquals(listOf("ring.jpg"), phone.draft.files["a"]?.map { it.name })
        phone.asks.choose("2")
        phone.asks.finish()
        settled()
        assertEquals(setOf("a"), answer().of("files").keys)
    }

    @Test fun aFileIsAMessageWhereNoAnswerTakesIt() = test {
        val phone = phone()
        program.set(question(notes = false))
        phone.chooses("ring.jpg")
        soon()
        phone.writing.type("look at this")
        assertNull(phone.writing.instead)
        phone.sends()
        settled()
        assertEquals("look at this", program.did("send").single().getString("text"))
        assertTrue(program.did("answer").isEmpty())
        // Nor is one that was there before the question an answer to it, whatever is written after it came.
        program.over("q1")
        phone.later = QuestionKeeper.LINGER
        program.tellState()
        phone.chooses("lid.png")
        soon()
        program.set(question("q2"))
        phone.writing.type("and this")
        assertNull(phone.writing.instead)
    }

    @Test fun aFileTakenOutAgainLeavesNothingForTheQuestion() = test {
        val phone = phone()
        program.set(question())
        phone.chooses("ring.jpg")
        soon()
        phone.writing.remove(phone.writing.files.single())
        assertNull(phone.writing.card)
        assertNull(phone.writing.instead)
        assertFalse(phone.asks.answers(phone.asks.card as ChatAsk.Question))
        // One that could not be read leaves nothing either.
        phone.writing.take("lid.png", {}) { throw java.io.IOException() }
        soon()
        assertNull(phone.writing.card)
    }

    @Test fun anAnswerTakesTenFilesAtMost() = test {
        val phone = phone()
        program.set(question())
        repeat(ChatWriting.ANSWER_FILES) {
            assertTrue(phone.writing.takesMore)
            phone.chooses("$it.png")
        }
        assertFalse(phone.writing.takesMore)
        soon()
        assertFalse(phone.writing.takesMore)
        // A message takes as many as one likes.
        phone.asks.fold(true)
        assertTrue(phone.writing.takesMore)
        // The same one twice says no more to a question than once.
        phone.asks.fold(false)
        phone.writing.remove(phone.writing.files.last())
        val twice = File(folder.root, "again").apply { mkdir() }.let { File(it, "0.png") }.apply { writeText("0.png") }
        phone.writing.take("0.png", {}) { ChatFile("0.png", "text/plain", twice.length(), twice) }
        soon()
        assertEquals(ChatWriting.ANSWER_FILES - 1, phone.writing.files.size)
        assertFalse(twice.exists())
    }

    @Test fun filesOfAQuestionThatWentAreInTheFieldAndGoBackToItWithItsWords() = test {
        val before = phone()
        program.set(question(then = true))
        before.chooses("ring.jpg")
        soon()
        before.sends()
        assertTrue(before.writing.clear)
        program.lose()
        program.items["q1"]!!.put("state", "gone")
        val phone = phone(before.store)
        phone.later = QuestionKeeper.LINGER
        program.tellState()
        settled()
        assertNull(phone.asks.card)
        assertEquals(listOf("ring.jpg"), phone.writing.files.map { it.name })
        assertEquals(FieldNote.Question, phone.writing.note)
        // Asked again it has it back; the field was not touched.
        program.set(question("q2", then = true))
        assertEquals(1, phone.draft.at)
        assertEquals(listOf("ring.jpg"), phone.draft.files["a"]?.map { it.name })
        assertTrue(phone.writing.clear)
    }

    /** The app was ended after the answer went and before that was heard: its photos are no part of the next message. */
    @Test fun filesThatWentWithAnAnswerDoNotComeBack() = test {
        suspend fun answered(by: String, vararg names: String): Pair<ChatPhone, List<ChatFile>> {
            val before = phone()
            program.set(question(then = true))
            for (name in listOf("ring.jpg", "box.jpg")) { before.chooses(name); soon() }
            before.writing.type("like these")
            before.sends()
            val files = before.draft.files.getValue("a")
            program.lose()
            program.items["q1"]!!.put("state", "answered").put("answer", JSONObject().put("by", by).put("answers", JSONObject("""{"a":["like these"],"b":["1"]}"""))
                .put("files", JSONObject().put("a", JSONArray(names.map { JSONObject().put("name", it) }))))
            return phone(before.store).also { settled() } to files
        }
        val (phone, files) = answered("Ada's phone", "ring.jpg", "box.jpg")
        assertTrue(phone.writing.clear)
        assertNull(phone.writing.note)
        assertFalse("nor are they kept", files.any { it.file.exists() })
        program.items.clear()
        val (other) = answered("Ada's phone", "ring.jpg")
        assertEquals("one that did not go with it is there still", listOf("box.jpg"), other.writing.files.map { it.name })
        program.items.clear()
        // By the same names, from somebody else.
        val (third, own) = answered("MacBook", "ring.jpg", "box.jpg")
        assertEquals(listOf("ring.jpg", "box.jpg"), third.writing.files.map { it.name })
        assertTrue(own.all { it.file.isFile })
    }

    @Test fun aRefusedAnswerHasItsFilesAgain() = test {
        val phone = phone()
        program.set(question())
        program.refuses["answer"] = "There is an unsent answer in the Terminal."
        phone.chooses("ring.jpg")
        soon()
        phone.writing.type("like this")
        phone.sends()
        settled()
        assertEquals("like this", phone.words)
        assertEquals(listOf("ring.jpg"), phone.writing.files.map { it.name })
        assertTrue(phone.writing.files.single().file.isFile)
        program.refuses.clear()
        phone.sends()
        settled()
        assertEquals(mapOf("a" to listOf("like this")), answer().of("answers"))
        assertEquals(1, answer().of("files").getValue("a").size)
        assertTrue(phone.writing.clear)
    }

    @Test fun whatWasGivenIsReadWithTheAnswer() = test {
        val phone = phone()
        program.set(question(then = true))
        program.over("q1", "answered", JSONObject("""{"by":"MacBook","answers":{"a":["1"],"b":[]},"notes":{"a":"a deep one"},"files":{"b":[{"name":"box.png","path":"/orbit/box.png"}]}}"""))
        assertEquals(listOf("The first · “a deep one”", "box.png"), decisions(phone.item("q1")).map { it.answer.said })
    }
}
