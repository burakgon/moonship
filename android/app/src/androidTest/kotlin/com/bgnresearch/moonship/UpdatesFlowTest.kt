package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentSetup
import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.ByItself
import com.bgnresearch.moonship.bridge.BytePipe
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Greeting
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.UpdateEntry
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Collections
import java.util.concurrent.LinkedBlockingQueue
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** More › Updates from the press to the end of it, on computers that are made up: one that keeps its updates itself, and one with an older Moonship, which this phone updates
 * in a Terminal there. No real one is asked for anything. */
internal class UpdatesFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val fleet by lazy { ViewModelProvider(ui.activity)[Fleet::class.java] }
    private val new = BuildConfig.VERSION_NAME
    private lateinit var page: UpdatesPage

    /** A computer on a wire of its own. It has a Moonship and two agents, of which Codex is behind, and answers what it is asked for those; all else it does not know. */
    private inner class Told(name: String, @Volatile var can: String, @Volatile var version: String, itself: ByItself? = null, setup: AgentSetup? = null) : BytePipe {
        val host = ui.runOnUiThread<Computer> { Computer(ui.activity.application as MoonshipApp, Profile(name, Endpoint("192.0.2.1", "guest"), automatic = false)) { null } }
        /** What it was asked to do. */
        val heard: MutableList<String> = Collections.synchronizedList(ArrayList())
        /** The updates it keeps once it was asked for some. */
        @Volatile var book = "[]"
        @Volatile var codex = "0.178.0"
        /** Why it does not do what it is asked to do of itself. */
        @Volatile var refuses: String? = null
        private val does = mutableMapOf("moonship" to "check", "agents" to "check")
        private val out = LinkedBlockingQueue<ByteArray>()
        private var rest = ByteArray(0)
        private var asked = ByteArray(0)

        init {
            out += Greeting("AAECAwQFBgcICQoLDA0ODw==", "AAECAwQFBgcICQoL").encoded()
            val bridge = runBlocking { Bridge.prepare(this@Told) }
            ui.runOnUiThread {
                bridge.start()
                host.now("link", Connected(name, bridge = bridge))
                host.now("background", false)
                host.now("phase", Phase.Online)
                host.now("sidebar", Sidebar(list = ListMarks()))
                host.projects.take(ProjectListing(emptyList(), profiles = listOf(AgentProfile("claude", "claude"), AgentProfile("codex", "codex")), byItself = itself, setup = setup))
                fleet.saved.add(host)
                fleet.updates.watch(host)
            }
        }

        fun tells(updates: String) {
            book = updates
            ui.runOnUiThread { host.now("sidebar", host.sidebar.copy(updates = UpdateEntry.book(updates))) }
        }

        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            if (rest.isEmpty()) rest = out.take()
            val some = minOf(count, rest.size)
            rest.copyInto(target, offset, 0, some)
            rest = rest.copyOfRange(some, rest.size)
            return some
        }

        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            asked += bytes.copyOfRange(offset, offset + count)
            while (asked.size >= 9) {
                val head = ByteBuffer.wrap(asked).order(ByteOrder.LITTLE_ENDIAN)
                val (kind, id, size) = Triple(head.get().toInt(), head.getInt(), head.getInt())
                if (asked.size < 9 + size) return
                val body = asked.copyOfRange(9, 9 + size)
                asked = asked.copyOfRange(9 + size, asked.size)
                if (kind == 5) out += packet(6, id, ByteArray(0))
                if (kind == 2) out += packet(2, id, answer(ByteBuffer.wrap(body, 4, size - 4).order(ByteOrder.LITTLE_ENDIAN)).let { number(it.size) + it })
            }
        }
        override fun close() { out += ByteArray(0) }

        private fun number(value: Int) = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(value).array()
        private fun packet(kind: Int, id: Int, body: ByteArray) = ByteArrayOutputStream().apply { write(kind); write(number(id)); write(number(body.size)); write(body) }.toByteArray()
        private fun words(tag: Int, words: String) = byteArrayOf(tag.toByte()) + number(words.toByteArray().size) + words.toByteArray()

        private fun answer(request: ByteBuffer): ByteArray {
            fun word() = ByteArray(request.getInt()).also(request::get).decodeToString()
            fun list() = List(request.getInt()) { word() }
            return when (request.get().toInt() and 255) {
                1 -> { heard += "open " + list().joinToString(" "); byteArrayOf(1) + number(12) }
                35 -> { heard += "close ${request.getInt()}"; byteArrayOf(3) }
                62 -> words(18, """{"profiles":[{"id":"claude","agent":"claude"},{"id":"codex","agent":"codex"}],$can}""")
                65 -> words(18, when (word()) {
                    "moonship" -> reading("moonship", version, new)
                    "claude" -> reading("claude", "2.1.44", "2.1.44")
                    else -> reading("codex", codex, "0.179.0")
                })
                69 -> words(18, version)
                131 -> list().let { said ->
                    heard += said.joinToString(" ")
                    if (said.first() != "by-itself") return words(18, book)
                    refuses?.let { return words(4, it) }
                    does[said[1]] = said[2]
                    words(18, JSONObject(does.toMap()).toString())
                }
                132 -> {
                    heard += "setup " + list().joinToString(" ")
                    words(18, """{"agentSetup":{"later":true,"said":"yes","profiles":[{"id":"claude","state":"set"},{"id":"codex","state":"asks"}]},"files":[]}""")
                }
                else -> words(4, "Unknown request.")
            }
        }
        private fun reading(program: String, from: String, to: String) =
            """{"program":"/bin/$program","installed":"$from","newest":"$to","state":"${if (from == to) "current" else "behind"}","runs":true}"""
    }

    @After fun over() = ui.runOnUiThread { for (host in fleet.saved.toList()) host.bridge?.close(); fleet.saved.clear() }

    private fun until(what: String, test: () -> Boolean) = ui.waitUntil(what, 15_000) { ui.runOnUiThread(test) }
    private fun <T> now(what: () -> T): T = ui.runOnUiThread(what)
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun wait(tag: String) = ui.waitUntil("$tag is there", 15_000) { there(tag) }
    private fun tap(tag: String) = ui.onNodeWithTag(tag).performClick()

    private fun show() {
        page = now { UpdatesPage(fleet) }
        ui.setContent { MoonTheme(Preferences(ui.activity)) { UpdatesScreen(fleet, page) } }
        wait("updates-all")
    }
    private fun Told.moonship() = fleet.updates.things(host).first { it.isMoonship }
    private fun Told.codex() = fleet.updates.things(host).first { it.id == "codex" }
    private val all = """"agentVersions":true,"agentUpdates":true,"moonshipUpdates":true"""

    @Test fun aComputerThatKeepsItsUpdatesIsAskedOnceForAllOfThemAndIsNoLostOneMeanwhile() {
        val mac = Told("MacBook Pro", all, "0.1.0")
        show()
        assertEquals(2 to UpdateSum(1, 1), now { fleet.updates.count to fleet.updates.sum })
        // Claude Code is there as it should be, and has nothing to press.
        assertTrue(there("update-${mac.host.id}-claude") && !there("update-${mac.host.id}-claude-update"))
        mac.book = """[{"id":4,"kind":"moonship","profile":"moonship","title":"Moonship","from":"0.1.0","to":"$new","state":"runs"},
            {"id":5,"kind":"update","profile":"codex","title":"Codex","from":"0.178.0","to":"0.179.0","state":"queued"}]"""
        tap("updates-all")
        wait("updates-going")
        val asked = mac.heard.single().removePrefix("start ").split(" {").mapIndexed { at, it -> JSONObject(if (at == 0) it else "{$it") }
        assertEquals(listOf("moonship" to new, "update" to "0.179.0"), asked.map { it.getString("kind") to it.getString("to") })
        assertEquals(UpdateSum(going = 2), now { fleet.updates.sum })
        until("its Moonship begins anew") { mac.host.renews }
        // It is away, which is nothing to worry about, and its card stays.
        now {
            mac.host.now("wantsConnection", true)
            mac.host.now("phase", Phase.Recovering)
            assertEquals(R.string.changes_updating, mac.host.awayWord)
            assertTrue(mac.host.connecting && !mac.host.silent)
        }
        ui.mainClock.advanceTimeBy(3_000)
        assertTrue(there("update-${mac.host.id}-moonship"))
        mac.version = new
        mac.codex = "0.179.0"
        now { mac.host.now("phase", Phase.Online) }
        mac.tells(mac.book.replace("\"runs\"", "\"done\"").replace("\"queued\"", "\"done\""))
        until("all of it is done") { mac.moonship().entry?.state == UpdateEntry.State.Done && mac.codex().entry?.state == UpdateEntry.State.Done }
        assertEquals(0, now { fleet.updates.count })
        assertEquals(new, now { mac.host.coreVersion })
        // Who leaves the page has seen it. The window there still hears of its new Moonship for a minute.
        now { page.close() }
        until("the agent's is put away") { "away 5" in mac.heard }
        assertFalse("away 4" in mac.heard)
    }

    @Test fun aComputerIsToldToBringAllOfItByItselfAndItsAgentsAreGivenWhatTheyLack() {
        val mac = Told("MacBook Pro", all, "0.1.0", ByItself.of(false), AgentSetup(listOf(AgentSetup.Row("claude", AgentSetup.State.Set), AgentSetup.Row("codex", AgentSetup.State.Never))))
        show()
        assertEquals(2 to false, now { fleet.updates.count to fleet.updates.runItself })
        val switch = "updates-itself-${mac.host.id}"
        ui.onNodeWithTag("updates-list").performScrollToNode(hasTestTag(switch))
        tap(switch)
        until("the computer does it") { mac.host.projects.byItself == ByItself.of(true) }
        assertEquals(listOf("by-itself moonship install", "by-itself agents install"), mac.heard.toList())
        // Nobody has to press anything, but whoever does not want to wait still can.
        assertEquals(0 to true, now { fleet.updates.count to fleet.updates.runItself })
        ui.waitUntil("one press for all of it is needless") { !there("updates-all") }
        assertTrue(there("update-${mac.host.id}-codex-update"))
        // It goes back where the computer refuses, which is said.
        mac.refuses = "The disk is full. Make room, then try again."
        now { ListFoot.note = null }
        tap(switch)
        until("it is said") { ListFoot.note?.failed == true }
        assertEquals(ByItself.of(true), now { fleet.updates.itself(mac.host) })
        ui.onNodeWithTag(switch).assertIsOn()
        mac.heard.clear()
        tap("updates-setup-${mac.host.id}-go")
        until("its agents have it") { mac.host.projects.setup?.ids(AgentSetup.State.Asks) == listOf("codex") }
        assertEquals(listOf("setup yes later"), mac.heard.toList())
        ui.waitUntil("there is nothing more to set up") { !there("updates-setup-${mac.host.id}-go") }
    }

    @Test fun anOlderMoonshipIsUpdatedInATerminalThatNobodyIsTakenToAndTheAgentsAfterIt() {
        val pc = Told("pc", """"agentVersions":true""", "0.1.0")
        show()
        // Its Moonship is behind the newest that is known here, and its agents wait for that.
        assertEquals(UpdateSum(1, 1), now { fleet.updates.sum })
        assertFalse(there("update-${pc.host.id}-codex-update"))
        tap("updates-all")
        until("the command runs") { "open moonship update" in pc.heard }
        now {
            pc.host.facts[12] = Facts(12, program = "moonship")
            pc.host.sessions[12] = Session(pc.host, 12)
            assertEquals(UpdateEntry.State.Runs to UpdateEntry.State.Queued, pc.moonship().entry?.state to pc.codex().entry?.state)
            assertTrue(fleet.panel == null && fleet.selected !== pc.host)
        }
        until("its Moonship begins anew") { pc.host.renews }
        Thread.sleep(300)
        now { pc.host.now("phase", Phase.Recovering) }
        pc.version = new
        pc.can = all
        pc.book = """[{"id":1,"kind":"update","profile":"codex","title":"Codex","from":"0.178.0","to":"0.179.0","state":"runs"}]"""
        Thread.sleep(300)
        now {
            pc.host.facts[12] = Facts(12, program = "moonship", exitStatus = 0)
            pc.host.now("phase", Phase.Online)
        }
        until("it is there") { pc.moonship().entry?.state == UpdateEntry.State.Done }
        assertEquals(new, now { pc.host.coreVersion })
        until("the Terminal is closed") { "close 12" in pc.heard }
        // The one that is there now keeps the updates of its agents.
        until("its agents after it") { pc.heard.any { it.startsWith("start") && "\"codex\"" in it } && pc.codex().entry?.state == UpdateEntry.State.Runs }
    }

    @Test fun whatDidNotGoThroughOffersAnotherTryAndALookAtItsTerminal() {
        val pc = Told("pc", all.substringBeforeLast(','), "0.1.0")
        show()
        val row = "update-${pc.host.id}-moonship"
        tap("$row-update")
        until("the command runs") { "open moonship update" in pc.heard }
        now {
            pc.host.facts[12] = Facts(12, program = "moonship", exitStatus = 1)
            pc.host.sessions[12] = Session(pc.host, 12)
        }
        until("it did not go through") { pc.moonship().entry?.state == UpdateEntry.State.Failed }
        ui.onNodeWithTag("updates-list").performScrollToNode(hasTestTag(row))
        wait("$row-again")
        assertTrue(there("$row-terminal"))
        assertFalse(pc.heard.any { it.startsWith("close") })
        // The agents can go without it: this one keeps their updates.
        assertTrue(there("update-${pc.host.id}-codex-update"))
    }
}
