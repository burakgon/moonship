package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import java.io.File
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TestRule
import org.junit.rules.TestWatcher
import org.junit.runner.Description

/** What a chat says of the folder it works in: that its repository is on its way there, whether it is trusted and what comes along, what waits meanwhile and for what, and that the conversation
 * goes on in another one. No computer is needed: the test tells the chat ([ToldChat]). `look=dark-tr-2.0` names the look, and `capture=yes` leaves a picture of each. */
internal class ChatFolderTest {
    private val asked = InstrumentationRegistry.getArguments()
    private val look = (asked.getString("look") ?: "light-en-1.0").split('-').let { (theme, language, text) -> Look(theme, language, text) }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    /** What was on the screen as a case fell: `test-fallen-CASE.png`. */
    @get:Rule(order = 2) val fallen: TestRule = object : TestWatcher() {
        override fun failed(error: Throwable, description: Description) {
            val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot() ?: return
            File(ui.activity.cacheDir, "test-fallen-${description.methodName}.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }
    private lateinit var chat: ToldChat
    private var shown by mutableStateOf<ToldChat?>(null)
    private var turn by mutableIntStateOf(0)

    @Before fun moves() = motion(on = true)
    @After fun rests() = motion(on = false)

    private fun main(run: () -> Unit) {
        ui.runOnUiThread(run)
        ui.waitForIdle()
    }
    private fun exists(tag: String) = ui.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.TestTag, tag)).fetchSemanticsNodes().isNotEmpty()
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    private fun heard(what: String, count: Int = 1): List<JSONObject> {
        ui.waitUntil("$what is asked", 5_000) { chat.heard(what).size >= count }
        return chat.heard(what)
    }

    private fun all(vararg of: Any?) = JSONArray(of.toList())
    private fun of(vararg fields: Pair<String, Any?>) = JSONObject().apply { for ((name, value) in fields) putOpt(name, value) }
    private fun waits(id: String, text: String, vararg more: Pair<String, Any?>) = of("id" to id, "kind" to "user", "text" to text, "state" to "waiting", *more)
    private fun note(id: String, text: String, vararg more: Pair<String, Any?>) = of("id" to id, "kind" to "note", "text" to text, *more)
    private val folder = "/home/ada/Developer/gum"
    private fun coming(vararg more: Pair<String, Any?>) = of("address" to "github.com/charmbracelet/gum", "folder" to folder, *more)
    private val cloned = note("n1", "Cloned charmbracelet/gum to ~/Developer/gum", "of" to "clone", "clone" to coming())
    private fun question(vararg more: Pair<String, Any?>) = of("id" to "t1", "kind" to "ask", "of" to "allow", "title" to "Do you trust this folder?", "trust" to true, "what" to folder, "folder" to folder,
        "why" to "Claude Code can read, change and run files here, and settings kept in the folder can run commands without asking.", "state" to "open",
        "choices" to all(of("id" to "trust", "name" to "Trust and Go On", "main" to true), of("id" to "deny", "name" to "Don’t Trust", "no" to true)), *more)
    private fun behind(vararg paths: String) = arrayOf("address" to "github.com/charmbracelet/gum", "private" to JSONArray(paths.map { of("path" to it, "size" to 212) }), "from" to "Studio", "root" to "/home/ada/Developer/gum")
    private val first = waits("u1", "Run the tests, and tell me what is broken.")
    private val second = waits("u2", "Then measure how long they take.")
    private fun state(vararg more: Pair<String, Any?>) = of("phase" to "quiet", "folder" to folder, *more)
    private val words = of("id" to "w1", "kind" to "text", "at" to 3.0, "text" to "The script is ready: `rename_photos.py`. It lists first which names would change, and changes them with `--write`.", "of" to "answer")

    /** A chat that is told anew, in a window of its own. */
    private fun tell(vararg can: String, what: ToldChat.() -> Unit) {
        main {
            chat = ToldChat(ui.activity, "queue", "edit", "drop", "move", "change", "stop", *can, version = "0.50.0")
            chat.host.near = { name -> chat.host.takeIf { name == "Studio" } }
            chat.tells()
            shown = chat
            turn++
        }
        main { chat.isThere() }
        main { chat.what() }
        ui.waitForIdle()
    }

    /** Its conversation has no project, as its computer's list has it. */
    private fun ToldChat.isLoose() {
        val terminal = room.terminal
        host.sessions[terminal] = session
        host.now("sidebar", Sidebar(listOf(Pane.Terminal(terminal))))
        host.facts[terminal] = Facts(terminal, "Name the photos by their date", program = "claude", app = "claude", status = "idle", conversation = true, folder = "/home/ada")
        val row = of("id" to "t1", "project" to "ada", "root" to "/home/ada", "name" to "ada", "folder" to "/home/ada", "branch" to "", "terminals" to all(terminal), "temp" to true, "general" to true)
        val listing = of("version" to 1, "workspaces" to JSONArray(), "agents" to all("claude"), "sharedWorkspaces" to true, "begin" to 1, "turns" to 1, "tempProjects" to true, "temps" to all(row))
        host.projects.take(runBlocking { ProjectDirectory { Reply.Text(listing.toString()) }.list()!! })
    }
    /** The turn that made a folder, with its answer. */
    private fun made(name: String) = arrayOf(said("Write a small script that names photos."),
        turn("t1").put("made", of("folder" to "/home/ada/Developer/$name", "name" to name)), JSONObject(words.toString()).put("turn", "t1"))

    private val states: Map<String, () -> Unit> = linkedMapOf(
        "cloning" to { tell { tells(first, second, more = state("clone" to coming("percent" to 43), "held" to "clone", "queue" to all("u1", "u2"))) } },
        "waits" to { tell { tells(first, more = state("clone" to coming("waits" to "github.com"), "held" to "clone", "queue" to all("u1"))) } },
        "stopping" to { tell { tells(first, more = state("clone" to coming("percent" to 43, "stopping" to true), "held" to "clone", "queue" to all("u1"))) } },
        "terminal" to { tell { tells(first, more = state("then" to "terminal", "clone" to coming("percent" to 71), "held" to "clone", "queue" to all("u1"))) } },
        "trust" to { tell { tells(cloned, first, question(*behind(".env")), more = state("phase" to "asking", "held" to "trust", "queue" to all("u1"), "asks" to all("t1"))) } },
        "trust-several" to {
            tell { tells(cloned, first, question(*behind(".env", ".env.local", "config/keys/service-account.json")), more = state("phase" to "asking", "held" to "trust", "queue" to all("u1"), "asks" to all("t1"))) }
            press("trust-copies")
            press("trust-copy-.env.local")
        },
        "trust-made" to { tell { tells(said("Write a small script that names photos."), words, question("made" to true), more = state("phase" to "asking", "held" to "trust", "asks" to all("t1"))) } },
        "not-copied" to {
            tell {
                tells(cloned, first, note("n2", ".env was not copied: this repository would commit it.", "tone" to "bad", "actions" to all(of("id" to "copy-again", "name" to "Try Again"), of("id" to "copy-without", "name" to "Go On Without It"))),
                    more = state("held" to "clone", "queue" to all("u1")))
            }
        },
        "changed-elsewhere" to {
            tell {
                tells(waits("u1", "Run the tests, and tell me what is broken.", "changing" to of("by" to "iPad")), waits("u2", "This is what it looks like.", "awaits" to all(of("name" to "photo.jpg", "from" to "iPhone"))), second.let { JSONObject(it.toString()).put("id", "u3") },
                    more = state("held" to "edit", "queue" to all("u1", "u2", "u3")))
            }
        },
        "changing" to {
            tell { tells(first, second, more = state("clone" to coming("percent" to 43), "held" to "clone", "queue" to all("u1", "u2"))) }
            press("waiting-change-u1")
            main { chat.tells(JSONObject(first.toString()).put("changing", of("by" to chat.room.by)), more = state("clone" to coming("percent" to 43), "held" to "edit", "queue" to all("u1", "u2"))) }
        },
        "meant" to {
            tell {
                tells(said("Write a small script that names photos."), words, waits("u1", "Make a second one for the videos.", "for" to "/home/ada"),
                    more = state("folder" to "/home/ada/Developer/photo-names", "held" to "folder", "queue" to all("u1")))
            }
        },
        "made" to { tell { isLoose(); tells(*made("photo-names"), more = state("folder" to "/home/ada")) } },
        "made-long" to { tell { isLoose(); tells(*made("names-for-the-photos-of-every-year"), more = state("folder" to "/home/ada")) } },
        "moved" to {
            tell {
                tells(said("Write a small script that names photos."), words,
                    more = state("folder" to "/home/ada/Developer/photo-names", "moved" to of("folder" to "/home/ada/Developer/photo-names", "left" to "rename_photos.py", "loose" to all("rename_photos.py"), "from" to "/home/ada", "undo" to true)))
            }
        },
    )
    private fun said(text: String) = of("id" to "m1", "kind" to "user", "at" to 1.0, "text" to text)

    private fun begin() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        // As the app's own window, whose frame leaves the bars and the keyboard their room.
        main {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
            @Suppress("DEPRECATION") ui.activity.window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        }
        ui.setContent { MoonTheme(settings) { shown?.let { key(turn) { Box(Modifier.fillMaxSize().background(chatGround()).safeDrawingPadding()) { it.Screen() } } } } }
        ui.waitForIdle()
    }

    private fun stands(state: String) {
        begin()
        states.getValue(state)()
    }
    /** A press just after others wait than before may have been for the one that stood there. */
    private fun meant(tag: String) {
        Thread.sleep(700)
        press(tag)
    }

    @Test fun whatWaitsForItsRepositoryIsChangedInTheFieldAndTakenOut() {
        stands("cloning")
        meant("waiting-change-u1")
        assertEquals("u1", heard("change").single().getString("id"))
        assertEquals("Run the tests, and tell me what is broken.", ui.runOnUiThread<String> { chat.room.writing.field.text.toString() })
        press("waiting-leave")
        assertEquals("", ui.runOnUiThread<String> { chat.room.writing.field.text.toString() })
        assertTrue(heard("change", 2).last().getBoolean("end"))
        meant("waiting-remove-u1")
        assertEquals("u1", heard("drop").single().getString("id"))
        assertTrue(chat.heard("now").isEmpty())
    }

    @Test fun whatWasWrittenForAnotherFolderGoesByAPressAlone() {
        stands("meant")
        assertTrue(chat.heard("now").isEmpty())
        meant("waiting-now-u1")
        assertEquals("u1", heard("now").single().getString("id"))
        states.getValue("meant")()
        press("waiting-more-u1")
        meant("waiting-remove-u1")
        assertEquals("u1", heard("drop").single().getString("id"))
        assertTrue(chat.heard("now").isEmpty())
    }

    @Test fun whatStayedBehindComesAlongOnlyWithItsTick() {
        stands("trust")
        assertFalse(ui.runOnUiThread<Boolean> { chat.room.brings.ticks("t1", ".env") })
        meant("allow-main-t1")
        heard("answer").single().let { yes ->
            assertEquals("trust", yes.getString("choice"))
            assertFalse(yes.has("copy"))
        }
        states.getValue("trust-several")()
        meant("allow-main-t1")
        heard("answer").single().let { yes ->
            assertEquals("trust", yes.getString("choice"))
            assertEquals(all(".env.local").toString(), yes.getJSONArray("copy").toString())
        }
        // The computer it lies on is away meanwhile: that is said, and by whom it was not sent.
        main { chat.tells(more = state("wants" to all(of("path" to ".env.local")))) }
        heard("bring").single().let { one ->
            assertEquals(".env.local", one.getString("path"))
            assertTrue(one.getString("failed"), one.getString("failed").startsWith("Studio "))
        }
    }

    @Test fun whatWasNotCopiedIsTriedAgainOrLeftBehind() {
        stands("not-copied")
        press("act-n2")
        assertEquals("n2 copy-again", heard("act").single().let { it.getString("id") + " " + it.getString("action") })
        press("act-n2-copy-without")
        assertEquals("copy-without", heard("act", 2).last().getString("action"))
    }

    /** What can be pressed is large enough for a finger, and no word is cut nor ends a line in itself. */
    @Test fun everyStateInThisLook() {
        begin()
        val wrong = mutableListOf<String>()
        for ((name, goes) in states) {
            if (asked.getString("pages")?.split(',')?.let { name in it } == false) continue
            goes()
            Thread.sleep(300)
            ui.waitForIdle()
            val dp = ui.density.density
            for (node in ui.onAllNodes(hasClickAction()).fetchSemanticsNodes()) {
                val tag = node.config.getOrNull(SemanticsProperties.TestTag) ?: continue
                val touch = node.touchBoundsInRoot
                if (!touch.isEmpty && (touch.height < 43.5f * dp || touch.width < 43.5f * dp)) wrong += "$name: $tag is too small for a finger, ${touch.size / dp}"
            }
            for (words in ui.brokenIn("chat")) wrong += "$name: “$words” ends a line in a word"
            if (look.text == "1.0") for (words in ui.cutIn("chat")) wrong += "$name: “$words” is cut"
            if (asked.getString("capture") == "yes") {
                val image = ui.picture()
                File(ui.activity.cacheDir, "test-chat-folder-$look-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
                image.recycle()
            }
        }
        assertEquals("", wrong.joinToString("\n"))
    }
}
