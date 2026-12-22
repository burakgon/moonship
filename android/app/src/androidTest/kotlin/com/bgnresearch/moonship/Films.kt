package com.bgnresearch.moonship

import android.accessibilityservice.AccessibilityServiceInfo
import android.content.Intent
import android.graphics.Rect
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.activity.ComponentActivity
import androidx.lifecycle.ViewModelProvider
import androidx.test.platform.app.InstrumentationRegistry
import kotlin.concurrent.thread
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Suite

/** Films of the app as the keyboard comes and goes, as a row is swiped and as the phone turns, to look at one frame after the other: what
 * jumps, or is small for a moment, no picture of a stop shows. Every other test here holds the app's clock; this one lets it run.
 *
 * Only where it is asked for (`film=yes`), with the sample work. The films are `film-NAME.mp4` in the device's `/data/local/tmp`. */
@RunWith(Suite::class)
@Suite.SuiteClasses(FilmsPair::class, FilmsWatch::class)
class Films

private fun asked() = assumeTrue(InstrumentationRegistry.getArguments().getString("film") == "yes")

/** Adds the computer the way every test does. The films then find it in an app that was started anew. */
internal class FilmsPair : ProjectClient() {
    @Before fun only() = asked()
    @Test fun pair() { loginDirect(); Thread.sleep(1_500) }
}

class FilmsWatch {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context get() = instrumentation.targetContext
    private val automation get() = instrumentation.uiAutomation

    @Before fun only() = asked()

    private fun shell(command: String) = ParcelFileDescriptor.AutoCloseInputStream(automation.executeShellCommand(command)).use { it.readBytes() }
    private fun motion(scale: Int) {
        for (one in listOf("window_animation_scale", "transition_animation_scale", "animator_duration_scale")) shell("settings put global $one $scale")
    }
    private fun turn(rotation: Int) { shell("cmd window user-rotation lock $rotation") }

    private fun <T> main(block: () -> T): T {
        var told: Result<T>? = null
        instrumentation.runOnMainSync { told = runCatching(block) }
        return checkNotNull(told).getOrThrow()
    }
    private fun until(what: String, met: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + 30_000
        while (!main(met)) { check(SystemClock.uptimeMillis() < end) { "never came: $what" }; Thread.sleep(100) }
    }

    private fun things(): List<AccessibilityNodeInfo> {
        val all = mutableListOf<AccessibilityNodeInfo>()
        fun gather(one: AccessibilityNodeInfo) { all += one; for (at in 0 until one.childCount) one.getChild(at)?.let(::gather) }
        for (window in automation.windows) window.root?.let(::gather)
        return all
    }
    private fun place(one: AccessibilityNodeInfo) = Rect().also(one::getBoundsInScreen)
    private fun tap(x: Float, y: Float) {
        val now = SystemClock.uptimeMillis()
        for ((action, at) in listOf(MotionEvent.ACTION_DOWN to now, MotionEvent.ACTION_UP to now + 40)) {
            val event = MotionEvent.obtain(now, at, action, x, y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
            automation.injectInputEvent(event, true)
            event.recycle()
        }
    }
    private fun tap(one: AccessibilityNodeInfo) = place(one).let { tap(it.exactCenterX(), it.exactCenterY()) }
    /** The highest thing of that name which is not one of the places in a rail: three are called More. */
    private fun tap(words: Int) {
        val name = context.getString(words)
        val rail = 90 * context.resources.displayMetrics.density
        val named = things().filter { it.contentDescription?.toString() == name || it.text?.toString() == name }.filter { place(it).left > rail }
        tap(checkNotNull(named.minByOrNull { place(it).top }) { "nothing is called $name" })
    }
    private fun tapField() = tap(things().last { it.isEditable && it.isVisibleToUser })
    private fun back() = instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)

    private fun film(name: String, seconds: Int, act: () -> Unit) {
        val camera = thread { shell("screenrecord --bit-rate 16000000 --time-limit $seconds /data/local/tmp/film-$name.mp4") }
        Thread.sleep(1_200)
        act()
        camera.join()
    }
    /** On its side and back again. */
    private fun filmTurns(name: String) = film(name, 11) { turn(1); Thread.sleep(4_000); turn(0); Thread.sleep(3_500) }

    @Test fun watch() {
        automation.serviceInfo = automation.serviceInfo.apply { flags = flags or AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS }
        motion(1)
        try {
            val start = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            val activity = instrumentation.startActivitySync(start) as ComponentActivity
            val fleet = main { ViewModelProvider(activity)[Fleet::class.java] }
            until("the sample work") {
                fleet.saved.firstOrNull()?.takeIf { it.interactive }?.projects?.listing?.workspaces.orEmpty().count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
            }
            Thread.sleep(3_000)
            val host = main { fleet.saved.first() }
            fun open(name: String) {
                main {
                    val workspace = host.projects.listing.workspaces.first { it.name == name || it.folder.endsWith("/$name") && it.folder == it.root }
                    fleet.show(host, workspace.terminals.firstOrNull { it in host.sidebar.chats } ?: workspace.terminals.first())
                }
                Thread.sleep(2_500)
            }

            film("search", 6) { tapField(); Thread.sleep(1_500); back(); Thread.sleep(1_500) }
            // A row is swiped toward the start, and the sheet that asks until when is put away again.
            val row = place(things().filter { "Flaky test" in "${it.text} ${it.contentDescription}" }.maxBy { place(it).width() })
            film("swipe", 6) {
                shell("input swipe ${row.right - row.width() / 6} ${row.centerY()} ${row.left + row.width() / 6} ${row.centerY()} 250")
                Thread.sleep(1_800); back(); Thread.sleep(1_500)
            }
            // The question for a name is a window of its own, and the keyboard comes with it.
            film("rename", 7) {
                shell("input swipe ${row.centerX()} ${row.centerY()} ${row.centerX()} ${row.centerY()} 700")
                Thread.sleep(900); tap(R.string.home_rename); Thread.sleep(2_500); back(); Thread.sleep(700)
            }
            if (things().any { it.isEditable && it.text?.toString() == "Flaky test" }) { back(); Thread.sleep(700) }
            open("notes")
            val view = main { checkNotNull(host.selectedSession?.view) }
            val at = IntArray(2).also { main { view.getLocationOnScreen(it) } }
            film("terminal", 6) { tap(at[0] + view.width / 2f, at[1] + view.height / 3f); Thread.sleep(2_000); back(); Thread.sleep(1_500) }
            // The same with words from top to bottom: the last of them go up and down with the keyboard, as large as they are.
            main { host.selectedSession?.paste((1..60).joinToString("\n") { "line $it of what was said here" }, enter = true) }
            Thread.sleep(1_200)
            film("terminal-full", 6) { tap(at[0] + view.width / 2f, at[1] + view.height / 3f); Thread.sleep(2_000); back(); Thread.sleep(1_500) }
            film("find", 7) { tap(R.string.more); Thread.sleep(900); tap(R.string.space_find); Thread.sleep(3_000) }
            back(); back(); Thread.sleep(600)
            open("Measure the hidden panes")
            film("chat", 6) { tapField(); Thread.sleep(2_000); back(); Thread.sleep(1_500) }
            filmTurns("chat-turns")
            main { fleet.home() }
            Thread.sleep(1_500)
            val room = context.resources.displayMetrics
            shell("input swipe ${room.widthPixels / 2} ${room.heightPixels * 6 / 10} ${room.widthPixels / 2} ${room.heightPixels * 3 / 10} 400")
            Thread.sleep(1_500)
            filmTurns("list-turns")
        } finally {
            turn(0)
            motion(0)
        }
    }
}
