package com.bgnresearch.moonship.bridge

import java.io.File
import java.util.concurrent.TimeUnit
import kotlin.coroutines.ContinuationInterceptor
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel as Inbox
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The chat's line against a real `moonship chat --play` in a Terminal of a
 * real Keeper, over a real `bridge serve` (CONTRACT §2–3). Set
 * MOONSHIP_TEST_BIN to the absolute path of a build of 0.18 to opt in. */
class ChatLineTest {
    @get:Rule val root = TemporaryFolder(File("/tmp").takeIf { System.getProperty("os.name") == "Mac OS X" })

    private val plays = File("../../crates/moonship/tests/chat/play").canonicalFile

    private class ProcessPipe(val process: Process) : BytePipe {
        override fun read(target: ByteArray, offset: Int, count: Int) =
            process.inputStream.read(target, offset, count).coerceAtLeast(0)
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            process.outputStream.write(bytes, offset, count)
            process.outputStream.flush()
        }
        override fun close() {
            process.outputStream.close()
            process.destroy()
        }
    }

    private inner class Host(val binary: String, val home: File, val dispatcher: CoroutineDispatcher) {
        fun start(vararg arguments: String): Process = ProcessBuilder(binary, *arguments).apply {
            directory(home)
            redirectError(ProcessBuilder.Redirect.INHERIT)
            environment().apply {
                clear()
                put("HOME", home.path)
                put("MOONSHIP_RUNTIME_DIR", File(home, "r").path)
                put("MOONSHIP_SETTINGS", File(home, "config/settings").path)
                put("MOONSHIP_RESTORE", File(home, "state").path)
                put("XDG_CONFIG_HOME", File(home, "config").path)
                put("PATH", "${home.path}/bin:/usr/bin:/bin")
                put("SHELL", "/bin/sh")
                put("LANG", "C.UTF-8")
                put("TERM", "xterm-256color")
            }
        }.start()

        suspend fun connect(): Bridge = Bridge.prepare(ProcessPipe(start("bridge", "serve")), dispatcher = dispatcher).also {
            it.onClosed = { e -> if (e.failure != Failure.Offline) System.err.println("Bridge ended: " + e.stackTraceToString().take(2000)) }
        }

        /** A Terminal playing [script], once the Sidebar names its chat. */
        suspend fun play(bridge: Bridge, script: String): Pair<Int, String> {
            val sidebar = Inbox<Reply>(Inbox.UNLIMITED)
            val watch = bridge.subscribe(Request.sidebar()) { it.onSuccess(sidebar::trySend) }
            val id = (bridge.request(Request.open(listOf(binary, "chat", "--play", File(plays, script).path), home.path)) as Reply.Opened).id
            try {
                while (true) {
                    val chats = (sidebar.receive() as? Reply.Layout)?.sidebar?.chats ?: continue
                    chats[id]?.let { return id to it }
                }
            } finally {
                watch.close()
            }
        }

        fun line(bridge: Bridge, id: Int, by: String = "Test phone", last: Int = 40) = ChatLine(id, "android test", by, last).also { line ->
            line.connect { opening, receive, end -> bridge.chat(id, opening, receive, end) }
        }
    }

    private fun isolated(block: suspend Host.() -> Unit) = runBlocking {
        val binary = System.getenv("MOONSHIP_TEST_BIN").orEmpty()
        assumeTrue(File(binary).isAbsolute && File(binary).canExecute())
        val home = root.newFolder("chat").canonicalFile
        val host = Host(binary, home, coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        try {
            withTimeout(90_000) { host.block() }
        } finally {
            val shutdown = host.start("shutdown")
            if (!shutdown.waitFor(5, TimeUnit.SECONDS)) shutdown.destroy()
        }
        Unit
    }

    private suspend fun until(line: ChatLine, what: String, millis: Long = 30_000, test: () -> Boolean) {
        withTimeout(millis) {
            while (!test()) {
                assertNull("$what: ${line.problem}", line.problem?.takeIf { !line.connected })
                delay(20)
            }
        }
    }

    @Test fun helloGrowthAnswersAndComingBackOverARealBridge() = isolated {
        val first = connect()
        first.start()
        val (id, chat) = play(first, "orbit.jsonl")
        assertTrue(chat.length == 32 && chat.all { it in "0123456789abcdef" })
        val line = line(first, id)
        var resets = 0
        line.onChange = { if (it.reset) resets++ }
        until(line, "the first part") { line.ready }
        val hello = line.hello!!
        assertEquals(chat, hello.chat)
        assertEquals("claude", hello.agent)
        assertEquals("Claude Code", hello.name)
        assertEquals(1, resets)
        // The finished turn of the drawings, whole and in its order.
        until(line, "the first turn") { line.item("i11") != null }
        val ids = line.items.map { it.id }
        assertEquals(ids.indexOf("i1") + 1, ids.indexOf("i2"))
        assertTrue(line.items.zipWithNext().all { (a, b) -> a.at <= b.at })
        assertEquals("Opus 5.5", line.state!!.option("model")!!.shown)

        // Text that streamed is what its last set says.
        until(line, "streamed words") { line.item("i16")?.open == false }
        assertEquals("📏 I’ll measure the frames a hidden pane draws, then compare both builds.", line.item("i16")!!.text)

        // The play holds at the approval until it is answered.
        until(line, "the approval") { line.state?.asks == listOf("i22") }
        assertEquals("cargo bench idle_frames -- --save-baseline hidden", line.item("i22")!!.json.getString("code"))
        val n = line.n

        // A lost connection: the next Bridge brings only what changed since.
        first.close()
        until(line, "the end of the first connection") { !line.connected }
        val second = connect()
        second.start()
        line.connect { opening, receive, end -> second.chat(id, opening, receive, end) }
        until(line, "coming back") { line.ready }
        assertEquals("the same epoch drops nothing", 1, resets)
        assertTrue(line.n >= n)
        assertNotNull(line.item("i1"))

        // The first answer counts; the second is told whose it was.
        val other = line(second, id, by = "MacBook")
        until(other, "a second client") { other.ready }
        line.answer("i22", "allow")
        val refused = runCatching { other.answer("i22", "deny") }.exceptionOrNull()
        assertTrue("$refused", refused is ChatRefusal && "Test phone" in refused.message!!)
        until(line, "the card answered") { line.item("i22")?.state == "answered" }
        assertEquals("Test phone", line.item("i22")!!.json.getJSONObject("answer").getString("by"))

        // The question: answers by question, then the turn ends in the limit.
        until(line, "the question") { line.state?.asks == listOf("i24") }
        line.answer("i24", mapOf("q1" to listOf("keep"), "q2" to listOf("tabs", "min")))
        until(line, "the limit") { line.state?.limitName == "5-hour limit" }
        assertEquals("warn", line.item("i26")!!.json.getString("tone"))
        // The end is told after the limit, in words of its own.
        until(line, "the end of the turn") { line.items.last { it.kind == "turn" }.json.has("end") }
        assertEquals("failed", line.items.last { it.kind == "turn" }.json.getString("end"))
        other.close()
        second.close()
    }

    @Test fun aKeyGoesOnceThroughALostConnectionAndARefusalIsWords() = isolated {
        val scope = kotlinx.coroutines.CoroutineScope(dispatcher)
        val bridge = connect()
        bridge.start()
        val (id, _) = play(bridge, "orbit.jsonl")
        val line = line(bridge, id)
        until(line, "ready") { line.ready }
        // Said, the connection lost before its answer: the same key goes again and counts once.
        // Said at once, the stream closed behind it: whether it arrived is not known.
        val sending = scope.async(start = kotlinx.coroutines.CoroutineStart.UNDISPATCHED) {
            line.send("Then write it into the changelog too", now = false, key = "train-1")
        }
        line.close()
        assertEquals(1, line.pending.size)
        val again = connect()
        again.start()
        line.connect { opening, receive, end -> again.chat(id, opening, receive, end) }
        sending.await()
        until(line, "the message") { line.items.any { it.kind == "user" && it.text == "Then write it into the changelog too" } }
        assertEquals(1, line.items.count { it.kind == "user" && it.text == "Then write it into the changelog too" })
        assertTrue(line.pending.isEmpty())
        // The same key once more does nothing twice.
        line.send("Then write it into the changelog too", now = false, key = "train-1")
        delay(300)
        assertEquals(1, line.items.count { it.kind == "user" && it.text == "Then write it into the changelog too" })

        // A Terminal without a chat says so in words.
        val plain = (again.request(Request.open(listOf("cat"), home.path)) as Reply.Opened).id
        val none = line(again, plain)
        withTimeout(10_000) { while (none.connected) delay(20) }
        assertTrue("${none.refused}", none.refused?.contains("holds no chat") == true)
        again.close()
    }

    @Test fun threeThousandItemsComeInPagesInTheirOrder() = isolated {
        val bridge = connect()
        bridge.start()
        val (id, _) = play(bridge, "long.jsonl")
        // Once the play has told its last item, a fresh client gets the last 40.
        val first = line(bridge, id)
        until(first, "the whole play") { first.item("i3000") != null }
        first.close()
        val line = line(bridge, id, last = 40)
        until(line, "ready") { line.ready }
        // About as many, and back to where the turn begins that they end in.
        assertTrue("${line.items.size} items", line.items.size in 40..80)
        val newest = line.items.last().id
        var pages = 0
        while (line.older(200)) pages++
        // Each of them goes back to where a turn begins, too.
        assertTrue("$pages pages", pages >= 5)
        // Finished turns come folded, with how many steps they have: opened one after the other everything is here.
        val folded = line.left.keys.toList()
        assertTrue(folded.isNotEmpty())
        for (turn in folded) line.wholeTurn(turn)
        assertTrue("${line.left}", line.left.isEmpty())
        assertTrue("${line.items.size} items", line.items.size >= 3000)
        assertEquals(newest, line.items.last().id)
        assertTrue(line.items.zipWithNext().all { (a, b) -> a.at <= b.at })
        assertEquals(line.items.size, line.items.map { it.id }.toSet().size)
        // A step's output cut on the wire comes whole when asked.
        line.items.firstOrNull { it.json.optInt("cut") > 0 }?.let { cut ->
            val whole = line.whole(cut.id)
            assertTrue(whole.out.length > cut.out.length)
        }
        bridge.close()
    }
}

/** Lines the play says, parsed as the client does: unit-level checks of growth. */
class ChatGrowthTest {
    private class Loop : ChatPipe {
        val said = mutableListOf<JSONObject>()
        override fun write(bytes: ByteArray): Boolean {
            bytes.decodeToString().lines().filter(String::isNotBlank).mapTo(said, ::JSONObject)
            return true
        }
        override fun close() {}
    }

    @Test fun whatIsAskedOfAConversationInItsTerminalNamesItAlsoWhenItGoesAgain() = runBlocking<Unit> {
        val loop = Loop()
        val line = ChatLine(4, "test", "phone", meant = "s1")
        val asked = launch(start = CoroutineStart.UNDISPATCHED) { line.send("Go on", key = "k1") }
        line.connect { opening, _, _ -> loop.write(opening); loop }
        line.connect { opening, _, _ -> loop.write(opening); loop }
        val said = loop.said.filter { it.optString("do") == "send" }
        assertEquals(listOf("s1", "s1"), said.map { it.getString("for") })
        asked.cancel()
        val own = Loop()
        val chat = ChatLine(4, "test", "phone")
        chat.connect { opening, _, _ -> own.write(opening); own }
        val stop = launch(start = CoroutineStart.UNDISPATCHED) { chat.stop() }
        assertFalse(own.said.last().has("for"))
        stop.cancel()
    }

    /** What its agent does now and how far it is with its list, and by how much its computer's clock is ahead of this one; none of it from a program that does not
     * tell it. */
    @Test fun whatTheAgentDoesNowAndTheClockItIsToldByAreRead() {
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone", meant = "s1")
        line.connect { _, got, _ -> receive = got; Loop() }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"pi","name":"Pi","folder":"/f","clock":${System.currentTimeMillis() + 90_000}}""",
            """{"n":1,"state":{"phase":"working","now":{"text":"Waiting for 3 agents","since":1797000000000,"item":"i3","agents":3}}}""")
        assertTrue(line.hello!!.ahead!! in 85_000L..90_000L)
        assertEquals(listOf("Waiting for 3 agents", 1_797_000_000_000L, "i3", 3), line.state!!.now!!.run { listOf(text, since, item, agents) })
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"pi","name":"Pi","folder":"/f","clock":${System.currentTimeMillis()}}""", """{"n":2,"state":{"phase":"quiet"}}""")
        assertEquals(0L, line.hello!!.ahead)
        assertNull(line.state!!.now)
        assertEquals(listOf(false, false), line.hello!!.run { listOf(tellsNow, tellsTodos) })
        assertEquals(listOf(null, null), line.state!!.run { listOf(todos, compacting) })
        say("""{"hello":1,"version":"0.49.1","chat":"c","epoch":"e1","agent":"pi","name":"Pi","folder":"/f"}""", """{"n":3,"state":{"phase":"working",
            "now":{"text":"Claude is overloaded, retrying (3 of 10)","until":1797000012000},"todos":{"item":"p1","done":2,"of":5,"at":2,"text":"Building the missing screens"}}}""".replace("\n", ""))
        assertNull(line.hello!!.ahead)
        assertEquals(listOf(true, true), line.hello!!.run { listOf(tellsNow, tellsTodos) })
        assertEquals(1_797_000_012_000L, line.state!!.now!!.until)
        assertEquals(listOf("p1", 2, 5, 2, "Building the missing screens"), line.state!!.todos!!.run { listOf(item, done, of, at, text) })
        say("""{"n":4,"state":{"phase":"compacting","compacting":1797000000000,"todos":{"item":"p1","done":5,"of":5}}}""")
        assertEquals(1_797_000_000_000L, line.state!!.compacting)
        assertEquals(listOf(5, null, ""), line.state!!.todos!!.run { listOf(done, at, text) })
        say("""{"n":5,"state":{"phase":"quiet","todos":{"item":"p1","done":0,"of":0}}}""")
        assertNull(line.state!!.todos)
    }

    /** Why its program cannot go back, what it is had to show, and what helps beside a refusal; rubbish in their place is none of it. */
    @Test fun whatAChatInItsTerminalTellsOfGoingBackIsRead() = runBlocking<Unit> {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone", meant = "s1")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"pi","name":"Pi","folder":"/f","git":false}""",
            """{"n":1,"state":{"phase":"quiet","can":["back"],"going":"back","back":{"why":"Going back in Pi needs Moonship's extension.","offer":"set-up","file":"~/x.js"}}}""")
        assertEquals(false, line.hello!!.git)
        assertEquals("back", line.state!!.going)
        assertEquals(listOf("Going back in Pi needs Moonship's extension.", "set-up", "~/x.js"), line.state!!.back!!.run { listOf(why, offer, file) })
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"pi","name":"Pi","folder":"/f","git":"no"}""",
            """{"n":2,"state":{"phase":"quiet","can":["back"],"going":null,"back":{"offer":"set-up"}}}""")
        assertNull(line.hello!!.git)
        assertNull(line.state!!.going)
        assertNull(line.state!!.back)
        var why: ChatRefusal? = null
        val asked = launch(start = CoroutineStart.UNDISPATCHED) { try { line.control("set-up") } catch (refused: ChatRefusal) { why = refused } }
        val request = loop.said.last { it.has("do") }
        assertEquals("set-up", request.getString("do"))
        say("""{"re":"${request.getString("key")}","error":"There is unsent text in the Terminal's own prompt.","offer":"terminal"}""")
        asked.join()
        assertEquals("terminal", why!!.offer)
        assertEquals(why, line.refusal)
        // The Terminal shows another one, by a chat's own word: what is asked from here on is meant for that.
        line.meant = "s2"
        val next = launch(start = CoroutineStart.UNDISPATCHED) { line.stop() }
        assertEquals("s2", loop.said.last().getString("for"))
        next.cancel()
    }

    /** What a chat says of a folder that is still to come: what waits for whose files, the repository that was brought, and the question whether it is trusted. */
    @Test fun whatAChatTellsOfAFolderThatIsBroughtForItIsRead() {
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        line.connect { _, got, _ -> receive = got; Loop() }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"claude","name":"Claude Code","folder":"/f"}""",
            """{"n":1,"set":[{"id":"u1","kind":"user","at":1,"state":"waiting","text":"Look","awaits":[{"name":"photo.jpg","from":"iPhone"},{"name":"","from":"iPhone"}]},""" +
                """{"id":"n1","kind":"note","at":2,"of":"clone","text":"Cloned charmbracelet/gum to ~/gum","clone":{"address":"github.com/charmbracelet/gum","folder":"/home/ada/gum"}},""" +
                """{"id":"n2","kind":"note","at":3,"of":"clone","text":"Cloned"},""" +
                """{"id":"n3","kind":"note","at":3,"of":"place","text":"In ~, without a project","place":{"folder":"/home/ada"}},""" +
                """{"id":"t1","kind":"ask","at":4,"state":"open","title":"Do you trust this folder?","folder":"/home/ada/gum","address":"github.com/charmbracelet/gum","private":[{"path":".env","size":812}],"from":"Studio","root":"/home/ada/Developer/gum"},""" +
                """{"id":"t2","kind":"ask","at":5,"state":"open","title":"Run this?"},{"id":"t3","kind":"ask","at":6,"state":"open","folder":"/home/ada/photo-names","made":true}]}""",
            """{"n":2,"state":{"phase":"quiet","held":"clone","then":"terminal","queue":["u1"]}}""")
        assertEquals(listOf(BeginOrder.Awaited("photo.jpg", "iPhone")), line.item("u1")!!.awaits)
        assertEquals("/home/ada/gum" to "github.com/charmbracelet/gum", line.item("n1")!!.cloned!!.let { it.folder to it.address })
        assertNull(line.item("n2")!!.cloned)
        assertEquals("only what was made for it, or where it is, says nothing yet", listOf("n3"), listOf("u1", "n1", "n2", "n3", "t1").filter { line.item(it)!!.tellsPlace })
        line.item("t1")!!.trust!!.run {
            assertEquals(listOf("", "/home/ada/gum", "github.com/charmbracelet/gum", false, "Studio", "/home/ada/Developer/gum"), listOf(computer, folder, address, made, from, root))
            assertEquals(listOf(SecretFile(".env", 812)), lacks)
        }
        assertNull(line.item("t2")!!.trust)
        assertTrue(line.item("t3")!!.trust!!.run { made && lacks.isEmpty() && address.isEmpty() })
        assertTrue(line.state!!.standsIn)
        // What comes by itself is no reason to be read; what a person has to end is.
        assertNull(line.state!!.stands)
        say("""{"n":3,"state":{"phase":"quiet","held":"Paused since you stopped it."}}""")
        assertEquals("Paused since you stopped it." to false, line.state!!.stands to line.state!!.standsIn)
    }

    @Test fun whatStoodInTheFieldAndWhatNobodyWaitsForAreNotSaidAgain() = runBlocking<Unit> {
        val loop = Loop()
        val line = ChatLine(4, "test", "phone")
        line.connect { opening, _, _ -> loop.write(opening); loop }
        var why: LinkException? = null
        val draft = launch(start = CoroutineStart.UNDISPATCHED) { try { line.draft("Half") } catch (lost: LinkException) { why = lost } }
        val left = launch(start = CoroutineStart.UNDISPATCHED) { line.rewind("u1", files = true) }
        val said = launch(start = CoroutineStart.UNDISPATCHED) { line.send("Go on", key = "k1") }
        assertEquals(listOf("draft", "rewind", "send"), line.pending.map { it.getString("do") })
        left.cancel()
        left.join()
        line.close()
        draft.join()
        assertEquals(Failure.Offline, why?.failure)
        loop.said.clear()
        line.connect { opening, _, _ -> loop.write(opening); loop }
        assertEquals(listOf("send"), loop.said.filter { it.has("do") }.map { it.getString("do") })
        said.cancel()
    }

    /** A button is pressed about the conversation as one sees it: minutes later, on the next connection, that has gone on, or is another one. */
    @Test fun whatIsPressedIsDoneOverThisConnectionOrNotAtAll() = runBlocking<Unit> {
        val loop = Loop()
        val line = ChatLine(4, "test", "phone")
        val presses = listOf<suspend () -> Unit>({ line.option("mode", "full") }, { line.act("n1", "continue") }, { line.control("clear") }, { line.compact() }, { line.go() },
            { line.move("q1", 0) }, { line.goOn("reset") }, { line.mcp("linear", "off") }, { line.stop() }, { line.stopShell() }, { line.take("Look again") })
        var lost = 0
        fun press() = presses.map { does -> launch(start = CoroutineStart.UNDISPATCHED) { try { does() } catch (why: LinkException) { if (why.failure == Failure.Offline) lost++ } } }
        // There is none: nobody hears it, and nothing waits.
        press().forEach { it.join() }
        assertEquals(presses.size to 0, lost to line.pending.size)
        assertEquals(Failure.Offline, (runCatching { line.undo() }.exceptionOrNull() as LinkException).failure)
        // It is lost before any of them is answered.
        line.connect { opening, _, _ -> loop.write(opening); loop }
        val asked = press()
        assertEquals(listOf("option", "act", "clear", "compact", "go", "move", "go-on", "mcp", "stop", "shell", "take"), loop.said.filter { it.has("do") }.map { it.getString("do") })
        val others = listOf<suspend () -> Unit>({ line.act("asleep", "wake") }, { line.undo() }).map { launch(start = CoroutineStart.UNDISPATCHED) { it() } }
        val undo = loop.said.last { it.optString("do") == "undo" }.getString("key")
        line.close()
        asked.forEach { it.join() }
        assertEquals(2 * presses.size, lost)
        loop.said.clear()
        line.connect { opening, _, _ -> loop.write(opening); loop }
        // A sleeping agent is woken all the same, and what was undone is asked for by its key: the chat may have done it.
        assertEquals(listOf("act wake", "undo "), loop.said.filter { it.has("do") }.map { it.getString("do") + " " + it.optString("action") })
        assertEquals(undo, loop.said.last { it.has("do") }.getString("key"))
        others.forEach { it.cancel() }
    }

    @Test fun aChatThatWasOnceRefusedIsLostLikeAnyOtherAfterwards() {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        var end: (LinkException) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        fun connect() = line.connect { _, got, ended -> receive = got; end = ended; loop }
        connect()
        receive("{\"error\":\"Terminal 4 holds no chat.\"}\n".encodeToByteArray())
        end(LinkException(Failure.Offline))
        assertEquals("Terminal 4 holds no chat.", line.refused)
        connect()
        assertNull(line.refused)
        end(LinkException(Failure.Offline))
        assertNull(line.refused)
        assertEquals(Failure.Offline, line.problem?.failure)
    }

    /** Items [from] to [to] of a conversation in one turn, which is its first item. */
    private fun part(from: Int, to: Int) = (from..to).joinToString(",") { k ->
        if (k == 1) """{"id":"i1","kind":"turn","at":1,"began":5}""" else """{"id":"i$k","kind":"step","at":$k,"verb":"run","state":"done","turn":"i1"}"""
    }

    @Test fun aPageIsAskedForFromThePartHeldWithoutAGapWhateverOlderCame() = runBlocking<Unit> {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        fun connect() = line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        val hello = """{"hello":1,"chat":"c","epoch":"e1","agent":"claude","name":"Claude Code","folder":"/f"}"""
        connect()
        assertTrue("it asks for the turns the last items came in", loop.said.single().getBoolean("around"))
        // The last ones, the turn they came in, and a question from before.
        say(hello, """{"n":8,"set":[${part(1, 1)},{"id":"i9","kind":"ask","at":9,"state":"open","turn":"i1"},${part(961, 1000)}]}""")
        assertNull("no part is here whole yet", line.floor)
        say("""{"n":9,"ready":true}""")
        assertEquals(listOf("i961", true, 42), listOf(line.first?.id, line.more, line.items.size))
        assertTrue(!line.follows(line.item("i1")!!) && line.follows(line.item("i961")!!))
        // Told anew the turn and the question are held, and the part begins where it began.
        say("""{"n":10,"set":[{"id":"i1","kind":"turn","at":1,"began":5,"files":3}]}""", """{"n":11,"set":[{"id":"i9","kind":"ask","at":9,"state":"answered","turn":"i1"}]}""")
        assertEquals(listOf("i961", 3, "answered"), listOf(line.first?.id, line.item("i1")!!.json.getInt("files"), line.item("i9")!!.state))
        // One from between that nothing here lies in comes with its page; what waits or goes on is held at once.
        say("""{"n":12,"set":[${part(500, 500)}]}""")
        assertNull(line.item("i500"))
        assertEquals(12, line.n)
        say("""{"n":13,"set":[{"id":"i600","kind":"user","at":600,"state":"waiting"},{"id":"i601","kind":"step","at":601,"state":"doing","turn":"i1"}]}""")
        assertEquals(listOf("i1", "i9", "i600", "i601", "i961"), line.items.take(5).map { it.id })
        assertEquals("i961", line.first?.id)
        fun page() = loop.said.last { it.optString("do") == "page" }
        fun answer(items: String, more: Boolean) = say("""{"re":"${page().getString("key")}","ok":true,"items":[$items],"more":$more}""")
        launch(start = CoroutineStart.UNDISPATCHED) { assertTrue(line.older(60)) }.also { answer(part(901, 960), true) }.join()
        assertEquals("i961", page().getString("before"))
        assertEquals(listOf("i901", 104), listOf(line.first?.id, line.items.size))
        // A connection that comes back brings what changed, and the part begins where it did.
        connect()
        say(hello, """{"n":14,"set":[${part(1, 1)},${part(1001, 1050)}]}""", """{"n":14,"ready":true}""")
        assertEquals(listOf("i901", true), listOf(line.first?.id, line.more))
        launch(start = CoroutineStart.UNDISPATCHED) { assertTrue(!line.older(200)) }.also { answer(part(1, 900), false) }.join()
        assertEquals("i901", page().getString("before"))
        assertEquals(listOf("i1", false, 1050), listOf(line.first?.id, line.more, line.items.size))
        assertTrue(line.follows(line.item("i1")!!) && line.items.zipWithNext().all { (a, b) -> a.at < b.at })
        // With nothing left before it what is put in at the very front is held.
        say("""{"n":15,"set":[{"id":"i1-task","kind":"note","at":0.5}]}""")
        assertEquals(listOf("i1-task", "i1-task"), listOf(line.items.first().id, line.first?.id))
        // Another epoch has a first part of its own: of fewer items than were asked for there are no others.
        connect()
        say(hello.replace("e1", "e2"))
        assertEquals(listOf(null, true), listOf(line.floor, line.more))
        say("""{"n":1,"set":[${part(1, 39)}]}""", """{"n":1,"ready":true}""")
        assertEquals(listOf("i1", false), listOf(line.first?.id, line.more))
        // An older computer leaves the turn out of it: told anew it is held, as what is here lies in it.
        connect()
        say(hello.replace("e1", "e3"), """{"n":1,"set":[${part(961, 1000)}]}""", """{"n":1,"ready":true}""", """{"n":2,"set":[${part(1, 1)}]}""")
        assertEquals(listOf("i1", "i961"), listOf(line.items.first().id, line.first?.id))
    }

    @Test fun aTurnToldFoldedLacksItsStepsUntilAllOfThemCame() = runBlocking<Unit> {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        assertTrue("it asks for finished turns folded", loop.said.single().getBoolean("folded"))
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        fun turn(id: String, at: Int) = """{"id":"$id","kind":"turn","at":$at,"end":"done"}"""
        fun text(at: Int, turn: String) = """{"id":"w$at","kind":"text","at":$at,"turn":"$turn","text":"Done."}"""
        fun step(at: Int, turn: String) = """{"id":"s$at","kind":"step","at":$at,"turn":"$turn","verb":"run","state":"done"}"""
        fun page() = loop.said.last { it.optString("do") == "page" }
        fun answer(more: Boolean, vararg items: String, part: String = "") =
            say("""{"re":"${page().getString("key")}","ok":true,"items":[${items.joinToString(",")}],"more":$more$part}""")
        say("""{"hello":1,"epoch":"e1","part":{"from":7,"more":true,"left":{"t2":3}}}""", """{"n":9,"set":[${turn("t2", 7)},${text(11, "t2")}]}""", """{"n":9,"ready":true}""")
        assertEquals(listOf(true, true, mapOf("t2" to 3), "t2"), listOf(line.more, line.lacks(line.item("t2")!!), line.left, line.first?.id))
        // A page brings the turn before it, folded as well.
        launch(start = CoroutineStart.UNDISPATCHED) { assertFalse(line.older(60)) }
            .also { answer(false, turn("t1", 1), text(5, "t1"), part = ""","part":{"from":1,"more":false,"left":{"t1":3}}""") }.join()
        assertEquals(listOf("t2", true), listOf(page().getString("before"), page().getBoolean("folded")))
        assertEquals(listOf(mapOf("t1" to 3, "t2" to 3), false, 4), listOf(line.left, line.more, line.items.size))
        // It is whole with the last of the answers, its latest part first.
        val whole = launch(start = CoroutineStart.UNDISPATCHED) { line.wholeTurn("t2") }
        assertEquals(listOf("t2", false), listOf(page().getString("turn"), page().has("before")))
        answer(true, step(10, "t2"), text(11, "t2"))
        yield()
        assertEquals(listOf("s10", true, 4), listOf(page().getString("before"), line.lacks(line.item("t2")!!), line.items.size))
        answer(false, turn("t2", 7), step(8, "t2"), step(9, "t2"))
        whole.join()
        assertFalse(line.lacks(line.item("t2")!!))
        assertEquals(listOf(1, 5, 7, 8, 9, 10, 11), line.items.map { it.at.toInt() })
        // One that runs, and began before what is told of it, stands over that; ended, its beginning is asked for.
        say("""{"hello":1,"epoch":"e2","part":{"from":30,"more":true,"left":{}}}""", """{"n":3,"set":[{"id":"t3","kind":"turn","at":20},${step(30, "t3")}]}""", """{"n":3,"ready":true}""")
        assertEquals(listOf("t3", "s30"), line.items.map { it.id })
        assertEquals(listOf("s30", false), listOf(line.first?.id, line.lacks(line.item("t3")!!)))
        say("""{"n":4,"set":[${turn("t3", 20)}]}""")
        assertEquals(listOf(true, null), listOf(line.lacks(line.item("t3")!!), line.left["t3"]))
        launch(start = CoroutineStart.UNDISPATCHED) { line.wholeTurn("t3") }.also { answer(false, turn("t3", 20), step(21, "t3"), step(30, "t3")) }.join()
        assertEquals(listOf(false, "t3"), listOf(line.lacks(line.item("t3")!!), line.first?.id))
    }

    @Test fun aPageAskedForInAnEpochBeforeMovesNothingAndIsAskedForOnceMore() = runBlocking<Unit> {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        fun connect() = line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        fun first(epoch: String, from: Int, to: Int) =
            say("""{"hello":1,"chat":"c","epoch":"$epoch"}""", """{"n":2,"set":[${part(from, to)}]}""", """{"n":2,"ready":true}""")
        connect()
        first("e1", 101, 140)
        val page = launch(start = CoroutineStart.UNDISPATCHED) { line.older(60) }
        val asked = loop.said.last { it.optString("do") == "page" }.getString("key")
        // The program behind it began anew before it answered, and the page is asked for again: up to where the part began then.
        connect()
        first("e2", 961, 1000)
        assertEquals(2, loop.said.count { it.optString("key") == asked })
        say("""{"re":"$asked","ok":true,"items":[${part(41, 100)}],"more":true}""")
        yield()
        assertEquals(listOf("i961", true, 40), listOf(line.first?.id, line.more, line.items.size))
        fun again(items: String) = loop.said.last { it.optString("do") == "page" }.let {
            assertEquals("i961", it.getString("before"))
            say("""{"re":"${it.getString("key")}","ok":true,"items":[$items],"more":true}""")
        }
        again(part(901, 960))
        page.join()
        assertEquals(listOf("i901", 100), listOf(line.first?.id, line.items.size))
        // Or the program knows nothing any more of where the part began.
        val refused = launch(start = CoroutineStart.UNDISPATCHED) { line.older(60) }
        connect()
        first("e3", 961, 1000)
        say("""{"re":"${loop.said.last { it.optString("do") == "page" }.getString("key")}","error":"There is no such item."}""")
        yield()
        again(part(921, 960))
        refused.join()
        assertEquals(listOf("i921", 80), listOf(line.first?.id, line.items.size))
    }

    @Test fun whatGrowsFarBeforeIsAskedForOnceAndHeldWhereItGoesOn() {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        fun asked(id: String) = loop.said.filter { it.optString("do") == "item" && it.optString("id") == id }
        say("""{"hello":1,"chat":"c","epoch":"e1"}""", """{"n":2,"set":[${part(961, 1000)}]}""", """{"n":2,"ready":true}""")
        // What a sub-agent writes there comes with its page.
        say("""{"n":3,"grow":{"id":"i500","from":3,"text":"more"}}""")
        say("""{"re":"${asked("i500").single().getString("key")}","ok":true,"item":{"id":"i500","kind":"text","at":500,"text":"So more","in":"i400"}}""")
        say("""{"n":4,"grow":{"id":"i500","from":7,"text":"!"}}""")
        assertNull(line.item("i500"))
        assertEquals("i961", line.items.first().id)
        assertEquals(1, asked("i500").size)
        // A server that was started there still runs: it is told of over the composer.
        say("""{"n":5,"grow":{"id":"i600","from":3,"out":"up"}}""")
        say("""{"re":"${asked("i600").single().getString("key")}","ok":true,"item":{"id":"i600","kind":"step","at":600,"state":"doing","background":true,"out":"It is up"}}""")
        say("""{"n":6,"grow":{"id":"i600","from":8,"out":"!"}}""")
        assertEquals("It is up!", line.item("i600")!!.out)
        assertEquals("i961", line.first?.id)
    }

    @Test fun growthThatDoesNotFitAsksForTheItemWholeAndAnotherEpochDropsAll() {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"claude","name":"Claude Code","folder":"/f"}""",
            """{"n":3,"set":[{"id":"i1","kind":"text","at":1.0,"text":"Héllo 👋","open":true}]}""",
            """{"ready":true,"n":3}""")
        // "Héllo 👋" is 8 UTF-16 units: the emoji counts two.
        say("""{"n":4,"grow":{"id":"i1","from":8,"text":" there"}}""")
        assertEquals("Héllo 👋 there", line.item("i1")!!.text)
        // A piece that doesn't follow on asks for the item whole, once.
        say("""{"n":5,"grow":{"id":"i1","from":99,"text":"lost"}}""", """{"n":6,"grow":{"id":"i1","from":120,"text":"lost"}}""")
        assertEquals("Héllo 👋 there", line.item("i1")!!.text)
        val asked = loop.said.filter { it.optString("do") == "item" }
        assertEquals(1, asked.size)
        say("""{"re":"${asked.single().getString("key")}","ok":true,"item":{"id":"i1","kind":"text","at":1.0,"text":"Whole now"}}""")
        assertEquals("Whole now", line.item("i1")!!.text)
        assertEquals(6, line.n)
        // A hello in another epoch: nothing held counts.
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        val hello = loop.said.last { it.has("hello") }
        assertEquals("e1", hello.getJSONObject("since").getString("epoch"))
        assertEquals(6, hello.getJSONObject("since").getLong("n"))
        say("""{"hello":1,"chat":"c","epoch":"e2"}""", """{"ready":true,"n":1}""")
        assertNull(line.item("i1"))
        assertEquals(1, line.n)
    }

    /** Before its first turn an agent starts, or asks whether it may work in the folder: what waits then waits for no turn's end. */
    @Test fun whatIsAskedBeforeTheFirstTurnIsToldFromAQuestionWithinOne() {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        var n = 0
        fun first(state: String): Boolean {
            receive("""{"n":${++n},"state":{$state}}${"\n"}""".encodeToByteArray())
            return line.state!!.asksFirst
        }
        assertEquals(listOf(true, true), listOf(first(""""phase":"starting""""), first(""""phase":"asking","asks":["i1"],"turn":null""")))
        assertEquals(listOf(false, false, false), listOf(first(""""phase":"asking","turn":{"began":1}"""), first(""""phase":"working""""), first(""""phase":"quiet"""")))
    }

    /** A chat that brings its repository first tells how far it is and what waits for it, then which files its person said to bring along, and in which folder it works
     * by then; rubbish in their place is none of it, and a program of before tells nothing of all this. */
    @Test fun aCloneItsTrustAndTheFolderAChatWorksInAreRead() = runBlocking<Unit> {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "Test phone")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"claude","name":"Claude Code","folder":"/h/p/gum"}""",
            """{"n":1,"state":{"phase":"starting","can":["stop"],"queue":["q1"],"held":"clone","clone":{"address":"github.com/charm/gum","folder":"/h/p/gum","percent":43}}}""")
        assertEquals(ChatClone("github.com/charm/gum", "/h/p/gum", 43, "", false), line.state!!.clone)
        assertEquals(ChatHold.Clone, line.state!!.waitsFor)
        say("""{"n":2,"state":{"phase":"starting","held":"clone","clone":{"address":"github.com/charm/gum","folder":"/h/p/gum","percent":430,"waits":"github.com","stopping":true}}}""")
        assertEquals(listOf(null, "github.com", true), line.state!!.clone!!.run { listOf(percent, waits, stopping) })
        say("""{"n":3,"set":[{"id":"q1","kind":"user","at":1,"text":"Look","state":"waiting","changing":{"by":"iPhone"},"for":"/h"},{"id":"q2","kind":"user","at":2,"text":"Go","changing":7},
            {"id":"t1","kind":"turn","at":0,"end":"done","made":{"folder":"/h/p/foto"}},{"id":"t2","kind":"turn","at":3,"made":{"folder":"foto","name":"foto"}}],"state":{"phase":"asking","held":"trust","wants":[{"path":".env"},{"path":7},{}]}}""".replace("\n", ""))
        assertEquals(listOf("iPhone", "/h", null, null), listOf(line.item("q1")!!.changing, line.item("q1")!!.meant, line.item("q2")!!.changing, line.item("q2")!!.meant))
        assertEquals(ChatMade("/h/p/foto", "foto") to null, line.item("t1")!!.made to line.item("t2")!!.made)
        assertEquals(ChatHold.Trust to listOf(".env"), line.state!!.run { waitsFor to wants })
        assertEquals("/h/p/gum", line.folder)
        say("""{"n":4,"state":{"phase":"quiet","held":"folder","moved":{"folder":"/h/p/foto","left":"a.py and b.py","undo":true,"loose":["a.py","b.py"],"from":"/h/is"}}}""")
        assertEquals(ChatMoved("/h/p/foto", "a.py and b.py", true, listOf("a.py", "b.py"), "/h/is") to "/h/p/foto", line.state!!.moved to line.folder)
        say("""{"n":5,"state":{"phase":"quiet","folder":"/h/p/ek","held":"Paused since you stopped it.","moved":{"folder":"ek"},"clone":"gum","wants":"all"}}""")
        assertEquals("/h/p/ek", line.folder)
        assertEquals(listOf(null, null, null, emptyList<String>()), line.state!!.run { listOf(waitsFor, clone, moved, wants) })
        assertTrue(line.state!!.paused)
    }

    /** Every message and answer names the folder the screen shows as it is said, a copy goes with the yes, and a file or a change is not said again on a later connection:
     * nobody waits for it by then. */
    @Test fun whatIsSaidNamesTheFolderItIsMeantFor() = runBlocking<Unit> {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "Test phone")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        val before = launch(start = CoroutineStart.UNDISPATCHED) { line.send("Early", key = "k0") }
        assertFalse(loop.said.last().has("in"))
        receive(("""{"hello":1,"chat":"c","epoch":"e1","agent":"claude","folder":"/h/p/gum"}""" + "\n").encodeToByteArray())
        val said = listOf<suspend () -> Unit>({ line.send("Go on") }, { line.answer("a1", "yes", copy = listOf(".env")) }, { line.answer("a1", mapOf("q" to listOf("x"))) }, { line.now("q1") })
            .map { ask -> launch(start = CoroutineStart.UNDISPATCHED) { ask() } }
        val asked = loop.said.filter { it.has("do") }.drop(1)
        assertEquals(List(4) { "/h/p/gum" }, asked.map { it.getString("in") })
        assertEquals("""[".env"]""", asked[1].getJSONArray("copy").toString())
        assertFalse(asked[2].has("copy"))
        val once = listOf<suspend () -> Unit>({ line.bring(".env", "A=1".encodeToByteArray()) }, { line.bring(".env", "This Mac is not connected.") }, { line.change("q1") }, { line.endChange("q1") })
            .map { ask -> launch(start = CoroutineStart.UNDISPATCHED) { try { ask() } catch (_: LinkException) { } } }
        val (brought, failed, began, ended) = loop.said.filter { it.has("do") }.takeLast(4)
        assertEquals("QT0x", brought.getString("data"))
        assertEquals("This Mac is not connected." to false, failed.getString("failed") to failed.has("data"))
        assertEquals("Test phone" to "q1", began.getString("by") to began.getString("id"))
        assertTrue(ended.getBoolean("end") && !ended.has("by"))
        loop.said.clear()
        line.close()
        once.forEach { it.join() }
        line.connect { opening, _, _ -> loop.write(opening); loop }
        assertEquals(listOf("send", "send", "answer", "answer", "now"), loop.said.filter { it.has("do") }.map { it.getString("do") })
        (said + before).forEach { it.cancel() }
    }

    /** An option none of whose choices can be chosen now, and one choice that cannot, each with why; nothing of it where that is no word. */
    @Test fun whyAChoiceCannotBeMadeNowIsRead() {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        receive(("""{"n":1,"state":{"phase":"quiet","options":[{"id":"model","value":"a","why":"Asking Claude Code for its models…","choices":[]},""" +
            """{"id":"mode","value":"default","why":"","choices":[{"id":"default"},{"id":"bypass","why":"Only where Claude Code was started with it."},{"id":"odd","why":7}]},""" +
            """{"id":"effort","value":"high","locked":true}]}}""" + "\n").encodeToByteArray())
        val state = line.state!!
        assertEquals("Asking Claude Code for its models…", state.option("model")!!.why)
        assertEquals(listOf(true, false, true), listOf("model", "mode", "effort").map { state.option(it)!!.locked })
        assertNull(state.option("mode")!!.why)
        assertNull(state.option("effort")!!.why)
        assertEquals(listOf(null, "Only where Claude Code was started with it.", null), state.option("mode")!!.choices.map { it.why })
    }

    /** What 0.29 tells (the field's draft, what was used, the access words, going on at a reset) is read where it is
     * whole and left out where it is rubbish, missing or unknown; none of it ever ends the chat (docs/chat.md). */
    @Test fun whatAChatOf029TellsIsReadAndRubbishIsLeftOut() {
        val loop = Loop()
        var receive: (ByteArray) -> Unit = {}
        val line = ChatLine(4, "test", "phone")
        val drafts = mutableListOf<Boolean>()
        line.onChange = { drafts.add(it.draft) }
        line.connect { opening, got, _ -> receive = got; loop.write(opening); loop }
        fun say(vararg lines: String) = receive((lines.joinToString("\n") + "\n").encodeToByteArray())
        say("""{"hello":1,"chat":"c","epoch":"e1","agent":"gemini","name":"Gemini CLI","folder":"/f","from":{"chat":"d","at":"i3","as":"side"}}""",
            """{"n":2,"draft":{"text":"Keep this","at":1797000000000,"by":"Ada's iPhone","quotes":[{"from":"a.rs","text":"x"}],"files":"rubbish","more":7}}""",
            """{"n":3,"state":{"phase":"quiet","queue":["q1"],"held":"Paused since you stopped it.","can":["move","draft","rewind"],"usage":{"input":1200000,"cached":"lots","output":-4,"cost":4.12},"background":2,"goOn":{"at":1797000000000},"options":[{"id":"mode","value":"plan","before":"default","choices":[{"id":"default","name":"Ask First","access":"ask"},{"id":"acceptEdits","name":"Accept Edits","access":"edits"},{"id":"yolo","name":"Full Access","access":"full"},{"id":"plan","name":"Plan First","plan":true},{"id":"odd","name":"Odd","access":"sideways"},{"id":"own","name":"Its own","access":7}]}],"unknown":{"deep":[1,2]}}}""",
            """{"ready":true,"n":3}""")
        assertEquals("Gemini CLI", line.hello!!.name)
        assertTrue(line.hello!!.side)
        val draft = line.draft!!
        assertEquals("Keep this", draft.text)
        assertEquals("Ada's iPhone", draft.by)
        assertEquals(1, draft.quotes.size)
        assertTrue(draft.files.isEmpty())
        assertFalse(draft.empty)
        assertTrue(drafts.any { it })
        val state = line.state!!
        assertTrue(state.paused)
        assertEquals(1_200_000L, state.usage!!.input)
        assertNull(state.usage!!.cached)
        assertNull(state.usage!!.output)
        assertEquals(4.12, state.usage!!.cost!!, 0.001)
        assertEquals(2, state.background)
        assertEquals(1797000000000L, state.goOn)
        val mode = state.option("mode")!!
        assertEquals("default", mode.before)
        assertEquals(listOf("ask", "edits", "full", null, null, null), mode.choices.map { it.access })
        assertEquals(listOf(false, false, false, true, false, false), mode.choices.map { it.plan })
        // Rubbish where a whole member stood: nothing of it, and the chat goes on.
        say("""{"n":4,"state":{"phase":"working","usage":"none","background":"two","goOn":{"at":"soon"},"held":7,"options":[{"id":"mode","choices":[{"access":null}],"before":3}]}}""",
            """{"n":5,"draft":{"text":7,"at":"now"}}""", """{"n":6,"draft":"rubbish"}""")
        val after = line.state!!
        assertNull(after.usage)
        assertEquals(0, after.background)
        assertNull(after.goOn)
        assertFalse(after.paused)
        assertNull(after.option("mode")!!.before)
        assertEquals("", line.draft!!.text)
        assertTrue(line.draft!!.empty)
        assertEquals(6, line.n)
        // A state of 0.28: none of the new members, and none of them read as zero.
        say("""{"n":7,"state":{"phase":"quiet","can":["images","queue"]}}""")
        assertNull(line.state!!.usage)
        assertNull(line.state!!.goOn)
        assertFalse(line.state!!.paused)
        // The requests of 0.29 say what docs/chat.md names, and the place is never below 0.
        runBlocking {
            for (ask in listOf<suspend () -> Unit>({ line.move("q1", -3) }, { line.now("q1") }, { line.draft("Words") },
                { line.rewind("u1", files = true) }, { line.undo() }, { line.look("mcp") }, { line.mcp("linear", "off") }, { line.goOn("reset") })) {
                launch(start = CoroutineStart.UNDISPATCHED) { ask() }.cancel()
            }
        }
        val asked = loop.said.filter { it.has("do") }.associateBy { it.getString("do") }
        assertEquals(0, asked.getValue("move").getInt("place"))
        assertEquals("Words", asked.getValue("draft").getString("text"))
        assertFalse(asked.getValue("draft").has("quotes"))
        assertTrue(asked.getValue("rewind").getBoolean("files"))
        assertEquals("mcp", asked.getValue("look").getString("at"))
        assertEquals("off", asked.getValue("mcp").getString("act"))
        assertEquals("reset", asked.getValue("go-on").getString("at"))
        assertTrue(asked.containsKey("now") && asked.containsKey("undo"))
    }
}
