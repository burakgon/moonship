package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.ParcelFileDescriptor
import android.view.KeyEvent
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.*
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import kotlin.math.abs
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.rules.TestRule
import org.junit.rules.TestWatcher
import org.junit.runner.Description

/** The base of a walk through the app that takes a picture at each stop. Every part of the app has a tour of its own, in a file of
 * its own: a test that calls [begin] and then says its stops in [part]s.
 *
 * It needs the throwaway computer with its sample work, like every test under [EmulatorClient]. The pictures are `test-NAME.png` in
 * the app's cache, and `test-audit.txt` beside them says for each how large it is and where the keyboard began. */
internal abstract class Tour : ProjectClient() {
    private val missed = mutableListOf<String>()

    /** What was on the screen as a case fell: `test-fallen.png`. */
    @get:Rule(order = 2) val fallen: TestRule = object : TestWatcher() {
        override fun failed(error: Throwable, description: Description) {
            val image = instrumentation.uiAutomation.takeScreenshot() ?: return
            File(context.cacheDir, "test-fallen.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    /** Signs in, chooses the look that was asked for (`theme=light`, else black) and waits until the sample work is there. */
    protected fun begin(workspaces: Int = 8) {
        // Whoever photographs the way in has read the computer's card already, and is on its page.
        if (ui.runOnUiThread { fleet.saved.isEmpty() }) loginDirect()
        main { fleet.settings.selectTheme(options.getString("theme") ?: "oled") }
        // By their ids: before the computer has told its workspaces, the folders of its Terminals stand for them, under other names.
        waitFor("the sample work", 30_000) { host.projects.listing.workspaces.count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= workspaces }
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
            runCatching { shot("missed-$name") }
        }
        hide()
        repeat(3) { if (ui.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1) back() }
        main {
            if (fleet.selected?.fullScreen == true) host.full()
            // The pages of the place it went to go too; else that shows them when it is next chosen.
            fleet.reset()
            fleet.home()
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

    /** A yes to the folders that the agent of [room] asks about: the first press on a card that is longer than the window shows its end. */
    protected fun trust(room: ChatRoom) {
        waitFor("the question", 60_000) { room.asking != null }
        settle(14)
        val allow = "allow-main-" + ui.runOnUiThread { checkNotNull(room.asking).id }
        tap(allow)
        settle(14)
        if (ui.runOnUiThread<Boolean> { room.asking != null } && exists(allow)) tap(allow)
        waitFor("a yes", 30_000) { room.asking == null }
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

    // What the lab's agents tell

    /** A shell of its own beside the tabs that are there, in front. */
    protected fun freshShell() {
        val before = ui.runOnUiThread { host.selected }
        main { host.newTerminal(session.facts.folder) }
        waitFor("a shell", 20_000) { host.selected != before && host.selectedSession?.view?.inputEnabled == true }
        Thread.sleep(800)
    }

    /** Runs [line] in the shell in front; what it is to say once it is through is [said]. */
    protected fun run(line: String, said: String) {
        main { session.write("$line\r".toByteArray()) }
        waitFor(said, 20_000) { session.screen?.text?.contains(said) == true }
        main { session.write("clear\r".toByteArray()) }
        waitFor("a clear screen") { session.screen?.text?.contains(said) == false }
    }

    /** Claude Code · Work signed in, with arguments of its own, Claude Code in its place while its plan is used up, and four windows, of the
     * first of which [five] percent are gone. */
    protected fun tellPlan(here: Computer, five: Int) {
        val at = { span: String -> "$(date -u -v+$span +%Y-%m-%dT%H:%M:00+00:00)" }
        val usage = """{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"pro","rate_limits_available":true,"rate_limits":{"limits":[""" +
            """{"kind":"five_hour","group":"session","percent":$five,"resets_at":"%s","scope":null,"is_active":true},""" +
            """{"kind":"weekly_all","group":"weekly","percent":19,"resets_at":"%s","scope":null,"is_active":false},""" +
            """{"kind":"weekly_scoped","group":"weekly","percent":86,"resets_at":"%s","scope":{"model":{"display_name":"Opus"}},"is_active":false},""" +
            """{"kind":"monthly_all","group":"monthly","percent":71,"scope":null,"is_active":false}]}}}}"""
        run("rm -f ~/work-home/signed-out; grep -q chrome ~/config/profiles || printf 'arguments = --chrome\\nfallback = claude\\n' >>~/config/profiles; " +
            "printf '$usage\\n' \"${at("3H")}\" \"${at("4d")}\" \"${at("4d")}\" >~/work-home/usage; echo set=$(grep -c 'percent\":$five,' ~/work-home/usage)", "set=1")
        main { here.scope.launch { here.readProfiles(); here.readPlans(fresh = true) } }
        waitFor("the plan of Claude Code · Work", 40_000) {
            here.plans["claude@work"]?.windows?.any { it.used.toInt() == five } == true && here.agentProfiles?.first { it.id == "claude@work" }?.fallback == "claude"
        }
    }

    // The hand

    protected fun main(block: () -> Unit) = ui.runOnUiThread(block)

    /** Time goes on, as while a keyboard comes or a button turns: the phone's own, and that of the page, which in a test stands still by itself. */
    protected fun settle(times: Int = 8) = repeat(times) {
        Thread.sleep(50)
        ui.mainClock.advanceTimeBy(50)
        ui.waitForIdle()
    }

    protected fun exists(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    /** The first of the things that carry [tag]. */
    protected fun node(tag: String) = ui.onAllNodesWithTag(tag)[0]

    /** The whole tag of the first thing whose tag begins with [prefix], for rows that are named after a number. */
    protected fun tag(prefix: String): String {
        val named = SemanticsMatcher("tag begins with $prefix") { it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith(prefix) == true }
        val found = ui.onAllNodes(named, useUnmergedTree = true).fetchSemanticsNodes().firstOrNull() ?: throw AssertionError("nothing begins with $prefix")
        return found.config[SemanticsProperties.TestTag]
    }

    /** Presses what carries [tag]. An answer of a question counts only once it has stood there for a moment. */
    protected fun tap(tag: String) {
        if (ui.inDialog(tag)) ui.pressOnceSettled(tag) else node(tag).performClick()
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
        // Of what is seen by then: a page that has only just been asked for takes no Back yet.
        ui.waitForIdle()
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        Thread.sleep(170)
    }

    /** How high the keyboard stands, 0 while it is away. */
    protected fun ime(): Int = ui.runOnUiThread { ViewCompat.getRootWindowInsets(ui.activity.window.decorView)?.getInsets(WindowInsetsCompat.Type.ime())?.bottom ?: 0 }

    protected fun hide() {
        if (ime() > 0) back()
    }

    /** Brings the keyboard up for what carries [tag], a field or a Terminal, as a tap on it does. */
    protected fun write(tag: String) {
        ui.waitUntil(8_000) { exists(tag) }
        if (SemanticsActions.RequestFocus in node(tag).fetchSemanticsNode().config) node(tag).performSemanticsAction(SemanticsActions.RequestFocus)
        else if (ime() == 0) tap(tag)
        Thread.sleep(500)
        if (ime() == 0) main { WindowCompat.getInsetsController(ui.activity.window, ui.activity.window.decorView).show(WindowInsetsCompat.Type.ime()) }
        val end = System.currentTimeMillis() + 8_000
        while (ime() == 0 && System.currentTimeMillis() < end) Thread.sleep(100)
        Thread.sleep(500)
    }

    /** Gives the window another size, in dp: a folding phone that is opened, folded or turned. Android makes the activity anew for it.
     * [folded] puts it back. */
    protected fun unfold(width: Int, height: Int) {
        // Not asked before it is needed: the first command of a test holds the rotation as it is then, and before the app is in front
        // that is the home screen's, upright.
        if (size == null) size = shell("wm size").lines().last { ':' in it }.substringAfter(':').trim()
        val density = context.resources.configuration.densityDpi
        shell("wm size ${width * density / 160}x${height * density / 160}")
        waitFor("a window of $width by $height", 20_000) { abs(ui.activity.resources.configuration.screenWidthDp - width) < 60 }
        ui.waitForIdle()
        Thread.sleep(700)
    }

    /** The window's size before the first [unfold]. */
    private var size: String? = null

    /** The device is as it was, whatever became of the test. */
    @After fun folded() {
        val before = size ?: return
        size = null
        shell("wm size $before")
        Thread.sleep(1_200)
        ui.waitForIdle()
    }

    protected fun shell(command: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(command)).bufferedReader().use { it.readText() }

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
