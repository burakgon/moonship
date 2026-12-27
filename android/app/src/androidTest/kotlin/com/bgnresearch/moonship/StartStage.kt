package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Rule
import org.junit.rules.TestRule
import org.junit.rules.TestWatcher
import org.junit.runner.Description

/** The whole app in its window with computers that are made up ([ToldStart]), for what begins work in it: how it looks ([StartGalleryTest]) and what comes of it ([StartFlowTest]). */
internal abstract class StartStage(protected val look: Look) {
    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    /** What was on the screen as a case fell: `test-fallen.png`. */
    @get:Rule(order = 2) val fallen: TestRule = object : TestWatcher() {
        override fun failed(error: Throwable, description: Description) {
            val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot() ?: return
            File(ui.activity.cacheDir, "test-fallen-${description.methodName}.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
    }
    protected lateinit var told: ToldStart
    protected val fleet get() = told.fleet
    protected val page get() = fleet.newWork!!
    protected val turkish get() = look.language == "tr"
    protected var there by mutableStateOf(false)

    protected fun main(run: () -> Unit) {
        ui.runOnUiThread(run)
        ui.waitForIdle()
    }
    protected fun wait(what: String, until: () -> Boolean) = ui.waitUntil("$what is there", 8_000) { ui.runOnUiThread<Boolean>(until) }
    protected fun shown(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    protected fun press(tag: String) {
        ui.waitUntil("$tag is there", 8_000) { shown(tag) }
        ui.onAllNodesWithTag(tag)[0].performClick()
        ui.waitForIdle()
    }
    protected fun type(tag: String, words: String) {
        press(tag)
        ui.onNodeWithTag(tag).performTextReplacement(words)
        ui.waitForIdle()
    }
    protected fun words() = type("new-workspace-task", if (turkish) "Aramayı hızlandır ve ne kadar sürdüğünü yaz" else "Make the search faster, and write how long it took")

    /** Three computers, the first with a project in front and the last away. */
    protected fun ToldStart.usual(): List<ToldSite> {
        val studio = site("Studio") {
            val orbit = project("orbit", tabs = arrayOf("Keep the list still under a finger"))
            work("retry-uploads", orbit, "Retry uploads that break off")
            project("atlas", hours = 5)
            project("ferry", hours = 50)
            project("notes", git = false, hours = 90)
            folder("kiln")
            folder("heart", days = 9)
            folder("clips", git = false, days = 20)
            left["$usual/orbit"] = JSONObject().put("version", 1).put("commits", 2).put("changed", 5).put("private", JSONArray().put(JSONObject().put("path", ".env").put("size", 212)))
        }
        val bench = site("workbench") {
            project("lantern", hours = 2)
            project("hava-durumu", hours = 30)
        }
        val laptop = site("laptop") { project("harbor", hours = 40) }
        laptop.answers(false)
        front(studio)
        return listOf(studio, bench, laptop)
    }

    /** The person is in its first Terminal, which nobody opens here. */
    protected fun ToldStart.front(site: ToldSite) {
        site.host.now("selected", 1)
        fleet.show(site.host)
    }

    protected fun usual(): List<ToldSite> {
        var all = emptyList<ToldSite>()
        main { all = told.usual() }
        return all
    }

    protected fun begin(kind: StartKind = StartKind.Project, on: ToldSite? = null) {
        main { fleet.newWork(on?.host) }
        wait("where work can go") { fleet.saved.filter { it.interactive }.all { fleet.finds.places(it.id) != null } }
        if (kind != StartKind.Project) main { page.kind(kind) }
    }

    /** The page on which a conversation of the first computer goes on in a project. */
    protected val into get() = fleet.pages(fleet.tab).filterIsInstance<IntoProject>().single()
    protected fun turn(pressed: String? = null, made: List<String> = emptyList(), loose: List<String> = emptyList(), program: String = "claude", tells: JSONObject.() -> Unit = {}) {
        val (studio) = usual()
        var id = 0
        main { id = studio.talk(if (turkish) "Fotoğrafları tarihe göre adlandır" else "Name the photos by their date", made = made, loose = loose, program = program) }
        studio.looks(id, tells)
        main { fleet.turnInto(studio.host, id, pressed?.let { studio.usual + "/" + it }) }
        wait("how it stands") { into.turn != null }
    }

    /** It is in front in its Terminal; [goes]: and in the project it was given. */
    protected fun talked(made: List<String>, loose: List<String> = emptyList(), goes: Boolean = false) {
        val (studio) = usual()
        var id = 0
        main { id = studio.talk(if (turkish) "Fotoğrafları tarihe göre adlandır" else "Name the photos by their date", made = made, loose = loose) }
        main { fleet.show(studio.host, id) }
        if (!goes) return
        main { fleet.turnInto(studio.host, id) }
        wait("how it stands") { into.turn != null }
        press("into-project-go")
        wait("the project") { studio.host.movedBy(id) != null && fleet.pages(fleet.tab).none { it is IntoProject } }
    }

    protected fun repository(address: String) = main { page.pick(StartThing.Repository(StartAim.Repository(RepositoryPlace.pasted(address)!!, address))) }
    protected fun told(what: String = "the answer") = wait(what) { page.view.let { !it.waits && (it.aim !is StartAim.Repository || it.looked != null) } }

    @After fun over() = ui.runOnUiThread { told.over() }

    /** The app stands, with none of the computers yet. */
    protected fun opens() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
            // As the app's own window.
            @Suppress("DEPRECATION") ui.activity.window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            told = ToldStart(ui.activity)
        }
        ui.setContent { MoonTheme(settings) { if (there) CompositionLocalProvider(LocalFleet provides fleet) { ClientWindow(fleet) {} } } }
        wait("what this phone keeps") { fleet.loaded }
    }

    /** Everything goes, and the app begins once more. */
    protected fun anew() {
        main { there = false; told.over() }
        main { there = true }
    }
}
