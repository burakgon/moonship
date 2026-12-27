package com.bgnresearch.moonship

import android.os.Process
import androidx.activity.ComponentActivity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.McpEntry
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Sidebar
import java.util.Collections
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** More › MCP Servers from the press on a switch to what is there then, on computers that are made up and keep their lists as a Moonship does. No real one is asked for anything. */
internal class McpFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val fleet by lazy { ViewModelProvider(ui.activity)[Fleet::class.java] }

    /** What a server's key is on the computer it is on. No failure of this test may print it. */
    private val key = "ghp_" + "0123456789abcdef"

    /** A computer on a wire of its own, with the servers of [has] that work. All it is asked for but those it does not know. */
    private inner class Told(name: String, vararg has: String) {
        val host = ui.runOnUiThread<Computer> { Computer(ui.activity.application as MoonshipApp, Profile(name, Endpoint("192.0.2.1", "guest"), automatic = false)) { null } }
        /** What it was asked to do, without what was given to it. */
        val heard: MutableList<String> = Collections.synchronizedList(ArrayList())
        private val servers = has.associateWithTo(LinkedHashMap()) { "works" }
        /** What it answers to a word instead of doing it. */
        val refuses: MutableMap<String, String> = Collections.synchronizedMap(HashMap())
        /** What the text it was given had in it. */
        @Volatile var given: JSONObject? = null
        /** The names of the keys that go along with a server of it. */
        @Volatile var keys = listOf<String>()

        init {
            val bridge = ToldWire { request, said -> if (request == ToldWire.AGENTS) answer(said) else throw ToldWire.No("Unknown request.") }.bridge()
            ui.runOnUiThread {
                bridge.start()
                host.now("link", Connected(name, bridge = bridge))
                host.now("background", false)
                host.now("phase", Phase.Online)
                host.now("sidebar", Sidebar(list = ListMarks()))
                host.projects.take(ProjectListing(emptyList(), servers = true))
                fleet.saved.add(host)
            }
        }

        private fun answer(said: List<String>): String {
            if (said.firstOrNull() != "mcp") return """{"profiles":[],"mcpServers":true}"""
            val word = said[1]
            if (word != "list") heard += if (word == "add") word else said.drop(1).joinToString(" ")
            refuses[word]?.let { throw ToldWire.No(it) }
            when (word) {
                "carry" -> return if (said.size == 3) """{"version":1,"name":"${said[2]}","revision":3,"address":false,"sure":true,"keys":${JSONArray(keys)},"places":[],"own":[],"leads":[]}"""
                    else JSONObject().put("version", 1).put("name", said[2]).put("off", JSONArray(listOf("codex")))
                        .put("add", JSONObject().put("name", said[2]).put("variables", JSONObject().apply { if (said[4] == "keys") for (name in keys) put(name, key) }).toString()).toString()
                "add" -> JSONObject(said[2]).let { given = it; servers[it.getString("name")] = "" }
                "try" -> servers[said[2]] = "works"
                "remove" -> servers -= said[2]
            }
            return """{"version":1,"agents":[{"id":"claude"},{"id":"codex"}],"servers":[${servers.entries.joinToString { (name, state) ->
                """{"name":"$name","kind":"command","shown":"uvx $name","revision":1,"state":"$state","why":"","tools":[{"name":"one"},{"name":"two"}],"used":[]}"""
            }}],"problem":""}"""
        }
    }

    @After fun over() = ui.runOnUiThread { for (host in fleet.saved.toList()) host.bridge?.close(); fleet.saved.clear() }

    private fun until(what: String, test: () -> Boolean) = ui.waitUntil(what, 15_000) { ui.runOnUiThread(test) }
    private fun <T> now(what: () -> T): T = ui.runOnUiThread(what)
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun wait(tag: String) = ui.waitUntil("$tag is there", 15_000) { there(tag) }
    private fun tap(tag: String) { ui.onNodeWithTag(tag).performClick() }
    private fun Told.row(name: String) = "mcp-$name-${host.id}"
    private fun Told.state(name: String) = fleet.mcp.place(host).server(name)?.state

    private fun show() {
        ui.setContent { MoonTheme(Preferences(ui.activity)) { McpScreen(fleet) } }
    }

    /** All that is on the screen, for the eye and for the ear, that the state keeps and says, that the app wrote into its log, and that lies in its files. */
    private fun everything(): String {
        fun SemanticsNode.all(): List<SemanticsNode> = listOf(this) + children.flatMap { it.all() }
        val seen = ui.onAllNodes(isRoot(), useUnmergedTree = true).fetchSemanticsNodes().flatMap { it.all() }.flatMap { node ->
            node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text } + node.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
                listOfNotNull(node.config.getOrNull(SemanticsProperties.StateDescription), node.config.getOrNull(SemanticsActions.OnClick)?.label)
        }
        val kept = now {
            FleetMcp::class.java.declaredFields.map { field -> field.isAccessible = true; field.get(fleet.mcp) }.joinToString() + (fleet.mcp.asks as? McpAsk.Put)?.along + ListFoot.note?.words
        }
        val log = ProcessBuilder("logcat", "-d", "--pid=${Process.myPid()}").redirectErrorStream(true).start().inputStream.use { it.readBytes().decodeToString() }
        val files = ui.activity.dataDir.walkTopDown().filter { it.isFile }.joinToString { it.readBytes().toString(Charsets.ISO_8859_1) }
        return listOf(seen.joinToString("\n"), kept, log, files).joinToString("\n")
    }
    private fun holdsNoKey(at: String) = assertFalse("a key is kept or said $at", key in everything())

    @Test fun aServerGoesToAnotherComputerWithItsKeyOnlyOnAYesAndNothingKeepsThat() {
        val mac = Told("MacBook Pro", "github").apply { keys = listOf("GITHUB_TOKEN") }
        val pc = Told("pc")
        show()
        wait(pc.row("github"))
        ui.onNodeWithTag(mac.row("github")).assertIsOn()
        ui.onNodeWithTag(pc.row("github")).assertIsOff()
        tap(pc.row("github"))
        wait("mcp-ask-keys")
        // It is asked by names, before the key was read at all.
        assertEquals(listOf("carry github"), mac.heard.toList())
        assertTrue(everything().contains("GITHUB_TOKEN"))
        holdsNoKey("while it is asked")
        assertEquals(emptyList<String>(), pc.heard.toList())
        tap("mcp-ask-cancel")
        until("nothing is done") { fleet.mcp.asks == null }
        ui.onNodeWithTag(pc.row("github")).assertIsOff()
        tap(pc.row("github"))
        wait("mcp-ask-keys")
        ui.pressOnceSettled("mcp-ask-keys")
        until("it works there") { pc.state("github") == McpEntry.State.Works }
        assertEquals(listOf("carry github", "carry github", "carry github 3 keys"), mac.heard.toList())
        assertEquals(listOf("add", "use github codex off", "try github"), pc.heard.toList())
        assertTrue("the key did not go along", pc.given?.getJSONObject("variables")?.optString("GITHUB_TOKEN") == key)
        ui.onNodeWithTag(pc.row("github")).assertIsOn()
        holdsNoKey("once it is there")
        // It is taken away after a question, too. Both have it, so that nothing is lost by it.
        tap(pc.row("github"))
        wait("mcp-remove-yes")
        assertFalse(now { (fleet.mcp.asks as McpAsk.Remove).last })
        ui.pressOnceSettled("mcp-remove-yes")
        until("it is gone there") { pc.state("github") == null }
        assertEquals("remove github", pc.heard.last())
        ui.onNodeWithTag(pc.row("github")).assertIsOff()
        // Without the key; and what is refused is said in the row, without what was given.
        pc.refuses["add"] = "There is a “github” in your list already."
        tap(pc.row("github"))
        wait("mcp-ask-put")
        ui.pressOnceSettled("mcp-ask-put")
        wait(pc.row("github") + "-refused")
        assertEquals("carry github 3 none", mac.heard.last())
        ui.onNodeWithTag(pc.row("github")).assertIsOff()
        holdsNoKey("where it was refused")
    }

    @Test fun onePressPutsItOnAllAndOneTooOldToGiveItIsPassedOver() {
        val studio = Told("studio", "docs").apply { refuses["carry"] = "This Moonship does not know that of MCP servers." }
        val mac = Told("MacBook Pro", "docs")
        val (pc, mini) = Told("pc") to Told("mac-mini", "other")
        show()
        wait("mcp-all-docs")
        assertEquals(2, now { fleet.mcp.count })
        tap("mcp-all-docs")
        // Nothing goes along that anybody would have to know of.
        until("it is on both") { pc.state("docs") == McpEntry.State.Works && mini.state("docs") == McpEntry.State.Works }
        assertEquals(listOf("carry docs"), studio.heard.toList())
        assertEquals(listOf("carry docs", "carry docs 3 none"), mac.heard.toList())
        assertEquals(List(2) { listOf("add", "use docs codex off", "try docs") }, listOf(pc.heard.toList(), mini.heard.toList()))
        ui.waitUntil("nobody lacks it") { !there("mcp-all-docs") }
        // Only one that is too old has the other one: it says so, and leads to its update.
        mini.refuses["carry"] = "This Moonship does not know that of MCP servers."
        tap(pc.row("other"))
        wait(pc.row("other") + "-refused")
        assertEquals(mini.host.id, now { fleet.mcp.refusal(pc.host.id, "other")?.update })
        now { McpPage(fleet).close() }
        ui.waitUntil("who left has seen it") { !there(pc.row("other") + "-refused") }
    }
}
