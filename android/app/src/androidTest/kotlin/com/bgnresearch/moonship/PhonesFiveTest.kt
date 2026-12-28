package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.ChatLast
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What a chat shows beside its words since 0.53, as a person sees and presses it, and how all of a chat is read out. */
internal class PhonesFiveTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "five") }
    private fun item(json: String) = JSONObject(json)
    private val user = item("""{"id":"u","kind":"user","at":1,"text":"Make the tests green","by":"Ada’s phone"}""")
    private val turn = item("""{"id":"t","kind":"turn","at":1.5,"began":${System.currentTimeMillis() - 40_000}}""")

    @Test fun thePageStandsSmallUntilItIsClosed() {
        stage.draw(follows = true)
        val open = item("""{"id":"s","kind":"step","turn":"t","at":2,"verb":"run","state":"done","title":"Ran","what":"moonship browser open localhost:5173","out":"4"}""")
        stage.main { stage.chat.tells(user, turn, open, more = ChatStage.phase("working")) }
        stage.seen("little-page")
        stage.shows("little", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK)
        ui.runOnUiThread { stage.settings.littleCorner(LittleCorner.LowerEnd) }
        ui.waitForIdle()
        stage.shows("little-low", *ChatStage.LOOKS)
        stage.tap("little-close")
        stage.seen("little-page", there = false)
        ui.runOnUiThread { stage.settings.littleCorner(LittleCorner.UpperEnd) }
    }

    @Test fun whatExtensionsSayAndWhatWeighs() {
        stage.draw(follows = true, agent = "pi" to "Pi")
        val status = JSONArray("""[{"id":"a","text":"indexing"},{"id":"b","text":"3 tests left"}]""")
        stage.main { stage.chat.tells(user, more = JSONObject().put("status", status)) }
        stage.seen("chat-status")
        assertTrue(stage.reads("Pi · indexing · 3 tests left"))
        stage.shows("status")
        stage.tap("chat-status")
        assertFalse(stage.reads("Pi · indexing"))
        assertTrue(stage.reads("3 tests left"))
        stage.main { stage.chat.tells(more = JSONObject().put("status", status).put("memory", item("""{"bytes":5000000000,"text":"This agent takes 5 GB of memory."}"""))) }
        stage.seen("chat-memory")
        assertFalse("the quiet line gives way", stage.there("chat-status"))
        assertFalse("nobody can put it to sleep", stage.there("chat-memory-sleep"))
        stage.shows("memory")
    }

    @Test fun aSearchOpensToItsPlacesAndSeveralStopAtOnce() {
        stage.draw(follows = true)
        val search = """{"id":"s","kind":"step","turn":"t","at":2,"verb":"search","state":"done","title":"Searched","what":"sun","found":{"files":2,"hits":6}"""
        stage.chat.wholes["s"] = item("""$search,"hits":[${(1..5).joinToString(",") { """{"path":"src/sky.kt","line":$it,"text":"  val sun$it = 1","marks":[[6,9]]}""" }},{"path":"README.md","line":4,"text":"The sun","marks":[[4,7]]}]}""")
        val crew = (1..3).map { item("""{"id":"c$it","kind":"step","turn":"t","at":${2 + it},"verb":"agent","state":"doing","stop":true,"title":"Asking a sub-agent","what":"part $it","background":true,"began":${System.currentTimeMillis() - 9_000}}""") }
        stage.main { stage.chat.tells(user, turn, item("$search}"), *crew.toTypedArray(), more = ChatStage.phase("working")) }
        stage.tap("step-s")
        stage.seen("hits-s")
        assertTrue(calls("Line 3: val sun3 = 1") && !calls("Line 4: val sun4 = 1"))
        stage.shows("hits", *ChatStage.LOOKS, ChatStage.WIDE)
        stage.tap("hits-more-0")
        assertTrue(calls("Line 5: val sun5 = 1"))
        val stop = ui.onAllNodesWithTagPrefix("crew-stop-")
        assertEquals(1, stop.size)
        stage.tap(stop.single())
        ui.waitUntil("all three are stopped", 5_000) { stage.chat.heard("act").size == 3 }
        assertEquals(setOf("c1", "c2", "c3"), stage.chat.heard("act").map { it.getString("id") }.toSet())
    }

    @Test fun aPageThatStandsAsCodeIsSeen() {
        stage.draw(follows = true)
        val words = "Here it is:\n\n```html\n<!doctype html>\n<h1>Orbit</h1><p>A page of its own.</p>\n```\n\n[![Build](https://img.example.com/b.svg)](https://ci.example.com/x)\n\n```mermaid\nflowchart LR\nA[one] --> B[two\nC]]\n```"
        stage.main { stage.chat.tells(user, turn.also { it.put("end", "done").put("ms", 4000) }, item("""{"id":"w","kind":"text","turn":"t","at":3}""").put("text", words)) }
        stage.tap("code-preview")
        stage.seen("code-page")
        assertTrue(stage.reads("Show Source"))
        ui.waitUntil("it is drawn", 15_000) { stage.there("page-web") }
        stage.shows("preview", *ChatStage.LOOKS)
        stage.tap("code-preview")
        stage.seen("code-page", there = false)
        assertTrue(stage.reads("<h1>Orbit</h1>"))
    }

    /** As a screen reader goes through it: each thing is said by one of its stops alone, one after the other from the top down, and nothing speaks by itself as an answer grows. */
    @Test fun aChatIsReadOutOnceAndInOrder() {
        stage.draw(follows = true)
        val read = item("""{"id":"r","kind":"step","turn":"t","at":2,"verb":"read","state":"done","title":"Read","what":"src/sky.kt"}""")
        val ran = item("""{"id":"m","kind":"step","turn":"t","at":4,"verb":"run","state":"failed","exit":2,"title":"Ran","what":"make check","out":"no rule"}""")
        val first = item("""{"id":"w1","kind":"text","turn":"t","at":3,"text":"I look at the sky."}""")
        val answer = item("""{"id":"w2","kind":"text","turn":"t","at":5,"open":true,"text":"It lacks"}""")
        stage.main { stage.chat.tells(user, turn, read, first, ran, answer, more = ChatStage.phase("working")) }
        stage.seen("words-w2")
        assertTrue(ui.onNodeWithTag("words-w2").fetchSemanticsNode().speaksAlone().isEmpty())
        stage.main { stage.chat.grows("w2", " a rule.") }
        ui.waitUntil("the words came", 5_000) { stage.reads("It lacks a rule.") }
        val feed = ui.onNodeWithTag("chat").fetchSemanticsNode()
        assertEquals("nothing in it speaks by itself", emptyList<String>(), feed.speaksAlone())
        val stops = feed.stops()
        val order = listOf("Make the tests green", "src/sky.kt", "I look at the sky.", "make check", "It lacks a rule.").map { words ->
            val at = stops.indices.filter { words in stops[it] }
            assertEquals("$words in ${stops.joinToString(" | ")}", 1, at.size)
            at.single()
        }
        assertEquals(order.sorted(), order)
        assertEquals("a step is said with how it ended", true, "Exit 2".lowercase() in stops[order[3]].lowercase())
        val card = item("""{"id":"q","kind":"ask","turn":"t","at":6,"state":"open","of":"command","title":"Run a command?","code":"make install","choices":[{"id":"yes","name":"Allow"},{"id":"no","name":"Don’t Allow","no":true}]}""")
        stage.main { stage.chat.tells(card) }
        ui.waitUntil("it asks", 5_000) { stage.reads("make install") }
        val asks = ui.onNodeWithTag("chat").fetchSemanticsNode().stops()
        assertEquals(asks.joinToString(" | "), 1, asks.count { "make install" in it })
    }

    /** The page as it looks, from its top, as its agent took a picture of it: as wide as a computer shows one. */
    private fun webPage(): ByteArray {
        lateinit var web: android.webkit.WebView
        val done = java.util.concurrent.CountDownLatch(1)
        val (wide, high) = 1280 to 800
        ui.runOnUiThread {
            web = android.webkit.WebView(ui.activity)
            web.setLayerType(android.view.View.LAYER_TYPE_SOFTWARE, null)
            web.webViewClient = object : android.webkit.WebViewClient() {
                override fun onPageFinished(view: android.webkit.WebView, url: String) =
                    view.postVisualStateCallback(1, object : android.webkit.WebView.VisualStateCallback() { override fun onComplete(id: Long) = done.countDown() })
            }
            web.setInitialScale(100)
            web.measure(android.view.View.MeasureSpec.makeMeasureSpec(wide, android.view.View.MeasureSpec.EXACTLY), android.view.View.MeasureSpec.makeMeasureSpec(high, android.view.View.MeasureSpec.EXACTLY))
            web.layout(0, 0, wide, high)
            web.loadDataWithBaseURL(null, """<!doctype html><style>body{margin:0;font:22px sans-serif;background:#f6f7fb;color:#1c1c1e}header{background:#1f3a8a;color:#fff;padding:28px 48px;font-size:40px;font-weight:700}
                main{padding:36px 48px;display:grid;grid-template-columns:1fr 1fr 1fr;gap:28px}article{background:#fff;border-radius:18px;padding:28px;height:230px}article b{display:block;font-size:64px;color:#0f8f7e}</style>
                <header>Hava Durumu</header><main>${listOf("Pazartesi" to 14, "Salı" to 17, "Çarşamba" to 12, "Perşembe" to 9, "Cuma" to 11, "Cumartesi" to 16).joinToString("") { (day, warm) -> "<article>$day<b>$warm°</b>Parçalı bulutlu</article>" }}</main>""",
                "text/html", "utf-8", null)
        }
        assertTrue("the page is drawn", done.await(15, java.util.concurrent.TimeUnit.SECONDS))
        val image = Bitmap.createBitmap(wide, high, Bitmap.Config.ARGB_8888)
        ui.runOnUiThread { web.draw(android.graphics.Canvas(image)); web.destroy() }
        return java.io.ByteArrayOutputStream().also { image.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
    }

    @Test fun theSmallPageShowsWhatItsAgentSaw() {
        val seen = webPage()
        stage.draw(follows = true)
        stage.chat.picture = seen
        fun step(id: String, at: Int, verb: String, what: String, more: String = "") = item("""{"id":"$id","kind":"step","turn":"t","at":$at,"verb":"$verb","state":"done","title":"Ran","what":"$what"$more}""")
        val pictures = ""","pictures":[{"name":"page.png","w":1280,"h":800,"bytes":${seen.size}}]"""
        stage.main { stage.chat.tells(user, turn, step("s1", 2, "run", "moonship browser open localhost:5173", ""","out":"4""""), step("s2", 3, "run", "moonship browser screenshot 4 /tmp/page.png"),
            step("s3", 4, "read", "/tmp/page.png", pictures), more = ChatStage.phase("working")) }
        stage.seen("little-page")
        ui.waitUntil("its picture is asked for", 5_000) { stage.chat.heard("picture").isNotEmpty() }
        // The colour of the page's own head, where the globe and the address stood before.
        ui.waitUntil("the picture stands there", 10_000) {
            val at = ui.onNodeWithTag("little-page").fetchSemanticsNode().boundsInWindow
            val all = ui.picture()
            val color = all.getPixel((at.left + at.width * .7f).toInt(), (at.top + at.height * .06f).toInt())
            all.recycle()
            android.graphics.Color.blue(color) in 125..150 && android.graphics.Color.red(color) in 20..45
        }
        stage.shows("little-seen", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK)
    }

    /** What each of them said last is asked in its own chat, over a line that lasts as long as the answer takes. */
    @Test fun whatEachSaidLastIsAskedInItsChat() {
        lateinit var chat: ToldChat
        lateinit var wire: ToldWire
        val heard = java.util.Collections.synchronizedList(ArrayList<Pair<Int, JSONObject>>())
        val settings = Preferences(ui.activity)
        val whos = listOf("Claude" to "claude", "Codex" to "codex", "Pi" to "pi", "Antigravity" to "agy")
        val long = "The login is **fixed**: the session is kept now. " + "It is kept in the store of the app. ".repeat(900)
        val gone = java.util.concurrent.atomic.AtomicBoolean()
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", follows = true)
            val host = chat.host
            wire = ToldWire({ terminal, request ->
                heard += terminal to request
                when {
                    terminal == 99 -> throw ToldWire.No("This chat is busy with its start.")
                    request.has("hello") -> JSONObject().put("hello", 1).put("version", "0.53.0").put("chat", "9f").put("agent", "claude").put("name", "Claude Code").put("folder", "/orbit").put("epoch", "k")
                    terminal == 98 -> JSONObject().put("error", "Nothing was said in it yet.")
                    terminal == 97 -> JSONObject().put("brief", "Login fix")
                    // It is on its way as the line is lost.
                    !gone.get() -> null
                    else -> JSONObject().put("brief", "Login fix").put("last", JSONObject().put("answer", long.take(8_000)).put("ran", "12 tests passed").put("well", true))
                }
            }) { _, words ->
                if (words.first() == "abreast") """{"version":1,"workspaces":[${listOf("a", "b", "c", "d").joinToString(",") { """{"id":"$it","name":"Login fix","files":1,"added":3,"removed":1}""" }}]}""" else throw ToldWire.No("Busy.")
            }
            val bridge = wire.bridge()
            bridge.start()
            host.now("link", Connected("told", bridge = bridge))
            val tabs = listOf(chat.session.id, 98, 97, 99)
            host.projects.take(ProjectListing(listOf("a", "b", "c", "d").mapIndexed { n, id ->
                WorkspaceInfo(id, "orbit", "/orbit", "Login fix · ${whos[n].first}", "/ws/$id", id, listOf(tabs[n]), git = true, deletable = true, abreast = "k") }, shelves = true))
            tabs.forEachIndexed { n, id -> host.facts[id] = Facts(id, "Login fix", program = whos[n].second, app = whos[n].second, status = "idle", conversation = true); host.sessions.getOrPut(id) { Session(host, id) } }
            host.now("sidebar", host.sidebar.copy(rows = tabs.map { Pane.Terminal(it) }, talks = mapOf(chat.session.id to "a-talk", 98 to "b-talk", 97 to "c-talk", 99 to "d-talk")))
            chat.isThere()
        }
        val page = ui.runOnUiThread<AbreastPage> { AbreastPage(chat.host, chat.session.id) }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { CompositionLocalProvider(LocalFleet provides chat.fleet) { AbreastScreen(chat.fleet, page) } } } }
        ui.waitUntil("each says why it has none", 10_000) { page.said.size == 3 && heard.any { it.first == chat.session.id && it.second.has("do") } }
        assertEquals(AbreastPage.Said.Told(ChatLast("", null, false)), page.said["b"])
        assertEquals(AbreastPage.Said.Not(R.string.abreast_untold), page.said["c"])
        assertEquals("in the computer's words", AbreastPage.Said.Not(theirs = "This chat is busy with its start."), page.said["d"])
        assertEquals("only the one that has yet to answer is open", listOf(chat.session.id), wire.talks)
        gone.set(true)
        wire.hangsUp()
        ui.waitUntil("the line was lost", 5_000) { page.said["a"] is AbreastPage.Said.Not }
        ui.runOnUiThread { chat.away(true) }
        ui.waitForIdle()
        ui.runOnUiThread { chat.away(false) }
        ui.waitUntil("it is asked once more as the computer is there again", 10_000) { page.said["a"] is AbreastPage.Said.Told }
        assertTrue(reads("The login is fixed: the session is kept now.") && reads("12 tests passed"))
        ui.waitUntil("no line stays open", 5_000) { wire.talks.isEmpty() }
        val asked = heard.filter { it.first == chat.session.id }.map { it.second }
        assertEquals(listOf("hello", "brief", "hello", "brief"), asked.map { it.optString("do", "hello") })
        assertTrue("no more of it than needed", asked.filter { it.has("hello") }.all { it.getInt("last") == 1 })
        assertTrue("meant for the conversation that is there", asked.filter { it.has("do") }.all { it.getString("for") == "a-talk" })
        keeps("together-last")
    }

    /** Several agents on one task: the line over the field, the page of all of them, and what is asked before one is kept. */
    @Test fun oneOfSeveralIsKept() {
        lateinit var chat: ToldChat
        val asked = java.util.Collections.synchronizedList(ArrayList<String>())
        val settings = Preferences(ui.activity)
        fun row(id: String, who: String, vararg tabs: Int) = WorkspaceInfo(id, "orbit", "/orbit", "Login fix · $who", "/ws/$id", id, tabs.toList(), git = true, deletable = true, abreast = "k")
        fun one(id: String, who: String, more: String) = """{"id":"$id","name":"Login fix · $who"$more}"""
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", follows = true)
            val host = chat.host
            val bridge = ToldWire { _, words ->
                asked += words.joinToString(" ")
                when {
                    words.first() == "list" -> throw ToldWire.No("Busy.")
                    words.first() == "abreast" && words.size == 2 -> """{"version":1,"workspaces":[${one("a", "Claude", ""","files":2,"added":30,"removed":1""")},${one("b", "Codex", ""","files":0,"added":0,"removed":0""")},${one("c", "Pi", "")}]}"""
                    words.first() == "abreast" -> """{"version":1,"others":["b","c"]}"""
                    else -> """{"version":1,"done":true}"""
                }
            }.bridge()
            bridge.start()
            host.now("link", Connected("told", bridge = bridge))
            host.projects.take(ProjectListing(listOf(row("a", "Claude", chat.session.id), row("b", "Codex", 98), row("c", "Pi")), shelves = true))
            for ((id, app) in listOf(chat.session.id to "claude", 98 to "codex")) {
                host.facts[id] = Facts(id, "Login fix", program = app, app = app, status = if (app == "codex") "working" else "idle", conversation = true)
                host.sessions.getOrPut(id) { Session(host, id) }
            }
            host.now("sidebar", host.sidebar.copy(rows = listOf(Pane.Terminal(chat.session.id), Pane.Terminal(98))))
            chat.isThere()
        }
        var page by mutableStateOf<AbreastPage?>(null)
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { CompositionLocalProvider(LocalFleet provides chat.fleet) { page?.let { AbreastScreen(chat.fleet, it) } ?: chat.Screen() } } } }
        ui.waitUntil("the line stands", 5_000) { reads("2 others work on this") }
        keeps("together-line")
        ui.runOnUiThread { page = AbreastPage(chat.host, chat.session.id) }
        ui.waitUntil("they are counted", 10_000) { reads("2 files · +30 −1") && reads("Nothing changed") && reads("What it changed can’t be told here") }
        ui.runOnUiThread { page!!.said["a"] = AbreastPage.Said.Told(ChatLast("The login is **fixed**: the session is kept now.", "12 tests passed", true)) }
        ui.waitForIdle()
        assertTrue(reads("The login is fixed: the session is kept now.") && reads("Login fix") && reads("Working"))
        keeps("together")
        ui.onNodeWithTag("abreast-keep-a").performClick()
        ui.waitUntil("it is asked", 5_000) { reads("Keep “Login fix · Claude” and put the others away?") }
        assertTrue(reads("Login fix · Codex: Nothing changed. It is still working and goes on."))
        keeps("together-asks")
        Thread.sleep(600)
        ui.onNodeWithTag("abreast-keep").performClick()
        ui.waitUntil("the others are put away", 10_000) { ListFoot.note != null }
        assertEquals(listOf("abreast a keep", "archive b", "archive c"), asked.filter { "keep" in it || "archive" in it }.map { it.replace("workspace ", "").replace("--workspace ", "") })
        ui.runOnUiThread { assertEquals("Kept “Login fix · Claude”. The 2 others are archived, nothing was deleted.", ListFoot.note?.words); ListFoot.note = null }
    }

    private fun reads(words: String) = ui.onAllNodesWithText(words, substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun calls(words: String) = ui.onAllNodesWithContentDescription(words, substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun keeps(what: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        ui.waitForIdle()
        File(ui.activity.cacheDir, "test-five-$what.png").outputStream().use { ui.picture().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun SemanticsNode.all(): List<SemanticsNode> = listOf(this) + children.flatMap { it.all() }
    private fun SemanticsNode.said() = (config.getOrNull(SemanticsProperties.ContentDescription) ?: config.getOrNull(SemanticsProperties.Text)?.map { it.text }).orEmpty().joinToString(" ")
    /** What it says at each stop, from the top down. */
    private fun SemanticsNode.stops() = all().filter { it.said().isNotBlank() && it.size.height > 0 }.sortedWith(compareBy({ it.boundsInRoot.top }, { it.boundsInRoot.left })).map { it.said() }
    private fun SemanticsNode.speaksAlone() = all().filter { it.config.getOrNull(SemanticsProperties.LiveRegion) != null }.map { it.said() }.filter { "lacks" in it || "sky" in it }

    private fun androidx.compose.ui.test.junit4.AndroidComposeTestRule<*, *>.onAllNodesWithTagPrefix(prefix: String) =
        onNodeWithTag("chat").fetchSemanticsNode().all().mapNotNull { it.config.getOrNull(SemanticsProperties.TestTag) }.filter { it.startsWith(prefix) }
}
