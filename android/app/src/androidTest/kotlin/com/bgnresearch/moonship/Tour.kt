package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.view.KeyEvent
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.*
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals

/** The base of a walk through the app that takes a picture at each stop. Every part of the app has a tour of its own, in a file of
 * its own: a test that calls [begin] and then says its stops in [part]s.
 *
 * It needs the throwaway computer with its sample work, like every test under [EmulatorClient]. The pictures are `test-NAME.png` in
 * the app's cache, and `test-audit.txt` beside them says for each how large it is and where the keyboard began. */
internal abstract class Tour : ProjectClient() {
    private val missed = mutableListOf<String>()

    /** Signs in, chooses the look that was asked for (`theme=light`, else black) and waits until the sample work is there. */
    protected fun begin(workspaces: Int = 8) {
        // Whoever photographs the way in has read the computer's card already, and is on its page.
        if (ui.runOnUiThread { fleet.saved.isEmpty() }) loginDirect()
        main { fleet.settings.selectTheme(options.getString("theme") ?: "oled") }
        waitFor("the sample work", 30_000) { host.projects.listing.workspaces.count { it.terminals.isNotEmpty() } >= workspaces }
        // The first states of the agents come after the list itself.
        Thread.sleep(2_500)
        main { fleet.panelOpen = false }
    }

    /** One place of the tour. If it cannot be walked to its end the others are still seen; what was missed is told when all are
     * through. Afterwards the app stands on its list again, whatever was open. */
    protected fun part(name: String, body: () -> Unit) {
        try {
            body()
        } catch (error: Throwable) {
            missed += "$name: ${error.message?.take(200)}"
            log("MISSED $name ${error.message?.take(200)}")
        }
        hide()
        repeat(3) { if (ui.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1) back() }
        main {
            if (fleet.selected?.fullScreen == true) host.full()
            fleet.home()
            fleet.choose(HomeTab.Agents)
            fleet.panelOpen = false
        }
    }

    @After fun everyPartWasSeen() = assertEquals("Parts that were not seen to their end", "", missed.joinToString("\n"))

    // Where the tour goes

    /** Opens a workspace of the sample work by its name, or a project by its folder's. */
    protected fun open(name: String) {
        main {
            val at = fleet.saved.first()
            val workspace = at.projects.listing.workspaces.first { it.name == name || it.folder.endsWith("/$name") && it.folder == it.root }
            fleet.show(at, workspace.terminals.firstOrNull { it in at.sidebar.chats } ?: workspace.terminals.first())
        }
        waitFor("workspace $name") { host.projects.active != null && host.selectedSession != null }
        Thread.sleep(150)
    }

    /** Opens a workspace whose agent is seen as a chat, and waits for its conversation. */
    protected fun chat(name: String): ChatRoom {
        open(name)
        waitFor("chat $name") { host.chat(session.id)?.let { it.ready && it.items.isNotEmpty() } == true }
        return ui.runOnUiThread { checkNotNull(host.chat(session.id)) }
    }

    /** Opens a page without the way there, and takes its picture. */
    protected fun page(name: String, make: () -> Panel) {
        main { fleet.open(make()) }
        shot(name, 500)
    }

    /** Opens the menu behind [tag], takes its picture and puts it away. */
    protected fun menu(tag: String, name: String = tag) {
        scroll(tag)
        tap(tag)
        shot(name, 350)
        back()
    }

    // The hand

    protected fun main(block: () -> Unit) = ui.runOnUiThread(block)

    protected fun exists(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    /** The first of the things that carry [tag]. */
    protected fun node(tag: String) = ui.onAllNodesWithTag(tag)[0]

    /** The whole tag of the first thing whose tag begins with [prefix], for rows that are named after a number. */
    protected fun tag(prefix: String): String {
        val named = SemanticsMatcher("tag begins with $prefix") { it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith(prefix) == true }
        val found = ui.onAllNodes(named, useUnmergedTree = true).fetchSemanticsNodes().firstOrNull() ?: throw AssertionError("nothing begins with $prefix")
        return found.config[SemanticsProperties.TestTag]
    }

    protected fun tap(tag: String) {
        node(tag).performClick()
        Thread.sleep(70)
    }

    protected fun hold(tag: String) {
        node(tag).performTouchInput { longClick() }
        Thread.sleep(70)
    }

    /** Brings [tag] into sight where it stands in something that scrolls. */
    protected fun scroll(tag: String) {
        try { node(tag).performScrollTo() } catch (_: AssertionError) {}
    }

    protected fun back() {
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        Thread.sleep(170)
    }

    /** How high the keyboard stands, 0 while it is away. */
    protected fun ime(): Int = ui.runOnUiThread { ViewCompat.getRootWindowInsets(ui.activity.window.decorView)?.getInsets(WindowInsetsCompat.Type.ime())?.bottom ?: 0 }

    protected fun hide() {
        if (ime() > 0) back()
    }

    /** Takes the picture of what is on the screen once it stands: [delay] is for what the computer still has to say, and for what
     * moves without Compose knowing of it. */
    protected fun shot(name: String, delay: Long = 180) {
        // What was asked for is composed before the wait, not after it: a page asks the computer only once it is there.
        ui.waitForIdle()
        Thread.sleep(delay)
        val image = ui.picture()
        val keyboard = ime()
        log("$name ${image.width}x${image.height} keyboard=$keyboard from=${image.height - keyboard}")
        File(context.cacheDir, "test-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        image.recycle()
    }

    protected fun log(line: String) = File(context.cacheDir, "test-audit.txt").appendText("$line\n")
}
