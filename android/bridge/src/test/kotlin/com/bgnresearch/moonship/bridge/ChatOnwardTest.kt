package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a chat tells since 0.54, as `docs/chat.md` has it. */
class ChatOnwardTest {
    private lateinit var hear: (ByteArray) -> Unit
    private val asked = ArrayList<JSONObject>()

    private fun chat(set: String = "", state: String = """{"phase":"quiet"}"""): ChatLine {
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            hear = receive
            object : ChatPipe {
                override fun write(bytes: ByteArray): Boolean {
                    bytes.decodeToString().lines().filter { it.isNotBlank() }.map(::JSONObject).filterTo(asked) { it.has("do") }
                    return true
                }
                override fun close() = Unit
            }
        }
        say("""{"hello":1,"version":"0.54.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}""")
        say("""{"n":1,"first":true,"more":false,"set":[$set],"state":$state}""")
        return line
    }

    private fun say(line: String) = hear((line.replace("\n", " ") + "\n").toByteArray())
    private fun answers(answer: String) = say(JSONObject(answer).put("re", asked.last().getString("key")).toString())

    @Test fun aChatTellsWhoWasThereBeforeWhatIsScheduledAndWhereItCompacts() {
        val state = chat(state = """{"phase":"done","had":[{"agent":"codex","name":"Codex"},{"agent":"claude-2"},{"name":"None"}],"context":{"used":100,"of":200000,"compacts":120000},
            "tasks":[{"id":"7","name":"Morning look","when":"Every weekday at 09:00","next":1798441200000,"last":{"at":1798354800000,"end":"failed","why":"Plan limit"}},
            {"id":"8","when":"Once","paused":true,"next":0},{"name":"No id"}]}""").state!!
        assertEquals(listOf(ChatHad("codex", "Codex"), ChatHad("claude-2", "claude-2")), state.had)
        val (one, two) = state.tasks
        assertEquals(ChatTask("7", "Morning look", "Every weekday at 09:00", 1798441200000, paused = false, runs = false, ChatTask.Last(1798354800000, "failed", "Plan limit")), one)
        assertEquals(ChatTask("8", "", "Once", null, paused = true, runs = false, null), two)
        assertEquals(2, state.tasks.size)
        assertEquals(120_000L, state.compacts)
        val old = ChatState(JSONObject("""{"phase":"quiet","context":{"used":1,"of":10,"compacts":10}}"""))
        assertTrue(old.had.isEmpty() && old.tasks.isEmpty())
        assertNull("it compacts where its room ends", old.compacts)
    }

    @Test fun aTurnNamesTheProgramThatStoppedItAndNoPerson() {
        val line = chat("""{"id":"a","kind":"turn","at":1,"end":"stopped","stopper":{"as":"agent","terminal":7}},{"id":"b","kind":"turn","at":2,"stopper":{"as":"agent","name":"Codex"}},
            {"id":"c","kind":"turn","at":3,"stopper":{"as":"person"}},{"id":"d","kind":"turn","at":4}""")
        assertEquals(listOf(ChatStopper(7, null), ChatStopper(null, "Codex"), null, null), line.items.map { it.stopper })
    }

    @Test fun whatPlaysIsReadAndWhatIsNotWholeIsLeftOut() {
        val line = chat("""{"id":"x","kind":"text","at":1,"text":"See the film.","media":[
            {"n":0,"file":"/orbit/out/run.mp4","name":"run.mp4","type":"video/mp4","play":"film","bytes":900000,"ms":4200,"w":640,"h":360,"as":"out/run.mp4"},
            {"n":1,"file":"/orbit/a.wav","type":"audio/wav","play":"sound","bytes":2000,"ms":0},{"n":2,"file":"/orbit/b.wav","type":"audio/wav","play":"smell","bytes":1},
            {"n":3,"file":"/orbit/c.wav","type":"audio/wav","play":"sound","bytes":0}]},
            {"id":"t","kind":"turn","at":2,"ran":{"media":[{"n":4,"file":"/orbit/d.mp3","name":"d.mp3","type":"audio/mpeg","play":"sound","bytes":10}]}}""")
        val (film, sound) = line.item("x")!!.media.also { assertEquals(listOf("x/0", "x/1"), it.map(ChatMedia::id)) }
        assertEquals(ChatMedia("x", 0, "/orbit/out/run.mp4", "run.mp4", "video/mp4", true, 900_000, 4200, 640, 360, "out/run.mp4"), film)
        assertEquals(ChatMedia("x", 1, "/orbit/a.wav", "a.wav", "audio/wav", false, 2000, null, null, null, null), sound)
        assertEquals(listOf("t/4"), line.item("t")!!.ranMedia.map { it.id })
        assertTrue(line.item("t")!!.media.isEmpty() && line.item("x")!!.ranMedia.isEmpty())
    }

    @Test fun aStretchOfItIsAskedForFromAPlace() = runBlocking {
        val line = chat("""{"id":"x","kind":"text","at":1,"text":"Hear it.","media":[{"n":2,"file":"/orbit/a.wav","type":"audio/wav","play":"sound","bytes":9}]}""")
        val part = async { line.media(line.item("x")!!.media.single(), 4, 3) }
        yield()
        assertEquals(listOf("media", "x", 2, 4L, 3), listOf("do", "id", "n", "from", "most").map { asked.last().get(it).let { told -> if (it == "from") (told as Number).toLong() else told } })
        answers("""{"ok":true,"type":"audio/wav","bytes":9,"from":4,"stamp":"s1","data":"AQID"}""")
        part.await().let {
            assertArrayEquals(byteArrayOf(1, 2, 3), it.data)
            assertEquals(Triple(9L, 4L, "s1"), Triple(it.bytes, it.from, it.stamp))
        }
    }

    /** What runs beside the one there ends only after a word of the person's. */
    @Test fun anotherAgentGoesOnAfterItWasAskedWhatEnds() = runBlocking {
        val line = chat()
        val first = async { line.goesOn("codex") }
        yield()
        assertEquals(false, asked.last().has("ends"))
        answers("""{"error":"This would end: 2 sub-agents.","ends":["2 sub-agents"]}""")
        assertEquals(ChatHandOver.Ends(listOf("2 sub-agents")), first.await())
        val second = async { line.goesOn("codex", ends = true) }
        yield()
        assertEquals("codex" to true, asked.last().let { it.getString("to") to it.getBoolean("ends") })
        answers("""{"ok":true,"agent":"codex","name":"Codex","terminal":8}""")
        assertEquals(ChatHandOver.Goes("Codex", 8), second.await())
    }

    @Test fun aRepositoryIsToldWithWhatIsKnownOfIt() = runBlocking {
        val line = chat()
        val told = async { line.repositories() }
        yield()
        answers("""{"ok":true,"repositories":[{"id":"r1","name":"orbit","folder":"/w/orbit","branch":"mend","files":3,"add":10,"del":2,
            "pull":{"number":12,"url":"https://example.com/orbit/pull/12","state":"open"}},{"folder":"/w/notes","pull":{"number":3}},{"name":"Nowhere"}]}""")
        assertEquals(listOf(
            ChatRepository("r1", "orbit", "/w/orbit", "mend", 3, 10, 2, ChatRepository.Pull(12, "https://example.com/orbit/pull/12", "open")),
            ChatRepository("/w/notes", "/w/notes", "/w/notes", null, null, null, null, null)), told.await())
    }

    @Test fun aKeyOfAStartGoesToItsComputerByItsName() = runBlocking {
        val sent = ArrayList<ByteArray>()
        val directory = ProjectDirectory { request ->
            sent += request.frame
            Reply.decode(Writer().apply { tag(18); string("""{"version":1}""") }.data())
        }
        val token = "0a".repeat(16)
        directory.startKeys(token, mapOf("B" to "three", "A" to "one"))
        val (word, of, keys) = Reader(sent.single().copyOfRange(5, sent.single().size)).let { wire -> List(wire.int()) { wire.string() } }
        assertEquals("start-keys" to token, word to of)
        assertEquals("""{"secrets":[{"name":"A","value":"one"},{"name":"B","value":"three"}]}""", JSONObject(keys).let { all ->
            JSONObject().put("secrets", JSONArray(all.getJSONArray("secrets").let { list -> List(list.length()) { n -> list.getJSONObject(n).let { linkedMapOf("name" to it["name"], "value" to it["value"]) } } })).toString()
        })
    }
}
