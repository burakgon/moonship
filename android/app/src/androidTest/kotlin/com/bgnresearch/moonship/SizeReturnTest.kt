package com.bgnresearch.moonship

import android.app.Activity
import android.app.Application
import android.os.Bundle
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.Lifecycle
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GridSize
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.terminal.TerminalKey
import com.bgnresearch.moonship.terminal.TerminalSize
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test

/** A Terminal has the size of this phone as soon as its person comes back to it or touches it, whoever had it meanwhile, and the others have it in
 * theirs again as that person goes. The other here is a second viewer as wide as a window. Run with the sample work, `sample twob`; what is said of
 * a chat wants a Claude Code that answers beside it, `claude=chat`. */
internal class SizeReturnTest : ShellTour() {
    private val window = GridSize(150, 45, 8, 16, 0xe5e5e5, 0x111111, 0xbababa)
    private lateinit var owner: Session
    private var other: Connected? = null
    /** The size that the Terminal has at the computer, as the other viewer is told. */
    @Volatile private var there = ""
    /** How wide the screens were that this phone has drawn. */
    private val drawn = CopyOnWriteArrayList<Int>()

    private val app get() = context.applicationContext as Application
    private val watch = object : Application.ActivityLifecycleCallbacks {
        override fun onActivityCreated(activity: Activity, state: Bundle?) {
            activity.window.decorView.viewTreeObserver.addOnDrawListener { drawnNow()?.let { drawn += it } }
        }
        override fun onActivityStarted(activity: Activity) = Unit
        override fun onActivityResumed(activity: Activity) = Unit
        override fun onActivityPaused(activity: Activity) = Unit
        override fun onActivityStopped(activity: Activity) = Unit
        override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) = Unit
        override fun onActivityDestroyed(activity: Activity) = Unit
    }

    private fun drawnNow() = if (::owner.isInitialized) owner.view?.takeIf { it.isAttachedToWindow }?.screen?.takeUnless { it.isClosed }?.columns else null
    private fun mine() = owner.view?.terminalSize?.let { "${it.columns}x${it.rows}" }
    private fun live() = owner.screen?.takeIf { owner.view?.screen === it }?.let { "${it.columns}x${it.rows}" }

    @Before fun watched() = app.registerActivityLifecycleCallbacks(watch)

    @After fun left() {
        app.unregisterActivityLifecycleCallbacks(watch)
        main { other?.close() }
    }

    private fun begun(words: String = "") {
        owner = shell()
        if (words.isNotEmpty()) submit(words)
        val id = owner.id
        main {
            host.scope.launch {
                other = host.dialer().connect().also { link ->
                    val bridge = checkNotNull(link.bridge)
                    bridge.start()
                    bridge.subscribe(Request.attach(id)) { said -> (said.getOrNull() as? Reply.Attached)?.let { there = "${it.columns}x${it.rows}" } }
                }
            }
        }
        waitFor("the other viewer") { there.isNotEmpty() }
        // The window that Android made for the test was there before this one listened.
        main { ui.activity.window.decorView.viewTreeObserver.addOnDrawListener { drawnNow()?.let { drawn += it } } }
        has("as it opens")
    }

    private fun has(what: String) = waitFor("$what: in this phone's size, and not ${live()} here and $there there", 8_000) { stands() }
    private fun stands() = live() != null && live() == mine() && there == mine()
    private fun theirs(what: String) = waitFor("$what: in the window's size, and not $there", 5_000) { there == "150x45" }

    /** The other viewer shows it, and nobody has touched it there. */
    private fun shown() = main { checkNotNull(other?.bridge).run { present(owner.id, null); present(owner.id, window) } }

    /** Somebody types there. */
    private fun taken() {
        main { checkNotNull(other?.bridge).run { present(owner.id, null); present(owner.id, window, claim = true) } }
        theirs("taken")
    }

    /** The person goes and comes again: the others have it meanwhile, and nothing as wide as their window is seen on the way back. */
    private fun comes(what: String, go: () -> Unit, back: () -> Unit) {
        shown()
        has("before $what")
        go()
        ui.waitForIdle()
        theirs("away by $what")
        taken()
        Thread.sleep(200)
        val widest = columns
        drawn.clear()
        back()
        has("back from $what")
        assertEquals("seen on the way back from $what", emptyList<Int>(), drawn.filter { it > widest }.distinct())
        log("$what: ${drawn.distinct()} seen, $there")
    }

    private val columns get() = ui.runOnUiThread { checkNotNull(owner.view?.terminalSize ?: last).also { last = it }.columns }
    private var last: TerminalSize? = null

    @Test fun whoComesBackHasItInThisPhonesSizeAndGivesItBackAsTheyGo() {
        begun("for i in $(seq 1 60); do echo \"line \$i, which is longer than a phone is wide and is broken there, but not beside it in a window\"; done")
        columns
        val scenario = ui.activityRule.scenario
        comes("another app", { scenario.moveToState(Lifecycle.State.CREATED) }) { scenario.moveToState(Lifecycle.State.RESUMED) }
        comes("a page", { main { fleet.open(Panel.Settings) } }) { main { fleet.back() } }
        comes("another place", { main { fleet.choose(HomeTab.More) } }) { main { fleet.choose(HomeTab.Agents) } }
        comes("the list", { main { fleet.leave() } }) { main { fleet.show(host, owner.id) } }
        val before = ui.runOnUiThread { host.group?.ids.orEmpty() + owner.id }
        val next = ui.runOnUiThread { host.sidebar.ordered.first { it !in before } }
        comes("another tab", { main { host.select(next) } }) { main { host.select(owner.id) } }
        // Beside Recents the app stays in sight, and is not told that it goes: only its window loses the focus.
        shown()
        has("before Recents")
        shell("input keyevent KEYCODE_APP_SWITCH")
        Thread.sleep(1_200)
        taken()
        shell("am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n ${context.packageName}/com.bgnresearch.moonship.MainActivity")
        has("back from Recents")
        // The one that is open is chosen once more, as where the list stands beside the work.
        shown()
        taken()
        main { host.select(owner.id) }
        has("chosen again")
    }

    @Test fun whoComesFromItsChatHasIt() {
        assumeTrue(options.getString("claude") == "chat")
        begun("touch ~/boxed; claude")
        waitFor("its conversation is named", 30_000) { owner.id in host.sidebar.talks }
        settle(20)
        main { owner.write("Fix the login\r".toByteArray()) }
        waitFor("its answer", 20_000) { owner.screen?.text?.contains("answered") == true }
        columns
        comes("its chat", {
            main { host.showTalk(owner, asChat = true) }
            waitFor("its chat is in sight") { owner.view == null && host.talk(owner.id) != null }
        }) { main { host.showTalk(owner, asChat = false) } }
    }

    @Test fun aWindowThatIsMadeAnewHasIt() {
        begun()
        columns
        for ((what, width, height) in listOf(Triple("unfolded", 820, 900), Triple("turned", 900, 420))) {
            shown()
            has("before it is $what")
            taken()
            unfold(width, height)
            has(what)
            assertEquals("seen as it was $what", emptyList<Int>(), drawn.takeLast(3).filter { it == 150 })
            folded()
            has("again as before")
        }
    }

    @Test fun whoTouchesItHasItWhereAnotherTookIt() {
        begun("for i in $(seq 1 60); do echo row \$i; done")
        val middle = ui.runOnUiThread { checkNotNull(owner.view).let { view -> IntArray(2).also(view::getLocationOnScreen).let { Offset(it[0] + view.width / 2f, it[1] + view.height / 2f) } } }
        fun touched(what: String, touch: () -> Unit) {
            shown()
            taken()
            waitFor("another's size here") { live() == "150x45" }
            touch()
            has(what)
        }
        fun glass(vararg events: Triple<Int, Offset, Long>) {
            val now = SystemClock.uptimeMillis()
            for ((action, at, wait) in events) {
                val event = MotionEvent.obtain(now, SystemClock.uptimeMillis(), action, at.x, at.y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
                instrumentation.uiAutomation.injectInputEvent(event, true)
                event.recycle()
                Thread.sleep(wait)
            }
        }
        hide()
        // The tap does what it does: here it brings the keyboard.
        touched("a tap") { touch(middle) }
        waitFor("its keyboard") { owner.keyboard }
        ui.waitUntil(6_000) { ime() > 0 }
        hide()
        val step = Offset(0f, dp(24f))
        touched("a drag") { glass(Triple(MotionEvent.ACTION_DOWN, middle, 30), Triple(MotionEvent.ACTION_MOVE, middle + step, 30), Triple(MotionEvent.ACTION_MOVE, middle + step * 2f, 400), Triple(MotionEvent.ACTION_UP, middle + step * 2f, 60)) }
        touched("a key") { tap("strip-mod-${TerminalKey.CTRL}") }
        main { owner.modifiers = 0; owner.locked = 0 }
        // Whoever marks words there keeps them: nothing is taken from under them.
        taken()
        waitFor("another's size here") { live() == "150x45" }
        val word = ui.runOnUiThread { checkNotNull(owner.view).let { view -> IntArray(2).also(view::getLocationOnScreen).let { Offset(it[0] + dp(6f), it[1] + view.height / 4f) } } }
        glass(Triple(MotionEvent.ACTION_DOWN, word, 900), Triple(MotionEvent.ACTION_UP, word, 700))
        assertNotNull("marked", ui.runOnUiThread { owner.selection })
        assertEquals("150x45", there)
        main { owner.view?.clearSelection() }
        touched("typed in") { type(owner, "x") }
    }

    @Test fun aLineThatComesBackKeepsWhatWasThisPhonesAndTakesNothingFromAnother() {
        begun()
        fun lost() {
            val line = ui.runOnUiThread { host.connectionId }
            main { checkNotNull(host.bridge).stop(LinkException(Failure.Timeout)) }
            waitFor("another line", 20_000) { host.connectionId != line && host.interactive && owner.ready }
        }
        shown()
        has("before the line is lost")
        lost()
        has("on the next line")
        taken()
        lost()
        Thread.sleep(1_500)
        assertEquals("nobody touched it here", "150x45", there)
        main { fleet.open(Panel.Settings) }
        ui.waitForIdle()
        Thread.sleep(200)
        main { fleet.back() }
        has("come back to")
    }

    /** The way back is enough by itself, for who reads back too: a window has the keys only some time after it is seen, and until then it would be in the
     * others' letters. Here it has them all the while, and says nothing of the way back. */
    @Test fun whoComesBackHasItBeforeTheWindowHasTheKeys() {
        begun("for i in $(seq 1 300); do echo row \$i; done")
        waitFor("the last row") { owner.screen?.text?.contains("row 300") == true }
        fun comes(what: String) {
            main { fleet.foreground(false) }
            taken()
            main { fleet.foreground(true) }
            has(what)
        }
        comes("back to what goes on")
        hide()
        main { checkNotNull(owner.view).scrollRows(-120) }
        waitFor("reading") { owner.history != null }
        Thread.sleep(500)
        comes("back to what is read")
        assertTrue("it is read on", ui.runOnUiThread { owner.view?.readingHistory == true })
    }

    @Test fun whoReadsBackKeepsTheirRows() {
        begun("for i in $(seq 1 300); do echo row \$i; done")
        waitFor("the last row") { owner.screen?.text?.contains("row 300") == true }
        hide()
        main { checkNotNull(owner.view).scrollRows(-120) }
        waitFor("reading") { owner.history != null }
        Thread.sleep(500)
        val top = ui.runOnUiThread { checkNotNull(owner.history).top }
        shown()
        val scenario = ui.activityRule.scenario
        scenario.moveToState(Lifecycle.State.CREATED)
        Thread.sleep(800)
        assertEquals("its rows stay as they are", ui.runOnUiThread { mine() }, there)
        taken()
        Thread.sleep(300)
        scenario.moveToState(Lifecycle.State.RESUMED)
        has("read on")
        Thread.sleep(600)
        assertEquals("the row at the top", top, ui.runOnUiThread { owner.history?.top })
        assertTrue(ui.runOnUiThread { owner.view?.readingHistory == true })
    }
}
